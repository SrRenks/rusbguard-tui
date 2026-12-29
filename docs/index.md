---
title: "Documentation"
description: "Entry point for rusbguard-tui documentation"
status: "Published"
owner: "SrRenks"
last_updated: "2026-12-28"
review_cycle: "quarterly"
audience: "users, maintainers, operators"
tags: ["index"]
---
<!-- type: reference -->

# Documentation

`rusbguard-tui` is a non-root Rust terminal interface for USBGuard over D-Bus.
This index lists the project documentation by purpose. Start with
[getting started](getting-started.md) for installation and controls, or read
[architecture](architecture.md) for the design.

## Tutorials

| Document | Audience | Description |
| --- | --- | --- |
| [Getting started](getting-started.md) | Users, new contributors | Build or install the application, run it, use the Devices tree, and handle Polkit prompts. |

## Explanation

| Document | Audience | Description |
| --- | --- | --- |
| [Architecture](architecture.md) | Contributors, reviewers | Layers, D-Bus backend, guarded mutation flow, TTY Polkit fallback, manual permanent warning, Devices views and worker/terminal model. |
| [Security model](security.md) | Operators, reviewers | Security invariants, authorization boundary, temporary TTY agent, privacy and terminal safety. |

## How-to

| Document | Audience | Description |
| --- | --- | --- |
| [Packaging and release](packaging.md) | Maintainers, packagers | Build the deterministic source archive, Arch package and release artifacts. |

## Reference

| Document | Audience | Description |
| --- | --- | --- |
| [Roadmap](roadmap.md) | Users, maintainers | Completed scope, deferred work and validation limits. |
| [Repository map](repository-map.md) | Contributors | Directory layout, modules, entry points and conventions. |
| [Validation](validation.md) | Reviewers, operators | Test commands, coverage, validation evidence and unverified scenarios. |
| [Validation checklist](validation-checklist.md) | Contributors | Required checks before declaring a change complete. |
| [Benchmarks](benchmarks.md) | Reviewers | Startup, memory, CPU and size measurements with limits. |
| [Evidence](evidence/index.md) | Reviewers, operators | Retained validation logs, benchmark samples, VM harnesses and policy-audit data. |
| [Decisions](decisions/index.md) | Contributors, reviewers | Architecture decision records, including D-Bus-only operation, disabled permanent actions, TTY fallback and manual permanent warning. |

## Project files

- [README](../README.md) - project overview and quick start.
- [CHANGELOG](../CHANGELOG.md) - release history.
- [LICENSE](../LICENSE) - MIT license.

## Quick navigation

- First run: [getting started](getting-started.md)
- Design: [architecture](architecture.md)
- Security boundaries: [security model](security.md)
- Current status: [roadmap](roadmap.md)
- Release checks: [validation checklist](validation-checklist.md)

---

## See also

- [README](../README.md)
- [Changelog](../CHANGELOG.md)
- [Evidence](evidence/index.md)

---

[← Back to README](../README.md)
