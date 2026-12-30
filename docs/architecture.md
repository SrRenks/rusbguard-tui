---
title: "Architecture"
description: "Layers, backend, guarded mutation flow and Devices tree/list views"
status: "Published"
owner: "SrRenks"
last_updated: "2026-12-28"
review_cycle: "quarterly"
audience: "contributors, reviewers"
tags: ["architecture", "design"]
---
<!-- type: explanation -->

# Architecture

`rusbguard-tui` is a Rust library and binary that reads USBGuard state over the
system D-Bus bus and exposes a terminal interface with guarded temporary device
actions. USBGuard remains the authority for rules, matching, policy evaluation
and device authorization. The application has no CLI fallback, native IPC
client or systemd mutation path.

## Components

| Component | Responsibility | Main files |
| --- | --- | --- |
| D-Bus backend | USBGuard proxies, signal stream, owner watch, mutation calls | `src/backend/dbus.rs`, `src/backend/sysfs.rs` |
| Domain | Device and rule parsing, metadata, placement classification, topology model, reject analysis, action guard, engine, state | `src/domain/` |
| Worker | Owns backend and engine on a dedicated runtime; serializes reads and mutation commands | `src/worker.rs`, `src/worker/` |
| UI | App state, key handling, search filtering, theme, privacy masking, session diagnostics, manual warning and views | `src/ui/` |
| Runtime | Entry point, headless probe, terminal loop, signal watcher, termios suspend/resume guard and temporary TTY agent | `src/main.rs`, `src/runtime.rs`, `src/terminal.rs`, `src/tty_agent.rs` |

## Data flow

```mermaid
flowchart LR
    USB[USBGuard D-Bus service] --> BE[D-Bus backend]
    SYS[Read-only sysfs] --> META[Validated metadata]
    BE --> WORKER[Worker and engine]
    META --> WORKER
    WORKER --> STATE[Read-only state]
    STATE --> APP[App and domain topology]
    APP --> UI[ratatui views]
    APP --> CMD[Guarded mutation commands]
    CMD --> WORKER
    WORKER --> BE
```

Reads use normal D-Bus activation flags. Mutations set `NO_AUTO_START` and
`ALLOW_INTERACTIVE_AUTH`; the backend subscribes to device and rule signals plus
`NameOwnerChanged`, and reports dropped signals as history gaps. A service owner
loss marks reads unavailable, and a mutation in flight enters the
outcome-unknown hold path.

## Devices tree and list views

The Devices tab is the primary device surface. It has two views:

- Tree, the default, renders the USB topology built by `Topology::build`.
- List renders the flat table with ID, status, VID:PID, name, port and reject
  note.

Press `t` to toggle the views. Selection follows the selected USBGuard device
when possible; placeholder hubs and unplaced groups exist only in the tree.
Device details, reveal state, confirmation and allow/block actions use the
selected node in tree view and the selected row in list view.

Tree rows come from USBGuard device records and their `via-port` paths. Missing
ancestors become placeholder hubs; devices without a valid unique path appear
under the unplaced group. Root hubs, hubs, composite devices and devices are
classified from metadata, hub interface codes and downstream relationships.
Hub and root hub actions warn about downstream USBGuard devices and are never
recursive. Interface nodes do not exist because interfaces share their device
authorization.

Inspector details include up to four recent session events whose `device_id`
matches the selected device. Event detail uses the same display masking as the
Events tab.

Tree rows use the same Devices columns, target status colors, reject notes,
port values and inspector split as the flat list; hierarchy uses tree
connectors (`├──`, `└──`, `│`) and `[+]`/`[-]` fold markers in the Device
column, with plain device labels and a muted `[hub]` tag for hubs and docks.
Placeholders are muted, and devices added after the initial connected snapshot
pulse their label style for about 1.8 seconds without extra symbols. Deep or
narrow terminals
replace the indentation with a compact path label in the Device column. Details
use the same renderer in both views. Sysfs metadata is read only after port
path and VID:PID validation; missing or mismatched sysfs never hides a
USBGuard device or grants authorization.

Device placement is derived in `domain::placement` from USBGuard's
`with-connect-type`, sysfs `removable` and the validated port path. The port
path distinguishes direct root-hub ports from paths behind a hub or dock.
External parent hubs/docks make descendants external; missing evidence stays
Unknown. Placement is display-only and never enters guard, preflight or
reject-analysis decisions. The Devices table starts with a colored single
character `Place` column (`E` bold green, `I` bold magenta, `R` muted, `?`
bold yellow), and Inspector details show the summary and evidence.

Search is UI-only state in `ui::app::search`; `/` opens an inline footer bar
while the active view remains visible and filters the current tab's displayed
fields on every keystroke. Tree search keeps matching nodes and ancestors;
list, Events and Rules navigation skips hidden rows. Rule and Events matching
uses masked display text unless reveal is active. Search never sends a worker
command or changes authorization state.

The always-visible footer is limited to operation/update status and the
`? Help` hint; complete keybindings live in the scrollable Help modal. During
inline search editing, the footer temporarily becomes the search input bar.
Help content is generated by a width-aware layout with aligned key and
description columns, hanging-indent wrapping, theme-separated headings/keys/
notes and scroll clamping based on the current viewport.
The renderer records the current viewport and uses normal layout from 60×16,
a compact one-line-tab layout from 40×10 when either dimension is below normal,
and a quit-only minimum notice below 40×10. Resize events update the viewport
and clamp scrollable modal offsets; Help recomputes wrapped lines from the
current width. Device, Event and Rule tables switch to reduced column sets in
compact mode, and filter modals drop headings/legends while keeping the
selected row visible.

Quit and cancellation are phase-aware. Offer requests and unconfirmed offers
cancel without dispatching a mutation. During the temporary TTY Polkit prompt,
the signal watcher consumes `SIGINT`, stops the temporary agent, restores the
TUI and shows the resulting cancellation status without exiting. External
Polkit waits and mutation holds open a Pending operation modal with Wait
(default) and Quit anyway; the modal states that a dispatched mutation cannot
be reverted. The worker/engine still own outcome-unknown reconciliation.

The Devices view chooses its layout from the available rectangle: full-screen
Inspector on request, vertical stacking when `height > width` and at least 24
rows, horizontal side-by-side splitting at 100+ columns, or table-only on
narrow layouts. Flat lists sort by placement rank; tree collection sorts
siblings by the same rank while preserving root hubs as hierarchy roots.

`ui::filter` holds Devices filter, sort, order and column preset state. Filters
combine with `/` search and apply to lists and tree rows; ancestor rows kept for
context are rendered muted and cannot be action targets while filtering is
active. Sorting applies to flat lists and tree siblings. These controls are
UI-only and never send commands or alter authorization.

`ui::tab_filter` holds Events and Rules column filter state with their modal
types in `ui::modal`. Events filter by kind, target, device presence and rule
presence; Rules filter by target, persistence, provenance and parse status.
Filters combine with `/` search and only affect visible rows and selection.

## Guarded mutations

Every temporary allow or block follows the same path:

1. A fresh engine refresh precedes offer creation.
2. The engine creates an opaque single-use offer with target fingerprint, basis,
   reject impact and expiry.
3. The UI requires explicit confirmation with Cancel focused first.
4. The engine runs a fresh preflight before dispatch.
5. With `--auth-agent auto` on an eligible local TTY, the terminal loop suspends
   the TUI, prints password instructions, starts a temporary `pkttyagent`
   bound to the exact application process with `--notify-fd` and without
   `--fallback`, waits for registration, then sends the confirmed mutation.
   The agent is stopped and reaped and the TUI is restored before the result is
   presented. Failure to start or register fails closed before dispatch.
6. The backend sends one call with `permanent=false`; there is no automatic
   retry.
7. Reconciliation compares a higher-revision snapshot.
8. Ambiguous replies, timeouts or connection loss enter an outcome-unknown hold
   until a fresh snapshot reconciles and the user acknowledges it.

Reject analysis is fail-closed. A failed selector probe or unparseable reject
rule blocks allow actions. Rule conditions are never evaluated locally. Rule
removal is limited to rules added in the current session; permanent device
actions are refused in the domain, backend, UI and help. See
[permanent actions decision](decisions/0002-permanent-device-actions-disabled.md).
`Shift+A` and `Shift+B` open a read-only warning modal with only a Back action.
It shows device identity, risk explanation and the exact USBGuard CLI command
only when the read-only `usbguard --version` probe reports 1.1.4; mismatch or
failure withholds the command. The warning sends no worker command and no
mutation.

## Worker and terminal loop

The worker owns the backend and engine, publishes connected snapshots only after
an initial read succeeds, reconnects with bounded backoff and stops publishing
on shutdown. The UI redraws on input, resize, worker events or timeout expiry;
clock-bearing views refresh at one-second intervals. The terminal guard saves
and restores raw mode, alternate screen and termios on normal exit, errors,
resize, panic and external SIGTERM, SIGHUP or SIGINT. It also suspends and
resumes the full-screen TUI around a temporary `pkttyagent` prompt and
resets the ratatui buffers for a full redraw afterwards.

## Privacy, theme and session facts

Serials, device hashes, parent hashes and raw rules are masked by default in
views, events, diagnostics, errors and modals. Reveal is temporary and resets on
tab change. Domain debug output redacts sensitive fields. Theme selection uses
terminal defaults and ANSI semantic colors with `NO_COLOR`, `--color` and
`RUSBGUARD_TUI_COLOR` overrides; focus and status use non-color markers.
Semantic roles keep labels and section/table headers cyan, info content in the
terminal default foreground, positive/allow/fresh values green,
warning/unknown/pending values yellow, block/reject/error/revealed values red,
internal placement magenta, and masked/missing/secondary values dim. The same
roles apply to Device details, Events, Rules, Diagnostics and Help so color
hierarchy stays consistent across views.
Session diagnostics report display variables, SSH, tmux, TERM and `pkttyagent`
availability without starting an agent. `--auth-agent auto` is the default and
is restricted to local TTY sessions with no display variables; desktop sessions
use the session agent, and `external` forces an existing agent. Auto mode binds the text agent to the exact application process so
the prompt appears in the active terminal, and prints account-password
instructions before the prompt.

## Boundaries and tests

Capability tests prevent UI modules and terminal dispatch from using backend,
guard or raw mutation symbols. Private-bus contract tests start a private
`dbus-daemon` with fake USBGuard services. PTY tests exercise terminal
restoration for quit, errors, resize, panic, signals and suspend/resume around
a temporary TTY agent. Unit tests cover agent registration, timeout, exit and
cleanup, CLI version parsing and warning modal rendering. Compile-fail doctests
enforce privacy and non-cloneable guard types.

---

## See also

- [Security model](security.md)
- [TTY fallback and manual warning](decisions/0004-tty-polkit-fallback-and-manual-permanent-warning.md)
- [Validation](validation.md)
- [Decisions](decisions/index.md)
- [Repository map](repository-map.md)

---

[← Back to docs index](index.md)
