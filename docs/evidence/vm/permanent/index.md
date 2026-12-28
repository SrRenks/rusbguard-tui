---
title: "Permanent policy audit harness"
description: "Disposable Arch VM harness for the USBGuard 1.1.4 permanent policy audit"
status: "Published"
owner: "SrRenks"
last_updated: "2026-12-28"
review_cycle: "quarterly"
audience: "reviewers"
tags: ["evidence", "vm", "usbguard", "audit"]
---
<!-- type: reference -->

# Permanent device policy audit harness

This harness reproduces the disposable Arch Linux VM evidence for the USBGuard
1.1.4 permanent device policy investigation summarized in
[ADR-0002](../../../decisions/0002-permanent-device-actions-disabled.md).

- `arch_perm_full.py` boots a disposable Arch Linux live ISO with a temporary
  persistent ext4 disk mounted over `/etc/usbguard` so the default
  `RuleFile=/etc/usbguard/rules.conf` survives daemon restart and full VM boot.
  It uses real systemd-logind local active tty sessions, default Polkit policy
  and default USBGuard services, with no test Polkit rules.
- `permanent_probe.rs` is a temporary audit-only D-Bus client built from the
  repository zbus dependency with `no_autostart` and `allow_interactive_auth`.
  It was not added to the product. It calls
  `org.usbguard.Devices1.applyDevicePolicy(id, target, permanent)` and reports
  the return rule ID, D-Bus error, or client timeout.
- `probe_driver.py` drives the probe and real `pkttyagent` in an active local
  session for interactive authorization, cancellation, missing-agent,
  delayed-authorization timeout and pending-authorization connection loss
  tests.
- `session_agent.py` runs commands in the disposable local tty2 session created
  by the harness.
- QEMU command line and guest setup are in `arch_perm_full.py`. The disposable
  guest uses the Arch Linux 2026.12.01 ISO (SHA-256
  `f8afaefe7db7f33017f6b510526f565867b4482977c68e8b2d3b6471f274f468`), kernel
  7.3.6-arch1-2, USBGuard 1.1.4-14, D-Bus 1.16.4-1, Polkit 128-1 and systemd
  262.2-1. No host configuration is changed.
- The guest device serial/hash values in the structured results are disposable
  QEMU USB fixtures and are labeled synthetic. Set `USBGUARD_WORKSPACE` to the
  directory containing the `usbguard-tui-rs` checkout, and replace the
  `<test-password>` placeholder with a disposable-guest-only password before
  rerunning. Do not copy test keys or guest configuration to a real machine.

Structured results and upstream excerpts are in
[`permanent-policy-audit/`](../../permanent-policy-audit/).

---

## See also

- [VM harnesses](../index.md)
- [Evidence index](../../index.md)
- [Permanent actions decision](../../../decisions/0002-permanent-device-actions-disabled.md)
- [Validation](../../../validation.md)

---

[← Back to docs index](../../../index.md)
