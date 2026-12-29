---
title: "ADR-0004: TTY Polkit fallback and manual permanent warning"
description: "Opt-in temporary TTY agent fallback and read-only permanent-policy command preview"
status: "Published"
owner: "SrRenks"
last_updated: "2026-12-28"
review_cycle: "quarterly"
audience: "operators, reviewers"
tags: ["adr", "polkit", "security", "tty"]
---
<!-- type: reference -->

# ADR-0004: TTY Polkit fallback and manual permanent warning

| Field | Value |
| --- | --- |
| Status | Accepted |
| Date | 2026-12-28 |
| Supersedes | None |
| Superseded by | None |

## Context

The earlier authorization model relied on an existing desktop or external
Polkit agent. In a local TTY or SSH session, the operator had to start
`pkttyagent` manually for the application process. The 2026 review of systemd,
PackageKit and fwupd showed the common fallback pattern: spawn
`pkttyagent --fallback` for the application process only when needed, use
`--notify-fd` to observe registration, and clean up the child after the
request.

A TUI prompt cannot paint over an active alternate-screen raw-mode terminal.
The fallback therefore has to suspend the terminal, let `pkttyagent` prompt,
and restore and redraw the TUI afterwards. The application must not read,
store or log the password.

The permanent-policy decision in ADR-0002 remains in force: the application
does not execute permanent allow or block mutations. Shift+A and Shift+B had
no action. The useful manual path is a read-only warning screen that explains
why the action is not executed, shows the selected device and the exact
upstream command, and includes a large risk warning. The displayed command
must not be confused with another USBGuard CLI version, so the screen checks
`usbguard --version` and shows the command only when it reports 1.1.4.

## Decision

- Add `--auth-agent external|auto`, defaulting to `auto`. Desktop sessions keep
  using their existing session agent; local TTY sessions get the temporary
  terminal agent without extra flags. `external` remains an explicit override.
- In auto mode, use a temporary `pkttyagent` only when:
  - stdin, stdout and stderr are terminals;
  - `DISPLAY` and `WAYLAND_DISPLAY` are unset or blank;
  - `pkttyagent` is found in `PATH`;
  - the user has already confirmed a guarded temporary mutation.
- Suspend raw mode and the alternate screen before starting the agent. Spawn
  `pkttyagent --notify-fd <fd> --process <pid>,<starttime>`, wait for
  registration, send one guarded mutation without retry, stop and reap the
  agent, then restore and reset the terminal.
- Do not pass `--fallback` in auto mode. The agent is bound to the exact
  application process and must answer on the TTY where the user is typing,
  even when another session has a desktop agent. This follows the exact-subject
  pattern used by treeland and the terminal-preferred behavior described in
  systemd's `SYSTEMD_POLKIT_AGENT_FALLBACK=0` discussion.
- Print a short terminal notice before the prompt so the operator knows to type
  the account password and press Enter, or press Ctrl+C to cancel.
- Fail closed before dispatch if the agent cannot start or register. Keep the
  existing timeout, unknown-outcome hold and reconciliation rules.
- Add a read-only Shift+A or Shift+B screen on the Devices tab. It has only a
  Back action; it creates no offer or confirmation and sends no mutation.
- The warning shows the selected device ID, label, VID:PID and current target,
  explains the upsert, save, timeout and append-rule limitations, and displays
  the exact `usbguard allow-device -p <id>` or
  `usbguard block-device -p <id>` command with a large at-your-own-risk warning.
- Run `usbguard --version` only for this warning preview. Show the command only
  when the reported version is exactly 1.1.4; otherwise withhold it and show
  the detected or unavailable version.

## Consequences

- Existing desktop workflows are unchanged and use the session agent. Local
  TTY sessions automatically use the temporary terminal agent; `external`
  preserves the previous external-agent-only behavior.
- Automatic fallback is limited to temporary mutations that already passed the
  guarded offer, confirmation and fresh preflight path. It does not add a
  permanent mutation or a CLI mutation path.
- Password input stays inside `pkttyagent` and Polkit. The application never
  handles credentials.
- The prompt is bound to the exact application process and appears in the
  terminal where the TUI runs; a desktop session agent does not silently take
  the prompt while the user is on a VT or TTY.
- The warning is documentation and a copyable preview only. Operators remain
  responsible for policy inspection, backups, validation and rollback when
  running USBGuard commands themselves.
- The read-only CLI version check is the only `usbguard` subprocess for the
  warning. It does not authorize or execute policy changes.
- The command preview is intentionally withheld for other USBGuard versions;
  operators must consult the matching upstream version.
- Automated coverage includes agent lifecycle, version parsing, warning modal
  tests and terminal suspend/resume PTY tests. Physical TTY and VM validation
  of automatic fallback remains tracked in [validation](../validation.md).

## References

- [D-Bus-only backend](0001-dbus-only-backend.md)
- [Permanent device actions disabled](0002-permanent-device-actions-disabled.md)
- [Security model](../security.md)
- [Validation](../validation.md)
- [systemd terminal agent preference discussion](https://github.com/systemd/systemd/pull/44750)
- [treeland exact-process TTY agent registration](https://github.com/linuxdeepin/treeland/pull/1800)

---

## See also

- [Decisions index](index.md)
- [Security model](../security.md)
- [Validation](../validation.md)

---

[← Back to docs index](../index.md)
