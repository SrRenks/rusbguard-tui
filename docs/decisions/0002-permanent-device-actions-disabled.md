---
title: "ADR-0002: Permanent device actions disabled"
description: "Keep permanent allow and block disabled after the USBGuard 1.1.4 API audit and appendRule review"
status: "Published"
owner: "SrRenks"
last_updated: "2026-12-28"
review_cycle: "quarterly"
audience: "reviewers, operators"
tags: ["adr", "security", "usbguard"]
---
<!-- type: reference -->

# ADR-0002: Permanent device actions disabled

| Field | Value |
| --- | --- |
| Status | Accepted |
| Date | 2026-12-26 |
| Supersedes | None |
| Superseded by | None |

## Context

USBGuard 1.1.4 supports `org.usbguard.Devices1.applyDevicePolicy(id, target,
permanent)` with `permanent=true`. An audit in a disposable Arch VM checked
whether the application could expose permanent allow and block without weakening
its guarded-mutation and rule-provenance guarantees.

The audit reproduced these behaviors:

| Finding | Observed behavior |
| --- | --- |
| Upsert, not append | A permanent block replaced an existing broad rule in place and returned its existing ID. |
| Partial in-memory mutation | With an immutable `rules.conf`, the call returned a save error while the new rule remained in daemon memory and the device target stayed unchanged. |
| Hidden persistence configuration | `Daemon::upsertRule` saves only with `RuleFile` configured; `RuleFolder` behavior did not match its documentation. D-Bus exposes no persistence capability query. |
| Timeout and delayed authorization | A client timeout did not cancel the pending Polkit prompt; a later password entry created the persistent rule. |
| No provenance or removal identity | Rule IDs change after daemon restart and the client cannot remove or verify a rule created by an earlier call. |

Structured results, upstream excerpts and the audit harness are in
[evidence/permanent-policy-audit](../evidence/permanent-policy-audit/) and
[evidence/vm/permanent](../evidence/vm/permanent/).

## Decision

Keep permanent device allow and block disabled in the domain guard, backend,
UI and help. Temporary operations pass `permanent=false`; session-only rule
removal remains limited to rules added in the current session. Existing daemon
rules remain unremovable.

## appendRule review (2026-12-28)

The review checked whether `org.usbguard.Policy1.appendRule` could replace the
disabled permanent path. It also checked the permanent implementation in
[anotherhadi/usbguard-tui](https://github.com/anotherhadi/usbguard-tui).

### anotherhadi/usbguard-tui

That project runs the USBGuard CLI as a subprocess for permanent device actions:

- `allow (permanent)` runs `usbguard allow-device -p <id>`.
- `block (permanent)` runs `usbguard block-device -p <id>`.
- `reject (permanent)` runs `usbguard reject-device -p <id>`.

The CLI wraps `applyDevicePolicy(id, target, permanent=true)`, the upsert path
described in the Context above. The project also determines permanent state by
finding `RuleFile` in the daemon configuration read through `systemctl cat`,
reading that file and comparing normalized rule text. It does not handle
`RuleFolder`, prove save success, or account for conditions and rule order. Its
NixOS branch queues rules for manual NixOS configuration when the rules file is
read-only. That approach cannot satisfy this client's guard and provenance
requirements.

### appendRule source findings

USBGuard 1.1.4 exposes:

```text
org.usbguard.Policy1.appendRule(rule, parent_id, temporary) -> id
```

The 1.1.4 source shows these behaviors:

- `Daemon::appendRule` appends the rule and saves the policy when `RuleFile` or
  `RuleFolder` is configured and the request is permanent. It contains
  `/* TODO: reevaluate the firewall rules for all active devices */` and does not
  update the current target of a device that is already present.
- Policy evaluation uses the first matching rule. A rule appended after an
  earlier matching rule is shadowed when that earlier rule has a different
  target.
- The D-Bus/Policy append path appends at the end or inserts after an existing
  rule ID. `RuleSet::appendRule` has a `parent_id == 0` branch, but
  `Policy::appendRule` looks up parent ID 0 while rule IDs start at 1, so the
  append path cannot reliably insert before the first conflicting rule.
- The rule is appended in memory before `_policy.save()`. A save error returns a
  D-Bus error after the in-memory rule change. If neither `RuleFile` nor
  `RuleFolder` is configured, the call can return success without persisting.
- The returned rule ID is runtime-only and is reassigned after daemon restart.
  `appendRule` has no durable label, and duplicate matching rules are possible.
- Polkit authorization happens before the daemon method. A delayed authorization
  can append and save after the client reports timeout; there is no transaction
  or idempotency token.
- Temporary rules added with `appendRule` are written to the policy file by a
  later permanent save ([USBGuard issue #636](https://github.com/USBGuard/usbguard/issues/636)).
- `appendRule` accepts a raw rule string. The client would have to generate and
  escape exact device selectors from untrusted USB metadata.

`appendRule` is therefore a policy-rule append operation, not a safe replacement
for permanent device allow or block. It cannot provide immediate target
application, unshadowed persistence, atomic save behavior, timeout reconciliation
or durable rule identity.

### Decision update

Do not implement automatic permanent actions through either
`applyDevicePolicy(permanent=true)` or `Policy1.appendRule`. Any future Shift+A
or Shift+B affordance must remain a non-mutating warning and command preview
unless upstream adds an atomic, ordered and observable apply-and-persist API.

### Safe manual administrator procedure

Administrators who need persistent policy changes perform them outside this
client.

1. Inspect the current policy and device state with USBGuard IPC access:

   ```sh
   usbguard list-rules
   usbguard list-devices
   ```

   Record the selected device ID, its current target, and any earlier rule that
   can match the device. Check the daemon configuration for `RuleFile` or
   `RuleFolder`.

2. Back up the active rules file or directory before editing it.

3. Build the exact device-specific allow or block rule and check rule order.
   If an earlier matching rule has a different target, appending the new rule
   will not take effect. Place the new rule before the first conflicting match
   in the rules configuration, or intentionally replace the existing rule after
   reviewing its scope.

4. Persist and apply the change. For an append-only rule with no earlier matching
   rule, run:

   ```sh
   usbguard append-rule '<DEVICE_RULE>'
   ```

   `append-rule` saves only when the daemon has a writable rules configuration.
   It does not update present devices immediately. Restart the USBGuard daemon
   as an administrator to apply the policy:

   ```sh
   systemctl restart usbguard
   ```

   Restarting the daemon can affect all USB devices and requires a controlled
   session. Alternatively, edit the rules configuration and restart the daemon.
   Do not mix `append-rule -t` temporary rules with later permanent saves because
   of issue #636.

   The CLI commands `usbguard allow-device -p <id>` and
   `usbguard block-device -p <id>` also persist the decision, but they call
   `applyDevicePolicy(permanent=true)` and remain upserts. Use them only after
   reviewing and accepting rule replacement or update semantics.

5. Verify the result:

   ```sh
   usbguard list-rules
   usbguard list-devices
   ```

   Confirm the rule order and device target. If verification fails, restore the
   backup and restart USBGuard as an administrator.

## Consequences

- The application cannot create or modify persistent USBGuard policy.
- Operators use temporary runtime actions or the upstream USBGuard configuration
  directly, outside this client, following the manual procedure above.
- `Policy1.appendRule` was reviewed and rejected as an automatic replacement for
  permanent device actions.
- A future implementation needs an atomic apply-and-persist API, rule-order
  control, observable persistence, durable rule identity and safe removal or
  rollback support.
- The audit did not add product code or change host configuration.

## References

- [Security model](../security.md)
- [Validation](../validation.md)
- [Upstream excerpts](../evidence/permanent-policy-audit/upstream-usbguard-1.1.4-excerpts.txt)
- [Structured audit results](../evidence/permanent-policy-audit/arch-perm-results.json)
- [anotherhadi/usbguard-tui permanent implementation](https://github.com/anotherhadi/usbguard-tui/blob/main/internal/guard/client.go)
- [USBGuard Daemon::appendRule](https://github.com/USBGuard/usbguard/blob/usbguard-1.1.4/src/Daemon/Daemon.cpp#L751-L767)
- [USBGuard Policy::appendRule](https://github.com/USBGuard/usbguard/blob/usbguard-1.1.4/src/Library/public/usbguard/Policy.cpp#L58-L95)
- [USBGuard RuleSet::getFirstMatchingRule](https://github.com/USBGuard/usbguard/blob/usbguard-1.1.4/src/Library/public/usbguard/RuleSet.cpp#L185-L201)
- [USBGuard append-rule CLI](https://github.com/USBGuard/usbguard/blob/usbguard-1.1.4/src/CLI/usbguard-append-rule.cpp)
- [USBGuard issue #636: temporary append rules written by later save](https://github.com/USBGuard/usbguard/issues/636)

---

## See also

- [Decisions index](index.md)
- [Security model](../security.md)
- [Validation](../validation.md)

---

[← Back to docs index](../index.md)
