---
title: "Architecture"
description: "Layers, backend, guarded mutation flow and Devices tree/list views"
status: "Published"
owner: "SrRenks"
last_updated: "2026-12-27"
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
| Domain | Device and rule parsing, metadata, topology model, reject analysis, action guard, engine, state | `src/domain/` |
| Worker | Owns backend and engine on a dedicated runtime; serializes reads and mutation commands | `src/worker.rs`, `src/worker/` |
| UI | App state, key handling, theme, privacy masking, session diagnostics, views | `src/ui/` |
| Runtime | Entry point, headless probe, terminal loop, signal watcher and termios guard | `src/main.rs`, `src/runtime.rs`, `src/terminal.rs` |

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

Tree rows use the same Devices columns, target status colors, reject notes,
port values and inspector split as the flat list; hierarchy uses tree
connectors and fold markers in the Device column. Deep or narrow terminals
replace the indentation with a compact path label in the Device column. Details
use the same renderer in both views. Sysfs metadata is read only after port
path and VID:PID validation; missing or mismatched sysfs never hides a
USBGuard device or grants authorization.

## Guarded mutations

Every temporary allow or block follows the same path:

1. A fresh engine refresh precedes offer creation.
2. The engine creates an opaque single-use offer with target fingerprint, basis,
   reject impact and expiry.
3. The UI requires explicit confirmation with Cancel focused first.
4. The engine runs a fresh preflight before dispatch.
5. The backend sends one call with `permanent=false`; there is no automatic
   retry.
6. Reconciliation compares a higher-revision snapshot.
7. Ambiguous replies, timeouts or connection loss enter an outcome-unknown hold
   until a fresh snapshot reconciles and the user acknowledges it.

Reject analysis is fail-closed. A failed selector probe or unparseable reject
rule blocks allow actions. Rule conditions are never evaluated locally. Rule
removal is limited to rules added in the current session; permanent device
actions are refused in the domain, backend, UI and help. See
[permanent actions decision](decisions/0002-permanent-device-actions-disabled.md).

## Worker and terminal loop

The worker owns the backend and engine, publishes connected snapshots only after
an initial read succeeds, reconnects with bounded backoff and stops publishing
on shutdown. The UI redraws on input, resize, worker events or timeout expiry;
clock-bearing views refresh at one-second intervals. The terminal guard saves
and restores raw mode, alternate screen and termios on normal exit, errors,
resize, panic and external SIGTERM, SIGHUP or SIGINT.

## Privacy, theme and session facts

Serials, device hashes, parent hashes and raw rules are masked by default in
views, events, diagnostics, errors and modals. Reveal is temporary and resets on
tab change. Domain debug output redacts sensitive fields. Theme selection uses
terminal defaults and ANSI semantic colors with `NO_COLOR`, `--color` and
`RUSBGUARD_TUI_COLOR` overrides; focus and status use non-color markers.
Session diagnostics report display variables, SSH, tmux, TERM and `pkttyagent`
availability without starting an agent.

## Boundaries and tests

Capability tests prevent UI modules and terminal dispatch from using backend,
guard or raw mutation symbols. Private-bus contract tests start a private
`dbus-daemon` with fake USBGuard services. PTY tests exercise terminal
restoration for quit, errors, resize, panic and signals. Compile-fail doctests
enforce privacy and non-cloneable guard types.

---

## See also

- [Security model](security.md)
- [Validation](validation.md)
- [Decisions](decisions/index.md)
- [Repository map](repository-map.md)

---

[← Back to docs index](index.md)
