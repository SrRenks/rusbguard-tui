# Validation and evidence

This document summarizes the evidence available for `rusbguard-tui` 0.2.0 and
the limits of that evidence. Raw logs and harnesses are under
[`evidence/`](../evidence/), with provenance and reproduction notes in
[`evidence/README.md`](../evidence/README.md).

## Automated checks

Run under Rust/Cargo 1.89.0:

```sh
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked --all-targets
cargo test --locked --doc
cargo build --release --locked
cargo build --release --locked --target x86_64-unknown-linux-musl
cargo metadata --locked --offline
```

The suite executes 216 tests: 182 library unit tests, 3 binary unit tests, 2
capability-boundary tests, 8 private-bus D-Bus contract tests, 9 PTY tests and
12 compile-fail doctests, plus 2 ignored PTY helper entry points.

The tests cover domain parsing and guards, engine preflight and reconciliation,
worker delivery and signal bursts, UI state and keyboard navigation, privacy
masking/reveal, topology and metadata edge cases, themes and color modes,
session diagnostics, terminal restoration and compile-fail token privacy.
Private-bus tests start a private `dbus-daemon` and never use the host bus or
change host USBGuard policy.

The GitHub Actions workflow in `.github/workflows/ci.yml` runs formatting,
Clippy, tests/doctests and a release build on Rust 1.89.0 with D-Bus installed.
It has not run on GitHub yet; the same commands were run locally.

## Host and terminal checks

- A read-only `--probe` against the host system D-Bus succeeded with 16
  devices, 16 rules, implicit policy target `block`, zero reject candidates,
  zero failed reject probes and zero unparseable rules. No USB authorization
  mutation was requested.
- The installed host package `rusbguard-tui 0.2.0-1` passed `pacman -Qkk` with
  0 altered files, matching package/installed hashes, root:root ownership,
  non-root `--version`, `--help`, read-only `--probe` and a PTY start/quit smoke
  with termios restoration. Probe output before and after package installation
  was byte-identical and USBGuard services stayed active. Details are in
  [`evidence/release/host-install.log`](../evidence/release/host-install.log).
- PTY tests passed in `TERM=linux` with `NO_COLOR=1` and in a Wayland/truecolor
  like environment. Actual private-socket `tmux` 100x30 and `kitty` 0.51.1
  Wayland sessions rendered the TUI and exited cleanly on `q`; see
  [`evidence/release/terminal-scenarios.log`](../evidence/release/terminal-scenarios.log).
- The live host probe log in
  [`evidence/release/live-host-readonly.log`](../evidence/release/live-host-readonly.log)
  redacts host device names, identifiers and rendered rows.

## Disposable VM validation

The Alpine 3.23 QEMU TCG run used USBGuard 1.1.4-r1, D-Bus 1.16.6, Polkit,
virtual QEMU USB keyboard/mouse devices and non-root `tester`. The guest uses a
documented test-only Polkit rule because Alpine live has no logind session.
All seven scenarios passed:

- basic privacy masking/reveal, default Cancel, missing-agent permission denial
- interactive `pkttyagent` allow and block success, then user cancellation
- signal delivery and reconnect
- timeout after dispatch, outcome-unknown hold, reconciliation and acknowledgement
- daemon loss during a mutation, hold after restart and acknowledgement
- reject candidate gating, masked/revealed rule text and unknown-provenance
  removal refusal

The harness is in [`evidence/vm/alpine/`](../evidence/vm/alpine/) and redacted
result JSON files plus the run log are under
[`evidence/vm/results/alpine/`](../evidence/vm/results/alpine/).

A prior disposable Arch Linux VM run covered real systemd-logind local tty
sessions, default Polkit policy and default USBGuard services without a test
Polkit rule. Its harness and retained result files are under
[`evidence/vm/arch/`](../evidence/vm/arch/) and
[`evidence/vm/results/arch/`](../evidence/vm/results/arch/). That suite was not
re-run during final repository preparation.

The permanent device policy audit used a disposable Arch VM with a persistent
`/etc/usbguard` disk and default logind/Polkit policy. Structured results,
upstream source excerpts and the harness are under
[`evidence/permanent-policy-audit/`](../evidence/permanent-policy-audit/) and
[`evidence/vm/permanent/`](../evidence/vm/permanent/); findings are in
[permanent policy audit](permanent-policy-audit.md).

## Package and archive verification

- `makepkg --cleanbuild` built `rusbguard-tui 0.2.0-1` from the deterministic
  source archive with the full test suite in `check()`.
- An isolated `unshare -r` pacman root validated install, file modes and
  metadata, upgrade to a test `0.2.0-2` package, non-root extracted-binary
  smoke checks and removal (`REMOVED_CLEAN`, `QUERY_NOT_FOUND`). Host runtime
  dependencies were assumed in the empty root and hooks were disabled for that
  isolated check.
- The owner-authorized host reinstall used `pkexec /usr/bin/pacman -U` with the
  locally built package. Installed files matched package contents and
  `pacman -Qkk` reported 0 altered files.
- The deterministic archive is generated with fixed mtime, ustar normalization
  and `gzip -n`, and verified against `packaging/PKGBUILD` with
  `makepkg --verifysource`. See [packaging](packaging.md).

## Unverified scenarios and limits

- Physical TTY logind/Polkit prompts were not executed because the active host
  session occupied the graphical VT and switching virtual terminals would
  disrupt it. PTY `TERM=linux` coverage passed.
- Actual host SSH terminal sessions were not validated. Host `sshd` accepts
  publickey only and no authorized test key was available; an isolated
  non-root `sshd` could not allocate a PTY because it could not change
  `/dev/pts/0` ownership. PTY tests cover terminal I/O and SSH environment
  diagnostics in a simulated environment.
- Host default-policy Polkit mutation success, cancellation and missing-agent
  flows were exercised in disposable VMs, not on the host; no host USB
  authorization mutation was requested.
- Real hardware docks, large real-device topology trees, aarch64 packaging,
  future USBGuard versions, graphical-session Polkit agents and hardware-rate
  signal floods under real USBGuard load were not validated. Topology tests are
  synthetic and cover nested/deep/wide graphs, composite devices, incomplete or
  mismatched sysfs, narrow 60x16 widths and hub-action scope warnings.
- The GitHub Actions workflow has not executed on GitHub.
- Comparative live Rust-versus-Go backend, mutation-latency and device-scale
  benchmarks were not measured; see [benchmarks](benchmarks.md).

## Reproduction notes

Retained VM harnesses use `/workspace` for the workspace root and
`<test-password>` for the disposable guest password. Replace both before
rerunning; never use a real password or host key. Synthetic QEMU identifiers,
serials and hashes in retained evidence use `SYNTHETIC:0001` and
`SYNTHETIC-QEMU-*` markers. Set `USBGUARD_WORKSPACE` to the directory
containing the `usbguard-tui-rs` checkout. Harness share directories, guest
ISOs and temporary keys are not committed; see
[`evidence/vm/README.md`](../evidence/vm/README.md).
