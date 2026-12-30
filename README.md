# rusbguard-tui

Terminal interface for USBGuard over D-Bus, for Linux operators who inspect USB
devices, understand hub and dock topology, and make explicit temporary
authorization changes without running the client as root.

**Documentation:** start at [docs/index.md](docs/index.md). New users should
read [getting started](docs/getting-started.md); design and security boundaries
are in [architecture](docs/architecture.md) and [security model](docs/security.md).

License: MIT. Upstream:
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
- Tree views use box-drawing connectors (`├──`, `└──`, `│`) with `[+]`/`[-]`
  fold markers and a muted `[hub]` tag for hubs and docks. Row selection uses
  `>`. Placeholders are muted, and newly plugged devices briefly pulse their
  label style without adding extra symbols. Deep or narrow layouts use the
  compact path table.
- Devices table columns in both views: `Place`, `ID`, `Status`, `Device`,
  `VID:PID`, `Port`, `Reject`. `Place` is the first column and uses one colored
  character: `E` external (bold green), `I` internal (bold magenta), `R` root
  hub (muted) and `?` unknown (bold yellow).
  `VID:PID` hides on narrow tables so device names stay readable. Status colors
  and reject notes remain. In compact terminal mode, 48–59 columns keep
  `Place`, `ID`, `Status`, `Device`, `Reject`; 40–47 columns keep `Place`,
  `Status`, `Device`.
- Flat list toggle with `t`; selection maps by USBGuard device ID when possible.
- Tree controls: `Left` and `Right` fold or navigate, `Space` toggles a fold.
- Device details for manufacturer, product, VID:PID, class, speed, interfaces
  and drivers, parent hub, port path, kernel authorization, runtime power and
  USBGuard evaluation fields.
- Inspector also shows up to four recent session events for the selected
  device; event detail follows the current reveal masking state.
- Device placement is shown directly in the Devices table (`Place` column) and
  in Inspector details. It distinguishes internal devices on direct ports,
  external devices, and devices through a hub or dock, using USBGuard connect
  type, sysfs `removable`, and port-path evidence. Unknown evidence stays
  `unknown`.
- Devices are ordered external first and internal last by default; unknown
  exposure sits between them and root hubs come last in the flat list. Tree
  siblings use the same ordering while root hubs stay as hierarchy roots.
- Device information adapts to terminal orientation: landscape wide layouts
  keep the Inspector beside Devices; vertical terminals
  (`height > width`, at least 24 rows) place the Inspector below Devices with
  adjusted heights.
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
- Permanent device actions are not executed by the domain guard, backend or UI.
  `Shift+A` and `Shift+B` open a read-only warning with the selected device and
  the exact USBGuard CLI command, shown only when the installed USBGuard CLI
  reports version 1.1.4. See
  [ADR-0002](docs/decisions/0002-permanent-device-actions-disabled.md) and
  [ADR-0004](docs/decisions/0004-tty-polkit-fallback-and-manual-permanent-warning.md).

### Operations and terminal UX

- Four tabs: Devices, Events, Rules, Diagnostics (`1` to `4`, `Tab` cycle).
- `/` opens an inline search bar at the bottom while the current view stays on
  screen and updates live as you type. Enter applies, Esc cancels or clears,
  Backspace edits, Ctrl+U clears and the bar shows the live match count. Tree
  search keeps matching devices and their ancestors; masked sensitive values
  are not searchable until revealed.
- Devices column filters: `f` opens a filter modal for placement, attachment
  (direct or hub/dock), status, reject impact, sort field, direction and
  columns. `o` toggles external-first/internal-first placement order and `c`
  cycles Auto/Compact/Wide columns. Filters combine with `/` search, and tree
  context ancestors are dimmed and cannot be action targets while filtering.
- Events and Rules column filters: `f` on Events filters kind, target, device
  presence and rule presence; `f` on Rules filters target, persistence,
  provenance and parse status. Both show live match counts and clear with Esc.
- Event history reports signal gaps and dropped rows.
- Footer shows only operation/update status and `? Help`; press `?` for the
  complete scrollable keyboard reference. Help is sectioned with colored
  headings and key columns, aligned descriptions and width-aware wrapping.
- Diagnostics reports Polkit guidance, display variables, TTY, SSH, tmux,
  `TERM` and `pkttyagent` availability without claiming an agent is running.
- Polkit defaults to `--auth-agent auto`: desktop sessions use their existing
  agent, while a local TTY without `DISPLAY`/`WAYLAND_DISPLAY` starts a
  temporary `pkttyagent` for one confirmed mutation. The agent binds to the
  exact application process, suspends and restores the TUI, and is reaped
  afterwards. The password prompt appears in the active terminal; type the
  account password and press Enter, or press Ctrl+C to cancel. Use
  `--auth-agent external` to force an existing agent.
- `Ctrl+C` at the temporary TTY Polkit prompt cancels authentication and
  returns to the TUI. When a mutation request was already sent or a mutation
  hold is active, `q`/`Ctrl+C` open a default-Wait modal with an explicit
  Quit anyway choice; closing cannot revert a request already sent.
- Privacy masking by default for serials, device hashes, parent hashes and raw
  rules; `v` reveals values for the active tab only and resets on tab change.
- Confirmation and permanent-policy warning modals show the selected device
  placement alongside identity and target details.
- Semantic terminal colors with `NO_COLOR`, ANSI, 256 and truecolor detection;
  `--color` and `RUSBGUARD_TUI_COLOR` overrides; focus does not rely on color.
  Cyan labels/headers, default info values, green success/allow/fresh, yellow
  warning/unknown/pending, red danger/block/reject/errors and dim masked or
  missing values apply across Device details, Events, Rules and Diagnostics.
- Event-driven redraws with one-second refresh only for clock-bearing views.
- Terminal state is restored on normal exit, errors, resize, panic and external
  SIGTERM, SIGHUP or SIGINT.
- Adaptive layout follows local, tmux and SSH/Termux resizes. Normal mode uses
  60×16 or larger; compact mode covers 40×10 through 59 columns or 10–15 rows
  with one-line tabs, compact status text, fewer table columns and compact
  filter modals. Below 40×10 the notice keeps `q`/`Ctrl+C` available. Help and
  scrollable modals clamp their offsets after resize.

## Requirements

- Linux x86_64; Arch Linux is the validated distribution.
- A running USBGuard D-Bus service (`org.usbguard1`).
- A normal non-root user session. The binary refuses effective UID 0.
- Polkit authorization for mutations. Reads require an active local session;
  mutations use the session/desktop agent automatically, or a temporary TTY
  agent on a local TTY without display variables.
- USBGuard CLI 1.1.4 in `PATH` to display the exact command in the manual
  permanent-policy warning. Other or missing CLI versions withhold the command.
- Rust 1.89 or newer when building from source.

## Installation

### Arch Linux package

The repository contains `packaging/PKGBUILD`. See
[packaging and release](docs/packaging.md) for the current package version,
deterministic source archive, checksum verification and build/install commands.
The package installs `/usr/bin/rusbguard-tui`, the README and license. It has no
install script and does not change USBGuard, Polkit, D-Bus, udev or systemd
configuration. See the [AUR section](#aur) for publication status.

### From source

```sh
$ git clone https://github.com/SrRenks/rusbguard-tui.git
$ cd rusbguard-tui
$ cargo build --release --locked
$ sudo install -Dm0755 target/release/rusbguard-tui /usr/local/bin/rusbguard-tui
```

Run as a normal desktop user, not with `sudo`.

## Updating

Each release is published on the
[GitHub releases page](https://github.com/SrRenks/rusbguard-tui/releases).
`rusbguard-tui` is not in the official Arch repositories or the AUR yet, so
`pacman -Syu` will not upgrade it.

Download the release package (`*.pkg.tar.zst`) and `SHA256SUMS` for the desired
release, then verify and upgrade:

```sh
$ VERSION=<release-version>
$ BASE="https://github.com/SrRenks/rusbguard-tui/releases/download/v${VERSION}"
$ curl -LO "$BASE/rusbguard-tui-${VERSION}-1-x86_64.pkg.tar.zst"
$ curl -LO "$BASE/SHA256SUMS"
$ grep "rusbguard-tui-${VERSION}-1-x86_64.pkg.tar.zst" SHA256SUMS | sha256sum -c -
$ sudo pacman -U "./rusbguard-tui-${VERSION}-1-x86_64.pkg.tar.zst"
$ rusbguard-tui --version
```

Set `VERSION` to the release number without the leading `v` (for example, a
release tagged `vX.Y.Z` uses `X.Y.Z`). `pacman -U` replaces the existing
package cleanly. No USBGuard, Polkit, D-Bus, udev or systemd configuration is
modified.

For a source build, fetch the release tag, build and install:

```sh
$ git fetch --tags
$ git switch --detach <release-tag>
$ cargo build --release --locked
$ sudo install -Dm0755 target/release/rusbguard-tui /usr/local/bin/rusbguard-tui
```

## AUR

`rusbguard-tui` is not published on the AUR yet. New AUR account registrations
are currently closed following the AUR malware incident; publication is planned
when registrations reopen. The package name will be `rusbguard-tui`. Until
then, use the verified GitHub release package or build from source.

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
| `Shift+A`, `Shift+B` | Open the read-only manual permanent-policy warning for the selected device |
| `/` | Open search; filters Devices, Events, Rules and Diagnostics |
| `f` | Devices/Events/Rules: open the column filter modal for the active tab |
| `o` | Devices: toggle external-first/internal-first placement order |
| `c` | Devices: cycle Auto/Compact/Wide column presets |
| `x` | Rules: request removal of a session-added rule |
| `v` | Toggle sensitive-value reveal for the active view |
| `h` | Review an active mutation hold |
| `?` | Keyboard help |
| `r` | Refresh |
| `q`, `Ctrl+C` | Quit; cancels an unconfirmed offer; pending authorization or hold opens a Wait / Quit anyway choice |

```sh
$ rusbguard-tui --version
$ rusbguard-tui --help
$ rusbguard-tui --probe
$ rusbguard-tui
$ rusbguard-tui --auth-agent external
```

`--probe` performs a read-only D-Bus query and prints device and rule counts,
the implicit policy target, parsed identities and reject-check status.

The default `--auth-agent auto` uses the desktop session agent when a display
environment is present. On a local TTY without `DISPLAY`/`WAYLAND_DISPLAY`, it
starts a temporary `pkttyagent` for one confirmed mutation. In a TTY or SSH
session where automatic fallback is not used, either run `pkttyagent` in
another terminal:

```sh
$ pkttyagent --process $(pgrep -x rusbguard-tui) --fallback
```

or pass `--auth-agent auto` explicitly. Automatic fallback happens only after
a confirmed temporary mutation, never at startup. It binds the text agent to
the exact application process and does not pass `--fallback`, so the prompt
appears in the terminal where you are typing even when another graphical
session exists. The screen prints instructions before the Polkit prompt: enter
your account password and press Enter, or press Ctrl+C to cancel
authentication and return to the TUI. While an external Polkit authorization
is waiting or a mutation hold is active, `q`/`Ctrl+C` open a default-Wait
modal with an explicit Quit anyway choice; closing cannot revert a mutation
already sent to USBGuard.

`Shift+A` and `Shift+B` never send a mutation. The warning explains why
rusbguard-tui does not run permanent actions, shows the selected device ID,
label, VID:PID and current target, and displays the exact
`usbguard allow-device -p <id>` or `usbguard block-device -p <id>` command only
when `usbguard --version` reports 1.1.4. The command is a manual administrator
action at your own risk.

## Safety model

- D-Bus is the only mutation backend transport; no CLI mutation, shell,
  `sudo`, `pkexec`, `run0`, native socket or systemd mutation path is used.
- The only `usbguard` subprocess is a read-only `--version` probe for the
  manual permanent-policy warning. It does not authorize or execute policy
  changes.
- The binary refuses effective UID 0.
- Mutations never skip offer creation, confirmation, preflight, dispatch,
  reconciliation or hold handling.
- `--auth-agent auto` is the default; it starts a temporary `pkttyagent` bound
  to the exact application process only for one confirmed temporary mutation
  on a local TTY without display variables, with terminal suspend/resume and
  child cleanup. It never receives credentials, and omits `--fallback` so the
  prompt stays in the active terminal.
- Permanent allow and block are not executed. The warning command preview is
  version-gated and read-only. Session-only rule removal requires typing the
  exact rule ID.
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
| [Validation](docs/validation.md) | Automated checks, 281 tests, VM/host evidence, unverified cases |
| [Validation checklist](docs/validation-checklist.md) | Pre-completion checks for contributors |
| [Packaging and release](docs/packaging.md) | Deterministic archive, Arch package, release procedure |
| [Benchmarks](docs/benchmarks.md) | Startup, memory, CPU and size measurements |
| [Roadmap](docs/roadmap.md) | Current scope, deferred work and links to validation limits |
| [Decisions](docs/decisions/index.md) | ADRs for D-Bus-only backend, disabled permanent actions, Devices tree view, TTY fallback and manual warning |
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

Current suite: 281 executing tests plus 3 ignored PTY helper entry points. D-Bus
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
- Retained validation evidence is under [docs/evidence](docs/evidence/index.md);
  see [validation](docs/validation.md) for the current checks and limits.
- GitHub Actions CI runs the same Rust checks on pushes and pull requests.
- Physical TTY and real host SSH Polkit prompts, real hardware docks, graphical
  agents, automatic TTY fallback in a disposable VM or physical TTY, aarch64
  and future USBGuard versions remain unverified. See
  [validation](docs/validation.md) and [roadmap](docs/roadmap.md).

Release history lives in [CHANGELOG.md](CHANGELOG.md). Permanent device actions
remain disabled for automatic execution; the manual warning and TTY Polkit
fallback are covered by automated tests, with real TTY/VM validation tracked in
[validation](docs/validation.md). See the AUR section above for publication
status.

## License

MIT. See [LICENSE](LICENSE).
