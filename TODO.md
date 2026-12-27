# Project status and roadmap

This is the public status and roadmap for `rusbguard-tui` 0.2.0. Implementation
is complete for the accepted 0.x scope; the project is not production-ready
and does not claim full hardware validation.

## Completed for 0.2.0

- D-Bus-only backend for `org.usbguard1` through zbus, with optional validated
  read-only sysfs metadata and no CLI or native-IPC fallback.
- Domain parsing, device fingerprints, conservative reject analysis,
  single-use action guard, engine preflight, reconciliation and outcome-unknown
  hold.
- Guarded temporary allow/block, provenance-restricted session-rule removal,
  explicit default-Cancel confirmation and disabled permanent actions.
- Five TUI tabs, shared device details, interactive topology (tree/path
  layouts), privacy masking and reveal, terminal-native colors and keyboard
  navigation.
- Polkit/TTY/SSH/tmux diagnostics and terminal guard for quit, errors, resize,
  panic and external signals.
- Disposable Alpine and Arch VM harnesses and retained validation results.
- 216 executing tests (182 library, 3 binary, 2 capability-boundary, 8
  private-bus, 9 PTY, 12 compile-fail doctests; 2 ignored PTY helpers),
  Clippy with warnings denied, doctests, GNU and static musl release builds.
- Deterministic source archive and Arch package validation; owner-installed
  host package verified with unchanged read-only probe and USBGuard service
  state.
- Idle-redraw optimization reducing same-host median idle CPU from 0.996% to
  0.0% on the default tab and 0.199% on Diagnostics.
- GitHub Actions workflow for Rust 1.89.0; not yet run on GitHub.

## Deferred and blocked

- Permanent device allow/block: disabled after the USBGuard 1.1.4 API audit
  showed upsert behavior, partial in-memory mutation after save failure,
  configuration-dependent persistence, timeout/delayed-authorization ambiguity
  and no provenance or removal path. See
  [permanent device policy audit](docs/permanent-policy-audit.md).
- Existing daemon rule removal: disabled because persistence and provenance are
  unknown to the client.
- Interface-level authorization: interfaces are informational parts of their
  USB device; there is no separate action.
- Non-USB dock functions such as DisplayPort Alt Mode: intentionally not
  modeled as USB devices.
- Automatic `pkttyagent` management, root helpers, config-file editing and CLI
  or native-IPC fallbacks: rejected by the security architecture.
- Config-file theme/keymap, command palette, search/filter/multi-select and a
  rule editor: deferred extended UX ideas.
- AUR publication: pending maintainer account registration and explicit owner
  authorization. Nothing is published to the AUR.

## Known limits not yet validated

- Physical TTY logind/Polkit prompts; a PTY with `TERM=linux` and `NO_COLOR=1`
  passed.
- Actual host SSH PTY sessions; host `sshd` accepts publickey only and no
  authorized test key was used. PTY tests cover terminal restoration and SSH
  environment diagnostics.
- Host default-policy Polkit mutation prompts; disposable VM runs cover success,
  cancellation, missing agent, denial, timeout, daemon loss and reconnect.
- Real hardware docks and large real-device topology trees; topology tests are
  synthetic and cover nested/deep/wide, composite, incomplete or mismatched
  sysfs, 60x16 layouts and hub-action scope warnings.
- Real hardware-rate signal floods, graphical Polkit agents, aarch64 packaging,
  future USBGuard versions and GitHub-hosted CI.
- Comparative live Rust-versus-Go backend, mutation-latency and device-scale
  benchmarks; the retained Go result uses a zero-device CLI stub for UI
  overhead only.

## Release and owner checklist

- Keep the public branch clean: no pre-sanitization blobs, secrets, host paths,
  synthetic-but-confusing host data, generated artifacts or local AI state.
- Build and verify the deterministic source archive, confirm its SHA-256 in
  `packaging/PKGBUILD`, and run `makepkg --verifysource`.
- After explicit owner authorization: push `main`, create and push tag `v0.2.0`,
  create the GitHub release with the verified archive, and only later submit
  the AUR package after account registration and separate authorization.
- Re-run the established validation suite after any source or packaging change:
  `cargo fmt --check`, Clippy with `-D warnings`, locked all-target and doc
  tests, GNU and static musl release builds, package build/check and archive
  checksum verification.
- Keep documentation, release notes and evidence consistent with the code and
  clearly distinguish measured results, synthetic scenarios and unverified
  limits.
