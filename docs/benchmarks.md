---
title: "Benchmarks"
description: "Startup, memory, CPU and size measurements for rusbguard-tui"
status: "Published"
owner: "SrRenks"
last_updated: "2026-12-28"
review_cycle: "quarterly"
audience: "reviewers"
tags: ["benchmarks", "performance"]
---
<!-- type: reference -->

# Benchmarks

The retained benchmark compares `rusbguard-tui` with the Go implementation
`anotherhadi/usbguard-tui` at commit `80cf106` using read-only process startup,
PTY lifecycle, `/proc` accounting and temporary PATH fixtures. Scripts and raw
samples are in [evidence/benchmarks](evidence/benchmarks/). Measurements
were recorded on the 0.2.0 build; the Devices view change in 0.3.0 uses the same
event loop and redraw policy.

## Environment

| Item | Value |
| --- | --- |
| Host | Arch Linux, kernel 7.3.11-arch1-2 |
| CPU | AMD Ryzen 7 250, 16 logical CPUs |
| Rust build | Rust/Cargo 1.89.0, release, 7 direct dependencies, 130 locked packages |
| Rust binary | 5,634,096 bytes |
| Go build | Go 1.27.5, `-trimpath`, 13,518,540 bytes |

## Results

Process startup, 20 runs each:

| Command | Rust median / p95 | Go median / p95 |
| --- | --- | --- |
| `--version` warm | 1.248 / 1.450 ms | 3.313 / 3.376 ms |
| `--help` warm | 1.236 / 1.358 ms | 3.351 / 7.366 ms |
| `--version` cold | 3.171 / 5.324 ms | 3.305 / 6.802 ms |

PTY 100x30 runs, 5 runs each:

| Metric | Rust on real system bus | Go with zero-device CLI stub |
| --- | --- | --- |
| First frame median / p95 | 11.914 / 12.086 ms | 42.043 / 42.166 ms |
| Idle RSS median | 7,144 KiB | 22,816 KiB |
| Peak VmHWM median | 7,232 KiB | 23,316 KiB |
| Idle CPU median | 0.995% | 0.997% |
| Terminal restored after quit | 5/5 | 5/5 |

The Go implementation shells out to the `usbguard` CLI and exited before
drawing on this host with a non-root IPC permission error. The zero-device
result uses a temporary PATH stub and measures UI overhead only; it is not a
feature or live-data comparison.

The idle-redraw change tied terminal redraws to input, resize, worker events or
clock-bearing views instead of a fixed 10 Hz loop. Same-host medians over 5
runs x 5 seconds on a 100x30 PTY changed from 0.996% to 0.0% median idle CPU on
the default tab and 0.199% on Diagnostics.

## Limits and reproduction

- Values are single-host indicatives with small samples, not guarantees.
- Cold runs evict executable pages with `posix_fadvise`; system caches were not
  dropped.
- Process timings include Python PTY and spawn overhead.
- Live Rust-versus-Go backend, device-count scaling and mutation latency were
  not measured.
- `docs/evidence/benchmarks/benchmark.py` accepts `RUSBGUARD_BENCH_DIR`,
  `RUSBGUARD_RUST_BIN` and `RUSBGUARD_GO_BIN` overrides.

---

## See also

- [Validation](validation.md)
- [Architecture](architecture.md)

---

[← Back to docs index](index.md)
