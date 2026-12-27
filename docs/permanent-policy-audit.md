---
title: "Permanent device policy API audit"
description: "USBGuard 1.1.4 applyDevicePolicy permanent semantics, persistence evidence, Polkit behavior and decision to keep permanent device actions disabled"
status: "Reference"
owner: "SrRenks"
last_updated: "2026-12-27"
review_cycle: "quarterly"
audience: "maintainers, reviewers, operators"
tags: ["audit", "api", "persistence", "usbguard", "vm", "security"]
---
<!-- type: reference -->

# Permanent device policy API audit

## Decision summary

Permanent device allow and block operations remain disabled. USBGuard 1.1.4
supports `applyDevicePolicy` with `permanent=true`, and the operation creates or
modifies a persistent rule under the default Arch Linux configuration, but the
application cannot establish the safety and persistence guarantees required by
its guarded-mutation architecture.

The blocking findings are:

- A permanent operation is an upsert. It can replace an existing matching
  policy rule instead of appending a new rule, and the existing rule match
  ignores rule targets, conditions and parent/port attributes. The returned
  rule ID can therefore belong to a modified existing rule.
- A save failure returns a D-Bus error after the daemon has already mutated its
  in-memory rule set. In the VM, an immutable `rules.conf` produced
  `org.freedesktop.DBus.Error.Failed` while `listRules` showed the newly
  inserted rule, the device target remained unchanged and `rules.conf` stayed
  empty.
- Persistence depends on daemon configuration that is not visible through
  D-Bus. `Daemon::upsertRule` saves only when `RuleFile` is configured, despite
  `RuleFolder` documentation stating that permanent rules are written there.
  The default configuration had `RuleFile` and persisted across daemon restart
  and full VM reboot; other supported configurations do not provide the same
  guarantee.
- A client timeout does not cancel pending Polkit authorization. In the VM, the
  client reported `TIMEOUT`, then delayed password entry completed
  authorization and created a persistent rule. A connection loss while
  authorization was pending returned `NoReply` with no change in that timing,
  but the D-Bus call has no transaction or idempotency token that resolves the
  ambiguity if the daemon commits before the reply.
- The application has no provenance or removal path for an existing daemon
  rule, and a permanent operation can alter a pre-existing rule with unknown
  provenance. Exposing permanent actions would create unremovable policy state
  or require weakening the rule-provenance and reject-impact guarantees.

The audit added no product code and did not weaken an existing security
invariant. `PersistenceCapability::TemporaryOnly`, guard refusal of
`Permanent`, backend refusal before dispatch and disabled UI controls remain in
place.

The restriction is not an unsupported-method claim: the D-Bus method works
under the default Arch `RuleFile` configuration. The restriction is that the
application cannot enforce or verify the safe policy behavior it would need to
promise.

## Capability, behavior and enforceable guarantees

- API capability: USBGuard 1.1.4 exposes
  `applyDevicePolicy(u id, u target, b permanent) -> u rule_id` and documents
  that permanent mode appends or modifies a policy rule.
- Experimental behavior: under the default Arch configuration with
  `RuleFile=/etc/usbguard/rules.conf`, allow and block created rules, returned
  IDs matched `listRules` in that daemon lifetime, and the rule survived daemon
  restart and a full VM reboot. The same tests showed existing-rule replacement,
  partial in-memory mutation after a save error, delayed persistence after a
  client timeout, and ID reassignment after restart.
- Guarantees the application can enforce: it can describe a runtime device
  target and verify a fresh observed target for temporary operations. It cannot
  guarantee append-only policy changes, prevent modification of
  unknown-provenance existing rules, determine whether the daemon will save
  durably, obtain an atomic persistence result, or remove a rule it created.

## Sources and disposable-VM setup

- Upstream source: USBGuard tag `usbguard-1.1.4`, tag commit
  `3d9aa1a5983a9bc1449f0465b3d0264f5360d5af`, source archive SHA-256
  `607c811fb65260634a6c3f58efb6351c9be36216eb4f4483a4606e744aefc5ec`.
  Source excerpts and metadata are in
  [`evidence/permanent-policy-audit/`](../evidence/permanent-policy-audit/).
- Disposable VM: Arch Linux 2026.12.01 live ISO with kernel 7.3.6-arch1-2,
  USBGuard 1.1.4-14, D-Bus 1.16.4-1, Polkit 128-1, systemd 262.2-1 and Python
  3.14.10. No host configuration was changed.
- A temporary ext4 data disk mounted over `/etc/usbguard` let the default
  `/etc/usbguard/rules.conf` and daemon configuration persist across the full
  VM reboot. `/etc/polkit-1/rules.d` was empty and the default
  `org.usbguard1.policy` was used.
- Authorization ran as non-root `tester` in an active local tty2 session
  (`seat0`, `Remote=no`, `Active=yes`) through real `pkttyagent` and the default
  `auth_admin` policy.

## Exact D-Bus contract

Interface: `org.usbguard.Devices1` at `/org/usbguard1/Devices`, service
`org.usbguard1`.

```
applyDevicePolicy(in u id, in u target, in b permanent) -> (out u rule_id)
```

- `target`: `0` = allow, `1` = block, `2` = reject. The repository permits only
  allow and block for device actions.
- `permanent`: `false` applies a runtime target without a policy rule; `true`
  upserts a policy rule and returns the modified or created rule ID.
- Polkit action: `org.usbguard.Devices1.applyDevicePolicy`. Upstream defaults
  are `allow_inactive=no` and `allow_active=auth_admin`. Temporary and
  permanent calls use the same action; there is no separate permanent
  permission.
- The bridge sets Polkit's interactive flag only when the D-Bus message
  carries `ALLOW_INTERACTIVE_AUTHORIZATION`. The repository mutation proxy
  sets `ALLOW_INTERACTIVE_AUTH` and `NO_AUTO_START`.
- Upstream `DBusInterface.xml` states that permanent mode appends a rule or
  modifies an existing device rule.

Primary upstream references are in
[`upstream-usbguard-1.1.4-excerpts.txt`](../evidence/permanent-policy-audit/upstream-usbguard-1.1.4-excerpts.txt):
`DBusInterface.xml:142-163`, `DBusBridge.cpp:250-268`, `520-560`,
`Daemon.cpp:692-708`, `794-813`, `1008-1062`, `RulePrivate.cpp:69-97`,
`DevicePrivate.cpp:77-125`, `RuleSet.cpp:128-165`, `FileRuleSet.cpp:45-70`,
`105-119`, `gdbus-server.cpp:66-77`, `IPCServerPrivate.cpp:417-464` and
`org.usbguard1.policy`.

## Verified behavior

All numbered claims below were reproduced in the disposable Arch VM.
Structured snapshots are in
[`arch-perm-results.json`](../evidence/permanent-policy-audit/arch-perm-results.json).

| Item | Verified result |
| --- | --- |
| 1. Supported in USBGuard 1.1.4 | Yes. A non-root active-session call with `permanent=true` returned `OK 5` for allow and block and created rules. |
| 2. Exact input/output signatures | `applyDevicePolicy(u id, u target, b permanent) -> u rule_id` on `org.usbguard.Devices1` at `/org/usbguard1/Devices`. |
| 3. Creates or modifies a persistent rule | It upserts. With an empty policy it created a device-specific rule in `rules.conf`. With an existing broad rule `allow id SYNTHETIC:0001`, a permanent block replaced that rule text in place and preserved rule ID `1` instead of appending a second rule. |
| 4. Appears in `listRules` | Yes. The returned rule ID matched the `listRules` entry immediately after success (`5` for allow/block from an empty policy; `1` for the replaced existing rule). |
| 5. Survives daemon restart | Yes under the default `RuleFile=/etc/usbguard/rules.conf` configuration. Rule text and device target survived restart. The rule ID changed from `5` to `1` and the keyboard device ID changed from `3` to `4`; numeric IDs are runtime-assigned, not persistent identities. |
| 6. Survives full VM reboot | Yes under the default `RuleFile` configuration. After a full VM boot with the same persistent `/etc/usbguard` disk, `rules.conf` and `listRules` contained the same allow rule (ID `1` after reload) and the keyboard target was `allow` while the mouse remained `block`; both services were active. |
| 7. Returned rule ID association | Reliable only for the immediate daemon lifetime. The success reply ID matched `listRules` and the rule created or replaced by that call. After daemon restart the ID was reassigned (`5` to `1`), so it is not a durable rule identifier. When an existing rule was modified, the returned ID was the existing rule's ID. |
| 8. Polkit permissions | Same `org.usbguard.Devices1.applyDevicePolicy` action with `allow_active=auth_admin`; a local active session and real `pkttyagent` password authentication authorized the call. No separate permanent action or permission exists. |
| 9. Denial or cancellation | Cancelling the agent and calling with no agent both returned `FDO(AccessDenied("Not authorized."))`; `listRules`, `rules.conf` and device targets stayed unchanged. |
| 10. Connection loss during operation | Killing the bridge and daemon while the Polkit prompt was pending produced `FDO(NoReply("Remote peer disconnected"))`; the daemon had not reached the apply path in that timing, so no rule or device change occurred. If the connection disappears after the daemon commits but before the reply, the client cannot distinguish success from failure; the backend maps `NoReply` and connection loss to `OutcomeUnknown`. |
| 11. Timeout ambiguity | A 3-second client timeout printed `TIMEOUT` and kept its D-Bus connection alive; the Polkit prompt remained pending. Delayed password entry then created the persistent rule (`OK` side effect in `rules.conf`, rule ID `5`, keyboard target `allow`) even though the client had already reported timeout. |
| 12. Temporary versus permanent differences | Temporary allow returned `4294967295` (upstream `Rule::DefaultID`) and changed only the runtime device target; `listRules` and `rules.conf` stayed empty. Permanent calls returned an assigned rule ID, upserted a rule, wrote `rules.conf` when `RuleFile` was configured, and returned rule ID `5` for created rules. Permanent allow rules included `parent-hash` and omitted `via-port` under `DeviceRulesWithPort=false`; permanent block rules omitted both. |

## Safety findings

### Existing rules can be replaced

`RuleSet::upsertRule` searches the policy for an existing rule whose attributes
apply to the generated device match rule. `RulePrivate::appliesTo` ignores rule
target and conditions and ignores parent-hash and via-port when
`parent_insensitive` is true. The daemon pass uses `parent_insensitive=true`.

VM test T4 started with the broad rule `allow id SYNTHETIC:0001`, which allowed
both the QEMU keyboard and mouse. A permanent block of the keyboard returned
`OK 1`, replaced that broad rule in `rules.conf` with a keyboard-specific block
rule, changed the keyboard target to `block`, and left the mouse temporarily
`allow` until the next daemon restart. After restart the mouse fell to `block`
from the implicit policy. A confirmation that describes only the selected
device cannot truthfully describe this policy change, and the application
cannot preview or safely reverse it without local rule-matching evaluation that
the architecture forbids.

With two matching existing rules (`allow id SYNTHETIC:0001` and
`block id SYNTHETIC:0001`), the daemon returned
`FDO(Failed("Rule set upsert: rule: Cannot upsert; multiple matching rules"))`
and left the policy and devices unchanged.

### Save failure leaves a partial in-memory policy mutation

VM test T6 made `/etc/usbguard/rules.conf` immutable and requested permanent
allow. The call returned
`FDO(Failed("FileRuleSet saving: /etc/usbguard/rules.conf: Operation not permitted"))`,
but `listRules` then showed the new allow rule (ID `5`) in daemon memory while
the keyboard target remained `block` and `rules.conf` was empty. A daemon
restart dropped the in-memory rule.

The existing backend classification maps an explicit
`org.freedesktop.DBus.Error.Failed` to `ConfirmedFailure(Rejected)`, which the
engine maps to `NOT APPLIED`. That classification is not safe for permanent
calls: the selected device target was not applied, but policy state was
mutated. Upstream `FileRuleSet::save` opens the rules file with truncation and
serializes without an atomic temp-file-and-rename step, so a partial write
failure can damage the existing file.

### Persistence is configuration-dependent and not observable

Upstream `Daemon::upsertRule` calls `_policy.save()` only when a `RuleFile`
setting exists. The upstream documentation says both `RuleFile` and
`RuleFolder` are used to write new rules, but the upsert path does not save for
`RuleFolder`-only configurations. The D-Bus API exposes no query for which rule
sets are configured, whether save succeeded atomically, or whether a returned
rule is durable. The default Arch configuration had both `RuleFile` and an
empty `RuleFolder`; the `RuleFile` path passed restart and reboot tests. That
result cannot be generalized to every configuration the daemon documents.

### Timeout and connection ambiguity

The D-Bus call has no operation token that makes retries or reconciliation
idempotent. VM test T7 proved that delayed authorization can create a permanent
rule after the client sees a timeout. VM test T8 proved that killing the bridge
while authorization was pending returns `NoReply` with no change in that
timing. The upstream bridge calls the daemon's `applyDevicePolicy` and then
returns the reply; a disconnect after the daemon commits and before the reply
leaves the client unable to know whether the persistent rule exists. The
outcome-unknown hold and explicit acknowledgement model would still be required
for any future implementation, but it does not remove the unrecoverable policy
side effect or the existing-rule replacement problem.

## Current application guarantees

- `PersistenceCapability::current()` remains `TemporaryOnly`;
  `ActionGuard::validate_device_action` returns `PermanentActionsUnavailable`
  for `Permanent` before any offer can be confirmed.
- `DbusBackend::execute_device_mutation` refuses any non-temporary target
  before dispatch and always passes `permanent=false` on the temporary path.
- The UI shows permanent allow and block as disabled with an explanation.
- Existing tests cover the disabled permanent scope, backend temporary-only
  signature, guard refusal and UI disabled presentation.

## What would be required to enable permanent actions

A future implementation needs upstream or deployment support for all of the
following before the application can expose permanent allow or block without
weakening the guard model:

1. An append-only or explicitly scoped operation that cannot silently modify
   an unrelated existing rule, or a reliable preflight authority query that
   identifies the exact rule that would be modified and the affected devices.
2. A D-Bus result that distinguishes durable persistence from in-memory
   mutation, including configuration capability and an atomic save outcome; the
   `RuleFolder` upsert path must match its documented behavior.
3. A trusted provenance and removal path for rules created by the application,
   with rule identity that remains stable across daemon reload if removal or
   reconciliation depends on it.
4. A product-level confirmation and impact analysis that states the persistent
   policy effect, including any existing-rule replacement; this must keep the
   conservative reject-impact and rule-provenance gates.
5. VM validation of failure injection (save failure, daemon kill before reply,
   timeout with delayed authorization) and of every supported rule-set
   configuration.

Until those capabilities exist, permanent device operations remain disabled.

## Limitations of this audit

- The VM exercised the default Arch `RuleFile` configuration; `RuleFolder`-only
  persistence was confirmed from upstream source inspection and was not run in
  the VM.
- The VM used the default `DeviceRulesWithPort=false` setting; port-specific
  rule generation was not tested.
- The audit tested allow and block targets. Reject target behavior was not
  tested because the application does not permit reject actions.
- The VM used a local active tty session and default Polkit policy; graphical
  session behavior and a non-admin user authenticating with separate admin
  credentials were not tested.
- A disconnect after the daemon commits and before the reply was established
  from the upstream call order and existing transport tests, not forced at that
  exact instruction boundary in the VM.
- A disk-full or interrupted write during `FileRuleSet::save` was not forced;
  the immutable-file test covered the error path and partial in-memory
  mutation.
- The persistent guest `/etc/usbguard` disk arrangement simulated a persistent
  `/etc/usbguard` on the disposable live ISO; it did not install a full Arch
  system to disk.

## Related documentation and evidence

- [Security model](security.md)
- [Validation and evidence](validation.md)
- [Structured VM results](../evidence/permanent-policy-audit/arch-perm-results.json)
- [Upstream source metadata](../evidence/permanent-policy-audit/upstream-usbguard-1.1.4-metadata.md)
- [Upstream source excerpts](../evidence/permanent-policy-audit/upstream-usbguard-1.1.4-excerpts.txt)
- [Permanent audit harness](../evidence/vm/permanent/)
- [Project TODO](../TODO.md)
