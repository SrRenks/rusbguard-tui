# rusbguard-tui

Terminal interface for USBGuard over D-Bus. It is built for Linux operators who
need to inspect USB devices, understand hub and dock connections, and make
explicit temporary authorization changes without running the application as
root.

Current version: `0.3.0`. License: MIT. Upstream:
<https://github.com/SrRenks/rusbguard-tui>.

## Stack

| Layer | Technology |
| --- | --- |
| Language | Rust 2024 edition, MSRV 1.89 |
| Terminal UI | ratatui and crossterm |
| Backend | zbus over the system D-Bus, USBGuard 1.1.4 |
| Authorization | Polkit through USBGuard D-Bus policy |
| Packaging | Arch Linux PKGBUILD, deterministic `git archive` source tarball |
| Validation | Rust unit, D-Bus contract, PTY and compile-fail tests |

## Quick start

| Action | Command |
| --- | --- |
| Build | `cargo build --release --locked` |
| Test | `cargo test --locked --offline --all-targets` |
| Lint | `cargo clippy --all-targets --locked --offline -- -D warnings` |
| Run | `target/release/rusbguard-tui` as a non-root user |
| Probe | `rusbguard-tui --probe` |

Install the binary from source or build the Arch package. See
[getting started](docs/getting-started.md) for installation, controls and Polkit
setup.

## What it does

- Opens on the Devices tab in tree view, showing root hubs, hubs, docks,
  composite devices, downstream ports and unplaced devices.
- Toggles the Devices view between tree and flat list with `t`; device details,
  privacy masking and allow/block actions work in both views.
- Lists USBGuard rules and events, with diagnostics for Polkit, TTY, SSH and
  tmux sessions.
- Uses guarded temporary allow and block operations with explicit confirmation,
  fresh preflight, reconciliation and an outcome-unknown hold.
- Keeps permanent device actions disabled and restricts rule removal to rules
  added in the current session.
- Masks serials, device hashes, parent hashes and raw rules by default; `v`
  reveals them for the active view only.
- Honors `NO_COLOR`, terminal color capabilities and `--color` overrides.

## Repository layout

```text
src/            Rust library and binary
tests/          D-Bus contract and capability-boundary tests
docs/           Project documentation, start at docs/index.md
docs/evidence/  Retained validation, benchmark and VM evidence
packaging/      Arch PKGBUILD
```

## Documentation

- [Documentation index](docs/index.md)
- [Getting started](docs/getting-started.md)
- [Architecture](docs/architecture.md)
- [Security model](docs/security.md)
- [Validation and evidence](docs/validation.md)
- [Packaging and release](docs/packaging.md)
- [Roadmap](docs/roadmap.md)
- [Changelog](CHANGELOG.md)

## Status

`rusbguard-tui` is a 0.x project. The D-Bus backend, guarded temporary actions,
Devices tree/list view, rule and event views, diagnostics, privacy masking and
packaging path are implemented and tested. Permanent device actions remain
disabled; see the
[permanent actions decision](docs/decisions/0002-permanent-device-actions-disabled.md).
Known validation gaps and deferred work are tracked in
[roadmap](docs/roadmap.md) and [validation](docs/validation.md).

## License

MIT. See [LICENSE](LICENSE).
