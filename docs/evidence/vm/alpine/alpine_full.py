import http.server
import os
import re
import select
import subprocess
import threading
import time
from pathlib import Path

ROOT = Path(os.environ.get('USBGUARD_WORKSPACE', '/workspace'))
REPO = ROOT / 'usbguard-tui-rs'
SHARE = ROOT / '.harness' / 'final' / 'share'
UPLOADS = ROOT / '.harness' / 'final' / 'alpine-uploads'
ISO = ROOT / '.downloads' / 'alpine-virt-3.23.0-x86_64.iso'
LOG = REPO / 'docs' / 'evidence' / 'vm' / 'results' / 'alpine' / 'alpine-vm-full.log'
MONITOR = ROOT / '.harness' / 'final' / 'alpine-monitor.sock'
SECRETS = {}


class Handler(http.server.SimpleHTTPRequestHandler):
    def __init__(self, *args, **kwargs):
        super().__init__(*args, directory=str(SHARE), **kwargs)

    def log_message(self, fmt, *args):
        pass

    def do_PUT(self):
        length = int(self.headers.get('Content-Length', '0'))
        data = self.rfile.read(length)
        name = os.path.basename(self.path.split('?', 1)[0])
        target = UPLOADS / name
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(data)
        self.send_response(200)
        self.end_headers()
        self.wfile.write(b'OK')


class VM:
    def __init__(self):
        self.httpd = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Handler)
        self.port = self.httpd.server_address[1]
        threading.Thread(target=self.httpd.serve_forever, daemon=True).start()
        if MONITOR.exists():
            MONITOR.unlink()
        cmd = [
            'qemu-system-x86_64', '-accel', 'tcg,thread=multi', '-m', '1536', '-smp', '2',
            '-display', 'none', '-serial', 'stdio',
            '-monitor', f'unix:{MONITOR},server=on,wait=off', '-no-reboot',
            '-cdrom', str(ISO), '-netdev', 'user,id=n0', '-device', 'virtio-net-pci,netdev=n0',
            '-device', 'qemu-xhci,id=xhci', '-device', 'usb-kbd,id=kbd0,bus=xhci.0',
            '-device', 'usb-mouse,id=mouse0,bus=xhci.0',
        ]
        self.proc = subprocess.Popen(
            cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT
        )
        os.set_blocking(self.proc.stdout.fileno(), False)
        self.buffer = bytearray()
        LOG.parent.mkdir(parents=True, exist_ok=True)
        self.log = open(LOG, 'wb')
        self.counter = 0

    def close(self):
        try:
            self.proc.terminate()
            self.proc.wait(timeout=5)
        except Exception:
            try:
                self.proc.kill()
            except Exception:
                pass
        self.httpd.shutdown()
        self.log.close()
        try:
            if MONITOR.exists():
                MONITOR.unlink()
        except OSError:
            pass

    def read_more(self, timeout):
        ready, _, _ = select.select([self.proc.stdout], [], [], timeout)
        if not ready:
            return False
        try:
            chunk = os.read(self.proc.stdout.fileno(), 65536)
        except BlockingIOError:
            return False
        if not chunk:
            return False
        self.buffer.extend(chunk)
        self.log.write(chunk)
        self.log.flush()
        return True

    def wait_until(self, pattern, timeout):
        regex = pattern if isinstance(pattern, re.Pattern) else re.compile(pattern)
        deadline = time.time() + timeout
        while time.time() < deadline:
            match = regex.search(self.buffer)
            if match:
                return match
            if self.proc.poll() is not None and not self.read_more(0.2):
                break
            self.read_more(0.5)
        raise TimeoutError(
            f'timeout waiting for {regex.pattern!r}; tail={bytes(self.buffer[-3000:])!r}'
        )

    def send(self, data):
        self.proc.stdin.write(data.encode() if isinstance(data, str) else data)
        self.proc.stdin.flush()

    def run(self, command, timeout=300, quiet=False):
        self.counter += 1
        marker = f'__CMD_{self.counter}'
        self.send(command + '\n')
        self.send(f"printf '\\n%s__\\n' '{marker}'\n")
        self.wait_until(re.compile(rb'\n' + marker.encode() + rb'__\r?\n'), timeout)
        start = self.buffer.rfind(command.encode())
        text = bytes(self.buffer[max(start, 0):]).decode('utf-8', 'replace')
        self.buffer.clear()
        if not quiet:
            print(text, flush=True)
        return text


def tester_command(vm, scenario, timeout=300):
    vm.run('rm -f /tmp/rusbguard_state_1000', 10, quiet=True)
    serial = SECRETS.get('serial', '')
    hash_value = SECRETS.get('hash', '')
    inner = (
        f"cd /tmp && KB_SERIAL='{serial}' KB_HASH='{hash_value}' "
        f"HTTP_PORT='{vm.port}' UPLOAD_PREFIX='{scenario}' "
        f"python3 /tmp/drive_tui.py {scenario}"
    )
    command = f"su -s /bin/sh tester -c \"{inner}\"; echo SCENARIO_RC=$?"
    return vm.run(command, timeout=timeout)


def start_background(vm, scenario):
    vm.run('rm -f /tmp/rusbguard_state_1000 /tmp/scenario.out', 10, quiet=True)
    serial = SECRETS.get('serial', '')
    hash_value = SECRETS.get('hash', '')
    inner = (
        f"cd /tmp && KB_SERIAL='{serial}' KB_HASH='{hash_value}' "
        f"HTTP_PORT='{vm.port}' UPLOAD_PREFIX='{scenario}' "
        f"python3 /tmp/drive_tui.py {scenario}"
    )
    vm.run(
        f"(su -s /bin/sh tester -c \"{inner}\" > /tmp/scenario.out 2>&1 &); echo started",
        20,
    )


def read_state(vm):
    text = vm.run('cat /tmp/rusbguard_state_1000 2>/dev/null || true', 10, quiet=True)
    matches = re.findall(r'\b(?:(?:STARTING|FINISHED)_[a-z_]+|[A-Z][A-Z0-9_]{2,})\b', text)
    return matches[-1] if matches else ''


def wait_state(vm, wanted, timeout=90):
    if isinstance(wanted, str):
        wanted = [wanted]
    deadline = time.time() + timeout
    last = ''
    while time.time() < deadline:
        state = read_state(vm)
        if state != last:
            print('STATE', state, flush=True)
            last = state
        if state in wanted:
            return state
        time.sleep(1.0)
    raise TimeoutError(f'timeout waiting for state {wanted}; last={last!r}')


def finish_background(vm, scenario, timeout=30):
    wait_state(vm, 'FINISHED_' + scenario, timeout=timeout)
    return vm.run('cat /tmp/scenario.out', 20)


def parse_secrets(vm):
    text = vm.run('usbguard list-devices', 30)
    serial_match = re.search(r'serial "([^"]+)"\s+name "QEMU USB Keyboard"', text)
    hash_match = re.search(r'name "QEMU USB Keyboard"\s+hash "([^"]+)"', text)
    if not serial_match or not hash_match:
        raise RuntimeError('could not parse keyboard identity from usbguard list-devices')
    SECRETS['serial'] = serial_match.group(1)
    SECRETS['hash'] = hash_match.group(1)
    print('parsed disposable keyboard identity', flush=True)


def start_bridge(vm):
    vm.run(
        'G_MESSAGES_DEBUG=all /usr/sbin/usbguard-dbus --system >> '
        '/var/log/usbguard-dbus-harness.log 2>&1 & echo $! > /run/usbguard-dbus-harness.pid; '
        'sleep 3; cat /run/usbguard-dbus-harness.pid',
        30,
    )


def start_daemon(vm):
    vm.run(
        'usbguard-daemon -f -s -c /etc/usbguard/usbguard-daemon.conf >> '
        '/var/log/usbguard-daemon-harness.log 2>&1 & echo $! > /run/usbguard-daemon-harness.pid; '
        'sleep 4; cat /run/usbguard-daemon-harness.pid',
        30,
    )


def monitor_command(command, timeout=15):
    import socket
    deadline = time.time() + timeout
    while time.time() < deadline:
        if MONITOR.exists():
            sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
            try:
                sock.connect(str(MONITOR))
                sock.settimeout(8)
                sock.sendall((command + '\n').encode())
                time.sleep(0.5)
                try:
                    response = sock.recv(4096)
                except socket.timeout:
                    response = b''
                print('MONITOR', command, response.decode('utf-8', 'replace').strip(), flush=True)
                return
            except OSError as error:
                last_error = error
            finally:
                sock.close()
        time.sleep(0.2)
    raise RuntimeError(f'monitor command failed: {command}: {last_error}')


def scenario_timeout_host(vm):
    start_background(vm, 'timeout')
    try:
        wait_state(vm, 'PROMPT', timeout=60)
        print('agent prompt reached; waiting for the 120-second mutation timeout', flush=True)
        wait_state(vm, ['UNKNOWN', 'RECONCILED', 'ACKED', 'FINISHED_timeout'], timeout=210)
        output = finish_background(vm, 'timeout', timeout=60)
        print(output, flush=True)
        if '{"ok": true}' not in output and "'ok': True" not in output:
            raise RuntimeError('timeout scenario failed: ' + output)
        vm.run('usbguard list-devices | grep -E "Keyboard|Mouse"', 30)
    finally:
        pass


def main():
    UPLOADS.mkdir(parents=True, exist_ok=True)
    for old in UPLOADS.glob('*'):
        old.unlink()
    vm = VM()
    try:
        print('HTTP port', vm.port, flush=True)
        vm.wait_until(rb'login: ', 240)
        vm.send('root\n')
        vm.wait_until(rb'localhost:~# ', 60)
        vm.buffer.clear()
        setup = [
            ('ip link set eth0 up && udhcpc -i eth0 -q -n', 120),
            ('printf "%s\\n" "https://dl-cdn.alpinelinux.org/alpine/v3.23/main" '
             '"https://dl-cdn.alpinelinux.org/alpine/v3.23/community" > /etc/apk/repositories '
             '&& apk update', 240),
            ('apk add --no-cache dbus usbguard usbguard-dbus udev polkit python3 shadow', 900),
            (f'mkdir -p /etc/dbus-1/system.d /etc/polkit-1/rules.d && '
             f'wget -q -O /etc/dbus-1/system.d/org.usbguard1.conf '
             f'http://10.0.2.2:{vm.port}/org.usbguard1.conf && '
             f'wget -q -O /etc/polkit-1/rules.d/49-usbguard-test-active-session.rules '
             f'http://10.0.2.2:{vm.port}/49-usbguard-test-active-session.rules && '
             f'wget -q -O /tmp/rusbguard-tui http://10.0.2.2:{vm.port}/rusbguard-tui && '
             f'chmod +x /tmp/rusbguard-tui && '
             f'wget -q -O /tmp/drive_tui.py http://10.0.2.2:{vm.port}/drive_tui.py && '
             'ls -l /etc/polkit-1/rules.d /tmp/rusbguard-tui /tmp/drive_tui.py', 90),
            ("adduser -D -s /bin/sh tester && echo 'tester:<test-password>' | chpasswd && "
             "echo 'root:<test-password>' | chpasswd && addgroup tester wheel && id tester", 60),
            ('mkdir -p /run/dbus /run/usbguard /run/udev && dbus-uuidgen --ensure && '
             '(udevd --daemon 2>/var/log/udevd-harness.err || true) && '
             '(dbus-daemon --system --fork --print-pid > /run/dbus-harness.pid) && sleep 2', 60),
            ('/usr/lib/polkit-1/polkitd --no-debug > /var/log/polkitd-harness.log 2>&1 & '
             'echo $! > /run/polkitd-harness.pid; sleep 2; /usr/bin/pkttyagent --help 2>&1 | head -20', 60),
            ('usbguard-daemon -f -s -c /etc/usbguard/usbguard-daemon.conf > '
             '/var/log/usbguard-daemon-harness.log 2>&1 & echo $! > /run/usbguard-daemon-harness.pid; '
             'sleep 4', 60),
            ('G_MESSAGES_DEBUG=all /usr/sbin/usbguard-dbus --system > '
             '/var/log/usbguard-dbus-harness.log 2>&1 & echo $! > /run/usbguard-dbus-harness.pid; '
             'sleep 3; ps -o pid,user,args | grep -E "usbguard|dbus-daemon|polkitd" | grep -v grep', 60),
        ]
        for command, timeout in setup:
            print('\n=== SETUP:', command, flush=True)
            vm.run(command, timeout)

        parse_secrets(vm)
        probe = vm.run("su -s /bin/sh tester -c '/tmp/rusbguard-tui --probe'", 120)
        if 'status=connected' not in probe:
            print('PROBE FAILED; stopping for diagnosis', flush=True)
            vm.run("cat /var/log/polkitd-harness.log; echo ---; cat /var/log/usbguard-dbus-harness.log; echo ---; cat /var/log/usbguard-daemon-harness.log", 30)
            return

        print('\n=== SCENARIO basic', flush=True)
        out = tester_command(vm, 'basic', 180)
        if '"ok": true' not in out:
            raise RuntimeError('basic scenario failed: ' + out)

        print('\n=== SCENARIO interactive', flush=True)
        out = tester_command(vm, 'interactive', 240)
        if '"ok": true' not in out:
            raise RuntimeError('interactive scenario failed: ' + out)

        print('\n=== SCENARIO signals', flush=True)
        start_background(vm, 'signals')
        wait_state(vm, 'MODAL_OPEN', 60)
        monitor_command('device_del kbd0')
        time.sleep(2)
        monitor_command('device_add usb-kbd,id=kbd1,bus=xhci.0')
        time.sleep(3)
        vm.run('usbguard list-devices | grep -E "Keyboard|Mouse"', 30)
        out = finish_background(vm, 'signals', 90)
        print(out, flush=True)
        if '"ok": true' not in out:
            raise RuntimeError('signals scenario failed: ' + out)
        vm.run('usbguard list-devices | grep -E "Keyboard|Mouse"', 30)

        print('\n=== SCENARIO reconnect', flush=True)
        start_background(vm, 'reconnect')
        wait_state(vm, 'MODAL_OPEN', 60)
        vm.run('kill $(pidof usbguard-dbus) 2>/dev/null || true; sleep 1', 20)
        wait_state(vm, 'LOST', 60)
        start_bridge(vm)
        wait_state(vm, 'BRIDGE_BACK', 60)
        vm.run('kill $(pidof usbguard-daemon) 2>/dev/null || true; '
               'kill $(pidof usbguard-dbus) 2>/dev/null || true; sleep 2', 22)
        wait_state(vm, 'DAEMON_DOWN', 60)
        start_daemon(vm)
        start_bridge(vm)
        out = finish_background(vm, 'reconnect', 90)
        print(out, flush=True)
        if '"ok": true' not in out:
            raise RuntimeError('reconnect scenario failed: ' + out)

        print('\n=== SCENARIO timeout', flush=True)
        scenario_timeout_host(vm)

        print('\n=== SCENARIO daemon_loss', flush=True)
        start_background(vm, 'daemon_loss')
        wait_state(vm, 'PROMPT', 90)
        vm.run('kill $(pidof usbguard-dbus) 2>/dev/null || true; '
               'kill $(pidof usbguard-daemon) 2>/dev/null || true; sleep 2', 25)
        wait_state(vm, ['UNKNOWN', 'RECONCILED', 'ACKED', 'FINISHED_daemon_loss'], timeout=90)
        start_daemon(vm)
        start_bridge(vm)
        out = finish_background(vm, 'daemon_loss', 120)
        print(out, flush=True)
        if '"ok": true' not in out:
            raise RuntimeError('daemon_loss scenario failed: ' + out)
        check = vm.run('usbguard list-devices | grep -E "QEMU USB Keyboard"', 30)
        if 'block' not in check:
            raise RuntimeError('keyboard target changed after daemon_loss: ' + check)

        print('\n=== SCENARIO rules_reject', flush=True)
        parse_secrets(vm)
        serial = SECRETS['serial']
        vm.run(
            f"usbguard append-rule -t 'reject id SYNTHETIC:0001 serial \"{serial}\" "
            "name \"QEMU USB Keyboard\"' && sleep 2 && usbguard list-rules",
            60,
        )
        out = tester_command(vm, 'rules_reject', 180)
        if '"ok": true' not in out:
            raise RuntimeError('rules_reject scenario failed: ' + out)
        rules_check = vm.run('usbguard list-rules', 30)
        if 'QEMU USB Keyboard' not in rules_check:
            raise RuntimeError('existing rule disappeared unexpectedly')
        print('\n=== VM validation complete', flush=True)
    finally:
        try:
            vm.run("cat /var/log/polkitd-harness.log; echo ---; cat /var/log/usbguard-dbus-harness.log; echo ---; cat /var/log/usbguard-daemon-harness.log", 30)
        except Exception:
            pass
        vm.close()


if __name__ == '__main__':
    main()
