---
title: "ADR-0001: D-Bus-only backend"
description: "Use USBGuard D-Bus as the only backend transport"
status: "Published"
owner: "SrRenks"
last_updated: "2026-12-27"
review_cycle: "quarterly"
audience: "contributors, reviewers"
tags: ["adr", "architecture", "dbus"]
---
<!-- type: reference -->

# ADR-0001: D-Bus-only backend

| Field | Value |
| --- | --- |
| Status | Accepted |
| Date | 2026-12-25 |
| Supersedes | None |
| Superseded by | None |

## Context

USBGuard exposes a D-Bus service, a command-line client and a native IPC socket.
The application runs as a non-root user and must avoid shelling out, privilege
escalation, configuration edits and transport-specific mutation paths.

## Decision

Use the system D-Bus service `org.usbguard1` through zbus as the only backend
transport. Reads use normal activation flags; temporary device mutations use
`NO_AUTO_START` and `ALLOW_INTERACTIVE_AUTH` and always pass `permanent=false`.
The application does not call `usbguard`, `sudo`, `pkexec`, native sockets or
systemd, and it does not manage Polkit agents.

## Consequences

- Authorization stays with USBGuard and Polkit policy; the application cannot
  bypass daemon rules through a client shortcut.
- The application works consistently over local desktop, TTY and SSH sessions
  with an external Polkit agent.
- Some USBGuard CLI features are unavailable; the client exposes only the D-Bus
  contract described in [architecture](../architecture.md).
- Backend behavior is covered by private-bus contract tests instead of a live
  host service.

## References

- [Architecture](../architecture.md)
- [Security model](../security.md)
- [Validation](../validation.md)

---

## See also

- [Decisions index](index.md)
- [Architecture](../architecture.md)
- [Security model](../security.md)

---

[← Back to docs index](../index.md)
