---
title: "Roadmap"
description: "Current status, deferred work and validation limits"
status: "Published"
owner: "SrRenks"
last_updated: "2026-12-27"
review_cycle: "quarterly"
audience: "users, maintainers"
tags: ["roadmap", "status"]
---
<!-- type: reference -->

# Roadmap

This page tracks the current scope, deferred work and validation limits for
`rusbguard-tui` 0.3.0. See [architecture](architecture.md) for the design and
[validation](validation.md) for evidence.

## Current release: 0.3.0

| Area | Status |
| --- | --- |
| D-Bus-only backend | Implemented, private-bus contract tested |
| Guarded temporary allow and block | Implemented with confirmation, preflight, reconciliation and hold |
| Devices tree view | Implemented and enabled by default; hubs, docks and downstream devices appear as a hierarchy |
| Devices flat list | Implemented via `t` toggle |
| Session-only rule removal | Implemented; existing daemon rules remain protected |
| Permanent device actions | Disabled by [decision 0002](decisions/0002-permanent-device-actions-disabled.md) |
| Device details, privacy masking and reveal | Implemented in both Devices views |
| Rules, events and diagnostics | Implemented; diagnostics reports Polkit and terminal facts |
| Theme and color controls | Implemented with `NO_COLOR`, ANSI, 256 and truecolor modes |
| Arch packaging and deterministic archive | Implemented; see [packaging](packaging.md) |
| Validation | 219 automated tests plus retained 0.2.0 VM and host evidence |

## Deferred and blocked

| Item | Reason |
| --- | --- |
| Permanent allow and block | USBGuard 1.1.4 upserts rules, can leave partial in-memory changes after save failure, hides persistence configuration and lacks provenance or removal identity. |
| Existing daemon rule removal | Persistence and provenance are unknown to the client. |
| Interface-level authorization | Interfaces share their USB device authorization in USBGuard. |
| Non-USB dock functions | DisplayPort Alt Mode and similar functions are outside USBGuard device authorization. |
| Automatic `pkttyagent` management | The security model requires a separate external agent. |
| Config-file themes or keymaps | Not needed for current operation; no configuration file is written. |
| Command palette, search and filter | Deferred extended UX work. |
| AUR publication | Pending account registration and owner approval. |

## Validation gaps

- Physical TTY logind and Polkit prompts, real host SSH PTY sessions and host
  default-policy mutation prompts.
- Real hardware docks, large device trees, hardware-rate signal floods and
  graphical Polkit agents.
- aarch64 packaging and future USBGuard versions.
- Live Rust-versus-Go backend and mutation benchmarks.
- GitHub-hosted CI results; local commands match the workflow.

---

## See also

- [Architecture](architecture.md)
- [Validation](validation.md)
- [Changelog](../CHANGELOG.md)
- [Decisions](decisions/index.md)

---

[← Back to docs index](index.md)
