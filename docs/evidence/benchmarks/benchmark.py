#!/usr/bin/env python3
"""Read-only TUI startup/idle benchmarks for rusbguard-tui and Go usbguard-tui.

Only process startup, PTY terminal lifecycle, /proc accounting and temporary
PATH fixtures are used. No USBGuard/Polkit/systemd configuration is changed.
"""
from __future__ import annotations

import fcntl
import json
import math
import os
import pty
import select
import shutil
import statistics
import subprocess
import sys
import termios
import time
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
BENCH = Path(os.environ.get("RUSBGUARD_BENCH_DIR", str(REPO / "target" / "review-bench")))
RUST = Path(
    os.environ.get("RUSBGUARD_RUST_BIN", str(REPO / "target" / "release" / "rusbguard-tui"))
)
GO = Path(
    os.environ.get("RUSBGUARD_GO_BIN", str(BENCH / "bin" / "usbguard-tui-go"))
)
CLK = os.sysconf("SC_CLK_TCK")


def p95(values):
    ordered = sorted(values)
    if not ordered:
        return None
    index = min(len(ordered) - 1, math.ceil(0.95 * len(ordered)) - 1)
    return ordered[index]


def timed_cli(cmd, env, runs=20):
    times = []
    codes = []
    for _ in range(runs):
        start = time.perf_counter()
        result = subprocess.run(cmd, env=env, stdout=subprocess.DEVNULL,
                                stderr=subprocess.DEVNULL, timeout=5)
        times.append((time.perf_counter() - start) * 1000.0)
        codes.append(result.returncode)
    return {
        "runs": runs,
        "median_ms": round(statistics.median(times), 3),
        "p95_ms": round(p95(times), 3),
        "min_ms": round(min(times), 3),
        "max_ms": round(max(times), 3),
        "exit_codes": sorted(set(codes)),
    }


def proc_rss_kb(pid):
    try:
        text = Path(f"/proc/{pid}/status").read_text()
    except OSError:
        return None, None
    values = {}
    for line in text.splitlines():
        if line.startswith(("VmRSS:", "VmHWM:")):
            key, value = line.split(":", 1)
            values[key] = int(value.strip().split()[0])
    return values.get("VmRSS"), values.get("VmHWM")


def proc_ticks(pid):
    try:
        fields = Path(f"/proc/{pid}/stat").read_text().split()
        return int(fields[13]) + int(fields[14])
    except (OSError, IndexError, ValueError):
        return None


def drain(master):
    data = bytearray()
    while True:
        ready, _, _ = select.select([master], [], [], 0.0)
        if not ready:
            return bytes(data)
        try:
            chunk = os.read(master, 65536)
        except OSError:
            return bytes(data)
        if not chunk:
            return bytes(data)
        data.extend(chunk)


def run_pty_tui(binary, args, env, keys, idle_seconds=5.0, interaction_seconds=2.0):
    master, slave = pty.openpty()
    fcntl.ioctl(slave, termios.TIOCSWINSZ, b"\x22\x00\x64\x00\x00\x00\x00\x00")
    try:
        original = termios.tcgetattr(slave)
    except termios.error:
        original = None
    start = time.perf_counter()
    proc = subprocess.Popen(
        [str(binary), *args],
        stdin=slave, stdout=slave, stderr=slave,
        preexec_fn=lambda: (os.setsid(), fcntl.ioctl(0, termios.TIOCSCTTY, 0)),
        env=env, cwd="/tmp",
    )
    os.set_blocking(master, False)
    first_byte_ms = None
    alt_screen_ms = None
    marker_ms = None
    output = bytearray()
    deadline = time.monotonic() + 6.0
    exited_early = False
    while time.monotonic() < deadline:
        chunk = drain(master)
        if chunk:
            output.extend(chunk)
            elapsed = (time.perf_counter() - start) * 1000.0
            if first_byte_ms is None:
                first_byte_ms = elapsed
            if alt_screen_ms is None and b"\x1b[?1049h" in output:
                alt_screen_ms = elapsed
            if marker_ms is None and (b"USBGuard TUI" in output or b"usbguard" in output.lower()):
                marker_ms = elapsed
            if alt_screen_ms is not None:
                break
        if proc.poll() is not None:
            exited_early = True
            break
        time.sleep(0.01)
    if exited_early:
        rest = drain(master)
        output.extend(rest)
        rss, hwm = proc_rss_kb(proc.pid)
        try:
            os.close(master)
            os.close(slave)
        except OSError:
            pass
        return {
            "exited_early": True,
            "exit_code": proc.returncode,
            "first_byte_ms": round(first_byte_ms, 3) if first_byte_ms is not None else None,
            "alt_screen_ms": round(alt_screen_ms, 3) if alt_screen_ms is not None else None,
            "marker_ms": round(marker_ms, 3) if marker_ms is not None else None,
            "captured_bytes": len(output),
            "head": bytes(output[:400]).decode("utf-8", "replace"),
        }
    time.sleep(1.0)
    drain(master)
    rss_start, hwm_start = proc_rss_kb(proc.pid)
    ticks_start = proc_ticks(proc.pid)
    idle_begin = time.perf_counter()
    while time.perf_counter() - idle_begin < idle_seconds:
        drain(master)
        time.sleep(0.05)
    idle_elapsed = time.perf_counter() - idle_begin
    ticks_idle_end = proc_ticks(proc.pid)
    rss_idle, hwm_idle = proc_rss_kb(proc.pid)
    idle_cpu = None
    if ticks_start is not None and ticks_idle_end is not None and idle_elapsed > 0:
        idle_cpu = (ticks_idle_end - ticks_start) / CLK / idle_elapsed * 100.0
    inter_ticks_start = proc_ticks(proc.pid)
    inter_begin = time.perf_counter()
    for key in keys:
        try:
            os.write(master, key)
        except OSError:
            break
        time.sleep(0.15)
        drain(master)
    while time.perf_counter() - inter_begin < interaction_seconds:
        drain(master)
        time.sleep(0.05)
    inter_elapsed = time.perf_counter() - inter_begin
    inter_ticks_end = proc_ticks(proc.pid)
    inter_cpu = None
    if inter_ticks_start is not None and inter_ticks_end is not None and inter_elapsed > 0:
        inter_cpu = (inter_ticks_end - inter_ticks_start) / CLK / inter_elapsed * 100.0
    rss_end, hwm_end = proc_rss_kb(proc.pid)
    try:
        os.write(master, b"q")
    except OSError:
        pass
    try:
        proc.wait(timeout=3)
    except subprocess.TimeoutExpired:
        try:
            os.write(master, b"\x03")
        except OSError:
            pass
        try:
            proc.wait(timeout=2)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait()
    try:
        exit_code = proc.returncode
    except Exception:
        exit_code = None
    restored = None
    if original is not None:
        try:
            restored = termios.tcgetattr(slave) == original
        except termios.error:
            restored = None
    try:
        os.close(master)
        os.close(slave)
    except OSError:
        pass
    return {
        "exited_early": False,
        "first_byte_ms": round(first_byte_ms, 3) if first_byte_ms is not None else None,
        "alt_screen_ms": round(alt_screen_ms, 3) if alt_screen_ms is not None else None,
        "marker_ms": round(marker_ms, 3) if marker_ms is not None else None,
        "rss_start_kb": rss_start,
        "rss_idle_kb": rss_idle,
        "rss_end_kb": rss_end,
        "vmhwm_kb": hwm_end,
        "idle_cpu_pct": round(idle_cpu, 3) if idle_cpu is not None else None,
        "idle_seconds": round(idle_elapsed, 3),
        "interaction_cpu_pct": round(inter_cpu, 3) if inter_cpu is not None else None,
        "interaction_seconds": round(inter_elapsed, 3),
        "exit_code": exit_code,
        "termios_restored": restored,
    }


def summarize_pty(runs):
    if any(run.get("exited_early") for run in runs):
        return {"samples": runs}
    keys = [
        "first_byte_ms", "alt_screen_ms", "marker_ms", "rss_idle_kb",
        "vmhwm_kb", "idle_cpu_pct", "interaction_cpu_pct",
    ]
    summary = {}
    for key in keys:
        values = [run[key] for run in runs if run.get(key) is not None]
        if values:
            summary[key] = {
                "median": round(statistics.median(values), 3),
                "p95": round(p95(values), 3),
                "min": round(min(values), 3),
                "max": round(max(values), 3),
            }
    return {
        "runs": len(runs),
        "exit_codes": sorted({run["exit_code"] for run in runs}),
        "termios_restored_all": all(run["termios_restored"] for run in runs),
        "summary": summary,
        "samples": runs,
    }


def main():
    stub_dir = BENCH / "stub"
    shutil.rmtree(stub_dir, ignore_errors=True)
    stub_dir.mkdir(parents=True)
    stub = stub_dir / "usbguard"
    stub.write_text(
        "#!/bin/sh\n"
        'case "$1" in\n'
        "  list-devices) exit 0;;\n"
        "  list-rules) exit 0;;\n"
        "  get-parameter) echo block; exit 0;;\n"
        "  *) exit 0;;\n"
        "esac\n"
    )
    stub.chmod(0o755)
    base_env = {
        "HOME": os.environ.get("HOME", "/tmp"),
        "USER": os.environ.get("USER", "user"),
        "LOGNAME": os.environ.get("LOGNAME", os.environ.get("USER", "user")),
        "PATH": os.environ.get("PATH", "/usr/bin:/bin"),
        "TERM": "xterm-256color",
        "LANG": os.environ.get("LANG", "C.UTF-8"),
    }
    rust_env = dict(base_env)
    go_stub_env = dict(base_env)
    go_stub_env["PATH"] = f"{stub_dir}:{base_env['PATH']}"
    results = {
        "environment": {
            "kernel": os.uname().release,
            "machine": os.uname().machine,
            "python": sys.version.split()[0],
            "cpu_model": next(
                (line.split(":", 1)[1].strip()
                 for line in Path("/proc/cpuinfo").read_text().splitlines()
                 if line.startswith("model name")), "unknown"),
            "nproc": os.cpu_count(),
            "loadavg": Path("/proc/loadavg").read_text().strip(),
        },
        "cli": {},
        "tui": {},
    }
    results["cli"]["rust_version"] = timed_cli([str(RUST), "--version"], rust_env)
    results["cli"]["rust_help"] = timed_cli([str(RUST), "--help"], rust_env)
    results["cli"]["go_version"] = timed_cli([str(GO), "--version"], base_env)
    results["cli"]["go_help"] = timed_cli([str(GO), "--help"], base_env)
    rust_runs = [
        run_pty_tui(
            RUST, [], rust_env,
            [b"5", b"\x1b[B", b"\x1b[A", b"r", b"\t", b"?", b"\x1b", b"1"],
            idle_seconds=3.0, interaction_seconds=1.0,
        )
        for _ in range(5)
    ]
    go_real_runs = [
        run_pty_tui(GO, [], base_env, [b"q"]) for _ in range(5)
    ]
    go_stub_runs = [
        run_pty_tui(
            GO, [], go_stub_env,
            [b"j", b"k", b"r", b"?", b"\x1b", b"\t"],
            idle_seconds=3.0, interaction_seconds=1.0,
        )
        for _ in range(5)
    ]
    results["tui"]["rust_real_system_bus"] = summarize_pty(rust_runs)
    results["tui"]["go_real_cli_path_no_stub"] = summarize_pty(go_real_runs)
    results["tui"]["go_zero_device_cli_stub"] = summarize_pty(go_stub_runs)
    print(json.dumps(results, indent=2))


if __name__ == "__main__":
    main()
