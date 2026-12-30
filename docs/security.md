---
title: "Security model"
description: "Security invariants, authorization, privacy and terminal safety"
status: "Published"
owner: "SrRenks"
last_updated: "2026-12-28"
review_cycle: "quarterly"
audience: "operators, reviewers"
tags: ["security", "authorization", "privacy"]
---
<!-- type: explanation -->

# Security model

`rusbguard-tui` is a non-root D-Bus client for USBGuard. It is designed to make
temporary device authorization changes explicit and observable, while refusing
operations that cannot meet its provenance and reconciliation guarantees.

## Invariants

- D-Bus is the only mutation backend transport. The application does not invoke
  the `usbguard` CLI for mutations, `sudo`, `pkexec`, `run0`, a native IPC
  socket or systemd. ADR-0004 documents the read-only `usbguard --version`
  check for the manual warning and the temporary TTY agent.
- The binary refuses effective UID 0 before terminal or D-Bus use.
- The application does not edit USBGuard, Polkit, D-Bus, udev, systemd or ACL
  configuration. It does not manage desktop authentication agents.
- Auto authorization uses an existing desktop or external session agent when
  available. On a local TTY it starts a temporary `pkttyagent` bound to the exact
  application process only for one confirmed temporary mutation without
  `DISPLAY`/`WAYLAND_DISPLAY`, after suspending the TUI. The child is reaped,
  parent-death cleanup is enabled, and the application never reads credentials.
- Every mutation passes through a fresh read, single-use offer, explicit
  default-Cancel confirmation, fresh preflight, one backend call and
  reconciliation. There is no automatic retry.
- Ambiguous mutation outcomes enter a hold that blocks further mutations until
  a fresh higher-revision snapshot reconciles it and the user acknowledges it.
- Reject analysis fails closed. Selector probe failures and unparseable reject
  rules block allow actions; rule conditions are not evaluated locally.
- Sysfs metadata and topology are read-only and informational. Port paths and
  VID:PID are validated before use; missing or mismatched metadata never grants
  authorization or hides a USBGuard device.
- Device placement is a display-only heuristic based on USBGuard connect type,
  sysfs `removable` and port path. It can report internal, external, hub/dock or
  unknown, and is never used for authorization or rule matching.
- Search and filtering operate only on displayed or masked text; hidden
  sensitive values are not matched until reveal is active.

## Authorization

Reads use the default USBGuard policy for an active local session. Mutation
methods use `NO_AUTO_START` and `ALLOW_INTERACTIVE_AUTH`, so Polkit can prompt
through a desktop, external or temporary TTY agent. Permission failures
distinguish authorization or missing-agent failure from backend or device
failure. If no agent is available in a TTY or SSH session, the operator can run
`pkttyagent --process $(pgrep -x rusbguard-tui) --fallback` in another terminal.
Auto mode binds the temporary agent to the exact application process and omits
`--fallback`, so the prompt appears in the terminal where the user is typing
instead of being routed to a graphical session agent. The terminal prints
password instructions before the prompt. Auto mode fails closed before dispatch
if the agent cannot start or register, and it keeps the single-dispatch,
timeout and hold rules.

Quit cancellation follows the same boundary: unconfirmed offers and temporary
TTY authentication requests can be cancelled before dispatch, while a mutation
already sent to USBGuard cannot be reverted. Pending external authorization and
mutation holds offer Wait or explicit Quit anyway; quitting does not claim a
rollback, and the next start reconciles USBGuard state.

Permanent device allow and block are disabled in the domain, backend, UI and
help. USBGuard 1.1.4 permanent calls upsert existing rules, can leave in-memory
policy mutations after save failures, depend on daemon configuration not visible
over D-Bus and can complete after a client timeout. Existing daemon rules have
unknown provenance and cannot be removed. See
[permanent actions decision](decisions/0002-permanent-device-actions-disabled.md).
The Shift+A/Shift+B warning is read-only: it runs only `usbguard --version` to
verify CLI 1.1.4, withholds the command on mismatch or failure, and never
executes the displayed `allow-device -p` or `block-device -p` command.

## Privacy

Serials, device hashes, parent hashes and raw policy text are masked across
views, events, diagnostics, errors and modals. Press `v` to reveal values for
the active tab; the setting resets on tab change. Domain debug implementations
redact sensitive values, and metadata and topology records do not store serials
or hashes. Event history is in memory, bounded to 512 entries and cleared on
exit; the application writes no log or configuration files.

Hashes and descriptors are identifying values, not secrets or trust proofs.
Masking reduces accidental screen disclosure; it does not protect against a local
observer with access to the process or the USBGuard daemon.

## Terminal and input safety

Variable text is sanitized before rendering. The terminal guard restores raw
mode, alternate screen, cursor visibility and termios after normal exit, errors,
resize, panic and external SIGTERM, SIGHUP or SIGINT. SIGKILL, SIGSTOP,
SIGQUIT and fatal faults cannot be caught, and blocked output can prevent final
cleanup. During TTY auth fallback the guard suspends the alternate
screen and raw mode, restores normal terminal attributes for the agent prompt,
and re-enters a cleared full-screen redraw after the agent is stopped and
reaped. Signals during the suspended prompt stop the agent and restore the
terminal before exit.

Modal focus starts on Cancel or Close. Rule removal requires typing the exact
rule ID before Confirm is enabled. Quit is blocked while a mutation is in flight
or a hold is active.

## Reporting

Report suspected vulnerabilities privately to `ricardocastro.developer@gmail.com`
with the version, environment, reproduction steps and any relevant USBGuard,
Polkit or D-Bus configuration. Do not include real serials, hashes,
authentication material or host secrets in public reports.

## Validation limits

The model is covered by unit, private-bus, PTY and compile-fail tests, with
disposable VM validation from the 0.2.0 release retained under
[evidence](evidence/index.md). Physical TTY prompts, host SSH PTY sessions,
host default-policy mutation prompts, real hardware docks, graphical Polkit
agents, aarch64 and future USBGuard versions remain unverified. See
[validation](validation.md).

---

## See also

- [Permanent actions decision](decisions/0002-permanent-device-actions-disabled.md)
- [TTY fallback and manual warning](decisions/0004-tty-polkit-fallback-and-manual-permanent-warning.md)
- [Architecture](architecture.md)
- [Validation](validation.md)

---

[← Back to docs index](index.md)
