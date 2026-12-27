---
title: "Documentation"
description: "Entry point for rusbguard-tui documentation, validation and evidence"
status: "Reference"
owner: "SrRenks"
last_updated: "2026-12-27"
review_cycle: "quarterly"
audience: "users, maintainers, reviewers, operators"
tags: ["index"]
---
<!-- type: reference -->

# Documentation

`rusbguard-tui` 0.2.0 is a non-root Rust terminal interface for USBGuard over
D-Bus/Polkit. Start with the [README](../README.md) for installation, keys and
usage. The documents below describe the architecture, security boundary,
validation evidence, benchmarks, packaging and release notes.

| Document | Purpose |
| --- | --- |
| [Architecture](architecture.md) | Layers, D-Bus backend, worker/engine guard, TUI views, topology and terminal loop. |
| [Security model](security.md) | Security invariants, Polkit boundary, disabled permanent actions, privacy and limitations. |
| [Validation and evidence](validation.md) | Automated tests, host/terminal checks, VM validation, package checks and unverified scenarios. |
| [Benchmarks](benchmarks.md) | Rust-versus-Go startup, memory, CPU and size measurements, idle-redraw improvement and limits. |
| [Permanent device policy audit](permanent-policy-audit.md) | USBGuard 1.1.4 `applyDevicePolicy(permanent=true)` findings and rationale for keeping permanent actions disabled. |
| [Packaging and release process](packaging.md) | Arch PKGBUILD metadata, deterministic archive, build/install and release procedure. |
| [Release notes for v0.2.0](release-notes-v0.2.0.md) | Highlights, installation, validation summary and known limitations. |
| [Validation and benchmark evidence](../evidence/README.md) | Retained logs, result JSON, VM harnesses and benchmark scripts. |
| [Project TODO and roadmap](../TODO.md) | Completed scope, deferred improvements, limitations and owner release checklist. |

---

[Back to README](../README.md)
