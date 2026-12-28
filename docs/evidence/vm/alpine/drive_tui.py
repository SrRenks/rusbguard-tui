import codecs
import fcntl
import json
import os
import pty
import select
import signal
import struct
import subprocess
import sys
import termios
import time
import traceback
import re
import pwd
import urllib.request
from pathlib import Path

PORT = os.environ.get('HTTP_PORT', '')
PREFIX = os.environ.get('UPLOAD_PREFIX', 'scenario')
BINARY = '/tmp/rusbguard-tui'
STATE = Path(f'/tmp/rusbguard_state_{os.geteuid()}')
DEBUG_LOG = Path(f'/tmp/rusbguard_drive_{os.geteuid()}.log')

def debug(message):
    with DEBUG_LOG.open('a') as handle:
        handle.write(f'{time.time():.3f} {message}\n')


class Screen:
    def __init__(self, rows, cols):
        self.rows = rows
        self.cols = cols
        self.grid = [[' '] * cols for _ in range(rows)]
        self.row = 0
        self.col = 0
        self.saved = (0, 0)
        self.state = 'normal'
        self.csi = ''

    def clear(self):
        self.grid = [[' '] * self.cols for _ in range(self.rows)]

    def feed(self, text):
        for char in text:
            self._feed_char(char)

    def _feed_char(self, char):
        if self.state == 'esc':
            self._esc(char)
            return
        if self.state == 'csi':
            if '@' <= char <= '~':
                self._csi(self.csi, char)
                self.state = 'normal'
            else:
                self.csi += char
            return
        if self.state == 'skip':
            self.state = 'normal'
            return
        if char == '\x1b':
            self.state = 'esc'
        elif char == '\r':
            self.col = 0
        elif char == '\n':
            self.row = min(self.rows - 1, self.row + 1)
        elif char == '\b':
            self.col = max(0, self.col - 1)
        elif char == '\t':
            self.col = min(self.cols - 1, (self.col // 8 + 1) * 8)
        elif char >= ' ' and char != '\x7f':
            if 0 <= self.row < self.rows and 0 <= self.col < self.cols:
                self.grid[self.row][self.col] = char
            self.col += 1
            if self.col >= self.cols:
                self.col = self.cols - 1

    def _esc(self, char):
        self.state = 'normal'
        if char == '[':
            self.state = 'csi'
            self.csi = ''
        elif char == '7':
            self.saved = (self.row, self.col)
        elif char == '8':
            self.row, self.col = self.saved
        elif char in '()#':
            self.state = 'skip'

    def _csi(self, raw, final):
        private = raw.startswith('?')
        body = raw[1:] if private else raw
        parts = body.split(';') if body else []
        def num(index, default=1):
            try:
                return int(parts[index]) if index < len(parts) and parts[index] else default
            except ValueError:
                return default
        if final in 'Hf':
            self.row = max(0, min(self.rows - 1, num(0) - 1))
            self.col = max(0, min(self.cols - 1, num(1) - 1))
        elif final == 'A':
            self.row = max(0, self.row - num(0))
        elif final == 'B':
            self.row = min(self.rows - 1, self.row + num(0))
        elif final == 'C':
            self.col = min(self.cols - 1, self.col + num(0))
        elif final == 'D':
            self.col = max(0, self.col - num(0))
        elif final == 'G':
            self.col = max(0, min(self.cols - 1, num(0) - 1))
        elif final == 'd':
            self.row = max(0, min(self.rows - 1, num(0) - 1))
        elif final == 'J':
            if num(0) in (2, 3):
                self.clear()
            elif num(0) == 0:
                self._erase_to_end()
        elif final == 'K':
            if num(0) == 0:
                for col in range(self.col, self.cols):
                    self.grid[self.row][col] = ' '
        elif final == 'P':
            count = num(0)
            row = self.grid[self.row]
            del row[self.col:self.col + count]
            row.extend([' '] * (self.cols - len(row)))

    def _erase_to_end(self):
        for row in range(self.row, self.rows):
            start = self.col if row == self.row else 0
            for col in range(start, self.cols):
                self.grid[row][col] = ' '

    def text(self):
        return '\n'.join(''.join(row).rstrip() for row in self.grid)


class PtyProcess:
    def __init__(self, argv, rows=34, cols=110, env=None, name='proc'):
        debug(f'PtyProcess start {name} {argv}')
        self.name = name
        self.rows = rows
        self.cols = cols
        self.screen = Screen(rows, cols)
        self.decoder = codecs.getincrementaldecoder('utf-8')('replace')
        self.raw = bytearray()
        self.master, self.slave = pty.openpty()
        fcntl.ioctl(self.master, termios.TIOCSWINSZ,
                    struct.pack('HHHH', rows, cols, 0, 0))
        self.original_termios = termios.tcgetattr(self.slave)
        run_env = os.environ.copy()
        entry = pwd.getpwuid(os.geteuid())
        run_env.update({
            'HOME': entry.pw_dir,
            'USER': entry.pw_name,
            'LOGNAME': entry.pw_name,
            'TERM': 'xterm-256color',
        })
        if env:
            run_env.update(env)

        def preexec():
            os.setsid()
            fcntl.ioctl(0, termios.TIOCSCTTY, 0)

        self.proc = subprocess.Popen(
            argv, stdin=self.slave, stdout=self.slave, stderr=self.slave,
            preexec_fn=preexec, env=run_env, cwd='/tmp', close_fds=True,
        )
        flags = fcntl.fcntl(self.master, fcntl.F_GETFL)
        fcntl.fcntl(self.master, fcntl.F_SETFL, flags | os.O_NONBLOCK)

    def pump(self, timeout=0.1):
        ready, _, _ = select.select([self.master], [], [], timeout)
        if not ready:
            return False
        try:
            chunk = os.read(self.master, 65536)
        except OSError:
            return False
        if not chunk:
            return False
        self.raw.extend(chunk)
        self.screen.feed(self.decoder.decode(chunk))
        return True

    def drain(self, quiet=0.08, max_time=0.6):
        start = time.time()
        last = start
        while time.time() - start < max_time:
            if self.pump(0.01):
                last = time.time()
            elif time.time() - last >= quiet:
                break

    def wait(self, predicate, timeout, description):
        deadline = time.time() + timeout
        while time.time() < deadline:
            self.pump(0.05)
            if predicate(self.screen):
                self.drain()
                if predicate(self.screen):
                    return
                continue
            if self.proc.poll() is not None:
                self.pump(0.05)
                if predicate(self.screen):
                    return
                raise AssertionError(
                    f'{self.name} exited waiting for {description}: rc={self.proc.returncode}\n'
                    + self.screen.text()
                )
        raise AssertionError(
            f'{self.name} timeout waiting for {description}\n' + self.screen.text()
        )

    def wait_text(self, needle, timeout=10):
        self.wait(lambda screen: needle in screen.text(), timeout, f'text {needle!r}')

    def wait_absent(self, needle, timeout=10):
        self.wait(lambda screen: needle not in screen.text(), timeout, f'absence of {needle!r}')

    def send(self, data):
        if isinstance(data, str):
            data = data.encode()
        os.write(self.master, data)

    def screenshot(self):
        return self.screen.text()

    def restored_termios(self):
        current = termios.tcgetattr(self.slave)
        mask = termios.ECHO | termios.ICANON
        return (current[3] & mask) == (self.original_termios[3] & mask)

    def close(self):
        if self.proc.poll() is None:
            try:
                self.proc.terminate()
                self.proc.wait(timeout=3)
            except Exception:
                self.proc.kill()
                self.proc.wait()
        try:
            os.close(self.master)
        except OSError:
            pass
        try:
            os.close(self.slave)
        except OSError:
            pass


def upload(name, data):
    if not PORT:
        return
    if isinstance(data, str):
        data = data.encode()
    try:
        url = f'http://10.0.2.2:{PORT}/upload/{name}'
        request = urllib.request.Request(url, data=data, method='PUT')
        urllib.request.urlopen(request, timeout=10).read()
    except Exception as error:
        print(f'upload {name} failed: {error}', flush=True)


def set_state(value):
    STATE.write_text(value + '\n')


def flat(text):
    return ''.join(text.split())


def contains_secret(screen_or_text, secret):
    if not secret:
        return False
    text = screen_or_text.text() if isinstance(screen_or_text, Screen) else screen_or_text
    probe = secret[:12]
    return probe in flat(text)


def redact_text(text):
    secrets = [os.environ.get('KB_SERIAL', ''), os.environ.get('KB_HASH', '')]
    for secret in secrets:
        if secret:
            text = text.replace(secret, '<redacted-in-evidence>')
    text = re.sub(r'[A-Za-z0-9+/]{20,}={0,2}|\b[A-Za-z0-9+/]{3,}={1,2}\b', '<redacted-token>', text)
    return text


def redact_obj(value):
    if isinstance(value, str):
        return redact_text(value)
    if isinstance(value, dict):
        return {key: redact_obj(item) for key, item in value.items()}
    if isinstance(value, list):
        return [redact_obj(item) for item in value]
    return value


def start_tui(rows=34, cols=110):
    tui = PtyProcess([BINARY], rows=rows, cols=cols, name='tui')
    tui.wait_text('data: fresh', 20)
    tui.wait_text('Devices', 5)
    return tui


def start_agent(tui):
    agent = PtyProcess(['pkttyagent', '--process', str(tui.proc.pid)], rows=20, cols=90, name='agent')
    time.sleep(0.5)
    if agent.proc.poll() is not None:
        agent.pump(0.1)
        raise AssertionError('pkttyagent exited early:\n' + agent.screenshot())
    return agent


OUTCOME_HEADINGS = (
    'OBSERVED APPLIED', 'NOT APPLIED', 'ACCEPTED, AWAITING RECONCILIATION', 'REMOVAL OBSERVED',
    'CONFLICT', 'OUTCOME UNKNOWN', 'Operation refused',
)


def wait_any_outcome(tui, timeout=150):
    def found(screen):
        text = screen.text()
        return any(heading in text for heading in OUTCOME_HEADINGS)
    tui.wait(found, timeout, 'operation outcome')
    text = tui.screenshot()
    return next(heading for heading in OUTCOME_HEADINGS if heading in text)


def answer_agent_prompt(agent, timeout=20):
    def prompted(screen):
        text = screen.text()
        return ('Password' in text or 'password' in text or 'authentication' in text
                or 'Authenticate' in text or 'Enter ' in text)
    agent.wait(prompted, timeout, 'polkit password prompt')
    agent.send('<test-password>\n')


def quit_tui(tui):
    tui.send('q')
    deadline = time.time() + 10
    while time.time() < deadline:
        tui.pump(0.1)
        if tui.proc.poll() is not None:
            tui.pump(0.1)
            break
    if tui.proc.poll() is None:
        raise AssertionError('TUI did not exit after q:\n' + tui.screenshot())
    rc = tui.proc.returncode
    restored = tui.restored_termios()
    return rc, restored


def select_keyboard(tui):
    for _ in range(12):
        tui.send('\x1b[A')
        time.sleep(0.03)
    time.sleep(0.2)
    for _ in range(12):
        tui.pump(0.15)
        if 'Name: QEMU USB Keyboard' in tui.screenshot():
            return
        tui.send('\x1b[B')
        time.sleep(0.15)
    raise AssertionError('could not select QEMU USB Keyboard:\n' + tui.screenshot())


def scenario_basic(args):
    tui = start_tui()
    try:
        select_keyboard(tui)
        initial = tui.screenshot()
        serial = os.environ.get('KB_SERIAL', '')
        hash_value = os.environ.get('KB_HASH', '')
        assert '<masked>' in initial, initial
        if serial:
            assert not contains_secret(initial, serial), 'serial leaked by default\n' + initial
        if hash_value:
            assert not contains_secret(initial, hash_value), 'hash leaked by default\n' + initial
        assert 'Permanent actions' in initial
        tui.send('v')
        tui.wait_text('SENSITIVE VALUES REVEALED', 5)
        if serial:
            tui.wait(lambda s: contains_secret(s, serial), 5, 'revealed serial')
        if hash_value:
            tui.wait(lambda s: contains_secret(s, hash_value), 5, 'revealed hash')
        tui.send('2')
        tui.send('1')
        tui.wait_text('Devices', 5)
        if serial:
            tui.wait(lambda s: not contains_secret(s, serial), 5, 'reveal reset')
        tui.send('a')
        tui.wait_text('Confirm temporary action', 10)
        modal = tui.screenshot()
        assert 'Confirm temporary action' in modal
        assert 'Temporary ALLOW' in modal, modal
        assert 'Scope: temporary' in modal, modal
        assert 'Permanent device actions are disabled' in modal, modal
        if serial:
            assert not contains_secret(modal, serial), 'serial leaked in modal'
        assert 'expires in' in modal
        tui.send('\r')
        tui.wait_absent('Confirm temporary action', 5)
        tui.wait_text('Cancelled; nothing was sent', 5)
        tui.send('a')
        tui.wait_text('Confirm temporary action', 10)
        tui.send('\t')
        time.sleep(0.2)
        tui.send('\r')
        tui.wait(lambda screen: 'NOT APPLIED' in screen.text() or 'Operation refused' in screen.text(), 25, 'missing-agent outcome')
        outcome = tui.screenshot()
        assert 'NOT APPLIED' in outcome or 'Operation refused' in outcome, outcome
        assert 'Permission denied' in outcome or 'denied' in outcome or 'not authorized' in outcome.lower(), outcome
        tui.send('\x1b')
        tui.wait_absent('Operation outcome', 5)
        rc, restored = quit_tui(tui)
        assert rc == 0, f'TUI rc={rc}'
        assert restored, 'termios not restored'
        return {'ok': True, 'rc': rc, 'restored': restored, 'outcome_snapshot': outcome}
    finally:
        tui.close()


def scenario_interactive(args):
    tui = start_tui()
    agent = None
    try:
        select_keyboard(tui)
        # Temporary allow keyboard (currently blocked) with interactive authorization.
        tui.send('a')
        tui.wait_text('Confirm temporary action', 10)
        agent = start_agent(tui)
        debug('interactive allow agent started')
        tui.send('\t')
        time.sleep(0.2)
        tui.send('\r')
        debug('interactive allow confirmed; waiting prompt')
        answer_agent_prompt(agent, 25)
        debug('interactive allow password sent; waiting outcome')
        heading = wait_any_outcome(tui, 150)
        debug(f'interactive allow outcome {heading}')
        print('ALLOW_OUTCOME', heading, flush=True)
        allow_screen = tui.screenshot()
        agent.close()
        agent = None
        assert heading == 'OBSERVED APPLIED' or heading.startswith('ACCEPTED, AWAITING'), allow_screen
        tui.send('\x1b')
        tui.wait_absent('Operation outcome', 5)
        tui.wait(lambda s: 'data: fresh' in s.text() and 'Target: allow' in s.text(), 20, 'fresh allow state')
        # Temporary block keyboard again.
        tui.send('b')
        tui.wait_text('Confirm temporary action', 10)
        agent = start_agent(tui)
        tui.send('\t')
        time.sleep(0.2)
        tui.send('\r')
        debug('interactive block waiting prompt')
        answer_agent_prompt(agent, 25)
        debug('interactive block password sent; waiting outcome')
        heading = wait_any_outcome(tui, 150)
        debug(f'interactive block outcome {heading}')
        print('BLOCK_OUTCOME', heading, flush=True)
        block_screen = tui.screenshot()
        agent.close()
        agent = None
        assert heading == 'OBSERVED APPLIED' or heading.startswith('ACCEPTED, AWAITING'), block_screen
        tui.send('\x1b')
        tui.wait_absent('Operation outcome', 5)
        tui.wait(lambda s: 'data: fresh' in s.text() and 'Target: block' in s.text(), 20, 'fresh block state')
        # Cancel authorization by interrupting the agent.
        tui.send('a')
        tui.wait_text('Confirm temporary action', 10)
        agent = start_agent(tui)
        tui.send('\t')
        time.sleep(0.2)
        tui.send('\r')
        agent.wait(lambda screen: any(word in screen.text() for word in ('Password', 'password', 'authentication', 'Enter ')), 25, 'cancel prompt')
        try:
            agent.send('\x03')
            time.sleep(0.5)
            if agent.proc.poll() is None:
                agent.proc.terminate()
        except Exception:
            pass
        tui.wait(lambda s: 'NOT APPLIED' in s.text() or 'Operation refused' in s.text(), 30, 'cancelled outcome')
        cancel_screen = tui.screenshot()
        agent.close()
        agent = None
        assert 'NOT APPLIED' in cancel_screen or 'Operation refused' in cancel_screen, cancel_screen
        tui.send('\x1b')
        tui.wait_absent('Operation outcome', 5)
        rc, restored = quit_tui(tui)
        assert rc == 0, f'TUI rc={rc}'
        assert restored, 'termios not restored'
        return {'ok': True, 'allow': allow_screen, 'block': block_screen, 'cancel': cancel_screen}
    finally:
        if agent is not None:
            agent.close()
        tui.close()


def scenario_signals(args):
    tui = start_tui()
    try:
        select_keyboard(tui)
        tui.send('a')
        tui.wait_text('Confirm temporary action', 10)
        set_state('MODAL_OPEN')
        tui.wait(lambda s: 'Confirm temporary action' not in s.text(), 30, 'modal invalidation')
        invalidated = tui.screenshot()
        assert 'invalidated' in invalidated or 'nothing was sent' in invalidated.lower(), invalidated
        set_state('INVALIDATED')
        tui.wait(lambda s: 'data: fresh' in s.text() and 'QEMU USB Keyboard' in s.text(), 35, 're-added keyboard fresh view')
        device_screen = tui.screenshot()
        tui.send('2')
        tui.wait_text('Events', 5)
        tui.wait(lambda s: 'insert' in s.text(), 15, 'insert signal event')
        events = tui.screenshot()
        set_state('DONE')
        rc, restored = quit_tui(tui)
        assert rc == 0 and restored, f'rc={rc} restored={restored}'
        return {'ok': True, 'invalidated': invalidated, 'device': device_screen, 'events': events}
    finally:
        tui.close()


def scenario_reconnect(args):
    tui = start_tui()
    try:
        select_keyboard(tui)
        tui.send('a')
        tui.wait_text('Confirm temporary action', 10)
        set_state('MODAL_OPEN')
        tui.wait(lambda s: 'Confirm temporary action' not in s.text(), 30, 'owner-loss modal invalidation')
        tui.wait(lambda s: ('STALE' in s.text() or 'disconnected' in s.text().lower()
                            or 'Connecting' in s.text()), 20, 'bridge loss indicator')
        set_state('LOST')
        tui.wait_text('data: fresh', 40)
        tui.wait_text('Devices', 5)
        set_state('BRIDGE_BACK')
        tui.wait(lambda s: ('STALE' in s.text() or 'disconnected' in s.text().lower()
                            or 'Connecting' in s.text()), 30, 'daemon loss indicator')
        set_state('DAEMON_DOWN')
        tui.wait_text('data: fresh', 40)
        tui.wait_text('QEMU USB Keyboard', 10)
        set_state('DAEMON_BACK')
        rc, restored = quit_tui(tui)
        assert rc == 0 and restored, f'rc={rc} restored={restored}'
        return {'ok': True, 'final': tui.screenshot()}
    finally:
        tui.close()


def scenario_unknown(args):
    tui = start_tui()
    agent = None
    try:
        select_keyboard(tui)
        agent = start_agent(tui)
        tui.send('a')
        tui.wait_text('Confirm temporary action', 10)
        tui.send('\t')
        time.sleep(0.2)
        tui.send('\r')
        agent.wait(lambda screen: any(word in screen.text() for word in ('Password', 'password', 'authentication', 'Enter ')), 25, 'unknown prompt')
        set_state('PROMPT')
        tui.wait_text('OUTCOME UNKNOWN', 40)
        unknown_screen = tui.screenshot()
        assert 'OUTCOME UNKNOWN' in unknown_screen, unknown_screen
        set_state('UNKNOWN')
        tui.send('\x1b')
        tui.wait_absent('Operation outcome', 5)
        tui.wait(lambda s: 'reconciled' in s.text().lower(), 60, 'hold reconciliation')
        reconciled = tui.screenshot()
        set_state('RECONCILED')
        tui.send('h')
        tui.wait_text('Mutation hold active', 10)
        tui.send('\t')
        time.sleep(0.2)
        tui.send('\r')
        tui.wait_text('acknowledged', 15)
        acked = tui.screenshot()
        assert 'acknowledged' in acked.lower(), acked
        set_state('ACKED')
        rc, restored = quit_tui(tui)
        assert rc == 0 and restored, f'rc={rc} restored={restored}'
        return {'ok': True, 'unknown': unknown_screen, 'reconciled': reconciled, 'acked': acked}
    finally:
        if agent is not None:
            agent.close()
        tui.close()


def scenario_timeout(args):
    tui = start_tui()
    agent = None
    try:
        select_keyboard(tui)
        tui.send('a')
        tui.wait_text('Confirm temporary action', 10)
        agent = start_agent(tui)
        tui.send('\t')
        time.sleep(0.2)
        tui.send('\r')
        agent.wait(lambda screen: any(word in screen.text() for word in ('Password', 'password', 'authentication', 'Enter ')), 25, 'timeout prompt')
        set_state('PROMPT')
        tui.wait_text('OUTCOME UNKNOWN', 180)
        unknown_screen = tui.screenshot()
        assert 'OUTCOME UNKNOWN' in unknown_screen, unknown_screen
        assert 'delayed authorization' in unknown_screen or 'may still' in unknown_screen, unknown_screen
        set_state('UNKNOWN')
        agent.close()
        agent = None
        tui.send('\x1b')
        tui.wait_absent('Operation outcome', 5)
        tui.wait(lambda s: 'reconciled' in s.text().lower(), 60, 'hold reconciliation')
        reconciled = tui.screenshot()
        set_state('RECONCILED')
        tui.send('h')
        tui.wait_text('Mutation hold active', 10)
        tui.send('\t')
        time.sleep(0.2)
        tui.send('\r')
        tui.wait_text('acknowledged', 15)
        acked = tui.screenshot()
        assert 'acknowledged' in acked.lower(), acked
        set_state('ACKED')
        rc, restored = quit_tui(tui)
        assert rc == 0 and restored, f'rc={rc} restored={restored}'
        return {'ok': True, 'unknown': unknown_screen, 'reconciled': reconciled, 'acked': acked}
    finally:
        if agent is not None:
            agent.close()
        tui.close()


def scenario_rules_reject(args):
    tui = start_tui()
    try:
        serial = os.environ.get('KB_SERIAL', '')
        select_keyboard(tui)
        tui.wait(lambda s: 'candidate' in s.text(), 20, 'reject candidate analysis')
        tui.send('a')
        tui.wait_text('Allow disabled', 10)
        notice = tui.screenshot()
        assert 'Confirm temporary action' not in notice, notice
        tui.send('b')
        tui.wait_text('Confirm temporary action', 10)
        tui.send('\x1b')
        tui.wait_absent('Confirm temporary action', 5)
        tui.send('3')
        tui.wait_text('Rules', 5)
        tui.wait(lambda s: 'unknown' in s.text().lower(), 10, 'rules view')
        rules_initial = tui.screenshot()
        if serial:
            assert not contains_secret(rules_initial, serial), 'rule serial leaked by default'
        tui.send('v')
        if serial:
            tui.wait(lambda s: contains_secret(s, serial), 5, 'rule reveal')
        else:
            tui.wait(lambda s: 'sensitive values revealed' in s.text().lower(), 5, 'rule reveal notice')
        revealed = tui.screenshot()
        assert 'sensitive values revealed' in revealed.lower(), revealed
        tui.send('v')
        tui.wait(lambda s: not contains_secret(s, serial) if serial else True, 5, 'rule hide')
        tui.send('x')
        tui.wait_text('provenance is unknown', 10)
        disabled = tui.screenshot()
        rc, restored = quit_tui(tui)
        assert rc == 0 and restored, f'rc={rc} restored={restored}'
        return {'ok': True, 'notice': notice, 'rules_masked': rules_initial, 'revealed': revealed, 'disabled': disabled}
    finally:
        tui.close()


def scenario_daemon_loss(args):
    tui = start_tui()
    agent = None
    try:
        select_keyboard(tui)
        tui.send('a')
        tui.wait_text('Confirm temporary action', 10)
        agent = start_agent(tui)
        tui.send('\t')
        time.sleep(0.2)
        tui.send('\r')
        agent.wait(lambda screen: any(word in screen.text() for word in ('Password', 'password', 'authentication', 'Authenticate', 'Enter ')), 25, 'daemon-loss password prompt')
        set_state('PROMPT')
        tui.wait_text('OUTCOME UNKNOWN', 60)
        unknown_screen = tui.screenshot()
        assert 'OUTCOME UNKNOWN' in unknown_screen, unknown_screen
        assert 'delayed' in unknown_screen.lower() or 'may still' in unknown_screen, unknown_screen
        set_state('UNKNOWN')
        agent.close()
        agent = None
        tui.send('\x1b')
        tui.wait_absent('Operation outcome', 5)
        tui.send('q')
        time.sleep(0.6)
        assert tui.proc.poll() is None, 'quit bypassed active hold after daemon loss'
        tui.send('2')
        tui.send('3')
        tui.send('4')
        tui.send('1')
        tui.wait_text('Devices', 5)
        tui.send('b')
        time.sleep(0.5)
        tui.drain()
        disabled = tui.screenshot()
        assert 'Confirm temporary action' not in disabled, disabled
        tui.wait(lambda s: 'data: fresh' in s.text() and 'HOLD' in s.text(), 60, 'fresh reconciled hold after restart')
        tui.wait(lambda s: 'reconciled' in s.text().lower(), 30, 'reconciled footer')
        reconciled = tui.screenshot()
        set_state('RECONCILED')
        tui.send('h')
        tui.wait_text('Mutation hold active', 10)
        tui.send('\t')
        time.sleep(0.2)
        tui.send('\r')
        tui.wait_text('acknowledged', 15)
        acked = tui.screenshot()
        assert 'acknowledged' in acked.lower(), acked
        set_state('ACKED')
        rc, restored = quit_tui(tui)
        assert rc == 0 and restored, f'rc={rc} restored={restored}'
        return {'ok': True, 'unknown': unknown_screen, 'disabled': disabled, 'reconciled': reconciled, 'acked': acked, 'rc': rc, 'restored': restored}
    finally:
        if agent is not None:
            agent.close()
        tui.close()


def scenario_nonadmin(args):
    tui = start_tui()
    agent = None
    try:
        select_keyboard(tui)
        tui.send('a')
        tui.wait_text('Confirm temporary action', 10)
        tui.send('\t')
        time.sleep(0.2)
        tui.send('\r')
        tui.wait(lambda s: 'NOT APPLIED' in s.text() or 'Operation refused' in s.text(), 30, 'nonadmin missing-agent outcome')
        missing = tui.screenshot()
        assert 'NOT APPLIED' in missing or 'Operation refused' in missing, missing
        tui.send('\x1b')
        tui.wait_absent('Operation outcome', 5)
        tui.send('a')
        tui.wait_text('Confirm temporary action', 10)
        agent = start_agent(tui)
        tui.send('\t')
        time.sleep(0.2)
        tui.send('\r')
        agent.wait(lambda screen: any(word in screen.text() for word in ('Password', 'password', 'authentication', 'Authenticate', 'Enter ')), 25, 'nonadmin password prompt')
        agent.send('\x03')
        time.sleep(0.5)
        if agent.proc.poll() is None:
            agent.proc.terminate()
        tui.wait(lambda s: 'NOT APPLIED' in s.text() or 'Operation refused' in s.text(), 30, 'nonadmin cancelled outcome')
        cancelled = tui.screenshot()
        agent.close()
        agent = None
        assert 'NOT APPLIED' in cancelled or 'Operation refused' in cancelled, cancelled
        tui.send('\x1b')
        tui.wait_absent('Operation outcome', 5)
        rc, restored = quit_tui(tui)
        assert rc == 0 and restored, f'rc={rc} restored={restored}'
        return {'ok': True, 'missing': missing, 'cancelled': cancelled, 'rc': rc, 'restored': restored}
    finally:
        if agent is not None:
            agent.close()
        tui.close()


SCENARIOS = {
    'basic': scenario_basic,
    'interactive': scenario_interactive,
    'signals': scenario_signals,
    'reconnect': scenario_reconnect,
    'unknown': scenario_unknown,
    'timeout': scenario_timeout,
    'rules_reject': scenario_rules_reject,
    'daemon_loss': scenario_daemon_loss,
    'nonadmin': scenario_nonadmin,
}


def main():
    name = sys.argv[1]
    debug(f'main start {name} argv={sys.argv}')
    set_state('STARTING_' + name)
    result = SCENARIOS[name](sys.argv[2:])
    upload(PREFIX + '-result.json', json.dumps(redact_obj(result), indent=2))
    print(json.dumps({k: v for k, v in result.items() if k in ('ok', 'rc', 'restored')}), flush=True)
    return 0


if __name__ == '__main__':
    scenario = sys.argv[1]
    try:
        rc = main()
    except Exception:
        error = redact_text(traceback.format_exc())
        print(error, flush=True)
        upload(PREFIX + '-error.txt', error)
        rc = 1
    finally:
        set_state('FINISHED_' + scenario)
    sys.exit(rc)
