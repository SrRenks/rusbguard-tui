import fcntl, json, os, pty, select, subprocess, sys, termios, time, traceback
from pathlib import Path

PROBE = '/tmp/permanent_probe'
STATE = Path('/run/rusbguard/tester/probe_state')


def set_state(value):
    try:
        STATE.write_text(value + '\n')
    except OSError:
        pass


class Agent:
    def __init__(self, pid):
        self.master, self.slave = pty.openpty()
        fcntl.ioctl(self.master, termios.TIOCSWINSZ, b'\x14\x00\x5a\x00\x00\x00\x00\x00')
        self.buf = b''
        def preexec():
            os.setsid()
            fcntl.ioctl(0, termios.TIOCSCTTY, 0)

        self.proc = subprocess.Popen(
            ['pkttyagent', '--process', str(pid)],
            stdin=self.slave, stdout=self.slave, stderr=self.slave,
            close_fds=True, preexec_fn=preexec,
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
        self.buf += chunk
        return True

    def text(self):
        return self.buf.decode('utf-8', 'replace')

    def wait_prompt(self, timeout=25):
        deadline = time.time() + timeout
        while time.time() < deadline:
            self.pump(0.1)
            text = self.text()
            if 'Error creating' in text or 'No such device' in text:
                raise AssertionError('agent error: ' + text[-1000:])
            if any(word in text for word in ('Password', 'password', 'Authenticate', 'Enter ')):
                return
            if self.proc.poll() is not None:
                raise AssertionError('agent exited early: ' + text[-1000:])
        raise AssertionError('agent prompt timeout: ' + self.text()[-1000:])

    def send(self, data):
        os.write(self.master, data.encode())

    def close(self):
        if self.proc.poll() is None:
            self.proc.terminate()
            try:
                self.proc.wait(timeout=2)
            except Exception:
                self.proc.kill()
                self.proc.wait()
        for fd in (self.master, self.slave):
            try:
                os.close(fd)
            except OSError:
                pass


class Probe:
    def __init__(self, args):
        self.proc = subprocess.Popen(
            [PROBE, *args], stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
            text=True, bufsize=1, cwd='/tmp',
        )
        self.lines = []
        self.buf = ''

    def pump(self, timeout=0.1):
        ready, _, _ = select.select([self.proc.stdout], [], [], timeout)
        if not ready:
            return None
        line = self.proc.stdout.readline()
        if line:
            self.lines.append(line.strip())
            return line.strip()
        return None

    def wait_line(self, timeout=130):
        deadline = time.time() + timeout
        while time.time() < deadline:
            line = self.pump(0.1)
            if line is not None:
                return line
            if self.proc.poll() is not None:
                line = self.pump(0.05)
                return line
        raise AssertionError(f'probe timeout; lines={self.lines}')

    def close(self):
        if self.proc.poll() is None:
            self.proc.terminate()
            try:
                self.proc.wait(timeout=2)
            except Exception:
                self.proc.kill()
                self.proc.wait()


def interactive(args, cancel=False):
    probe = Probe(args)
    agent = None
    try:
        agent = Agent(probe.proc.pid)
        time.sleep(0.2)
        if cancel:
            agent.wait_prompt()
            try:
                agent.send('\x03')
                time.sleep(0.5)
                if agent.proc.poll() is None:
                    agent.proc.terminate()
            except Exception:
                pass
        else:
            agent.wait_prompt()
            agent.send('<test-password>\n')
        line = probe.wait_line(130)
        deadline = time.time() + 5
        while time.time() < deadline and probe.proc.poll() is None:
            extra = probe.pump(0.1)
            if extra:
                pass
        return {'ok': True, 'cancel': cancel, 'lines': probe.lines, 'agent': agent.text()[-1200:]}
    finally:
        if agent is not None:
            agent.close()
        probe.close()


def missing(args):
    probe = Probe(args)
    try:
        line = probe.wait_line(60)
        return {'ok': True, 'lines': probe.lines}
    finally:
        probe.close()


def timeout_linger(timeout_s, linger_s, args):
    probe = Probe([*args[:3], str(timeout_s), str(linger_s)])
    agent = None
    try:
        agent = Agent(probe.proc.pid)
        time.sleep(0.2)
        agent.wait_prompt()
        line = probe.wait_line(int(timeout_s) + 15)
        if line != 'TIMEOUT':
            return {'ok': True, 'lines': probe.lines, 'early': line}
        time.sleep(1.0)
        agent.send('<test-password>\n')
        deadline = time.time() + int(linger_s) + 15
        while time.time() < deadline:
            line = probe.pump(0.1)
            if line == 'LINGER_DONE':
                break
            if probe.proc.poll() is not None and line is None:
                break
        return {'ok': True, 'lines': probe.lines, 'agent': agent.text()[-1200:]}
    finally:
        if agent is not None:
            agent.close()
        probe.close()


def pending(args):
    probe = Probe(args)
    agent = None
    try:
        agent = Agent(probe.proc.pid)
        time.sleep(0.2)
        agent.wait_prompt()
        set_state('PROMPT')
        line = probe.wait_line(60)
        return {'ok': True, 'lines': probe.lines, 'agent': agent.text()[-1200:]}
    finally:
        if agent is not None:
            agent.close()
        probe.close()


def main():
    action = sys.argv[1]
    if action == 'interactive':
        result = interactive(sys.argv[2:])
    elif action == 'cancel':
        result = interactive(sys.argv[2:], cancel=True)
    elif action == 'missing':
        result = missing(sys.argv[2:])
    elif action == 'timeout_linger':
        result = timeout_linger(sys.argv[2], sys.argv[3], sys.argv[4:])
    elif action == 'pending':
        result = pending(sys.argv[2:])
    else:
        raise ValueError(action)
    print(json.dumps(result), flush=True)


if __name__ == '__main__':
    try:
        main()
    except Exception:
        set_state('ERROR')
        print(json.dumps({'ok': False, 'error': traceback.format_exc()}), flush=True)
        sys.exit(1)
