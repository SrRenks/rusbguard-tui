# Security model

`rusbguard-tui` is a non-root terminal client for USBGuard over D-Bus. It is
designed to make device authorization changes explicit, bounded, observable
and reversible for temporary runtime targets, while refusing operations that
cannot meet those guarantees.

## Security invariants

- D-Bus is the only backend transport. There is no CLI, shell, native IPC,
  socket or systemd fallback.
- The binary refuses effective UID 0 before terminal or D-Bus use. It never
  invokes `sudo` or `pkexec`, and it never edits USBGuard, Polkit, D-Bus, udev,
  systemd or ACL configuration.
- Reads are read-only and use normal D-Bus activation semantics. Mutations set
  `ALLOW_INTERACTIVE_AUTH` and `NO_AUTO_START`; the authentication agent is
  external to the application.
- No mutation bypasses the engine offer, fresh preflight, single-use target,
  explicit default-Cancel confirmation and post-operation reconciliation.
- Permanent device allow and block are disabled in the domain, backend, UI and
  help. Existing daemon rules have unknown provenance and cannot be removed.
- Reject analysis is fail-closed. A failed selector probe or unparseable reject
  rule marks devices unknown, and only a clear impact allows an allow action.
  Conditions and policy order are never evaluated locally.
- Ambiguous mutation outcomes enter a hold. No automatic retry occurs, and new
  mutations stay blocked until a fresh higher-revision snapshot reconciles the
  hold and the user acknowledges it.
- Metadata and topology are informational. Sysfs enrichment is read-only,
  validated against the USBGuard port path and VID:PID, and never changes
  authorization or hides a USBGuard device when missing or mismatched.

## Authorization and Polkit

USBGuard D-Bus policy and Polkit decide whether a caller may read or mutate.
`applyDevicePolicy` and `removeRule` use the `org.usbguard.Devices1` and
`org.usbguard.Policy1` actions. The same device-policy action covers temporary
and permanent calls upstream; the application restricts itself to
`permanent=false` and session-rule removal.

Authentication agents are not managed by the application. Graphical sessions
normally provide a desktop agent. In a TTY/SSH session without one, the user
can run `pkttyagent --process <rusbguard-tui-pid>` in another terminal; using
`--fallback` avoids replacing an existing agent. Diagnostics reports
environment facts and guidance without starting an agent. Permission denial
guidance distinguishes authorization or agent failure from a device failure and
notes that USBGuard D-Bus policy may deny a caller independently.

## Permanent actions remain disabled

The [permanent device policy audit](permanent-policy-audit.md) reproduces the
USBGuard 1.1.4 `applyDevicePolicy(permanent=true)` behavior in a disposable
Arch VM. The operation is an upsert that can replace existing rules, can leave
partial in-memory policy mutation after a save error, depends on
configuration not observable through D-Bus, and can commit after a client
timeout or delayed authorization. The API exposes no durable rule identity,
provenance or removal path. Enabling permanent action would weaken the guard
and rule-provenance guarantees, so the operation is refused before dispatch.

## Privacy

- Serial numbers, device hashes, parent hashes and raw policy text are masked
  by default across views, events, diagnostics, errors and modals.
- `v` reveals values for the current view only and resets on tab change. The UI
  marks reveal in the header and footer.
- Domain debug output redacts sensitive values. Metadata and topology records
  do not store serials or hashes.
- Hashes and descriptors are identifying values, not secrets or trust proofs.
  Masking reduces accidental disclosure through screens, logs or modal text; it
  is not a defense against a local observer with access to the process or the
  USBGuard daemon.
- Event history is in memory only, bounded to 512 entries and cleared on exit.
  The application writes no logs or configuration files.

## Terminal and input safety

Variable text is sanitized before rendering to remove control and bidirectional
format characters where possible. The terminal guard captures exact termios
state and restores raw mode, alternate screen, cursor visibility and the
previous screen on normal exit, errors, resize, panic and external SIGTERM,
SIGHUP or SIGINT. SIGKILL, SIGSTOP, SIGQUIT and fatal fault signals cannot be
handled; blocked terminal output can prevent cleanup.

Modal focus defaults to the safe action (Cancel or Close). Confirm and
Acknowledge require explicit activation. Rule removal requires typing the
exact rule ID before Confirm is enabled. Quit is blocked while a mutation is in
flight or a hold is active.

## Validation limits and reporting

This document describes the intended boundary and the tested behaviors. It
does not claim production readiness or full hardware validation. Known
unverified scenarios are listed in [validation](validation.md), including
physical TTY sessions, actual SSH PTYs, host default-policy Polkit mutation
prompts, real hardware topology, graphical Polkit agents, aarch64 and
future USBGuard versions.

Security issues can be reported privately to the maintainer at
`ricardocastro.developer@gmail.com`. Include the version, environment,
reproduction steps and whether any host USBGuard, Polkit or D-Bus configuration
was involved. Do not include real device serials, hashes or authentication
material in public issue reports.
