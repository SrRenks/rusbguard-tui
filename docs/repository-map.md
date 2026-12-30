---
title: "Repository map"
description: "Directory layout, modules and entry points"
status: "Published"
owner: "SrRenks"
last_updated: "2026-12-28"
review_cycle: "quarterly"
audience: "contributors"
tags: ["reference", "structure"]
---
<!-- type: reference -->

# Repository map

This page maps the repository layout, source modules and main entry points for
contributors.

## Top level

| Path | Purpose |
| --- | --- |
| `src/` | Rust library and binary |
| `tests/` | D-Bus contract and capability-boundary tests |
| `docs/` | Project documentation, starting at [index](index.md); evidence under [`docs/evidence/`](evidence/index.md) |
| `packaging/` | Arch PKGBUILD |
| `README.md` | Project entry point |
| `CHANGELOG.md` | Release history |
| `Cargo.toml`, `Cargo.lock` | Crate metadata and locked dependencies |
| `.github/workflows/ci.yml` | Formatting, Clippy, tests, doctests and release build |

## Source modules

| Module | Responsibility |
| --- | --- |
| `src/main.rs` | Entry point, non-root check, argument parsing and headless probe |
| `src/lib.rs` | Public crate modules and shared entry types |
| `src/backend/` | D-Bus proxies, mutation calls, signal stream and read-only sysfs metadata |
| `src/domain/` | Device, rule, metadata, placement, topology, reject analysis, guard, engine and state |
| `src/domain/topology/` | Port path validation, ordering and interface parsing |
| `src/worker.rs`, `src/worker/` | Worker thread, runtime, refresh loop, reconnects and command handling |
| `src/ui/app.rs`, `src/ui/app/` | UI state, tabs, Devices view mode, key handling, search filtering, actions and topology selection |
| `src/ui/views/` | ratatui views for Devices list/tree, Events, Rules, Diagnostics, details and modals |
| `src/ui/theme.rs`, `src/ui/privacy.rs` | Color selection and sensitive-value masking |
| `src/ui/filter.rs` | Devices column filters, sorting, ordering and column presets |
| `src/ui/tab_filter.rs` | Events and Rules column filter state and values |
| `src/ui/session.rs` | Polkit and terminal-session diagnostics, TTY fallback eligibility and read-only USBGuard CLI version probe |
| `src/runtime.rs`, `src/terminal.rs` | Terminal loop, signal watcher, TTY confirmation flow and termios guard |
| `src/terminal_guard.rs` | Raw-mode/alternate-screen restore and suspend/resume for external prompts |
| `src/tty_agent.rs` | Temporary `pkttyagent` registration, cleanup and parent-death handling |

## Data flow

```text
USBGuard D-Bus -> backend -> worker/engine -> ReadOnlyState -> App -> ratatui views
                                   ^                |
                                   |                v
                         guarded commands <- confirmation and offers
```

## Tests and evidence

| Path | Contents |
| --- | --- |
| `tests/dbus_contract.rs` | Private-bus D-Bus contract tests |
| `tests/capability_boundary.rs` | UI and terminal capability scans; approved worker commands |
| `src/**` test modules | Unit, UI and PTY tests; compile-fail doctests in domain/action_guard |
| `docs/evidence/benchmarks/` | Benchmark script, samples and artifacts |
| `docs/evidence/release/` | Validation, package, host and terminal logs |
| `docs/evidence/vm/` | Alpine, Arch and permanent-audit harnesses and results |
| `docs/evidence/permanent-policy-audit/` | Structured results and upstream USBGuard excerpts |

## Conventions

- Rust 2024 edition, MSRV 1.89; `rustfmt` and Clippy with `-D warnings`.
- D-Bus and domain code stay independent from UI presentation.
- UI modules must not reference backend or raw mutation capabilities; see
  [architecture](architecture.md).
- Documentation follows the project docs standard with frontmatter, Diátaxis
  type tags and relative links.
- Use conventional commits. Do not commit generated build output or local
  agent state.

---

## See also

- [Architecture](architecture.md)
- [Validation checklist](validation-checklist.md)
- [Getting started](getting-started.md)

---

[← Back to docs index](index.md)
