---
title: "ADR-0002: Permanent device actions disabled"
description: "Keep permanent allow and block disabled after the USBGuard 1.1.4 API audit"
status: "Published"
owner: "SrRenks"
last_updated: "2026-12-27"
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
[evidence/permanent-policy-audit](../../evidence/permanent-policy-audit/) and
[evidence/vm/permanent](../../evidence/vm/permanent/).

## Decision

Keep permanent device allow and block disabled in the domain guard, backend,
UI and help. Temporary operations pass `permanent=false`; session-only rule
removal remains limited to rules added in the current session. Existing daemon
rules remain unremovable.

## Consequences

- The application cannot create or modify persistent USBGuard policy.
- Operators use temporary runtime actions or the upstream USBGuard configuration
  directly, outside this client.
- A future implementation needs an append-only or scoped API, observable atomic
  persistence, durable rule identity and safe removal or rollback support.
- The audit did not add product code or change host configuration.

## References

- [Security model](../security.md)
- [Validation](../validation.md)
- [Upstream excerpts](../../evidence/permanent-policy-audit/upstream-usbguard-1.1.4-excerpts.txt)
- [Structured audit results](../../evidence/permanent-policy-audit/arch-perm-results.json)

---

## See also

- [Decisions index](index.md)
- [Security model](../security.md)
- [Validation](../validation.md)

---

[← Back to docs index](../index.md)
