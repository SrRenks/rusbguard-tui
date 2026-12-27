---
title: "Security model"
description: "Security invariants, authorization, privacy and terminal safety"
status: "Published"
owner: "SrRenks"
last_updated: "2026-12-27"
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

- D-Bus is the only backend transport. The application does not invoke the
  `usbguard` CLI, `sudo`, `pkexec`, a native IPC socket or systemd.
- The binary refuses effective UID 0 before terminal or D-Bus use.
- The application does not edit USBGuard, Polkit, D-Bus, udev, systemd or ACL
  configuration, and it does not manage authentication agents.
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

## Authorization

Reads use the default USBGuard policy for an active local session. Mutation
methods use `NO_AUTO_START` and `ALLOW_INTERACTIVE_AUTH`, so Polkit can prompt
through an external agent. Permission failures distinguish authorization or
missing-agent failure from backend or device failure. If no agent is available
in a TTY or SSH session, the operator can run `pkttyagent --process $(pgrep -x
rusbguard-tui)` in another terminal.

Permanent device allow and block are disabled in the domain, backend, UI and
help. USBGuard 1.1.4 permanent calls upsert existing rules, can leave in-memory
policy mutations after save failures, depend on daemon configuration not visible
over D-Bus and can complete after a client timeout. Existing daemon rules have
unknown provenance and cannot be removed. See
[permanent actions decision](decisions/0002-permanent-device-actions-disabled.md).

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
cleanup.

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
[evidence](../evidence/README.md). Physical TTY prompts, host SSH PTY sessions,
host default-policy mutation prompts, real hardware docks, graphical Polkit
agents, aarch64 and future USBGuard versions remain unverified. See
[validation](validation.md).

---

## See also

- [Permanent actions decision](decisions/0002-permanent-device-actions-disabled.md)
- [Architecture](architecture.md)
- [Validation](validation.md)

---

[← Back to docs index](index.md)
