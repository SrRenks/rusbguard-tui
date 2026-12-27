---
title: "Evidence"
description: "Retained validation, benchmark and VM evidence for rusbguard-tui"
status: "Published"
owner: "SrRenks"
last_updated: "2026-12-27"
review_cycle: "quarterly"
audience: "reviewers, operators"
tags: ["evidence", "validation"]
---
<!-- type: reference -->

# Evidence

This directory contains retained validation evidence for `rusbguard-tui`. The
VM, host, package and benchmark records were collected during the 0.2.0
release. The 0.3.0 change changes the Devices UI layout and keeps the same
D-Bus, action-guard and backend paths; current automated validation is recorded
in [`release/validation-0.3.0.log`](release/validation-0.3.0.log).

## Layout

| Path | Contents |
| --- | --- |
| [`benchmarks/`](benchmarks/) | Benchmark script, JSON samples, artifact metadata and startup notes |
| [`release/`](release/) | Validation logs, package verification, host install, terminal session and live probe records |
| [`vm/alpine/`](vm/alpine/) | Alpine 3.23 VM harness for privacy, Polkit, signals, reconnect, timeout and reject scenarios |
| [`vm/arch/`](vm/arch/) | Arch Linux VM harness for systemd-logind local tty sessions and default Polkit policy |
| [`vm/permanent/`](vm/permanent/) | Arch VM harness and audit probe for permanent `applyDevicePolicy` tests |
| [`vm/results/`](vm/results/) | Redacted result JSON and retained Alpine and Arch logs |
| [`permanent-policy-audit/`](permanent-policy-audit/) | Structured results, upstream USBGuard 1.1.4 excerpts and metadata for [ADR-0002](../docs/decisions/0002-permanent-device-actions-disabled.md) |

## Provenance and synthetic data

- VM runs use disposable QEMU virtual USB devices. Redacted JSON uses synthetic
  identifiers such as `SYNTHETIC:0001` and `SYNTHETIC-QEMU-*`.
- The Alpine VM uses a documented test-only Polkit rule because Alpine live has
  no logind session. The Arch harnesses use default logind and Polkit policy.
- Host probe evidence omits host device names, serials and identifiers.
- Workspace paths use `/workspace`, the maintainer hostname uses `review-host`,
  disposable guest passwords use `<test-password>` and temporary guest keys use
  `<temporary-guest-key-redacted>`. Harness scripts use the same placeholders.
- Guest ISOs, temporary SSH keys, shared payloads and generated VM files are not
  committed. See [`vm/README.md`](vm/README.md) for harness setup.
- No production tokens, private keys, real-account passwords or real host USB
  serials or hashes are retained.
- `packaging/` is export-ignored from the deterministic source archive because
  `PKGBUILD` records the archive checksum. Documentation, evidence, roadmap and
  changelog are included.
- `benchmarks/benchmark.py` accepts `RUSBGUARD_BENCH_DIR`,
  `RUSBGUARD_RUST_BIN` and `RUSBGUARD_GO_BIN` overrides.

---

## See also

- [Validation](../docs/validation.md)
- [Benchmarks](../docs/benchmarks.md)
- [Packaging and release](../docs/packaging.md)
- [Permanent actions decision](../docs/decisions/0002-permanent-device-actions-disabled.md)

---

[← Back to docs index](../docs/index.md)
