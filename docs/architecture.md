# Architecture

`rusbguard-tui` is a Rust 2024 library plus binary with four layers: a D-Bus
backend, a pure domain, a terminal UI and a worker/composition boundary. The
library forbids unsafe application code. USBGuard remains the authority for
rule parsing, matching, policy evaluation and device authorization.

## Layers

- `src/backend/`: zbus client for `org.usbguard1` and the optional read-only
  sysfs metadata reader.
- `src/domain/`: device and rule parsing, identity and fingerprints, action
  guard, engine, reject analysis, state, metadata and USB topology.
- `src/ui/`: application state, keyboard handling, privacy masking, theme,
  session diagnostics and ratatui views.
- `src/worker.rs`, `src/worker/`: one OS thread and Tokio runtime that owns the
  backend and engine, refreshes the read-only view and processes commands.
- `src/main.rs`, `src/runtime.rs`, `src/terminal.rs`: binary entry point,
  headless probe, terminal loop, signal watcher and terminal guard.

## D-Bus backend

The client talks only to the system D-Bus name `org.usbguard1`:

- `/org/usbguard1` (`org.usbguard1`) for `getParameter` and root signals.
- `/org/usbguard1/Policy` (`org.usbguard.Policy1`) for `listRules` and
  session-rule `removeRule`.
- `/org/usbguard1/Devices` (`org.usbguard.Devices1`) for `listDevices`,
  `applyDevicePolicy` and device signals.

Reads use normal D-Bus activation flags and stay read-only. Mutation proxy
methods set `no_autostart` and `allow_interactive_auth`. The backend subscribes
to the five USBGuard signals and an owner watcher for `NameOwnerChanged`. A
bounded signal channel reports drops as a history gap so stale state is
visible. Service-owner loss marks reads unavailable and triggers the existing
outcome-unknown hold when a mutation is affected.

There is no CLI fallback, native IPC client, libqb transport, direct socket or
systemd command in the product. `src/backend/sysfs.rs` reads
`/sys/bus/usb/devices` only after validating the USBGuard `via-port` path and
matching sysfs `idVendor`/`idProduct` against the USBGuard record. Sysfs data is
informational and never authorizes a device.

## Domain and action guard

`DeviceRecord` and `RuleRecord` parse USBGuard D-Bus text into typed fields.
Device hashes are format-validated only; they are not treated as trust proofs.
Reject analysis is conservative: the daemon is asked for matching selectors and
only a `Clear` result for every reject rule permits an allow action. Rule
conditions are never evaluated locally.

Every mutation passes through:

1. A fresh engine refresh before an offer is created.
2. An opaque offer with a single-use ID, target fingerprint, action basis,
   reject impact and expiry.
3. Explicit default-Cancel confirmation in the UI.
4. A fresh preflight in the engine before the backend call.
5. Backend dispatch with no automatic retry.
6. Reconciliation against a higher-revision fresh snapshot.
7. An outcome-unknown hold when the reply is ambiguous, connection loss or
   timeout after dispatch leaves the result uncertain.

The hold blocks further mutations until a fresh reconciled state is observed
and the user explicitly acknowledges it. Permanent actions are refused in the
domain, backend, UI and help; see
[permanent device policy audit](permanent-policy-audit.md).

## Worker and terminal loop

The worker owns the engine and canonical `ReadOnlyState`, sends read-only view
and engine events to the TUI, and receives bounded commands. It publishes a
connected view only after an initial read succeeds, reconnects with bounded
backoff on connection/service loss and stops publishing state on shutdown.

The terminal loop draws when input, resize, worker events or timeout expiry mark
the view dirty. Views with clock-relative text (Offer, Hold, Outcome with an
active hold, and Diagnostics) refresh at a one-second cadence; other views do
not redraw while idle. The event poll remains 100 ms. The terminal guard saves
and restores raw mode, alternate screen and termios on quit, errors, resize,
panic and external SIGTERM, SIGHUP or SIGINT.

## TUI views and behavior

- Devices: compact table with ID, status, VID:PID, display name, port and
  reject note; optional details pane at wide widths or a full details view via
  `Enter`/`i`.
- Events: bounded in-memory signal history with gap/drop markers.
- Rules: policy rules with provenance and masked raw text; only session-added
  rules can request removal.
- Diagnostics: connection, freshness, reject analysis, hold, privacy and
  Polkit/session environment facts.
- Topology: root hubs, hubs, downstream ports, ordinary and composite devices,
  non-actionable placeholders and an actionable unplaced group. Shallow trees
  use indentation; deep or narrow layouts use a compact path table.

Device details share the same renderer between Devices and Topology. Interface
descriptors attach to their device rather than becoming separate USB nodes.
Actions target the selected USB device only. Blocking a hub or root hub warns
about downstream USBGuard devices that may disconnect and never acts
recursively. Interface actions and non-USB dock functions are not modeled.

## Privacy, theme and session diagnostics

Serial numbers, device hashes, parent hashes and raw policy text are masked by
default. `v` toggles a temporary reveal that resets on tab change. Debug
implementations for sensitive domain types redact values. Metadata and topology
structures do not store serials or hashes.

The theme uses terminal default foreground/background, ANSI semantic colors for
success, warning, danger and accent, and reverse/bold for selection and focus.
It detects `NO_COLOR`, non-TTY output, `TERM=dumb`/empty, `COLORTERM`
truecolor and `*256color`; `--color` and `RUSBGUARD_TUI_COLOR` provide explicit
overrides. No key action depends on color.

Session diagnostics report display-variable presence, SSH/tmux/TERM facts,
`pkttyagent` availability in `PATH` and guidance. Presence of
`DISPLAY`/`WAYLAND_DISPLAY` is not proof that an agent is running, and the
application never starts or manages agents.

## Boundaries and tests

Capability-boundary tests scan UI modules and terminal dispatch for forbidden
backend, guard and mutation capabilities. Private-bus D-Bus contract tests
start a private `dbus-daemon` with fake `org.usbguard1` services. PTY tests
spawn the binary or helpers on real PTYs and check termios restoration after
quit, init failures, draw failures, resize, panic and external signals.
Compile-fail doctests enforce token privacy and non-cloneable guard types.
