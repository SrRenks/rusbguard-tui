---
title: "Release notes for rusbguard-tui v0.2.0"
description: "Initial public release notes for the rusbguard-tui 0.2.0 terminal interface"
status: "Reference"
owner: "SrRenks"
last_updated: "2026-12-27"
review_cycle: "quarterly"
audience: "users, packagers, reviewers"
tags: ["release", "notes"]
---
<!-- type: reference -->

# Release notes for rusbguard-tui v0.2.0

`rusbguard-tui` 0.2.0 is the first public release of the Rust terminal
interface for inspecting and managing USBGuard devices over D-Bus. It runs as
a normal non-root user and requires the USBGuard D-Bus service and Polkit for
authorized changes.

## What is included

- Guarded temporary allow and block actions with explicit default-Cancel
  confirmation, fresh preflight reads, reconciliation and an outcome-unknown
  hold that requires acknowledgement before further mutations.
- Provenance-restricted removal of rules added in the current session. Existing
  daemon rules remain unremovable because their provenance is unknown.
- Five tabs: Devices, Events, Rules, Diagnostics and Topology.
- Device details for manufacturer, product, VID:PID, class, speed, interfaces
  and drivers, parent hub, port path, kernel authorization, runtime power and
  USBGuard evaluation fields. Read-only sysfs metadata is validated by port
  path and VID:PID and never grants authorization.
- An interactive USB topology view with an expandable tree for shallow layouts
  and a compact path table for deep or narrow terminals. Missing ancestors and
  devices without a valid port stay visible. Hub actions warn about affected
  downstream devices and never act recursively.
- Privacy defaults that mask serials, device hashes, parent hashes and raw rule
  text until the user presses `v`; reveal resets on tab change.
- Terminal-native semantic colors with `NO_COLOR`, ANSI16/256/truecolor
  detection, `RUSBGUARD_TUI_COLOR` and `--color` overrides. Focus and status
  remain readable without color.
- Keyboard focus navigation in dialogs with arrow keys, Tab and Shift+Tab,
  scrollable help, explicit small-terminal states and a non-color focus marker.
- Polkit, TTY, SSH and tmux diagnostics that report environment facts and
  `pkttyagent` availability without starting or managing agents.
- Event-driven terminal redraws with a one-second refresh for clock-bearing
  views. Same-host median idle CPU measured 0.996% before and 0.0% after on the
  default tab, with 0.199% on Diagnostics.
- A minimal GitHub Actions workflow for Rust 1.89 formatting, Clippy, tests,
  doctests and a release build. It has not yet run on GitHub.

Permanent device allow and block remain disabled. USBGuard 1.1.4
`applyDevicePolicy(permanent=true)` upserts existing rules, can leave in-memory
policy changes after a save failure, has timeout and delayed-authorization
ambiguity and exposes no provenance or removal path. The UI, help and
documentation explain this restriction; see
[permanent device policy audit](permanent-policy-audit.md).

## Installation

Arch Linux users can build the package from the deterministic release source
archive using `packaging/PKGBUILD`, or install the binary from source:

```sh
cargo build --release --locked
sudo install -Dm0755 target/release/rusbguard-tui /usr/local/bin/rusbguard-tui
```

Run as the desktop user, not with `sudo`. A read-only diagnostic is
`rusbguard-tui --probe`. Verify the release archive SHA-256 against the value
in `packaging/PKGBUILD` before building; see [packaging](packaging.md).

## Validation summary

- Rust/Cargo 1.89.0: 216 executing tests passed (182 library, 3 binary, 2
  capability-boundary, 8 private-bus, 9 PTY and 12 compile-fail doctests; 2
  ignored PTY helper entry points), plus formatting, Clippy with warnings
  denied, doctests and GNU/static musl release builds.
- Storage and packaging: deterministic source archive, `makepkg --cleanbuild`
  with the full test suite in `check()`, isolated pacman install, upgrade and
  removal, and final package checksum verification.
- Disposable Alpine 3.23 VM with USBGuard 1.1.4-r1 and virtual USB devices:
  privacy and missing-agent denial, `pkttyagent` allow and block, cancellation,
  signal recovery, reconnect, timeout hold, daemon loss during a mutation and
  reject-rule handling passed with the documented test-only Polkit rule.
- The host-installed package passed `pacman -Qkk`, matching hashes, non-root
  `--version`/`--help`/`--probe` and PTY smoke checks. The read-only host probe
  returned 16 devices and 16 rules with zero reject candidates or parse errors;
  no host USB authorization mutation was requested.
- Detailed evidence and limits are in [validation](validation.md) and
  [`evidence/`](../evidence/README.md).

## Known limitations

- Permanent device actions remain disabled; no interface-level authorization
  action exists, and non-USB dock functions are not modeled as USB devices.
- Physical TTY, real host SSH PTY sessions, host default-policy Polkit mutation
  prompts, the Arch VM suite during final preparation, real hardware docks and
  large real-device topology trees were not validated in final preparation.
- The Alpine VM used a test-only Polkit rule because Alpine live has no logind
  session. Prior Arch Linux VM validation used default logind and Polkit policy;
  it was not re-run during final preparation.
- Graphical desktop Polkit agent behavior, aarch64 packaging and future
  USBGuard versions remain unvalidated.
- The Go comparison uses a zero-device CLI stub for UI overhead only; live
  Rust-versus-Go backend and mutation benchmarks were not measured.
- The GitHub Actions workflow has not run on GitHub yet.

## Evidence and license

Validation logs, redacted result JSON, benchmark samples and reproducible VM
harnesses are under `evidence/`. Publication sanitization replaced host paths,
hostnames, test password, temporary public guest keys, synthetic device
identifiers/serials/hashes and live-host peripheral rows with documented
placeholders or redaction markers. See
[`evidence/README.md`](../evidence/README.md) for details and rerun
requirements.

License: MIT. See [`LICENSE`](../LICENSE).
