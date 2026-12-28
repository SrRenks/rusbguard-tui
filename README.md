# rusbguard-tui

Terminal interface for USBGuard over D-Bus, for Linux operators who inspect USB
devices, understand hub and dock topology, and make explicit temporary
authorization changes without running the client as root.

**Documentation:** start at [docs/index.md](docs/index.md). New users should
read [getting started](docs/getting-started.md); design and security boundaries
are in [architecture](docs/architecture.md) and [security model](docs/security.md).

Current version: `0.3.0`. License: MIT. Upstream:
<https://github.com/SrRenks/rusbguard-tui>.

## Overview

`rusbguard-tui` is a non-root D-Bus client for USBGuard 1.1.4. USBGuard remains
responsible for policy rules, rule matching, device authorization and
persistence. The client provides a terminal interface, read-only sysfs metadata
and topology enrichment, and guarded temporary allow and block operations.

The Devices tab opens in tree view. Root hubs, hubs, docks, composite devices
and downstream devices appear with tree connectors in the standard Devices
table. Press `t` to switch to the flat device list or back to the tree.

All mutations require an opaque offer, fresh preflight, explicit confirmation
with Cancel focused first, one backend call without automatic retry, and fresh
reconciliation. Ambiguous outcomes enter a hold that blocks further mutations
until acknowledged.

## Features

### Devices and topology

- Tree view enabled by default for root hubs, hubs, docks, composite devices,
  downstream ports and unplaced devices.
- Original Devices table columns kept in both views: `ID`, `Status`, `VID:PID`,
  `Device`, `Port`, `Reject`, with target status colors and reject notes.
- Flat list toggle with `t`; selection maps by USBGuard device ID when possible.
- Tree controls: `Left` and `Right` fold or navigate, `Space` toggles a fold.
- Device details for manufacturer, product, VID:PID, class, speed, interfaces
  and drivers, parent hub, port path, kernel authorization, runtime power and
  USBGuard evaluation fields.
- Hub warnings explain downstream USBGuard devices; actions apply to the
  selected USB device only and are never recursive.
- Read-only sysfs metadata is used after port path and VID:PID validation;
  missing or mismatched metadata never hides a USBGuard device.

### Guarded actions

- Temporary allow and block actions use explicit confirmation and bounded
  offers.
- Reject analysis is fail-closed: failed selector probes and unparseable reject
  rules block allow actions.
- Confirmation modals focus Cancel or Close first; arrow keys, `Tab` and
  `Shift+Tab` move focus; `Esc` cancels.
- Outcome-unknown and conflict states are visible; new mutations remain
  blocked until reconciliation and acknowledgement.
- Rule removal is restricted to rules added in the current session. Existing
  daemon rules have unknown provenance and cannot be removed.
- Permanent device actions are disabled in the domain guard, backend, UI and
  help. See [ADR-0002](docs/decisions/0002-permanent-device-actions-disabled.md).

### Operations and terminal UX

- Four tabs: Devices, Events, Rules, Diagnostics (`1` to `4`, `Tab` cycle).
- Event history reports signal gaps and dropped rows.
- Diagnostics reports Polkit guidance, display variables, TTY, SSH, tmux,
  `TERM` and `pkttyagent` availability without starting an agent.
- Privacy masking by default for serials, device hashes, parent hashes and raw
  rules; `v` reveals values for the active tab only and resets on tab change.
- Semantic terminal colors with `NO_COLOR`, ANSI, 256 and truecolor detection;
  `--color` and `RUSBGUARD_TUI_COLOR` overrides; focus does not rely on color.
- Event-driven redraws with one-second refresh only for clock-bearing views.
- Terminal state is restored on normal exit, errors, resize, panic and external
  SIGTERM, SIGHUP or SIGINT.

## Requirements

- Linux x86_64; Arch Linux is the validated distribution.
- A running USBGuard D-Bus service (`org.usbguard1`).
- A normal non-root user session. The binary refuses effective UID 0.
- Polkit authorization for mutations. Reads require an active local session;
  mutations require an interactive agent.
- Rust 1.89 or newer when building from source.

## Installation

### Arch Linux package

The repository contains `packaging/PKGBUILD` for `rusbguard-tui 0.3.0-1`.
Generate the deterministic source archive, verify it against `PKGBUILD`, and
build:

```sh
$ git archive --format=tar --mtime=2026-12-26T00:00:00+0000 \
    --prefix=rusbguard-tui-0.3.0/ HEAD \
  | bsdtar -cf - --format=ustar @- \
  | gzip -n > rusbguard-tui-0.3.0.tar.gz
$ cp rusbguard-tui-0.3.0.tar.gz packaging/
$ cd packaging
$ makepkg --cleanbuild
$ sudo pacman -U rusbguard-tui-0.3.0-1-x86_64.pkg.tar.zst
```

The package installs `/usr/bin/rusbguard-tui`, the README and license. It has no
install script and does not change USBGuard, Polkit, D-Bus, udev or systemd
configuration. See [packaging](docs/packaging.md) for release details. The AUR
package is not published yet.

### From source

```sh
$ git clone https://github.com/SrRenks/rusbguard-tui.git
$ cd rusbguard-tui
$ cargo build --release --locked
$ sudo install -Dm0755 target/release/rusbguard-tui /usr/local/bin/rusbguard-tui
```

Run as a normal desktop user, not with `sudo`.

## Usage

| Key | Action |
| --- | --- |
| `1`..`4` | Devices, Events, Rules, Diagnostics |
| `Tab`, `Shift+Tab` | Next or previous tab |
| `Up`, `k` / `Down`, `j` | Select rows |
| `Left`, `Right`, `Space` | Devices tree: collapse, expand, move to parent/first child, toggle fold |
| `t` | Devices: toggle tree and flat list |
| `Enter`, `i` | Toggle device details or inspector |
| `a`, `b` | Request temporary allow or block for the selected device |
| `x` | Rules: request removal of a session-added rule |
| `v` | Toggle sensitive-value reveal for the active view |
| `h` | Review an active mutation hold |
| `?` | Keyboard help |
| `r` | Refresh |
| `q`, `Ctrl+C` | Quit when no mutation or hold is active |

```sh
$ rusbguard-tui --version
$ rusbguard-tui --help
$ rusbguard-tui --probe
$ rusbguard-tui
```

`--probe` performs a read-only D-Bus query and prints device and rule counts,
the implicit policy target, parsed identities and reject-check status.

In a TTY or SSH session without a Polkit agent, run:

```sh
$ pkttyagent --process $(pgrep -x rusbguard-tui)
```

## Safety model

- D-Bus is the only backend transport; no CLI, shell, `sudo`, `pkexec`, native
  socket or systemd mutation path is used.
- The binary refuses effective UID 0.
- Mutations never skip offer creation, confirmation, preflight, dispatch,
  reconciliation or hold handling.
- Permanent allow and block remain disabled. Session-only rule removal requires
  typing the exact rule ID.
- The application writes no configuration or log files; event history is in
  memory and bounded.

See [security model](docs/security.md) for the full boundary and reporting
information.

## Documentation

| Document | Contents |
| --- | --- |
| [Documentation index](docs/index.md) | Task-oriented navigation by Diátaxis category |
| [Getting started](docs/getting-started.md) | Build, install, first run, controls, Polkit, privacy |
| [Architecture](docs/architecture.md) | Layers, D-Bus data flow, Devices tree/list, guarded mutation flow |
| [Security model](docs/security.md) | Invariants, authorization, privacy, terminal safety, limits |
| [Validation](docs/validation.md) | Automated checks, 219 tests, VM/host evidence, unverified cases |
| [Validation checklist](docs/validation-checklist.md) | Pre-completion checks for contributors |
| [Packaging and release](docs/packaging.md) | Deterministic archive, Arch package, release procedure |
| [Benchmarks](docs/benchmarks.md) | Startup, memory, CPU and size measurements |
| [Roadmap](docs/roadmap.md) | Current scope, deferred work and links to validation limits |
| [Decisions](docs/decisions/index.md) | ADRs for D-Bus-only backend, disabled permanent actions and Devices tree view |
| [Evidence](docs/evidence/index.md) | Retained validation logs, benchmark samples, VM harnesses and audit data |
| [Repository map](docs/repository-map.md) | File layout, source modules and conventions |
| [Changelog](CHANGELOG.md) | Release history |

## Development

```sh
$ cargo fmt --check
$ cargo clippy --all-targets --locked --offline -- -D warnings
$ cargo test --locked --offline --all-targets
$ cargo test --locked --offline --doc
$ cargo build --release --locked
$ cargo build --release --locked --target x86_64-unknown-linux-musl
```

Current suite: 219 executing tests plus 2 ignored PTY helper entry points. D-Bus
contract tests start a private `dbus-daemon`; PTY tests require `/dev/ptmx`.
`.github/workflows/ci.yml` runs the Rust checks on Rust 1.89.0.

```text
src/            Rust library and binary
tests/          D-Bus contract and capability-boundary tests
docs/           Project documentation, start at docs/index.md
docs/evidence/  Retained validation, benchmark and VM evidence
packaging/      Arch PKGBUILD
```

Before sending a change, read [repository map](docs/repository-map.md) and run
the [validation checklist](docs/validation-checklist.md). The checklist links to
the canonical commands in [validation](docs/validation.md). The project is
maintained by a small team, so contribution rules live in those docs rather
than a separate root file.

## Validation and status

- Automated checks cover unit, D-Bus contract, capability-boundary, PTY and
  compile-fail tests on Rust 1.89.0.
- v0.2.0 VM, host and package evidence is retained under
  [docs/evidence/release/0.2.0](docs/evidence/release/0.2.0/); current
  automated validation is in
  [docs/evidence/release/0.3.0/validation.log](docs/evidence/release/0.3.0/validation.log).
- GitHub Actions CI runs the same Rust checks on pushes and pull requests.
- Physical TTY and real host SSH Polkit prompts, real hardware docks, graphical
  agents, aarch64 and future USBGuard versions remain unverified. See
  [validation](docs/validation.md) and [roadmap](docs/roadmap.md).

`rusbguard-tui` is a 0.x project. Version 0.3.0 includes the default Devices
tree view, restored original table columns and colors, guarded temporary
actions, privacy masking, diagnostics, documentation restructure and Arch
packaging. Permanent device actions remain disabled. The AUR package is not
published yet.

## License

MIT. See [LICENSE](LICENSE).
