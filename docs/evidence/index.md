---
title: "Evidence"
description: "Retained validation, benchmark and VM evidence for rusbguard-tui"
status: "Published"
owner: "SrRenks"
last_updated: "2026-12-29"
review_cycle: "quarterly"
audience: "reviewers, operators"
tags: ["evidence", "validation"]
---
<!-- type: reference -->

# Evidence

This directory stores retained validation evidence for `rusbguard-tui` as raw
logs, result data and reproducible harnesses. It is documentation-adjacent
reference material: the current validation results are summarized in
[validation](../validation.md), while the VM, host, package and benchmark
records here were collected during the 0.2.0 release. The current automated
validation log is in
[`release/0.7.3/validation.log`](release/0.7.3/validation.log); historical
release logs are grouped by version under `release/`.

## Layout

| Path | Contents |
| --- | --- |
| [`benchmarks/`](benchmarks/) | Benchmark script, JSON samples, artifact metadata and startup notes |
| [`release/`](release/) | Validation logs grouped by release: 0.2.0 host/package records, 0.3.0, 0.4.0, 0.5.0, 0.6.0, 0.7.0, 0.7.1, 0.7.2 and 0.7.3 automated validation |
| [`vm/alpine/`](vm/alpine/) | Alpine 3.23 VM harness for privacy, Polkit, signals, reconnect, timeout and reject scenarios |
| [`vm/arch/`](vm/arch/) | Arch Linux VM harness for systemd-logind local tty sessions and default Polkit policy |
| [`vm/permanent/`](vm/permanent/) | Arch VM harness and audit probe for permanent `applyDevicePolicy` tests |
| [`vm/results/`](vm/results/) | Redacted result JSON and retained Alpine and Arch logs |
| [`permanent-policy-audit/`](permanent-policy-audit/) | Structured results, upstream USBGuard 1.1.4 excerpts and metadata for [ADR-0002](../decisions/0002-permanent-device-actions-disabled.md) |

The VM harness setup, ISO expectations and placeholders are described in
[`vm/index.md`](vm/index.md).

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
  committed. See [`vm/index.md`](vm/index.md) for harness setup.
- No production tokens, private keys, real-account passwords or real host USB
  serials or hashes are retained.
- `packaging/` is export-ignored from the deterministic source archive because
  `PKGBUILD` records the archive checksum. Documentation, evidence, roadmap and
  changelog are included.
- `benchmarks/benchmark.py` accepts `RUSBGUARD_BENCH_DIR`,
  `RUSBGUARD_RUST_BIN` and `RUSBGUARD_GO_BIN` overrides.

---

## See also

- [Validation](../validation.md)
- [Benchmarks](../benchmarks.md)
- [Packaging and release](../packaging.md)
- [Permanent actions decision](../decisions/0002-permanent-device-actions-disabled.md)

---

[← Back to docs index](../index.md)
