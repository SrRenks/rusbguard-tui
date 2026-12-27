# Benchmarks

The benchmark evidence compares `rusbguard-tui` with the sibling Go
implementation `anotherhadi/usbguard-tui` at commit `80cf106` using read-only
process startup, PTY terminal lifecycle, `/proc` accounting and temporary PATH
fixtures. No USBGuard, Polkit, D-Bus or systemd configuration is changed.
Scripts and raw samples are in [`evidence/benchmarks/`](../evidence/benchmarks/).

## Environment and builds

- Host: Arch Linux, kernel 7.3.11-arch1-2, AMD Ryzen 7 250, 16 logical CPUs,
  load average about 2.0.
- Rust: `cargo build --release --locked --offline`, Rust/Cargo 1.89.0, binary
  5,634,096 bytes, 7 direct Cargo dependencies (130 locked packages), linked to
  libc/libm/libgcc/loader.
- Go: `go build -trimpath` from `anotherhadi/usbguard-tui` commit `80cf106`,
  Go 1.27.5, binary 13,518,540 bytes, not stripped. The upstream goreleaser
  configuration adds `-s -w`; this comparison records the raw default build.
  Go module downloads used a temporary module cache during measurement.

## Measured results

Process startup, 20 runs each:

| Command | Rust median / p95 | Go median / p95 |
| --- | --- | --- |
| `--version` (warm) | 1.248 / 1.450 ms | 3.313 / 3.376 ms |
| `--help` (warm) | 1.236 / 1.358 ms | 3.351 / 7.366 ms |
| `--version` after executable page-cache eviction (5 runs) | 3.171 / 5.324 ms | 3.305 / 6.802 ms |

PTY 100x30 terminal runs, 5 runs each:

| Metric | Rust on real system bus | Go, real CLI path | Go, zero-device CLI stub |
| --- | --- | --- | --- |
| First frame median / p95 | 11.914 / 12.086 ms | exits before TUI | 42.043 / 42.166 ms |
| Idle RSS median | 7,144 KiB | n/a | 22,816 KiB |
| Peak VmHWM median | 7,232 KiB | n/a | 23,316 KiB |
| Idle CPU median | 0.995% | n/a | 0.997% |
| Interaction CPU median | 1.665% | n/a | 1.998% |
| Terminal restored after quit | 5/5 | n/a | 5/5 |

The Go implementation shells out to the `usbguard` CLI. On this host it exited
before drawing with `usbguard-tui: ERROR: IPC connect: service=usbguard: No such
file or directory` in all five runs (about 22 ms, exit code 1). The
zero-device result uses a temporary PATH `usbguard` stub and measures only UI
overhead; it is not a full-feature, live-data or authorization comparison.

## Idle-redraw improvement

An earlier terminal loop redrew at 10 Hz regardless of changes. The current
loop redraws on input, resize, worker events or timeout expiry, with a
one-second cadence only for clock-bearing views (Offer/Hold/Outcome-with-hold
modals and Diagnostics). Same-host medians over 5 runs x 5 seconds on a 100x30
PTY:

| Metric | Before | After |
| --- | --- | --- |
| Idle CPU on Devices | 0.996% median, 1.194% p95 | 0.0% median, 0.199% p95 |
| Idle CPU on Diagnostics (1 s age refresh) | not separately measured | 0.199% median |
| First frame | 2.264 ms | 2.187 ms |

Both runs exited 0 and restored termios. No idle output bytes were emitted
after the initial frame. The event poll remains 100 ms and timeout expiry stays
prompt.

## Interpretation and limits

- Measurements are single-host indicatives over small samples, not guarantees.
- Cold measurements evict only executable file pages with `posix_fadvise`;
  dropping system caches would require host changes and was not performed.
- Process timings include Python PTY harness and spawn overhead.
- Rust's first frame is produced before a backend read completes; the live
  read-only D-Bus probe succeeded separately. Successful Rust mutation latency,
  device-count scaling and a fair Rust-versus-Go live backend benchmark were
  not measured. Go requires its CLI/root environment, while Rust uses non-root
  D-Bus reads; no host configuration was changed to force equivalence.
- The committed PTY benchmark script accepts `RUSBGUARD_BENCH_DIR`,
  `RUSBGUARD_RUST_BIN` and `RUSBGUARD_GO_BIN` overrides; see
  [`evidence/benchmarks/benchmark.py`](../evidence/benchmarks/benchmark.py).
