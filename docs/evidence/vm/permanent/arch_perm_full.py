import base64, http.server, json, os, re, select, subprocess, threading, time, traceback
from pathlib import Path

ROOT = Path(os.environ.get('USBGUARD_WORKSPACE', '/workspace'))
REPO = ROOT / 'usbguard-tui-rs'
WORK = ROOT / '.harness' / 'perm'
SHARE = WORK / 'share'
OUT = REPO / 'docs' / 'evidence' / 'permanent-policy-audit'
OUT.mkdir(parents=True, exist_ok=True)
ISO = ROOT / '.downloads' / 'archlinux-2026.12.01-x86_64.iso'
KERNEL = WORK / 'iso-boot' / 'arch' / 'boot' / 'x86_64' / 'vmlinuz-linux'
INITRD = WORK / 'iso-boot' / 'arch' / 'boot' / 'x86_64' / 'initramfs-linux.img'
KEY = WORK / 'arch_ssh_key'
PUB = (KEY.with_suffix(KEY.suffix + '.pub')).read_text().strip()
SSH_PORT = '22227'
DATA_IMG = WORK / 'usbguard-data.img'
DRIVER_LOG = WORK / 'arch-perm-driver.stdout.log'
SERIAL_BOOT1 = OUT / 'arch-perm-vm-serial-boot1.log'
SERIAL_BOOT2 = OUT / 'arch-perm-vm-serial-boot2.log'
RESULTS = {}

class Handler(http.server.SimpleHTTPRequestHandler):
    def __init__(self, *args, **kwargs):
        super().__init__(*args, directory=str(SHARE), **kwargs)
    def log_message(self, fmt, *args):
        pass

class ArchVM:
    def __init__(self, log_path):
        self.httpd = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Handler)
        self.port = self.httpd.server_address[1]
        threading.Thread(target=self.httpd.serve_forever, daemon=True).start()
        cmd = [
            'qemu-system-x86_64', '-accel', 'tcg,thread=multi', '-m', '2048', '-smp', '2',
            '-display', 'none', '-serial', 'stdio', '-monitor', 'none', '-no-reboot',
            '-kernel', str(KERNEL), '-initrd', str(INITRD),
            '-append', 'archisobasedir=arch archisolabel=ARCH_202612 console=ttyS0,115200 quiet',
            '-cdrom', str(ISO),
            '-drive', f'file={DATA_IMG},if=virtio,format=raw',
            '-device', 'qemu-xhci,id=xhci', '-device', 'usb-kbd,id=kbd0,bus=xhci.0',
            '-device', 'usb-mouse,id=mouse0,bus=xhci.0',
            '-nic', f'user,model=virtio-net-pci,hostfwd=tcp:127.0.0.1:{SSH_PORT}-:22',
        ]
        self.proc = subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        os.set_blocking(self.proc.stdout.fileno(), False)
        self.buffer = bytearray()
        self.log = open(log_path, 'wb')
        self.lines = []

    def write_log(self, label, text=''):
        line = f'[{time.strftime("%H:%M:%S")}] {label}'
        print(line, flush=True)
        self.lines.append(line)
        if text:
            print(text, flush=True)
            self.lines.append(text)

    def append_driver_log(self):
        with DRIVER_LOG.open('a') as handle:
            handle.write('\n'.join(self.lines) + '\n')

    def close(self, poweroff=False):
        if poweroff:
            try:
                self.proc.wait(timeout=30)
            except Exception:
                pass
        if self.proc.poll() is None:
            self.proc.terminate()
            try:
                self.proc.wait(timeout=5)
            except Exception:
                self.proc.kill()
        try:
            self.httpd.shutdown()
        except Exception:
            pass
        self.log.close()
        self.append_driver_log()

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

    def wait_for(self, needle, timeout):
        deadline = time.time() + timeout
        while time.time() < deadline:
            if needle in self.buffer:
                return
            self.read_more(0.5)
        raise TimeoutError(f'timeout waiting for {needle!r}; tail={bytes(self.buffer[-3000:])!r}')

    def send(self, data):
        self.proc.stdin.write(data.encode() if isinstance(data, str) else data)
        self.proc.stdin.flush()

    def slow_line(self, s, delay=0.004):
        for ch in s:
            self.send(ch)
            time.sleep(delay)
        self.send('\n')

def ssh_base(user, command):
    return ['ssh', '-F', '/dev/null', '-i', str(KEY), '-p', SSH_PORT,
            '-o', 'StrictHostKeyChecking=no', '-o', 'UserKnownHostsFile=/dev/null',
            '-o', 'ConnectTimeout=10', '-o', 'BatchMode=yes',
            f'{user}@127.0.0.1', command]

def ssh(vm, command, user='root', timeout=180, check=True, input_text=None, quiet=False):
    result = subprocess.run(ssh_base(user, command), input=input_text, capture_output=True, text=True, timeout=timeout)
    if not quiet:
        vm.write_log(f'SSH[{user}] rc={result.returncode}: {command[:500]}', (result.stdout or '')[-4500:])
    err = '\n'.join(line for line in (result.stderr or '').splitlines() if 'Warning: Permanently added' not in line)
    if err.strip() and not quiet:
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
            vm.write_log(f'LOCAL[{user}] rc={rc}: {command}', out[-5000:])
            return rc, out
        time.sleep(0.5)
    raise TimeoutError(f'local command timed out for {user}: {command}')

def start_local_command(vm, user, command):
    base = f'/run/rusbguard/{user}'
    ssh(vm, f'rm -f {base}/cmd {base}/out {base}/rc {base}/out.tmp {base}/rc.tmp')
    ssh(vm, f'cat > {base}/cmd', input_text=command)
    return base

def finish_local_command(vm, base, user, timeout=180):
    deadline = time.time() + timeout
    while time.time() < deadline:
        r = ssh(vm, f'test -f {base}/rc && cat {base}/rc', check=False, timeout=20, quiet=True)
        if r.returncode == 0 and r.stdout.strip().isdigit():
            out = ssh(vm, f'cat {base}/out 2>/dev/null || true', check=False, timeout=30).stdout
            vm.write_log(f'LOCAL[{user}] rc={r.stdout.strip()}', out[-5000:])
            return out
        time.sleep(0.5)
    raise TimeoutError(f'local command did not finish for {user}: {command}')

def parse_session_map(vm):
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

def setup_root_ssh(vm):
    vm.wait_for(b'archiso login:', 320)
    vm.send('root\n')
    vm.wait_for(b'# ', 60)
    time.sleep(0.5)
    for cmd in ['mkdir -p /root/.ssh', 'chmod 700 /root/.ssh',
                f"echo '{PUB}' > /root/.ssh/authorized_keys", 'chmod 600 /root/.ssh/authorized_keys']:
        vm.slow_line(cmd)
        time.sleep(0.3)
    time.sleep(1)
    for _ in range(25):
        r = subprocess.run(ssh_base('root', 'id'), capture_output=True, text=True, timeout=15)
        if r.returncode == 0 and 'uid=0' in r.stdout:
            return
        time.sleep(1)
    raise RuntimeError('root SSH did not become ready')

def install_usbguard(vm):
    ssh(vm, 'pacman-key --init >/tmp/key.log 2>&1; pacman-key --populate archlinux >>/tmp/key.log 2>&1; pacman -Sy --noconfirm --needed usbguard curl python >/tmp/pac.log 2>&1; echo PAC_RC=$?; tail -8 /tmp/pac.log', timeout=300)
    ssh(vm, 'source /etc/os-release; echo "$PRETTY_NAME"; uname -r; pacman -Q usbguard dbus polkit systemd python curl')
    ssh(vm, 'ls -la /etc/polkit-1/rules.d; echo "--- polkit policy ---"; grep -A4 "<defaults>" /usr/share/polkit-1/actions/org.usbguard1.policy | head -30; echo "--- daemon conf ---"; cat /etc/usbguard/usbguard-daemon.conf; echo "--- rules.conf ---"; cat /etc/usbguard/rules.conf; echo "--- rules.d ---"; ls -la /etc/usbguard/rules.d')

def setup_persistent_data(vm):
    ssh(vm, 'lsblk -o NAME,SIZE,FSTYPE,MOUNTPOINTS')
    ssh(vm, 'mkfs.ext4 -F /dev/vda && mkdir -p /mnt/usbguard-data && mount /dev/vda /mnt/usbguard-data && mkdir -p /etc/usbguard && cp -a /etc/usbguard/. /mnt/usbguard-data/ && mount --bind /mnt/usbguard-data /etc/usbguard && findmnt /etc/usbguard && ls -la /etc/usbguard')
    vm.write_log('persistent guest /etc/usbguard bound to /dev/vda')

def mount_persistent_data(vm):
    ssh(vm, 'lsblk -o NAME,SIZE,FSTYPE,MOUNTPOINTS; mkdir -p /mnt/usbguard-data; mount /dev/vda /mnt/usbguard-data; mkdir -p /etc/usbguard; mount --bind /mnt/usbguard-data /etc/usbguard; findmnt /etc/usbguard; echo --- rules.conf ---; cat /etc/usbguard/rules.conf; echo --- daemon.conf selectors ---; grep -E "RuleFile|RuleFolder|DeviceRulesWithPort|ImplicitPolicyTarget" /etc/usbguard/usbguard-daemon.conf')

def set_rules(vm, rules_text):
    ssh(vm, 'systemctl stop usbguard-dbus.service usbguard.service 2>/dev/null || true')
    b64 = base64.b64encode(rules_text.encode()).decode()
    ssh(vm, f"echo {b64} | base64 -d > /etc/usbguard/rules.conf; rm -f /etc/usbguard/rules.d/*; sync; cat /etc/usbguard/rules.conf")
    ssh(vm, 'systemctl start usbguard.service usbguard-dbus.service; sleep 2; systemctl is-active usbguard usbguard-dbus')

def restart_services(vm):
    ssh(vm, 'systemctl restart usbguard.service usbguard-dbus.service; sleep 2; systemctl is-active usbguard usbguard-dbus')

def parse_device(text, name):
    for line in text.splitlines():
        if f'name "{name}"' in line:
            m = re.match(r'(\d+):\s+(allow|block|reject)\s+id\s+(\S+)', line)
            if m:
                return {'id': int(m.group(1)), 'target': m.group(2), 'vid_pid': m.group(3)}
    raise RuntimeError(f'device not found: {name}\n{text}')

def snapshot(vm, label):
    rules = ssh(vm, 'usbguard list-rules', check=False, timeout=30).stdout
    devices = ssh(vm, 'usbguard list-devices', timeout=30).stdout
    conf = ssh(vm, 'cat /etc/usbguard/rules.conf', timeout=30).stdout
    active = ssh(vm, 'systemctl is-active usbguard usbguard-dbus || true', check=False, timeout=30).stdout
    snap = {
        'label': label,
        'rules_conf': conf,
        'list_rules': rules,
        'list_devices': devices,
        'keyboard': parse_device(devices, 'QEMU USB Keyboard'),
        'mouse': parse_device(devices, 'QEMU USB Mouse'),
        'services': active.strip().splitlines(),
    }
    RESULTS.setdefault('snapshots', {})[label] = snap
    (OUT / 'arch-perm-results.json').write_text(json.dumps(RESULTS, indent=2) + '\n')
    vm.write_log(f'SNAPSHOT {label}', json.dumps(snap, indent=2))
    return snap

def run_probe(vm, action, args, timeout=150):
    command = 'python3 /tmp/probe_driver.py ' + action + ' ' + ' '.join(str(a) for a in args)
    rc, out = local_run(vm, 'tester', command, timeout=timeout)
    parsed = None
    for line in reversed(out.strip().splitlines()):
        line = line.strip()
        if line.startswith('{') and line.endswith('}'):
            try:
                parsed = json.loads(line)
                break
            except json.JSONDecodeError:
                pass
    if parsed is None:
        parsed = {'ok': False, 'raw': out}
    parsed['rc'] = rc
    parsed['command'] = command
    return parsed

def setup_users_sessions(vm):
    setup = f"useradd -m -s /bin/bash tester && echo 'tester:<test-password>' | chpasswd && usermod -aG wheel tester; mkdir -p /home/tester/.ssh; echo '{PUB}' > /home/tester/.ssh/authorized_keys; chmod 700 /home/tester/.ssh; chmod 600 /home/tester/.ssh/authorized_keys; chown -R tester:tester /home/tester/.ssh; id tester"
    ssh(vm, setup)
    guest_write(vm, '/usr/local/bin/rusbguard_session_agent.py', (SHARE / 'session_agent.py').read_text(), '0755')
    profile = """if [ -z "$RUSBGUARD_SESSION_AGENT" ] && [ "$(tty)" = "/dev/tty2" ]; then
  exec env RUSBGUARD_SESSION_AGENT=1 /usr/bin/python3 /usr/local/bin/rusbguard_session_agent.py
fi
"""
    guest_write(vm, '/home/tester/.bash_profile', profile, '0644')
    ssh(vm, 'chown tester:tester /home/tester/.bash_profile')
    ssh(vm, 'mkdir -p /run/rusbguard/tester && chmod 0777 /run/rusbguard /run/rusbguard/tester')
    drop_dir = '/etc/systemd/system/getty@tty2.service.d'
    ssh(vm, f'mkdir -p {drop_dir}')
    drop = '[Service]\nExecStart=\nExecStart=-/sbin/agetty --autologin tester --noclear %I $TERM\n'
    guest_write(vm, f'{drop_dir}/autologin.conf', drop, '0644')
    ssh(vm, 'systemctl daemon-reload; systemctl start getty@tty2.service; sleep 2; loginctl list-sessions --no-legend')
    deadline = time.time() + 20
    while time.time() < deadline:
        if ssh(vm, 'test -f /run/rusbguard/tester/ready && echo READY', check=False, timeout=15).stdout.strip() == 'READY':
            break
        time.sleep(0.5)
    else:
        raise RuntimeError('session agent for tester did not start')
    sessions = parse_session_map(vm)
    vm.write_log('SESSIONS', json.dumps(sessions))
    if 'tester' not in sessions:
        raise RuntimeError(f'expected local session for tester: {sessions}')
    activate_session(vm, 'tester', sessions['tester'])
    ssh(vm, 'systemctl enable --now usbguard.service usbguard-dbus.service; sleep 3; systemctl is-active usbguard usbguard-dbus; systemctl is-enabled usbguard usbguard-dbus')
    ssh(vm, f"curl -fsSL http://10.0.2.2:{vm.port}/permanent_probe -o /tmp/permanent_probe && curl -fsSL http://10.0.2.2:{vm.port}/probe_driver.py -o /tmp/probe_driver.py && chmod 755 /tmp/permanent_probe /tmp/probe_driver.py && ls -l /tmp/permanent_probe /tmp/probe_driver.py")
    ssh(vm, 'ls -la /etc/polkit-1/rules.d')
    rc, out = local_run(vm, 'tester', 'id; echo XDG_SESSION_ID=$XDG_SESSION_ID; loginctl show-session $XDG_SESSION_ID -p Id -p User -p Seat -p Remote -p Active -p State -p Type -p Class -p Service', timeout=60)
    if 'Active=yes' not in out or 'Remote=no' not in out:
        raise RuntimeError(f'tester active local session check failed: {out}')
    return sessions

def record(vm, key, value):
    RESULTS[key] = value
    (OUT / 'arch-perm-results.json').write_text(json.dumps(RESULTS, indent=2) + '\n')
    vm.write_log(f'RESULT {key}', json.dumps(value, indent=2))

def main():
    DRIVER_LOG.write_text('')
    RESULTS.clear()
    DATA_IMG.write_bytes(b'')
    os.truncate(DATA_IMG, 64 * 1024 * 1024)
    vm = ArchVM(SERIAL_BOOT1)
    try:
        vm.write_log('boot1 start')
        setup_root_ssh(vm)
        install_usbguard(vm)
        setup_persistent_data(vm)
        setup_users_sessions(vm)
        initial = snapshot(vm, 'initial')

        def test(name, fn):
            try:
                fn()
            except Exception as exc:
                vm.write_log(f'ERROR {name}', traceback.format_exc())
                record(vm, f'error_{name}', repr(exc))

        def t1():
            set_rules(vm, '')
            before = snapshot(vm, 't1_empty_before')
            kb_id = before['keyboard']['id']
            temp = run_probe(vm, 'interactive', [kb_id, 0, 0, 40], timeout=60)
            after_temp = snapshot(vm, 't1_after_temporary_allow')
            perm = run_probe(vm, 'interactive', [kb_id, 0, 1, 40], timeout=60)
            after_perm = snapshot(vm, 't1_after_permanent_allow')
            restart_services(vm)
            after_restart = snapshot(vm, 't1_after_daemon_restart')
            record(vm, 't1_temporary_vs_permanent', {'temporary_probe': temp, 'permanent_probe': perm, 'before': before, 'after_temporary': after_temp, 'after_permanent': after_perm, 'after_daemon_restart': after_restart})

        def t2():
            set_rules(vm, '')
            before = snapshot(vm, 't2_before_permanent_block')
            kb_id = before['keyboard']['id']
            block_probe = run_probe(vm, 'interactive', [kb_id, 1, 1, 40], timeout=60)
            after_block = snapshot(vm, 't2_after_permanent_block')
            restart_services(vm)
            after_block_restart = snapshot(vm, 't2_after_block_daemon_restart')
            record(vm, 't2_permanent_block', {'probe': block_probe, 'before': before, 'after': after_block, 'after_daemon_restart': after_block_restart})

        def t3():
            set_rules(vm, '')
            before = snapshot(vm, 't3_before_denied')
            kb_id = before['keyboard']['id']
            cancel = run_probe(vm, 'cancel', [kb_id, 0, 1, 40], timeout=60)
            after_cancel = snapshot(vm, 't3_after_cancel')
            missing = run_probe(vm, 'missing', [kb_id, 0, 1, 40], timeout=60)
            after_missing = snapshot(vm, 't3_after_missing_agent')
            record(vm, 't3_denied_cancel_missing', {'before': before, 'cancel_probe': cancel, 'after_cancel': after_cancel, 'missing_probe': missing, 'after_missing': after_missing})

        def t4():
            set_rules(vm, 'allow id SYNTHETIC:0001\n')
            before = snapshot(vm, 't4_broad_rule_before')
            kb_id = before['keyboard']['id']
            replace = run_probe(vm, 'interactive', [kb_id, 1, 1, 40], timeout=60)
            after_replace = snapshot(vm, 't4_after_upsert_replace')
            restart_services(vm)
            after_replace_restart = snapshot(vm, 't4_after_replace_daemon_restart')
            record(vm, 't4_existing_rule_replacement', {'probe': replace, 'before': before, 'after': after_replace, 'after_daemon_restart': after_replace_restart})

        def t5():
            set_rules(vm, 'allow id SYNTHETIC:0001\nblock id SYNTHETIC:0001\n')
            before = snapshot(vm, 't5_multiple_before')
            kb_id = before['keyboard']['id']
            multi = run_probe(vm, 'interactive', [kb_id, 0, 1, 40], timeout=60)
            after_multi = snapshot(vm, 't5_after_multiple')
            record(vm, 't5_multiple_matching_rules', {'probe': multi, 'before': before, 'after': after_multi})

        def t6():
            set_rules(vm, '')
            imm = ssh(vm, 'chattr +i /etc/usbguard/rules.conf; echo CHATTR_RC=$?; lsattr /etc/usbguard/rules.conf', check=False)
            before = snapshot(vm, 't6_before_save_failure')
            kb_id = before['keyboard']['id']
            save_fail = run_probe(vm, 'interactive', [kb_id, 0, 1, 40], timeout=60)
            after_fail = snapshot(vm, 't6_after_save_failure')
            ssh(vm, 'chattr -i /etc/usbguard/rules.conf; echo UNCHATTR_RC=$?; lsattr /etc/usbguard/rules.conf', check=False)
            restart_services(vm)
            after_restart = snapshot(vm, 't6_after_save_failure_daemon_restart')
            record(vm, 't6_save_failure_partial_mutation', {'chattr_output': imm.stdout, 'probe': save_fail, 'before': before, 'after': after_fail, 'after_daemon_restart': after_restart})

        def t7():
            set_rules(vm, '')
            before = snapshot(vm, 't7_before_timeout')
            kb_id = before['keyboard']['id']
            timeout_result = run_probe(vm, 'timeout_linger', [3, 12, kb_id, 0, 1], timeout=70)
            after_timeout = snapshot(vm, 't7_after_timeout_delayed_auth')
            record(vm, 't7_timeout_delayed_persistence', {'probe': timeout_result, 'before': before, 'after': after_timeout})

        def t8():
            set_rules(vm, '')
            before = snapshot(vm, 't8_before_bridge_loss')
            kb_id = before['keyboard']['id']
            base = start_local_command(vm, 'tester', 'rm -f /run/rusbguard/tester/probe_state; python3 /tmp/probe_driver.py pending ' + f'{kb_id} 0 1 40')
            deadline = time.time() + 30
            while time.time() < deadline:
                r = ssh(vm, 'cat /run/rusbguard/tester/probe_state 2>/dev/null || true', check=False, timeout=20, quiet=True)
                if 'PROMPT' in r.stdout:
                    vm.write_log('T8 probe agent prompt observed')
                    break
                time.sleep(1)
            else:
                raise RuntimeError('T8 pending prompt state not observed')
            ssh(vm, 'systemctl stop usbguard-dbus.service usbguard.service; sleep 1; systemctl is-active usbguard usbguard-dbus || true', check=False)
            out_loss = finish_local_command(vm, base, 'tester', timeout=60)
            rules_after_loss = ssh(vm, 'cat /etc/usbguard/rules.conf', check=False, timeout=30).stdout
            ssh(vm, 'systemctl start usbguard.service usbguard-dbus.service; sleep 2; systemctl is-active usbguard usbguard-dbus', check=False)
            after_loss = snapshot(vm, 't8_after_bridge_loss_restart')
            record(vm, 't8_connection_loss_pending_auth', {'command_output': out_loss, 'rules_conf_while_down': rules_after_loss, 'before': before, 'after': after_loss})

        reboot_state = {}
        def t9():
            set_rules(vm, '')
            before = snapshot(vm, 't9_before_reboot')
            kb_id = before['keyboard']['id']
            reboot_probe = run_probe(vm, 'interactive', [kb_id, 0, 1, 40], timeout=60)
            before_reboot = snapshot(vm, 't9_before_reboot_applied')
            reboot_state['probe'] = reboot_probe
            reboot_state['before_reboot'] = before_reboot
            ssh(vm, 'sync; poweroff -f', check=False, timeout=30)
            time.sleep(2)

        for name, fn in [('t1', t1), ('t2', t2), ('t3', t3), ('t4', t4), ('t5', t5), ('t6', t6), ('t7', t7), ('t8', t8), ('t9', t9)]:
            test(name, fn)
    except Exception as exc:
        vm.write_log('ERROR boot1', traceback.format_exc())
        RESULTS['error_boot1'] = repr(exc)
    finally:
        vm.close()
        (OUT / 'arch-perm-results.json').write_text(json.dumps(RESULTS, indent=2) + '\n')
    vm2 = ArchVM(SERIAL_BOOT2)
    try:
        vm2.write_log('boot2 start (full VM reboot, same persistent data disk)')
        setup_root_ssh(vm2)
        install_usbguard(vm2)
        mount_persistent_data(vm2)
        ssh(vm2, 'systemctl enable --now usbguard.service usbguard-dbus.service; sleep 3; systemctl is-active usbguard usbguard-dbus')
        after_reboot = snapshot(vm2, 't9_after_full_vm_reboot')
        record(vm2, 't9_full_vm_reboot', {'probe_before_reboot': reboot_state.get('probe'), 'before_reboot': reboot_state.get('before_reboot'), 'after_full_vm_reboot': after_reboot})
        vm2.write_log('ARCH PERMANENT POLICY AUDIT COMPLETE')
        ssh(vm2, 'sync; poweroff -f', check=False, timeout=30)
        time.sleep(2)
    except Exception as exc:
        vm2.write_log('ERROR boot2', traceback.format_exc())
        RESULTS['error_boot2'] = repr(exc)
    finally:
        vm2.close(poweroff=True)
        (OUT / 'arch-perm-results.json').write_text(json.dumps(RESULTS, indent=2) + '\n')
        (WORK / 'arch-perm-results.json').write_text(json.dumps(RESULTS, indent=2) + '\n')

if __name__ == '__main__':
    main()
