# rusbguard-tui

Rust terminal interface for USBGuard over D-Bus. The TUI shows USBGuard
devices, events, rules, diagnostics and an interactive USB topology, and exposes
guarded temporary allow and block actions plus provenance-restricted rule
removal. Device details combine USBGuard D-Bus facts with validated read-only
sysfs metadata (manufacturer, product, classes, interfaces/drivers, parent,
port/authorization and runtime power) while masking serials, hashes and raw
rules by default. Every mutation uses an opaque engine offer, an explicit
default-Cancel confirmation and fresh preflight. Version 0.2.0 is a release
candidate: real USBGuard/Polkit validation in a disposable VM, local Arch
packaging validation and the permanent-policy API audit are complete, and the
2026-12-27 product/UX/security/compatibility/performance review added topology,
metadata, keyboard, color, session-diagnostics and benchmark evidence.
Permanent device actions remain disabled by the documented API guarantees. See
Increment 5 verification,
final hardening verification,
permanent policy audit,
2026-12-27 review and TODO.md.

- Official upstream repository: <https://github.com/SrRenks/rusbguard-tui>
- Maintainer: `SrRenks` <ricardocastro.developer@gmail.com>
- Version: `0.2.0`
- Target distribution: Arch Linux; intended AUR package: `rusbguard-tui`

The repository exists but is currently empty; it has not been pushed yet. The
project is not published to the AUR or crates.io. AUR new-account registration
is currently closed; the project intends to publish on the AUR when the
maintainer can register and publication is possible. See
docs/aur-publication.md for dated official AUR
references, manual installation from the repository PKGBUILD and the intended
publication procedure. The earlier development name `usbguard-tui-rs` is
retained in historical Increment 1-5 evidence; see
docs/name-transition.md.

## Current status

- Backend: system D-Bus (`org.usbguard1`) through zbus only. No CLI fallback,
  native IPC client, libqb transport, direct socket or systemd call. The
  read-only port and the separate token-only mutation port are both present.
- Domain/engine: device-rule parsing, device hash validation, connection
  generation, snapshot freshness, reject-candidate analysis, single-use action
  tokens, canonical engine state, fresh preflight, reconciliation and the
  outcome-unknown mutation hold.
- Worker: owns the engine and canonical state, publishes read-only state and
  hold snapshots, verifies service readiness before a connected view, watches
  `NameOwnerChanged`, records signal-queue gaps, and keeps processing signals
  and bounded commands while a long mutation is in flight.
- TUI: five tabs (`Devices`, `Events`, `Rules`, `Diagnostics`, `Topology`),
  temporary allow/block and eligible rule-removal controls, default-Cancel/
  default-Close confirmation modals with arrow, Tab and Shift+Tab focus
  navigation, outcome and hold review, masking by default with explicit
  temporary reveal, scrollable details and a scrollable help overlay. The
  Topology tab adapts between an expandable tree and a compact breadcrumb/path
  table for deep or narrow layouts; metadata is read-only and never grants
  authorization. Terminal-native semantic colors honor `NO_COLOR`, support
  ANSI16/256/truecolor detection, `RUSBGUARD_TUI_COLOR` and
  `--color <auto|never|always|16|256|truecolor>`, and never rely on color alone.
  Permanent device actions are disabled and explained. External SIGTERM, SIGHUP
  and SIGINT requests are caught by a signal watcher thread; the normal terminal
  loop restores the terminal and exits with the conventional 128+signal status.
- Privacy and hardening: serials, device hashes, parent hashes and raw rule
  text are masked by default across tabs, events, diagnostics, errors and
  modals. `v` reveals values for the current view only and resets on tab
  change. Manufacturers, products, class/interface descriptors, port paths and
  runtime-PM values are useful identifying metadata shown without masking;
  hashes and descriptors are identifying values, not secrets or trust proofs.
  The binary refuses effective UID 0 before terminal or D-Bus use, and a
  terminal guard restores raw mode, alternate screen, cursor and exact termios
  on errors, resize, quit and panic.
- Topology and action scope: root hubs, hubs, downstream ports, ordinary and
  composite devices are modeled from validated `via-port`/sysfs identity;
  missing ancestors become non-actionable placeholders and devices without a
  valid unique port remain actionable under an unplaced group. Interfaces belong
  to their device (no separate interface action), non-USB dock functions are not
  fabricated as USB devices, and actions are never recursive. Blocking a hub
  warns about downstream devices that may disconnect while targeting only the
  selected device.
- Events: five USBGuard signal subscriptions plus the D-Bus owner watcher feed
  a bounded in-memory history. Signals invalidate state and trigger
  reconciliation; snapshots remain authoritative. Dropped signal batches and
  dropped history rows are shown in Events. No history is written to disk.
  While a mutation is in flight, periodic and explicit refresh reads are
  deferred so a blocked daemon read cannot stop timeout or outcome processing.
- Temporary allow/block and provenance-restricted rule removal are reachable
  from the TUI through the worker engine only. Permanent device actions remain
  disabled after the permanent device policy API audit;
  existing-rule removal, append/parameter writes, NixOS export and
  configuration editing remain unavailable.
- The application never requires root and never invokes `sudo`. It does not
  enable, configure, or modify USBGuard, Polkit, D-Bus, or systemd.

The conservative reject check ignores rule conditions because the daemon's
`listDevices("match ...")` selector query does not evaluate them. A device is
shown as `clear`, `candidate`, `unknown`, or `pending`; candidates, failed
probes and unknown analysis disable allow actions in the engine and UI. Block
remains available with the reject state shown in the confirmation modal.

## Requirements

- Linux, Arch Linux first (x86_64 validated for packaging; other architectures
  are not yet validated).
- A running USBGuard 1.1.4 daemon and the `org.usbguard1` D-Bus service.
- A normal non-root D-Bus/Polkit environment. Reads use the default USBGuard
  policy for an active local session; mutations use interactive authorization
  with `NO_AUTO_START` and fail visibly when denied, cancelled or unavailable.
- A Polkit authentication agent is external: graphical sessions use the desktop
  agent; TTY/SSH sessions without one need `pkttyagent --process
  <rusbguard-tui-pid>` run separately (prefer `--fallback` if an agent may
  already exist). Diagnostics reports environment facts and `pkttyagent`
  availability without claiming an agent is running, and never starts one.
- Rust 1.89 or newer only if building from source. Rust/Cargo 1.89.0 is the
  verified MSRV and the version used for recorded evidence.

The app never starts or enables services. Read calls keep normal D-Bus
activation semantics; mutation calls set `NO_AUTO_START` and
`ALLOW_INTERACTIVE_AUTH`. Service lifecycle and Polkit configuration remain the
administrator's responsibility.

## Build and test

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test --locked
cargo build --release --locked
```

For the verified 1.89 toolchain:

```sh
rustup toolchain install 1.89.0
cargo +1.89.0 test --locked
cargo +1.89.0 build --release --locked
```

Test composition in this checkout:

- 181 library unit tests plus 2 binary tests for domain, metadata/topology,
  guard, engine, worker, UI state/navigation, privacy, masking, rendering,
  themes, session diagnostics, terminal guard behavior, audit regressions,
  signal-flood stress and daemon-loss cases.
- 2 capability-boundary tests that scan UI sources and terminal command
  dispatch for forbidden backend, guard or raw mutation capability.
- 8 private-bus integration tests. They start a private `dbus-daemon`, expose a
  fake `org.usbguard1` service with the real methods, paths, all five signal
  contracts, and error names, and drive the production zbus client. Additional
  private-bus mutation, owner-change and signal-burst tests live with the
  backend modules.
- 9 PTY integration tests plus 2 ignored helper entry points. They spawn the
  built binary or helper processes on real PTYs and check exact termios
  restoration after quit, initialization failure, draw failure, resize, panic
  and external SIGTERM/SIGHUP/SIGINT signals, including TTY-like
  (`TERM=linux`, `NO_COLOR=1`) and Wayland/truecolor-like environments.
- 12 compile-fail doctests for token privacy, non-`Clone`, private construction
  and raw-ID mutation rejection.

The full suite executes 214 tests (181 library unit, 2 binary unit, 2
capability, 8 private-bus, 9 PTY and 12 compile-fail doctests), with two
ignored helper entry points invoked by parent PTY tests.

Exit after build with `target/release/rusbguard-tui`. The binary is also
buildable as a static musl executable with
`cargo build --release --locked --target x86_64-unknown-linux-musl`.

## Arch Linux installation

Admin prerequisites (not performed by the app):

```sh
sudo pacman -S --needed usbguard dbus
sudo systemctl enable --now usbguard.service usbguard-dbus.service
```

The application does not enable or restart services and does not modify
USBGuard, Polkit, D-Bus, systemd or ACL configuration. Preserve the existing
service state on systems where USBGuard is already configured.

While AUR registration is unavailable, build and install the local package from
the repository's PKGBUILD:

```sh
git clone https://github.com/SrRenks/rusbguard-tui.git
cd rusbguard-tui
git archive --format=tar --mtime=2026-12-26T00:00:00+0000 --prefix=rusbguard-tui-0.2.0/ HEAD \
  | bsdtar -cf - --format=ustar @- \
  | gzip -n > packaging/rusbguard-tui-0.2.0.tar.gz
cd packaging
makepkg --cleanbuild
sudo pacman -U rusbguard-tui-0.2.0-1-x86_64.pkg.tar.zst
```

`makepkg` verifies the archive against the SHA-256 checksum in
packaging/PKGBUILD. Use normal interactive authorization
for `pacman -U`. Full instructions, AUR status and publication steps are in
docs/aur-publication.md.

Local source install, without building a package:

```sh
cargo build --release --locked
sudo install -Dm0755 target/release/rusbguard-tui /usr/local/bin/rusbguard-tui
```

Run as the normal desktop user, not with `sudo`:

```sh
rusbguard-tui
rusbguard-tui --probe   # headless read-only smoke/diagnostic
rusbguard-tui --color never
```

Effective UID 0 is refused before arguments, terminal setup or D-Bus access.
If the D-Bus service is disabled or `usbguard-dbus` cannot activate, the TUI
starts, reports `D-Bus: disconnected` or `D-Bus: connecting`, keeps cached data
marked stale, disables mutations, and does not fall back to the CLI. It never
edits service or Polkit configuration.

## Usage and keys

| Key | Action |
| --- | --- |
| `1`..`5` | Devices / Events / Rules / Diagnostics / Topology |
| `Tab`, `Shift+Tab` | Next / previous tab |
| `Up`, `k` / `Down`, `j` | Move selection |
| `a` / `b` | Request temporary allow / block offer for the selected device on Devices or Topology |
| `x` | Request rule-removal offer on Rules (session provenance only) |
| `i`, `Enter` | Toggle scrollable device details on Devices or Topology |
| `Left`, `Right` | On Topology: collapse/expand or move to parent/first child |
| `Space` | On Topology: toggle fold of selected node |
| `PageUp`, `PageDown` | Scroll details, open modal or help |
| `v` | Toggle temporary sensitive-data reveal for the current view |
| `h` | Review mutation hold and acknowledge only after reconciliation |
| `?` | Show scrollable keyboard help |
| `r` | Request an immediate refresh |
| `q`, `Ctrl+C` | Quit when no mutation or hold is active |

Confirmation modals start with Cancel focused; outcome/hold modals start with
Close focused. `Left`/`Right`, `Up`/`Down`, `Tab` and `Shift+Tab` move focus, a
non-color `▶ [ label ]` marker shows focus, `Enter` activates the focused
button, and `Esc` cancels/closes. Rule removal also requires typing the exact
rule ID before Confirm is enabled. Quit is blocked while a mutation is in
flight or a hold is active.

The header states connection, freshness and hold status. The footer shows
mutation state, context keys and the temporary reveal warning. The Events tab
marks signal gaps and dropped history rows. `--probe` performs one complete
read-only connection and prints counts, `ImplicitPolicyTarget`, parsed device
identities, and reject-check status using the production D-Bus backend.
Diagnostics reports the Polkit/D-Bus authorization model, display-variable
presence, SSH/tmux/TERM facts, `pkttyagent` availability and guidance; it does
not infer a running agent from `DISPLAY`/`WAYLAND_DISPLAY` and never changes
session or Polkit configuration.

## Upstream, packaging and AUR status

- Package and binary name: `rusbguard-tui` version `0.2.0`.
- Maintainer: `SrRenks` <ricardocastro.developer@gmail.com>.
- Official upstream: <https://github.com/SrRenks/rusbguard-tui>.
- Status: not published to GitHub, AUR or crates.io yet; the crate remains
  `publish = false`. The GitHub repository exists but is empty as of 2026-12-26
  and no local remote is configured.
- AUR status checked 2026-12-26: new account registration is closed; SSH/git
  push access for existing accounts was re-enabled on 2026-08-11; no reopening
  date is announced. Official references, manual build instructions and the
  intended future AUR procedure are in docs/aur-publication.md.
- packaging/PKGBUILD contains the confirmed maintainer
  header, official upstream URL, dependencies, build/check functions and a real
  SHA-256 checksum for the deterministic release archive. There are no
  placeholder or `SKIP` checksums. The release asset URL is
  `https://github.com/SrRenks/rusbguard-tui/releases/download/v0.2.0/rusbguard-tui-0.2.0.tar.gz`;
  the maintainer must upload the exact archive generated by the documented
  command when the release is published.
- The deterministic source archive is generated with `git archive --mtime=2026-12-26T00:00:00+0000`
  from the release commit using the `export-ignore` rules in `.gitattributes`
  (excluding `packaging/`, `evidence/` and `TODO.md`), then normalized to ustar
  with `bsdtar` to drop Git's pax global header containing the commit ID and
  compressed with `gzip -n`, so entry timestamps and bytes do not depend on
  commit time or commit hash. `bsdtar` is provided by `libarchive` on Arch Linux
  and is included with normal `base-devel` packaging tools. `packaging/` is excluded so the
  PKGBUILD can contain the archive checksum without a circular self-reference;
  `evidence/` and `TODO.md` are excluded as disposable validation material and
  living tracker that can change after package validation. The release archive
  must be regenerated whenever an included source or documentation file changes.
- Local packaging validation for `rusbguard-tui` 0.2.0-1 previously covered
  `makepkg`, file integrity/mode checks, same-path reproducibility and
  disposable pacman install/upgrade/remove; `namcap` reported only documented
  warnings for `libm`, implicit `libgcc` and runtime service dependencies
  `usbguard`/`dbus`. Final consolidation validated the final PKGBUILD and
  package on the actual Arch Linux host. Historical details are in
  Increment 5 verification and
  `evidence/phase2/increment-5/`.
- The 2026-12-27 review changed included source and documentation files, so
  the deterministic source archive and the `PKGBUILD` checksum were regenerated
  and verified against the exact archive (`makepkg --verifysource`); the full
  package install/upgrade/remove cycle was not re-run on the host during this
  review. The release asset must be uploaded from this regenerated archive when
  publication is authorized; exact verification output is in
  `evidence/review-2026-12-27/metadata-validation.log`.
- Update workflow for a future release: bump `pkgver`, reset `pkgrel=1`,
  generate the deterministic release archive, upload it as the GitHub release
  asset, replace the source checksum with the verified value, run
  `makepkg --syncdeps --cleanbuild`, run `namcap` when available, validate
  package install/upgrade/remove in a disposable environment, then publish to
  the AUR only after registration and authorization. Current `arch=('x86_64')`;
  aarch64 packaging is not validated.

## Contributing and support

The official upstream repository is
<https://github.com/SrRenks/rusbguard-tui>. Use the repository issue tracker at
<https://github.com/SrRenks/rusbguard-tui/issues> for bug reports and support
questions after the initial push. Include the version, Arch Linux version and
exact error text, but do not post device serial numbers, hashes, raw device
descriptors or sensitive policy contents.

The project scope is intentionally limited to a secure D-Bus/Polkit TUI.
Permanent device policy actions, existing-rule removal, exact reject-impact
evaluation, CLI/shell fallbacks and privilege escalation are deliberately not
supported. See TODO.md for the current state and the
permanent policy audit for the
security rationale. Do not weaken the non-root, confirmation, preflight,
no-retry or unknown-outcome hold rules when contributing.

## Verification status

See TODO.md for the living roadmap, docs/phase2/index.md
for increment verification, docs/phase2/final-hardening-rename-verification.md
for final hardening, rename and Arch validation, docs/phase2/permanent-policy-audit.md
for the permanent device policy API audit,
docs/review-2026-12-27.md for the 2026-12-27
product/UX/security/compatibility/performance review, and
docs/phase1-evidence.md for the Phase 1 baseline. In short:

- Rust/Cargo 1.89.0 fmt, clippy, tests, doctests, GNU release build and static
  musl build, plus system Rust 1.101.0 tests, doctests and GNU release build:
  **pass** in the recorded environment.
- Private-bus D-Bus contract, mutation and signal-burst tests: **pass**.
- Real PTY tests for terminal restoration, initialization failure, draw error,
  resize, quit, panic and external SIGTERM/SIGHUP/SIGINT: **pass**.
- Deterministic stress tests for bounded signal queues and history,
  coalescing, invalidation, revision barriers, dirty-state retention and
  reconnect recovery: **pass**.
- Deterministic daemon-loss tests for not-sent, confirmed-failure and
  unknown-outcome stages; hold persistence against reconnect, navigation and
  quit; no retry: **pass**.
- UID 0 refusal with a user-namespace root process and in the Arch VM:
  **pass**.
- Real USBGuard 1.1.4-r1, D-Bus 1.16.6 and Polkit in a disposable Alpine 3.23
  QEMU TCG VM as non-root `tester`: all seven post-rename scenarios **pass**,
  including daemon loss during an active mutation with hold reconciliation and
  acknowledgement. The Alpine VM used a test-only Polkit rule to emulate
  active-session defaults because Alpine live has no logind session.
- Production-like Arch Linux VM validation (Arch ISO 2026.12.01, kernel
  7.3.6-arch1-2, USBGuard 1.1.4-14, D-Bus 1.16.4-1, Polkit 128-1, systemd
  262.2-1) with real logind active local tty sessions, default Polkit policy
  and no test Polkit rules: tester active-session reads, real `pkttyagent`
  allow/block, cancellation, missing-agent denial, daemon loss with hold and
  acknowledgement, viewer active-session reads and non-admin denial, root
  refusal and missing-bus failure **pass**. D-Bus activation details are in
  final hardening verification.
- Dependency audit: `cargo audit` 0.23.0 scanned 130 locked dependencies with
  no reported vulnerability. `cargo-deny` and `semgrep` were not available.
- Local Arch packaging for `rusbguard-tui`: `makepkg`, package integrity,
  same-directory reproducible rebuild and install/upgrade/remove in a
  disposable pacman root **pass**. `namcap` reported only documented warnings
  for `libm`, `libgcc` and runtime service dependencies. Final consolidation
  replaced the historical PKGBUILD placeholders with the confirmed maintainer,
  official upstream URL and verified release-archive checksum.
- Permanent device policy API audit (USBGuard 1.1.4, disposable Arch VM): `applyDevicePolicy(permanent=true)` is supported and persisted under the default Arch `RuleFile` configuration across daemon restart and full VM reboot, but existing-rule upsert, partial in-memory mutation on save failure, timeout/delayed-authorization ambiguity and configuration-dependent persistence keep permanent actions disabled. Local fmt/clippy/tests/builds **pass**; evidence is in `evidence/phase2/permanent-policy-audit/`.
- Final consolidation validation, package build, disposable package checks and
  installation on the user's Arch Linux machine are recorded in
  `evidence/final-consolidation/`; USBGuard, Polkit, D-Bus, systemd and ACL
  configuration and service state were not changed. Historical validation did
  not modify the host real system D-Bus service. The 2026-12-27 review ran a
  read-only live `--probe` and PTY TUI start/quit against the real host D-Bus
  service without requesting a mutation or changing configuration; `--probe`
  reported 16 devices, 16 rules, zero reject candidates and zero parse errors,
  and the PTY run exited 0 with termios restored.
- 2026-12-27 review validation (Rust/Cargo 1.89.0): `cargo fmt --check`,
  clippy `-D warnings`, 214 executing tests (181 library, 2 binary, 2 capability,
  8 private-bus, 9 PTY, 12 compile-fail doctests; 2 ignored PTY helper entry
  points) and the release build **pass**. PTY tests cover `TERM=linux`+
  `NO_COLOR=1` and Wayland/truecolor-like environments; actual private-socket
  `tmux` and `kitty` 0.51.1 Wayland sessions rendered the TUI and exited cleanly
  on `q`. Physical TTY/SSH prompts and live mutation/Polkit agent flows were not
  re-run on this host; the earlier VM evidence above remains the authority for
  those scenarios. Detailed results, limitations and the reproducible PTY
  benchmark harness are in
  the review and
  `evidence/review-2026-12-27/`.
- Rust-versus-Go read-only benchmark (same host): Rust release binary
  5,634,096 bytes versus Go 13,518,540 bytes; warm `--version` median 1.248 ms
  versus 3.313 ms; Rust TUI first frame median 11.914 ms, idle RSS median
  7,144 KiB versus Go zero-device stub 42.043 ms and 22,816 KiB. The Go real
  `usbguard` CLI path exits with `IPC connect ... No such file or directory` on
  this host, so live device-list/authorization/mutation comparisons are not
  equivalent and were not claimed; details are in the review and
  `evidence/review-2026-12-27/benchmarks.json`.

Raw logs are in evidence/.

## Documentation

- Documentation index
- 2026-12-27 product, UX, security, compatibility and performance review
- Upstream, packaging and AUR publication status
- Project TODO and roadmap tracker
- Phase 1 quality audit and audit findings
- Phase 2 planning and verification: specification, state and execution contract, risk matrix, implementation plan and increment evidence

## License

MIT. See [LICENSE](LICENSE).
