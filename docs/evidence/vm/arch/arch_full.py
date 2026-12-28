import base64, http.server, json, os, re, select, subprocess, threading, time, sys
from pathlib import Path

ROOT = Path(os.environ.get('USBGUARD_WORKSPACE', '/workspace'))
REPO = ROOT / 'usbguard-tui-rs'
SHARE = ROOT / '.harness' / 'final' / 'share'
UPLOADS = SHARE / 'uploads'
OUT = REPO / 'docs' / 'evidence' / 'vm' / 'results' / 'arch'
OUT.mkdir(parents=True, exist_ok=True)
LOG_PATH = OUT / 'arch-vm-serial.log'
ISO = ROOT / '.downloads' / 'archlinux-2026.12.01-x86_64.iso'
KERNEL = ROOT / '.downloads' / 'arch-iso-boot' / 'arch' / 'boot' / 'x86_64' / 'vmlinuz-linux'
INITRD = ROOT / '.downloads' / 'arch-iso-boot' / 'arch' / 'boot' / 'x86_64' / 'initramfs-linux.img'
KEY = ROOT / '.harness' / 'arch_ssh_key'
PUB = (KEY.with_suffix(KEY.suffix + '.pub')).read_text().strip()
SSH_PORT = '22222'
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
        self.send_response(200); self.end_headers(); self.wfile.write(b'OK')

class ArchVM:
    def __init__(self):
        self.httpd = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Handler)
        self.port = self.httpd.server_address[1]
        threading.Thread(target=self.httpd.serve_forever, daemon=True).start()
        cmd = [
            'qemu-system-x86_64', '-accel', 'tcg,thread=multi', '-m', '2048', '-smp', '2',
            '-display', 'none', '-serial', 'stdio', '-monitor', 'none', '-no-reboot',
            '-kernel', str(KERNEL), '-initrd', str(INITRD),
            '-append', 'archisobasedir=arch archisolabel=ARCH_202612 console=ttyS0,115200 quiet',
            '-cdrom', str(ISO),
            '-device', 'qemu-xhci,id=xhci', '-device', 'usb-kbd,id=kbd0,bus=xhci.0',
            '-device', 'usb-mouse,id=mouse0,bus=xhci.0',
            '-nic', f'user,model=virtio-net-pci,hostfwd=tcp:127.0.0.1:{SSH_PORT}-:22',
        ]
        self.proc = subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        os.set_blocking(self.proc.stdout.fileno(), False)
        self.buffer = bytearray()
        self.log = open(LOG_PATH, 'wb')
        self.lines = []

    def write_log(self, label, text=''):
        line = f'[{time.strftime("%H:%M:%S")}] {label}'
        print(line, flush=True)
        self.lines.append(line)
        if text:
            print(text, flush=True)
            self.lines.append(text)

    def close(self):
        try:
            self.proc.terminate(); self.proc.wait(timeout=5)
        except Exception:
            try: self.proc.kill()
            except Exception: pass
        self.httpd.shutdown(); self.log.close()
        (OUT / 'arch-vm-driver.stdout.log').write_text('\n'.join(self.lines) + '\n')

    def read_more(self, timeout):
        ready, _, _ = select.select([self.proc.stdout], [], [], timeout)
        if not ready: return False
        try: chunk = os.read(self.proc.stdout.fileno(), 65536)
        except BlockingIOError: return False
        if not chunk: return False
        self.buffer.extend(chunk); self.log.write(chunk); self.log.flush(); return True

    def wait_for(self, needle, timeout):
        deadline = time.time() + timeout
        while time.time() < deadline:
            if needle in self.buffer: return
            self.read_more(0.5)
        raise TimeoutError(f'timeout waiting for {needle!r}; tail={bytes(self.buffer[-3000:])!r}')

    def send(self, data):
        self.proc.stdin.write(data.encode() if isinstance(data, str) else data); self.proc.stdin.flush()

    def slow_line(self, s, delay=0.006):
        for ch in s:
            self.send(ch); time.sleep(delay)
        self.send('\n')

def ssh_base(user, command, timeout=120, extra=()):
    return ['ssh', '-F', '/dev/null', '-i', str(KEY), '-p', SSH_PORT,
            '-o', 'StrictHostKeyChecking=no', '-o', 'UserKnownHostsFile=/dev/null',
            '-o', 'ConnectTimeout=10', '-o', 'BatchMode=yes', *extra,
            f'{user}@127.0.0.1', command]

def ssh(vm, command, user='root', timeout=180, check=True, extra=(), input_text=None, quiet=False):
    result = subprocess.run(ssh_base(user, command, timeout, extra), input=input_text, capture_output=True, text=True, timeout=timeout)
    if not quiet:
        vm.write_log(f'SSH[{user}] rc={result.returncode}: {command}', (result.stdout or '')[-3500:])
    err = '\n'.join(line for line in (result.stderr or '').splitlines() if 'Warning: Permanently added' not in line)
    if err.strip():
        vm.write_log('SSH_STDERR', err[-1500:])
    if check and result.returncode != 0:
        raise RuntimeError(f'ssh failed rc={result.returncode}: {command}: {err[-500:]}')
    return result

def guest_write(vm, path, content, mode='0644'):
    b64 = base64.b64encode(content.encode()).decode()
    ssh(vm, f"echo {b64} | base64 -d > {path} && chmod {mode} {path}")

def local_run(vm, user, command, timeout=180):
    base = f'/run/rusbguard/{user}'
    ssh(vm, f'rm -f {base}/cmd {base}/out {base}/rc {base}/out.tmp {base}/rc.tmp')
    ssh(vm, f'cat > {base}/cmd', input_text=command)
    deadline = time.time() + timeout
    while time.time() < deadline:
        r = ssh(vm, f'test -f {base}/rc && cat {base}/rc', check=False, timeout=20, quiet=True)
        if r.returncode == 0 and r.stdout.strip().isdigit():
            rc = int(r.stdout.strip())
            out = ssh(vm, f'cat {base}/out 2>/dev/null || true', check=False, timeout=30).stdout
            vm.write_log(f'LOCAL[{user}] rc={rc}: {command}', out[-4000:])
            return rc, out
        time.sleep(0.5)
    ssh(vm, f'echo --- agent.log ---; cat {base}/agent.log 2>/dev/null | tail -30; echo --- drive log ---; cat /tmp/rusbguard_drive_*.log 2>/dev/null | tail -40; echo --- state ---; cat /tmp/rusbguard_state_* 2>/dev/null; echo --- ps ---; ps -ef --forest | grep -E "rusbguard|drive_tui|pkttyagent|python3|bash" | grep -v grep | tail -40; echo --- dir ---; ls -la {base}', check=False, timeout=30)
    raise TimeoutError(f'local command timed out for {user}: {command}')

def run_driver_local(vm, scenario, user='tester', timeout=240):
    command = driver_env(vm, scenario) + f'python3 /tmp/drive_tui.py {scenario}'
    rc, out = local_run(vm, user, command, timeout=timeout)
    if rc != 0 or '"ok": true' not in out:
        raise RuntimeError(f'{scenario} failed rc={rc}: {out[-2000:]}')
    vm.write_log(f'SCENARIO {scenario} [{user}] OK')
    return rc, out

def start_driver_local(vm, scenario, user='tester'):
    command = driver_env(vm, scenario) + f'python3 /tmp/drive_tui.py {scenario}'
    base = f'/run/rusbguard/{user}'
    ssh(vm, f'rm -f {base}/cmd {base}/out {base}/rc {base}/out.tmp {base}/rc.tmp')
    ssh(vm, f'cat > {base}/cmd', input_text=command)
    return base

def finish_driver_local(vm, base, user, timeout=180):
    deadline = time.time() + timeout
    while time.time() < deadline:
        r = ssh(vm, f'test -f {base}/rc && cat {base}/rc', check=False, timeout=20, quiet=True)
        if r.returncode == 0 and r.stdout.strip().isdigit():
            out = ssh(vm, f'cat {base}/out 2>/dev/null || true', check=False, timeout=30).stdout
            vm.write_log(f'DRIVER[{user}] rc={r.stdout.strip()}', out[-4000:])
            return out
        time.sleep(1.0)
    raise TimeoutError(f'driver did not finish for {user}')

def wait_state(vm, wanted, timeout=90, uid=1000):
    if isinstance(wanted, str): wanted = [wanted]
    deadline = time.time() + timeout
    last = ''
    while time.time() < deadline:
        r = ssh(vm, f'cat /tmp/rusbguard_state_{uid} 2>/dev/null || true', check=False, timeout=20)
        m = re.findall(r'\b(?:(?:STARTING|FINISHED)_[a-z_]+|[A-Z][A-Z0-9_]{2,})\b', r.stdout)
        state = m[-1] if m else ''
        if state != last:
            vm.write_log(f'STATE[{uid}] {state}')
            last = state
        if state in wanted: return state
        time.sleep(1.0)
    raise TimeoutError(f'timeout waiting for state {wanted}; last={last!r}')

def session_map(vm):
    out = ssh(vm, 'loginctl list-sessions --no-legend', check=True, timeout=30).stdout
    sessions = {}
    for line in out.splitlines():
        parts = line.split()
        if len(parts) >= 6 and parts[2] in ('tester', 'viewer'):
            if any(token in ('tty2', 'tty3') for token in parts[4:]):
                sessions[parts[2]] = parts[0]
    return sessions

def activate_session(vm, user, session_id):
    ssh(vm, f'loginctl activate {session_id}; sleep 1; loginctl show-session {session_id} -p Id -p User -p Seat -p Remote -p Active -p State -p Type -p Class -p Service')
    info = ssh(vm, f'loginctl show-session {session_id} -p Active -p State', check=True, timeout=20).stdout
    if 'Active=yes' not in info or 'State=active' not in info:
        raise RuntimeError(f'session {user} {session_id} did not become active: {info}')

def parse_secrets(vm):
    r = ssh(vm, 'usbguard list-devices', timeout=30)
    text = r.stdout
    serial_match = re.search(r'serial "([^"]+)"\s+name "QEMU USB Keyboard"', text)
    hash_match = re.search(r'name "QEMU USB Keyboard"\s+hash "([^"]+)"', text)
    if not serial_match or not hash_match:
        raise RuntimeError('could not parse keyboard identity')
    SECRETS['serial'] = serial_match.group(1); SECRETS['hash'] = hash_match.group(1)
    vm.write_log('parsed disposable keyboard identity')

def driver_env(vm, scenario):
    return (f"cd /tmp && KB_SERIAL='{SECRETS.get('serial','')}' KB_HASH='{SECRETS.get('hash','')}' "
            f"HTTP_PORT='{vm.port}' UPLOAD_PREFIX='{scenario}' ")

def run_driver(vm, scenario, user='tester', timeout=180):
    command = driver_env(vm, scenario) + f'python3 /tmp/drive_tui.py {scenario}'
    r = ssh(vm, command, user=user, timeout=timeout)
    if '"ok": true' not in r.stdout:
        raise RuntimeError(f'{scenario} failed: {r.stdout[-2000:]}')
    vm.write_log(f'SCENARIO {scenario} [{user}] OK')
    return r

def start_driver(vm, scenario, user='tester'):
    command = driver_env(vm, scenario) + f'python3 /tmp/drive_tui.py {scenario}'
    return subprocess.Popen(ssh_base(user, command), stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)

def main():
    for old in UPLOADS.glob('*'):
        old.unlink()
    vm = ArchVM()
    try:
        vm.write_log('boot Arch ISO', f'HTTP_PORT={vm.port}')
        vm.wait_for(b'archiso login:', 260)
        vm.send('root\n'); vm.wait_for(b'# ', 50); time.sleep(0.5)
        for cmd in ['mkdir -p /root/.ssh', 'chmod 700 /root/.ssh',
                    f"echo '{PUB}' > /root/.ssh/authorized_keys", 'chmod 600 /root/.ssh/authorized_keys']:
            vm.slow_line(cmd); time.sleep(0.4)
        time.sleep(1)
        for attempt in range(20):
            r = subprocess.run(ssh_base('root', 'id'), capture_output=True, text=True, timeout=15)
            if r.returncode == 0 and 'uid=0' in r.stdout: break
            time.sleep(1)
        else:
            raise RuntimeError('root SSH did not become ready')
        ssh(vm, 'cat /etc/os-release | head -4; uname -r; loginctl list-sessions --no-legend')
        ssh(vm, 'pacman-key --init && pacman-key --populate archlinux >/tmp/key.log 2>&1; pacman -Sy --noconfirm --needed usbguard curl >/tmp/pac.log 2>&1; echo PAC_RC=$?; tail -5 /tmp/pac.log', timeout=300)
        ssh(vm, 'python3 --version; pacman -Q usbguard dbus polkit systemd python curl | head -20')
        ssh(vm, 'mkdir -p /etc/usbguard; ls -l /etc/polkit-1/rules.d; echo "--- policy defaults ---"; grep -A3 "<defaults>" /usr/share/polkit-1/actions/org.usbguard1.policy | grep -E "allow_|action" | head -30; echo "--- dbus activation ---"; cat /usr/share/dbus-1/system-services/org.usbguard1.service; echo "--- rules file ---"; cat /etc/usbguard/rules.conf')
        setup_users = f"useradd -m -s /bin/bash tester && echo 'tester:<test-password>' | chpasswd && usermod -aG wheel tester; useradd -m -s /bin/bash viewer && echo 'viewer:<test-password>' | chpasswd; for u in tester viewer; do mkdir -p /home/$u/.ssh; echo '{PUB}' > /home/$u/.ssh/authorized_keys; chmod 700 /home/$u/.ssh; chmod 600 /home/$u/.ssh/authorized_keys; chown -R $u:$u /home/$u/.ssh; done; id tester; id viewer"
        ssh(vm, setup_users)
        guest_write(vm, '/usr/local/bin/rusbguard_session_agent.py', (SHARE / 'session_agent.py').read_text(), '0755')
        profile = '''if [ -z "$RUSBGUARD_SESSION_AGENT" ] && { [ "$(tty)" = "/dev/tty2" ] || [ "$(tty)" = "/dev/tty3" ]; }; then
  exec env RUSBGUARD_SESSION_AGENT=1 /usr/bin/python3 /usr/local/bin/rusbguard_session_agent.py
fi
'''
        for u in ['tester', 'viewer']:
            guest_write(vm, f'/home/{u}/.bash_profile', profile, '0644')
            ssh(vm, f'chown {u}:{u} /home/{u}/.bash_profile')
        ssh(vm, 'mkdir -p /run/rusbguard/tester /run/rusbguard/viewer && chmod 0777 /run/rusbguard /run/rusbguard/tester /run/rusbguard/viewer')
        for tty, u in [('tty2', 'tester'), ('tty3', 'viewer')]:
            drop_dir = f'/etc/systemd/system/getty@{tty}.service.d'
            ssh(vm, f'mkdir -p {drop_dir}')
            drop = f'[Service]\nExecStart=\nExecStart=-/sbin/agetty --autologin {u} --noclear %I $TERM\n'
            guest_write(vm, f'{drop_dir}/autologin.conf', drop, '0644')
        ssh(vm, 'systemctl daemon-reload; systemctl start getty@tty2.service getty@tty3.service; sleep 2; ls -l /run/rusbguard/tester /run/rusbguard/viewer; loginctl list-sessions --no-legend')
        for u in ['tester', 'viewer']:
            deadline = time.time() + 20
            while time.time() < deadline:
                if ssh(vm, f'test -f /run/rusbguard/{u}/ready && echo READY', check=False, timeout=15).stdout.strip() == 'READY':
                    break
                time.sleep(0.5)
            else:
                raise RuntimeError(f'session agent for {u} did not start')
        sessions = session_map(vm)
        vm.write_log('SESSIONS', json.dumps(sessions))
        if set(sessions) != {'tester', 'viewer'}:
            raise RuntimeError(f'expected local sessions for tester and viewer: {sessions}')
        activate_session(vm, 'tester', sessions['tester'])
        activate_session(vm, 'viewer', sessions['viewer'])
        activate_session(vm, 'tester', sessions['tester'])
        ssh(vm, 'systemctl enable --now usbguard.service usbguard-dbus.service; sleep 3; systemctl is-active usbguard usbguard-dbus; systemctl is-enabled usbguard usbguard-dbus; ls -l /etc/systemd/system/ | grep -i usbguard || true; ps -o pid,user,comm,args -C usbguard-daemon -C usbguard-dbus')
        ssh(vm, f"curl -fsSL http://10.0.2.2:{vm.port}/rusbguard-tui -o /tmp/rusbguard-tui && curl -fsSL http://10.0.2.2:{vm.port}/drive_tui.py -o /tmp/drive_tui.py && chmod 755 /tmp/rusbguard-tui /tmp/drive_tui.py && ls -l /tmp/rusbguard-tui /tmp/drive_tui.py; echo SETUP_FILES_OK")
        ssh(vm, 'usbguard list-devices')
        parse_secrets(vm)
        # session state
        for u in ['tester']:
            rc, out = local_run(vm, u, 'id; echo XDG_SESSION_ID=$XDG_SESSION_ID; loginctl show-session $XDG_SESSION_ID -p Id -p User -p Seat -p Remote -p Active -p State -p Type -p Class -p Service; echo ---PROBE---; /tmp/rusbguard-tui --probe; echo PROBE_RC=$?', timeout=60)
            if 'status=connected' not in out or 'Active=yes' not in out or 'PROBE_RC=0' not in out:
                raise RuntimeError(f'{u} active-session local read/probe failed: {out}')
            vm.write_log(f'{u} local active-session read probe connected')
        # root refusal
        r = ssh(vm, '/tmp/rusbguard-tui --version; echo VERSION_RC=$?; /tmp/rusbguard-tui --probe; echo PROBE_RC=$?', user='root', check=False, timeout=30)
        combined = (r.stdout or '') + (r.stderr or '')
        if 'refusing to run as effective UID 0' not in combined or 'VERSION_RC=1' not in combined:
            raise RuntimeError('root refusal not observed: ' + combined[-1000:])
        vm.write_log('root refusal validated')
        # TUI scenarios as active-session non-root users
        run_driver_local(vm, 'basic', 'tester', 180)
        run_driver_local(vm, 'interactive', 'tester', 240)
        # daemon loss during active mutation
        base = start_driver_local(vm, 'daemon_loss', 'tester')
        wait_state(vm, 'PROMPT', 90, uid=1000)
        ssh(vm, 'systemctl stop usbguard-dbus.service usbguard.service; sleep 1; systemctl is-active usbguard usbguard-dbus || true')
        wait_state(vm, ['UNKNOWN', 'RECONCILED', 'ACKED', 'FINISHED_daemon_loss'], 90, uid=1000)
        ssh(vm, 'systemctl start usbguard.service usbguard-dbus.service; sleep 2; systemctl is-active usbguard usbguard-dbus')
        out = finish_driver_local(vm, base, 'tester', 180)
        if '"ok": true' not in out:
            raise RuntimeError('daemon_loss failed: ' + out)
        check = ssh(vm, 'usbguard list-devices | grep -E "Keyboard|Mouse"; echo ---; usbguard list-rules', timeout=30)
        if 'QEMU USB Keyboard' not in check.stdout:
            raise RuntimeError('keyboard missing after daemon loss')
        if re.search(r': block .*name "QEMU USB Keyboard"', check.stdout) is None:
            raise RuntimeError('keyboard target changed unexpectedly after daemon loss')
        vm.write_log('daemon loss no-retry target check ok')
        # viewer non-admin behavior in active session
        activate_session(vm, 'viewer', sessions['viewer'])
        rc, vout = local_run(vm, 'viewer', 'id; echo XDG_SESSION_ID=$XDG_SESSION_ID; loginctl show-session $XDG_SESSION_ID -p Active -p State -p Seat -p Remote; /tmp/rusbguard-tui --probe; echo PROBE_RC=$?', timeout=60)
        if 'status=connected' not in vout or 'Active=yes' not in vout:
            raise RuntimeError('viewer active-session local read probe failed: ' + vout)
        vm.write_log('viewer local active-session read probe connected')
        run_driver_local(vm, 'nonadmin', 'viewer', 180)
        activate_session(vm, 'tester', sessions['tester'])
        # D-Bus activation and daemon availability
        ssh(vm, 'systemctl stop usbguard-dbus.service usbguard.service; sleep 1; systemctl is-active usbguard usbguard-dbus || true')
        rc, act = local_run(vm, 'tester', '/tmp/rusbguard-tui --probe; echo PROBE_RC=$?', timeout=60)
        vm.write_log('D-Bus activation first probe output', act)
        ssh(vm, 'sleep 3; systemctl is-active usbguard usbguard-dbus; systemctl is-enabled usbguard usbguard-dbus')
        rc, act2 = local_run(vm, 'tester', '/tmp/rusbguard-tui --probe; echo PROBE_RC=$?', timeout=60)
        vm.write_log('D-Bus activation follow-up probe output', act2)
        if 'status=connected' not in act and 'status=connected' not in act2:
            raise RuntimeError('D-Bus activation did not yield a connected read probe')
        if 'status=connected' not in act:
            vm.write_log('activation readiness: first probe reported unavailable while services started; follow-up probe connected')
        rc, miss = local_run(vm, 'tester', 'DBUS_SYSTEM_BUS_ADDRESS=unix:path=/tmp/rusbguard-missing-bus /tmp/rusbguard-tui --probe; echo PROBE_RC=$?', timeout=30)
        if 'PROBE_RC=0' in miss:
            raise RuntimeError('missing-bus probe unexpectedly succeeded')
        vm.write_log('missing-bus graceful failure validated')
        ssh(vm, 'systemctl start usbguard.service usbguard-dbus.service; sleep 2; systemctl is-active usbguard usbguard-dbus; usbguard list-rules')
        vm.write_log('ARCH VM validation complete')
    finally:
        try:
            ssh(vm, 'echo "=== final services ==="; systemctl is-active usbguard usbguard-dbus 2>&1; echo "=== rules ==="; usbguard list-rules 2>&1; echo "=== polkit rules dir ==="; ls -la /etc/polkit-1/rules.d', timeout=30, check=False)
        except Exception:
            pass
        vm.close()

if __name__ == '__main__':
    main()
