---
title: "ADR-0003: Devices tree view enabled by default"
description: "Integrate USB topology into the Devices tab as the default view"
status: "Published"
owner: "SrRenks"
last_updated: "2026-12-27"
review_cycle: "quarterly"
audience: "contributors, reviewers"
tags: ["adr", "ui", "topology"]
---
<!-- type: reference -->

# ADR-0003: Devices tree view enabled by default

| Field | Value |
| --- | --- |
| Status | Accepted |
| Date | 2026-12-27 |
| Supersedes | None |
| Superseded by | None |

## Context

In 0.2.0, USB topology lived in a separate Topology tab reached with `5`. The
tree rendered hubs and downstream devices correctly, but operators looking at
the default Devices tab did not see the hierarchy of connected hubs and docks.
A live host session showed the USB2.0 Hub and USB3.0 Hub and their downstream
devices in the tree, while the default screen showed a flat list.

## Decision

Integrate topology into the Devices tab as a view mode and make tree view the
default:

- Devices opens in tree view; `t` toggles between tree and flat list.
- Both views share device selection as far as possible, details, privacy
  masking, confirmation and allow/block actions.
- Both views keep the original Devices table columns, target status colors,
  reject notes and inspector split; tree rows add tree connectors and fold
  markers in the Device column.
- Tree view keeps fold controls (`Left`, `Right`, `Space`), placeholder hubs,
  the unplaced group, hub warnings and a compact path label in the Device
  column for deep or narrow terminals.
- Remove the separate Topology tab and the `5` shortcut.
- Initial selection falls back to the first actionable tree node when the first
  visible node is a placeholder.

## Consequences

- Hubs and docks are visible immediately after start without a hidden tab.
- The tab bar has four tabs: Devices, Events, Rules, Diagnostics.
- Users who want compact ID/status/VID:PID rows press `t` for the list view.
- Toggling views maps selection by USBGuard device ID; placeholder and unplaced
  group selections have no flat-list equivalent.
- Documentation, tests and help text describe four tabs and the `t` toggle.

## References

- [Getting started](../getting-started.md)
- [Architecture](../architecture.md)
- [Changelog](../../CHANGELOG.md)

---

## See also

- [Decisions index](index.md)
- [Getting started](../getting-started.md)
- [Architecture](../architecture.md)
- [Changelog](../../CHANGELOG.md)

---

[← Back to docs index](../index.md)
