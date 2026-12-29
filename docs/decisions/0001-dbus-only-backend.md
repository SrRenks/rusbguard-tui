---
title: "ADR-0001: D-Bus-only backend"
description: "Use USBGuard D-Bus as the only backend transport"
status: "Published"
owner: "SrRenks"
last_updated: "2026-12-28"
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

Use the system D-Bus service `org.usbguard1` through zbus as the only mutation
backend transport. Reads use normal activation flags; temporary device
mutations use `NO_AUTO_START` and `ALLOW_INTERACTIVE_AUTH` and always pass
`permanent=false`. The application does not invoke `usbguard` for mutations,
`sudo`, `pkexec`, native sockets or systemd. [ADR-0004](0004-tty-polkit-fallback-and-manual-permanent-warning.md)
permits a read-only `usbguard --version` probe for the manual permanent-policy
warning and an explicitly enabled temporary `pkttyagent` for TTY mutations.

## Consequences

- Authorization stays with USBGuard and Polkit policy; the application cannot
  bypass daemon rules through a client shortcut.
- The application works over local desktop, TTY and SSH sessions with an
  external Polkit agent or the automatic temporary TTY fallback from ADR-0004.
- Some USBGuard CLI features are unavailable; the client exposes only the D-Bus
  contract described in [architecture](../architecture.md).
- Backend behavior is covered by private-bus contract tests instead of a live
  host service.

## References

- [Architecture](../architecture.md)
- [Security model](../security.md)
- [Validation](../validation.md)
- [TTY fallback and manual warning](0004-tty-polkit-fallback-and-manual-permanent-warning.md)

---

## See also

- [Decisions index](index.md)
- [Architecture](../architecture.md)
- [Security model](../security.md)

---

[← Back to docs index](../index.md)
