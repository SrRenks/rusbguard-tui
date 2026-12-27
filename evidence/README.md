# Validation and benchmark evidence

This directory contains curated evidence for `rusbguard-tui` 0.2.0. It records
measured results and reproducible harnesses without host-specific environment
details.

## Layout

- `benchmarks/`: read-only Rust-versus-Go startup, memory, CPU and size
  measurements, sample JSON, artifact metadata and cold/warm startup notes.
- `release/`: final validation log, package validation summary, host install
  verification, read-only live probe and terminal-session evidence.
- `vm/alpine/`: disposable Alpine 3.23 harness for privacy, Polkit interactive
  allow/block/cancel, signals, reconnect, timeout hold, daemon loss and reject
  handling.
- `vm/arch/`: disposable Arch Linux harness for real systemd-logind local tty
  sessions and default Polkit policy.
- `vm/permanent/`: disposable Arch harness and probe for the permanent
  `applyDevicePolicy` audit.
- `vm/results/`: redacted result JSON and retained logs from the Alpine and
  Arch VM runs.
- `permanent-policy-audit/`: structured results, upstream USBGuard 1.1.4
  excerpts and source metadata supporting
  [`docs/permanent-policy-audit.md`](../docs/permanent-policy-audit.md).

## What is measured versus synthetic

- Benchmark values are measured on the host environment recorded in
  `benchmarks/`; limitations are stated in
  [`docs/benchmarks.md`](../docs/benchmarks.md).
- VM results use disposable QEMU virtual USB devices, not real hardware.
  Redacted result JSON files contain synthetic identifiers such as
  `SYNTHETIC:0001`, `SYNTHETIC-QEMU-*` serials/hashes and placeholder
  `<test-password>`.
- The Alpine VM uses a documented test-only Polkit rule because Alpine live has
  no logind session. The Arch VM harnesses use default logind and Polkit policy.
- Host read-only probe evidence redacts host device names and identifiers.

## Sanitization and reproduction

- Workspace paths use `/workspace`; the maintainer hostname uses `review-host`;
  disposable guest passwords use `<test-password>`; temporary guest public SSH
  keys use `<temporary-guest-key-redacted>`. Harness scripts contain the same
  placeholders. Set `USBGUARD_WORKSPACE` to the directory containing the
  `usbguard-tui-rs` checkout and replace `<test-password>` with a
  disposable-guest-only value before rerunning. Never use real credentials,
  host keys or Polkit rules on a real machine.
- Guest ISOs, temporary SSH keys, share directories and generated VM files are
  not committed. See [`vm/README.md`](vm/README.md) for harness setup.
- No production API tokens, private keys, real-account passwords or real host
  USB serials/hashes are present. Historical pre-sanitization repository
  history is not included in the public Git history.
- `packaging/` is export-ignored from the deterministic source archive
  (`.gitattributes`) because the PKGBUILD records the archive checksum.
  Documentation, evidence and TODO are reproducible inputs to the archive.
- The benchmark script accepts `RUSBGUARD_BENCH_DIR`, `RUSBGUARD_RUST_BIN` and
  `RUSBGUARD_GO_BIN` overrides.
