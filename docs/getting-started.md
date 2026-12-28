---
title: "Getting started"
description: "Build, install, run and operate rusbguard-tui"
status: "Published"
owner: "SrRenks"
last_updated: "2026-12-28"
review_cycle: "quarterly"
audience: "users, new contributors"
tags: ["tutorial", "installation", "usage"]
---
<!-- type: tutorial -->

# Getting started

This guide covers prerequisites, installation, first run, Devices tree usage and
Polkit authorization for `rusbguard-tui` 0.3.0.

## Prerequisites

- Linux x86_64. Arch Linux is the validated distribution.
- A running USBGuard D-Bus service (`org.usbguard1`, service
  `usbguard-dbus.service`). USBGuard owns rule parsing, matching and device
  authorization.
- A normal non-root user session. The binary refuses effective UID 0.
- Polkit authorization for temporary device actions. Reads need an active local
  session; mutations need an interactive Polkit agent.
- Rust 1.89 or newer when building from source.

## Build from source

```sh
$ git clone https://github.com/SrRenks/rusbguard-tui.git
$ cd rusbguard-tui
$ cargo build --release --locked
$ sudo install -Dm0755 target/release/rusbguard-tui /usr/local/bin/rusbguard-tui
```

Run the installed binary as a normal user, not with `sudo`.

For the Arch package, place the deterministic source archive beside
`packaging/PKGBUILD` and run `makepkg --cleanbuild`. See
[packaging](packaging.md) for archive generation, checksum verification and
installation.

## First run

```sh
$ rusbguard-tui --version
$ rusbguard-tui --probe
$ rusbguard-tui
```

`--probe` performs one read-only D-Bus query and prints device and rule counts,
the implicit policy target, parsed device identities and reject-check status. It
does not request a mutation.

The TUI opens on the Devices tab in tree view. Root hubs, hubs, docks and
downstream devices appear as a tree with connectors in the standard Devices
table, keeping its ID, status color, VID:PID, port, reject and details fields.
Select a row to inspect it in the details pane, press `t` for the flat device
list, and press `t` again to return to the tree.

## Controls

| Key | Action |
| --- | --- |
| `1`..`4` | Devices, Events, Rules, Diagnostics |
| `Tab`, `Shift+Tab` | Next or previous tab |
| `Up`, `k` / `Down`, `j` | Select rows |
| `Left`, `Right`, `Space` | In Devices tree: collapse, expand or move to parent/first child; toggle fold |
| `t` | On Devices: toggle tree and flat list views |
| `Enter`, `i` | Toggle device details or inspector |
| `a`, `b` | Request temporary allow or block for the selected device |
| `x` | On Rules: request removal of a session-added rule |
| `v` | Toggle sensitive-value reveal for the active view |
| `h` | Review an active mutation hold |
| `?` | Open keyboard help |
| `r` | Request an immediate refresh |
| `PgUp`, `PgDn` | Scroll details, help or a modal |
| `q`, `Ctrl+C` | Quit when no mutation or hold is active |

Actions apply to the selected USB device only. Selecting a hub and blocking it
warns about downstream USBGuard devices; the operation is not recursive.
Interfaces belong to their device and have no separate action. Placeholder
nodes that are not USBGuard devices cannot be acted on.

Confirmations focus Cancel first. Use arrows, `Tab` or `Shift+Tab` to move
focus, `Enter` to activate, and `Esc` to cancel. Rule removal requires typing
the exact rule ID before Confirm is enabled.

## Polkit in TTY and SSH sessions

The application uses the external Polkit agent and never starts or manages one.
Desktop sessions normally use the desktop agent. In a TTY or SSH session with
no agent, run `pkttyagent` in another terminal for the application process:

```sh
$ pkttyagent --process $(pgrep -x rusbguard-tui)
```

Use `--fallback` if an agent may already exist. The Diagnostics tab reports
display and terminal facts, `pkttyagent` availability and guidance without
claiming that an agent is running.

## Privacy

Serials, device hashes, parent hashes and raw rules are masked by default
across views, events, diagnostics and modals. Press `v` to reveal them for the
current tab; the setting resets on tab change. Reveal status appears in the
header and footer.

## Build, test and lint

```sh
$ cargo fmt --check
$ cargo clippy --all-targets --locked --offline -- -D warnings
$ cargo test --locked --offline --all-targets
$ cargo test --locked --offline --doc
$ cargo build --release --locked
$ cargo build --release --locked --target x86_64-unknown-linux-musl
```

## Project tour

| Path | Purpose |
| --- | --- |
| `src/` | Rust library and binary |
| `tests/` | D-Bus contract and capability-boundary tests |
| `docs/` | Project documentation |
| `docs/evidence/` | Retained validation and benchmark evidence |
| `packaging/` | Arch PKGBUILD |

## Next steps

- Read [architecture](architecture.md) to understand the D-Bus, worker and
  guarded mutation design.
- Read [security model](security.md) for the authorization and privacy
  boundaries.
- Check [roadmap](roadmap.md) for current status and deferred work.

---

## See also

- [Architecture](architecture.md)
- [Security model](security.md)
- [Packaging and release](packaging.md)
- [Validation](validation.md)

---

[← Back to docs index](index.md)
