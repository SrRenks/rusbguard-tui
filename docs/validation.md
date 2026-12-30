---
title: "Validation"
description: "Automated checks, validation evidence and unverified scenarios"
status: "Published"
owner: "SrRenks"
last_updated: "2026-12-29"
review_cycle: "quarterly"
audience: "reviewers, operators"
tags: ["validation", "testing"]
---
<!-- type: reference -->

# Validation

This page lists the automated checks, retained evidence and remaining
validation limits for `rusbguard-tui`. Raw logs and VM harnesses are under
[evidence](evidence/index.md).

## Automated checks

Run with Rust/Cargo 1.89.0:

```sh
$ cargo fmt --check
$ cargo clippy --all-targets --locked --offline -- -D warnings
$ cargo test --locked --offline --all-targets
$ cargo test --locked --offline --doc
$ cargo build --release --locked
$ cargo build --release --locked --target x86_64-unknown-linux-musl
$ cargo metadata --locked --offline
$ git diff --check
```

Current suite: 282 executing tests plus 3 ignored PTY helper entry points.

| Area | Count | Coverage |
| --- | --- | --- |
| Library unit tests | 245 | Domain, placement, topology, engine, worker, UI state, search, filters, responsive layout including compact mode and resize reflow, privacy, theme and semantic color roles, diagnostics, TTY agent, CLI version parsing, warning modal, pending-operation quit flow, structured Help and device animation |
| Binary unit tests | 5 | CLI flags and terminal behavior |
| Capability-boundary tests | 2 | UI and terminal isolation from mutation capabilities |
| Private-bus D-Bus contract tests | 8 | Proxy contract, signals, rejection and removal behavior |
| PTY tests | 10 | Terminal restoration across exit, errors, resize, panic, signals and suspend/resume redraw |
| Compile-fail doctests | 12 | Privacy and guard token boundaries |

The D-Bus contract tests start their own `dbus-daemon` and do not use the host
bus. PTY tests require `/dev/ptmx`. `.github/workflows/ci.yml` runs formatting,
Clippy, tests, doctests and a release build on Rust 1.89.0.

## Host and terminal validation

Read-only host checks and the installed-package verification from the 0.2.0
release are retained under [evidence](evidence/index.md):

- Read-only `--probe` returned 16 devices and 16 rules with zero reject
  candidates, failed probes or unparseable rules; no USB mutation was requested.
- Host package checks covered `pacman -Qkk`, file hashes, non-root
  `--version`/`--help`/`--probe` and PTY start/quit with termios restoration.
- The installed binary was captured in a live active user session on 2026-12-27:
  Devices tree showed 16 nodes, including the connected USB2.0 Hub with
  downstream keyboard, receiver and billboard devices, and the USB3.0 Hub.
- Unit tests cover fake `pkttyagent` registration, early exit and timeout
  cleanup, USBGuard CLI version parsing, warning command gating and Shift+A/B
  zero-mutation behavior, exact-process subject arguments and new-device
  animation expiry. PTY tests cover terminal suspend and resume with
  full-screen redraw. Placement tests cover internal, external, hub/dock
  inheritance, missing ports and conflicting evidence; UI tests cover placement
  column/details and search filtering on every tab with privacy masking.
  Events navigation order, filtered tree keys, clearing search selection and
  external-first device ordering are covered by UI tests. Responsive layout
  tests cover landscape side split, vertical bottom Inspector and table-only.
  Filter modal, sort, column preset and recent-event inspector tests are in
  `src/ui/tests_filters.rs`.

## Disposable VM validation

The 0.2.0 validation evidence includes disposable QEMU runs:

- Alpine 3.23 with USBGuard 1.1.4-r1 passed seven scenarios: privacy and
  missing-agent denial, `pkttyagent` allow/block and cancellation, signal
  recovery and reconnect, timeout hold, daemon loss during mutation and reject
  rule handling. A documented test-only Polkit rule was used because Alpine live
  has no logind session.
- A prior Arch Linux run covered local tty systemd-logind sessions and default
  Polkit policy without a test rule.
- The permanent device policy audit used a disposable Arch VM with persistent
  `/etc/usbguard` and default logind/Polkit policy. Its structured results and
  upstream excerpts are in
  [evidence/permanent-policy-audit](evidence/permanent-policy-audit/).

## Package validation

Package builds use `packaging/PKGBUILD` with the full test suite in `check()`.
The deterministic archive is regenerated with fixed mtime, ustar normalization
and `gzip -n`; two generations must match and the checksum must match
`sha256sums`. Isolated pacman install, hash checks and removal are performed
with `unshare -r`. See [packaging](packaging.md).

## Unverified scenarios

- Physical TTY logind/Polkit prompts; PTY coverage passes.
- Default `--auth-agent auto` fallback with a real Polkit prompt on a physical
  TTY or disposable Arch VM; unit and PTY tests cover the agent lifecycle and
  terminal transition.
- Real host SSH PTY sessions; PTY tests cover terminal restoration and SSH
  environment diagnostics.
- Host default-policy Polkit mutation prompts; disposable VMs cover the prompt,
  cancellation, missing-agent and denial paths.
- Real hardware docks and large topology trees; topology tests cover nested,
  composite, missing-ancestor, mismatched-sysfs, narrow-terminal and
  unplaced-device cases.
- Graphical Polkit agents, aarch64, future USBGuard versions and
  hardware-rate signal floods.
- Running the manual permanent-policy warning against a real USBGuard CLI
  version other than 1.1.4; command hiding is covered with fixture versions.
- Live placement classification on real dock/hub hardware; unit and UI tests
  cover the documented evidence rules, including unknown fallback.
- Live Rust-versus-Go backend and mutation benchmarks; see
  [benchmarks](benchmarks.md).

---

## See also

- [Validation checklist](validation-checklist.md)
- [Packaging and release](packaging.md)
- [Security model](security.md)
- [Benchmarks](benchmarks.md)

---

[← Back to docs index](index.md)
