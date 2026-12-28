---
title: "VM harnesses"
description: "Reproducible QEMU validation harnesses under docs/evidence/vm"
status: "Published"
owner: "SrRenks"
last_updated: "2026-12-28"
review_cycle: "quarterly"
audience: "reviewers, operators"
tags: ["evidence", "vm", "qemu"]
---
<!-- type: reference -->

# Disposable VM harnesses

These scripts reproduce the disposable QEMU VM validation recorded in
[`docs/validation.md`](../../validation.md). They are test harnesses, not
product code, and do not modify host USBGuard, Polkit, D-Bus, udev, systemd or
network configuration.

## Common setup

- QEMU TCG (`qemu-system-x86_64`), Python 3 and standard Linux command-line
  tools are required. The harnesses boot live ISOs and use QEMU user-mode
  networking and local temporary HTTP servers.
- Set `USBGUARD_WORKSPACE` to the directory containing the
  `usbguard-tui-rs` checkout (default `/workspace`).
- Guest ISOs, temporary SSH keys, shared payload directories and generated VM
  files are not committed. Stage those under `<workspace>/.harness/` and
  `<workspace>/.downloads/` as referenced by the scripts.
- Replace `<test-password>` in setup and driver commands with a
  disposable-guest-only password before rerunning. Never use a real password,
  host key or personal credential.
- The `permanent` scripts create a temporary SSH key at
  `<workspace>/.harness/perm/arch_ssh_key`; the Alpine and Arch harnesses use a
  staging share directory. Public keys in historical logs are redacted; private
  keys are never committed.
- Harness outputs are written under `docs/evidence/vm/results/` and
  `docs/evidence/permanent-policy-audit/` in the checkout.

## Alpine 3.23 (`alpine/`)

`alpine_full.py` boots the Alpine virtual ISO, installs D-Bus, USBGuard,
usbguard-dbus, udev, Polkit and Python in the guest, configures the documented
test-only Polkit rule because Alpine live has no logind session, and drives the
TUI through `drive_tui.py` for seven scenarios.

- `49-usbguard-test-active-session.rules` and `org.usbguard1.conf` are the
  test-only Polkit and D-Bus policy fixtures for the guest.
- The guest uses a non-root `tester` user and virtual QEMU USB keyboard/mouse
  devices. Device serials and hashes are extracted at runtime and replaced with
  `SYNTHETIC-QEMU-*` markers in retained logs.
- Redacted output JSON and the retained run log are in
  `results/alpine/`.

## Arch Linux (`arch/`)

`arch_full.py` boots a disposable Arch Linux live ISO, sets up local tty2
(`tester`) and tty3 (`viewer`) logind sessions, uses the default Polkit policy
and default USBGuard services, and drives the TUI through `arch_drive_tui.py`
with `session_agent.py`.

- It expects the Arch live ISO and extracted kernel/initramfs under
  `<workspace>/.downloads/`; adjust paths in the script for another layout.
- It exercises logind local active sessions without a test Polkit rule.
- Retained redacted result JSON and the driver stdout log are in
  `results/arch/`. This suite was not re-run during final repository
  preparation.

## Permanent device policy audit (`permanent/`)

The harness boots Arch Linux with a temporary persistent ext4 disk mounted over
`/etc/usbguard`, uses default logind/Polkit policy and runs the audit-only
`permanent_probe.rs` plus `probe_driver.py` through `session_agent.py`.
`permanent_probe.rs` is not part of the product and is built only for the
audit. See [`permanent/index.md`](permanent/index.md) for parameter details.
Structured results and upstream source excerpts are in
[`permanent-policy-audit/`](../permanent-policy-audit/).

---

## See also

- [Evidence index](../index.md)
- [Validation](../../validation.md)
- [Permanent actions decision](../../decisions/0002-permanent-device-actions-disabled.md)

---

[← Back to docs index](../../index.md)
