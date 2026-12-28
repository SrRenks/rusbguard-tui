#!/usr/bin/env python3
import os
import pwd
import subprocess
import time
import traceback
from pathlib import Path

user = pwd.getpwuid(os.geteuid()).pw_name
base = Path(f'/run/rusbguard/{user}')
base.mkdir(parents=True, exist_ok=True)
(base / 'ready').write_text(f'{user} {os.getpid()}\n')
log = base / 'agent.log'
def log_line(text):
    with log.open('a') as handle:
        handle.write(f'{time.time():.3f} {text}\n')
while True:
    cmd_file = base / 'cmd'
    if cmd_file.exists():
        try:
            command = cmd_file.read_text().strip()
        except OSError:
            time.sleep(0.1)
            continue
        try:
            cmd_file.unlink()
        except OSError:
            continue
        if command:
            try:
                log_line(f'start len={len(command)} first={command[:80]!r}')
                result = subprocess.run(['/bin/bash', '-c', command], capture_output=True, text=True, env={**os.environ, 'RUSBGUARD_SESSION_AGENT': '1'})
                log_line(f'finish rc={result.returncode} out={len(result.stdout or "")} err={len(result.stderr or "")}')
                tmp_out = base / 'out.tmp'
                tmp_rc = base / 'rc.tmp'
                tmp_out.write_text((result.stdout or '') + (result.stderr or ''))
                tmp_rc.write_text(str(result.returncode))
                tmp_out.replace(base / 'out')
                tmp_rc.replace(base / 'rc')
            except Exception:
                log_line('exception ' + traceback.format_exc())
        else:
            log_line('empty command')
    time.sleep(0.15)
