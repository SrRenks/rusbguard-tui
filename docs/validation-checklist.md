---
title: "Validation checklist"
description: "Checks required before declaring a change complete"
status: "Published"
owner: "SrRenks"
last_updated: "2026-12-28"
review_cycle: "quarterly"
audience: "contributors"
tags: ["validation", "checklist"]
---
<!-- type: reference -->

# Validation checklist

Use this checklist before declaring a code, documentation or packaging change
complete. Run the canonical command set in
[validation: automated checks](validation.md#automated-checks).

Package changes also require `makepkg --verifysource` and a clean
`makepkg --cleanbuild`; PTY tests need access to `/dev/ptmx`.

## Change checks

- [ ] Tests cover new behavior and all existing tests pass.
- [ ] Formatting, Clippy and doctests report no warnings or failures.
- [ ] Complexity budgets met: cyclomatic <= 10, cognitive <= 15, parameters <= 4,
  nesting <= 3, function <= 60 lines, file <= 500 lines.
- [ ] UI modules and terminal dispatch have no new backend or raw mutation
  capability.
- [ ] D-Bus and domain boundaries remain independent from UI code.
- [ ] Mutations still require offer, confirmation, preflight, reconciliation and
  hold handling; permanent actions remain disabled for automatic execution and
  the Shift+A/B warning stays non-mutating.
- [ ] Default `auto` TTY fallback uses the session agent when applicable, falls
  back only on local TTY without display variables, fails closed on agent
  registration failure, cleans up the child and restores the terminal.
- [ ] Privacy masking covers new views, errors and modal text.
- [ ] Relative documentation links, frontmatter and Diátaxis type tags are
  valid; prose follows the project writing standard.
- [ ] Archive checksum, PKGBUILD and release references match when packaging or
  release files change.
- [ ] No generated artifacts, secrets or local agent state are tracked.
- [ ] Diff contains only the requested scope; files are staged explicitly.
- [ ] Commit or publication happens only after human approval.

---

## See also

- [Validation](validation.md)
- [Packaging and release](packaging.md)
- [Repository map](repository-map.md)

---

[← Back to docs index](index.md)
