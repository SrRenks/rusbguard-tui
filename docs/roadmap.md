---
title: "Roadmap"
description: "Current status, deferred work and validation limits"
status: "Published"
owner: "SrRenks"
last_updated: "2026-12-29"
review_cycle: "quarterly"
audience: "users, maintainers"
tags: ["roadmap", "status"]
---
<!-- type: reference -->

# Roadmap

This page tracks the current scope, deferred work and validation limits for
`rusbguard-tui` 0.5.0. See [architecture](architecture.md) for the design and
[validation](validation.md) for evidence and validation limits.

## Current release: 0.5.0

| Area | Status |
| --- | --- |
| D-Bus-only backend | Implemented, private-bus contract tested |
| Guarded temporary allow and block | Implemented with confirmation, preflight, reconciliation and hold |
| Devices tree view | Implemented and enabled by default; hubs, docks and downstream devices appear as a hierarchy |
| Device placement | Implemented with a colored single-character `Place` column and Inspector evidence: internal, external, hub/dock and unknown |
| Device placement order | Implemented: external first, internal last, unknown between and root hub last in flat list; tree siblings ordered |
| Device filters and sorting | Implemented: `f` column filters, sort fields, direction, live counts, `o` order toggle and `c` column presets |
| Responsive Devices layout | Implemented: landscape side split, vertical bottom Inspector, narrow table-only |
| Global search | Implemented with `/` across Devices, Events, Rules and Diagnostics |
| Events and Rules filters | Implemented on `f` with live match counts and column-based values |
| Devices flat list | Implemented via `t` toggle |
| Session-only rule removal | Implemented; existing daemon rules remain protected |
| Permanent device actions | Automatic mutation disabled by [decision 0002](decisions/0002-permanent-device-actions-disabled.md); Shift+A/B shows a read-only warning and version-gated CLI command |
| TTY Polkit fallback | Implemented as default `--auth-agent auto`: session agent on desktop, temporary exact-process `pkttyagent` on local TTY, terminal suspend/resume and cleanup; `external` override remains |
| Device details, privacy masking and reveal | Implemented in both Devices views |
| Inspector recent events | Implemented: up to four recent session events for the selected device |
| Rules, events and diagnostics | Implemented; diagnostics reports Polkit and terminal facts |
| Theme and color controls | Implemented with `NO_COLOR`, ANSI, 256 and truecolor modes |
| Arch packaging and deterministic archive | Implemented; see [packaging](packaging.md) |
| Validation | 248 automated tests plus retained 0.2.0 VM and host evidence |

## Deferred and blocked

| Item | Reason |
| --- | --- |
| Permanent allow and block | USBGuard 1.1.4 upserts rules, can leave partial in-memory changes after save failure, hides persistence configuration and lacks provenance or removal identity. |
| Existing daemon rule removal | Persistence and provenance are unknown to the client. |
| Interface-level authorization | Interfaces share their USB device authorization in USBGuard. |
| Non-USB dock functions | DisplayPort Alt Mode and similar functions are outside USBGuard device authorization. |
| Real TTY/VM validation of default automatic TTY fallback | The default is `auto`; unit and PTY tests cover lifecycle, while physical TTY/VM validation remains in the validation page. |
| Config-file themes or keymaps | Not needed for current operation; no configuration file is written. |
| Command palette | Deferred extended UX work; search and filtering are implemented. |
| AUR publication | Pending reopening of AUR account registrations after the AUR malware incident and owner approval. |

---

## See also

- [Architecture](architecture.md)
- [Validation](validation.md)
- [Changelog](../CHANGELOG.md)
- [Decisions](decisions/index.md)

---

[← Back to docs index](index.md)
