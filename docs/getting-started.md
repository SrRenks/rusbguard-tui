---
title: "Getting started"
description: "Build, install, run and operate rusbguard-tui"
status: "Published"
owner: "SrRenks"
last_updated: "2026-12-28"
review_cycle: "quarterly"
audience: "users, new contributors"
tags: ["tutorial", "installation", "usage"]
---
<!-- type: tutorial -->

# Getting started

This guide covers prerequisites, installation, first run, Devices tree usage and
Polkit authorization for `rusbguard-tui` 0.7.3.

## Prerequisites

- Linux x86_64. Arch Linux is the validated distribution.
- A running USBGuard D-Bus service (`org.usbguard1`, service
  `usbguard-dbus.service`). USBGuard owns rule parsing, matching and device
  authorization.
- A normal non-root user session. The binary refuses effective UID 0.
- Polkit authorization for temporary device actions. Reads need an active local
  session; mutations use the desktop/session agent automatically or the TTY
  fallback below.
- USBGuard CLI 1.1.4 in `PATH` to show the exact command in the manual
  permanent-policy warning. Other or missing versions hide the command.
- Rust 1.89 or newer when building from source.

## Build from source

```sh
$ git clone https://github.com/SrRenks/rusbguard-tui.git
$ cd rusbguard-tui
$ cargo build --release --locked
$ sudo install -Dm0755 target/release/rusbguard-tui /usr/local/bin/rusbguard-tui
```

Run the installed binary as a normal user, not with `sudo`.

For the Arch package, place the deterministic source archive beside
`packaging/PKGBUILD` and run `makepkg --cleanbuild`. See
[packaging](packaging.md) for archive generation, checksum verification and
installation.

## First run

```sh
$ rusbguard-tui --version
$ rusbguard-tui --probe
$ rusbguard-tui
```

`--probe` performs one read-only D-Bus query and prints device and rule counts,
the implicit policy target, parsed device identities and reject-check status. It
does not request a mutation.

The TUI opens on the Devices tab in tree view. Root hubs, hubs, docks and
downstream devices appear as a tree with connectors in the standard Devices
table, keeping its ID, status color, VID:PID, port, reject and details fields.
Select a row to inspect it in the details pane, press `t` for the flat device
list, and press `t` again to return to the tree.

Tree views use box-drawing connectors (`├──`, `└──`, `│`) with `[+]`/`[-]`
fold markers and a muted `[hub]` tag for hubs and docks. Row selection uses
`>`. Newly plugged devices pulse their label style for about 1.8 seconds so
arrivals are easy to notice. Placeholder rows are muted. Deep or narrow
layouts use the compact path table.

## Terminal sizes and resizing

The TUI reacts to terminal resizing through `SIGWINCH`/`Event::Resize` on local
terminals, tmux panes and SSH/Termux PTYs:

| Mode | Minimum size | Behavior |
| --- | --- | --- |
| Normal | 60×16 | Full header, footer, split layouts and all table columns |
| Compact | 40×10 (below normal width or height) | One-line tab header, compact status/footer text, reduced columns, compact filter modals; all keys active |
| Too small | Below 40×10 | Minimum-size notice; `q`/`Ctrl+C` still quit |

Compact Devices columns are `Place, ID, Status, Device, Reject` at 48–59
columns and `Place, Status, Device` at 40–47 columns. Events keep
`Kind, Device, Target`; Rules keep `ID, Target, Rule`; Diagnostics wraps.
Full details remain available in Inspector and confirmation modals.
Scrollable modals and Help clamp scroll offsets on resize, and Help reflows
its key/description columns to the new width.

## Controls

The footer shows operation/update status and `? Help` only. Press `?` for the
complete scrollable keybind reference. Help is organized into color-coded
sections with aligned key and description columns, adaptive wrapping for narrow
terminals and clamped scrolling.

| Key | Action |
| --- | --- |
| `1`..`4` | Devices, Events, Rules, Diagnostics |
| `Tab`, `Shift+Tab` | Next or previous tab |
| `Up`, `k` / `Down`, `j` | Select rows |
| `Left`, `Right`, `Space` | In Devices tree: collapse, expand or move to parent/first child; toggle fold |
| `t` | On Devices: toggle tree and flat list views |
| `Enter`, `i` | Toggle device details or inspector |
| `a`, `b` | Request temporary allow or block for the selected device |
| `Shift+A`, `Shift+B` | Open the read-only manual permanent-policy warning for the selected device |
| `/` | Open search; filters Devices, Events, Rules and Diagnostics |
| `f` | On Devices/Events/Rules: open the column filter modal for the active tab |
| `o` | On Devices: toggle external-first/internal-first placement order |
| `c` | On Devices: cycle Auto/Compact/Wide column presets |
| `x` | On Rules: request removal of a session-added rule |
| `v` | Toggle sensitive-value reveal for the active view |
| `h` | Review an active mutation hold |
| `?` | Open keyboard help |
| `r` | Request an immediate refresh |
| `PgUp`, `PgDn` | Scroll details, help or a modal |
| `q`, `Ctrl+C` | Quit; cancels an unconfirmed offer; pending authorization or hold opens a Wait / Quit anyway choice |

Actions apply to the selected USB device only. Selecting a hub and blocking it
warns about downstream USBGuard devices; the operation is not recursive.
Interfaces belong to their device and have no separate action. Placeholder
nodes that are not USBGuard devices cannot be acted on.

Confirmations focus Cancel first. Use arrows, `Tab` or `Shift+Tab` to move
focus, `Enter` to activate, and `Esc` to cancel. Rule removal requires typing
the exact rule ID before Confirm is enabled.

## Manual permanent-policy warning

`Shift+A` and `Shift+B` open a read-only warning screen for the selected
device. The screen has only a Back action and never creates an offer or sends a
mutation. It shows the selected device ID, label, VID:PID and current target,
explains why permanent actions stay disabled in rusbguard-tui, and displays a
large at-your-own-risk warning.

The screen checks `usbguard --version` and shows the exact
`usbguard allow-device -p <id>` or `usbguard block-device -p <id>` command only
when the CLI reports USBGuard 1.1.4. If the version differs or cannot be
detected, the command is withheld and the detected or unavailable version is
shown so command syntax cannot be confused across versions. The command is an
upstream USBGuard CLI upsert and remains the operator's responsibility.

## Device placement

Devices and Inspector details show where a device is physically connected:

- **internal**: direct port with internal evidence, such as
  `with-connect-type "hardwired"` or `"not used"`, or sysfs `removable=fixed`.
- **external**: external port evidence, such as `with-connect-type "hotplug"` or
  sysfs `removable=removable`.
- **int hub / ext hub**: the port path is behind a hub or dock. Devices behind
  an external parent hub/dock inherit external exposure.
- **root hub**: the controller root hub is shown separately from device ports.
- **unknown / ? hub**: evidence is missing or cannot safely prove placement.

The Devices table starts with a colored single-character `Place` column:
`E` external (bold green), `I` internal (bold magenta), `R` root hub (muted)
and `?` unknown (bold yellow). Color is never the only signal, and the
character remains readable with `NO_COLOR`. `VID:PID` hides on narrow tables
so device names stay readable. Inspector details always
show the full placement summary and evidence (`USBGuard connect type`, sysfs
`removable`, direct versus hub/dock path). This metadata is display-only and
never changes authorization decisions.

Inspector details include the latest session events for the selected device
(up to four), with masked event detail unless reveal is active.

## Color hierarchy

The theme follows common terminal dashboard conventions (labels and
headers cyan, content in the terminal default foreground, status colors for
meaning, secondary data dim):

| Role | Color | Used for |
| --- | --- | --- |
| Section and table headers | bold cyan | Inspector sections, table headers, Help headings |
| Field labels | cyan | `Label:` prefixes in details, diagnostics and filter modals |
| Info content | terminal default | names, paths, metadata, rule text when revealed |
| Positive / allowed / fresh | green | allow target, yes/fresh states, insert and policy-applied events, session provenance |
| Caution / unknown / pending | yellow | unknown targets, stale data, pending operations, removals, temporary rules, disabled permanent actions |
| Danger / block / error | red | block/reject targets, connection errors, reveal-active warnings, failed event kinds |
| Internal placement | bold magenta | internal `I` placement |
| Secondary / masked / missing | dim | masked identifiers, unavailable/empty/not-provided values, timestamps, explanatory notes |

Color never carries meaning alone: labels keep their text, targets keep their
words, and `NO_COLOR` preserves hierarchy with bold and dim modifiers.

Devices are ordered with external devices at the top and internal devices at
the bottom. Unknown exposure sits between them, and root hubs are last in the
flat list. In the tree view sibling hubs and devices follow the same ordering,
while root hubs remain the top-level hierarchy roots.

## Device filters, sorting and columns

Press `f` on Devices to open the column filter modal:

- Placement: Any, `E` external, `I` internal, `R` root hub, `?` unknown
- Attachment: Any, Direct, Hub or dock
- Status: Any, Allow, Block, Reject
- Reject: Any, Clear, Candidate, Unknown, Pending
- Sort: Placement, ID, Status, Device, Port
- Direction: `E first`/`I first` for Placement, Ascending/Descending otherwise
- Columns: Auto, Compact, Wide

Use Up/Down to move between rows, Left/Right to change a value, Enter to apply,
Esc to cancel and `c` to clear all values in the modal. The modal shows live
match counts. Filters combine with `/` search.

Outside the modal, `o` toggles placement order directly and `c` cycles column
presets. `Auto` hides `VID:PID` on narrow tables; `Compact` keeps Place, ID,
Status, Device and Reject; `Wide` shows all columns. Tree searches and filters
keep ancestors as dimmed context rows; context rows do not accept device
actions while filtering is active. `Esc` clears active search first, then
active filters, then closes the Inspector.

## Events and Rules column filters

Press `f` on Events or Rules for tab-specific column filters:

- Events: Kind, Target change, Device presence (With/Without), Rule presence
  (With/Without)
- Rules: Target, Persistence, Provenance, Parse status

Use Up/Down to select a row, Left/Right to change a value, Enter to apply, Esc
to cancel and `c` to clear all values in the modal. Filters show live match
counts and combine with `/` search. `Esc` outside a modal clears active search
first, then active tab filters.

## Terminal orientation

The Devices view adjusts to the terminal shape:

- Landscape with at least 100 columns: table/tree on the left and the Inspector
  on the right.
- Vertical (`height > width`) with at least 24 rows: table/tree on top and the
  Inspector below (58%/42% height split).
- Narrower layouts: full-width table/tree; press `i` for full-screen Inspector.
- `i` always opens the full-screen Inspector; `Esc` returns.

## Search

Press `/` on any tab to open the inline search bar at the bottom. The active
view stays on screen and updates live as you type; the bar shows the query and
live match count. Enter applies and closes the bar, Esc cancels and restores
the previous query, Backspace edits, and Ctrl+U clears the query. With search
applied, Esc clears it before other actions. Devices tree search keeps matching
devices and their ancestors; Events and Rules selection skips hidden rows.
Search matches displayed fields, so masked serials, hashes and raw rules are
not matched until reveal is enabled.

## Polkit in TTY and SSH sessions

The default `--auth-agent auto` mode uses the desktop session agent when a
display environment is present. On a local TTY without display variables it
starts a temporary agent automatically. `--auth-agent external` forces an
existing agent. In a TTY or SSH session without automatic fallback, run
`pkttyagent` in another terminal for the application process:

```sh
$ pkttyagent --process $(pgrep -x rusbguard-tui) --fallback
```

On a local TTY with no `DISPLAY`/`WAYLAND_DISPLAY`, auto is already the default.
You can also select it explicitly:

```sh
$ rusbguard-tui --auth-agent auto
```

Auto mode is limited to interactive local TTY sessions where stdin, stdout and
stderr are terminals, `DISPLAY` and `WAYLAND_DISPLAY` are unset or blank, and
`pkttyagent` is in `PATH`. After a confirmed temporary mutation, the TUI
suspends raw mode and the alternate screen, starts a temporary text agent
bound to the exact application process, waits for registration, sends the
single confirmed D-Bus call, stops and reaps the agent, and restores the TUI.
It does not pass `--fallback`, so the prompt appears in the terminal where you
are typing instead of being routed to a desktop agent in another session.
Before the prompt, the terminal shows:

```text
Polkit authentication required for USBGuard.
Type your account password at the prompt below and press Enter.
Press Ctrl+C to cancel authentication and return to the TUI.
```

Type the account password and press Enter to approve. Failure to start or
register the agent fails closed before dispatch. The application never reads
or stores the password and does not manage a desktop agent.

`SIGHUP` and `SIGTERM` still perform full terminal cleanup and shutdown.
During a temporary TTY prompt, `Ctrl+C` cancels only that authentication
request and returns to the live TUI with `Authentication cancelled; waiting
for operation outcome...`.

## Quitting with a pending operation

`q` and `Ctrl+C` cancel an unconfirmed offer or an awaiting offer request
without sending a mutation. If a mutation request was already sent to USBGuard
or a mutation hold is active, the TUI opens a modal with:

- **Wait** (default): keep the TUI open for the operation outcome.
- **Quit anyway**: exit the TUI and reconcile USBGuard state on the next start.

Closing cannot revert a mutation already sent. External/desktop Polkit prompts
cannot be cancelled from the TUI; use Wait or close the external prompt and
then choose. A mutation hold can still be acknowledged with `h` when
reconciled.

The Diagnostics tab reports display and terminal facts, `pkttyagent` availability
and guidance without claiming that an agent is running.

## Privacy

Serials, device hashes, parent hashes and raw rules are masked by default
across views, events, diagnostics and modals. Press `v` to reveal them for the
current tab; the setting resets on tab change. Reveal status appears in the
header and footer.

## Build, test and lint

```sh
$ cargo fmt --check
$ cargo clippy --all-targets --locked --offline -- -D warnings
$ cargo test --locked --offline --all-targets
$ cargo test --locked --offline --doc
$ cargo build --release --locked
$ cargo build --release --locked --target x86_64-unknown-linux-musl
```

## Project tour

| Path | Purpose |
| --- | --- |
| `src/` | Rust library and binary |
| `tests/` | D-Bus contract and capability-boundary tests |
| `docs/` | Project documentation |
| `docs/evidence/` | Retained validation and benchmark evidence |
| `packaging/` | Arch PKGBUILD |

## Next steps

- Read [architecture](architecture.md) to understand the D-Bus, worker and
  guarded mutation design.
- Read [security model](security.md) for the authorization and privacy
  boundaries.
- Check [roadmap](roadmap.md) for current status and deferred work.

---

## See also

- [Architecture](architecture.md)
- [Security model](security.md)
- [Packaging and release](packaging.md)
- [Validation](validation.md)

---

[← Back to docs index](index.md)
