# rusbguard-tui

Rust terminal interface for USBGuard over D-Bus. It shows USBGuard devices,
events, rules, diagnostics and an interactive USB topology, and exposes guarded
temporary allow and block actions plus provenance-restricted removal of rules
added in the current session. Every mutation uses an opaque engine offer, an
explicit default-Cancel confirmation and fresh preflight reads.

Device details combine USBGuard D-Bus records with validated, read-only sysfs
metadata. Serials, device hashes, parent hashes and raw rules stay masked until
the user presses `v`. Permanent device actions and existing-rule removal remain
disabled; see [permanent device policy audit](docs/permanent-policy-audit.md)
for the USBGuard 1.1.4 findings behind that decision.

- Official upstream: <https://github.com/SrRenks/rusbguard-tui>
- Maintainer: `SrRenks` <ricardocastro.developer@gmail.com>
- Version: `0.2.0`
- License: MIT
- Target distribution: Arch Linux first; intended AUR package `rusbguard-tui`

## Features

- D-Bus-only backend for `org.usbguard1` through zbus. No CLI fallback, native
  IPC client, socket transport or systemd call.
- Guarded temporary allow and block actions with default-Cancel confirmation,
  reject-impact gating, fresh preflight, post-operation reconciliation and an
  outcome-unknown hold that blocks further mutations until acknowledged.
- Removal of rules added in the current session only. Existing daemon rules
  have unknown provenance and stay unremovable.
- Five tabs: Devices, Events, Rules, Diagnostics and Topology.
- Device details for manufacturer, product, VID:PID, class, speed, interfaces
  and drivers, parent hub, port path, kernel authorization, USBGuard selectors,
  runtime power and evaluation details.
- Interactive topology with expandable tree layout for shallow topologies and a
  compact path table for deep or narrow terminals. Missing ancestors and
  devices without a valid port stay visible. Hub actions warn about downstream
  devices and never act recursively.
- Privacy masking by default for serials, hashes, parent hashes and raw rule
  text; `v` reveals values for the current view only and resets on tab change.
- Terminal-native semantic colors honoring `NO_COLOR`, `RUSBGUARD_TUI_COLOR`
  and `--color auto|never|always|16|256|truecolor`. Focus and status do not rely
  on color.
- Keyboard navigation for lists, topology and dialogs (arrows, Tab, Shift+Tab,
  Enter, Esc), scrollable details and help, and explicit minimum-size states.
- Polkit, TTY, SSH and tmux diagnostics with `pkttyagent` guidance. The
  application never starts or manages authentication agents.
- Event-driven redraws with a one-second refresh only for clock-bearing views.
- A GitHub Actions workflow for formatting, Clippy, tests, doctests and a
  release build on Rust 1.89.0.

## Requirements

- Linux x86_64 (Arch Linux validated; other architectures not validated).
- A running USBGuard D-Bus service (`org.usbguard1`). USBGuard owns rule
  parsing, matching and authorization.
- A normal non-root user session. The binary refuses effective UID 0.
- Polkit authorization for mutations. Reads use the default USBGuard policy for
  an active local session; mutations use interactive authorization with
  `NO_AUTO_START` and fail visibly when denied, cancelled or unavailable.
- An external Polkit agent: graphical sessions use the desktop agent; TTY or
  SSH sessions without one need `pkttyagent --process <rusbguard-tui-pid>` run
  separately. Prefer `--fallback` if an agent might already exist. The
  application does not start agents or modify Polkit, D-Bus, USBGuard, udev or
  systemd configuration.
- Rust 1.89 or newer when building from source. Rust/Cargo 1.89.0 is the
  verified MSRV.

## Build and test

```sh
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked --all-targets
cargo test --locked --doc
cargo build --release --locked
```

The static musl build target, when installed, is:

```sh
cargo build --release --locked --target x86_64-unknown-linux-musl
```

The test suite executes 216 tests: 182 library unit tests, 3 binary unit tests,
2 capability-boundary tests, 8 private-bus D-Bus contract tests, 9 PTY tests
and 12 compile-fail doctests, plus 2 ignored PTY helper entry points. Private-bus
tests start their own `dbus-daemon` and do not touch the host bus. PTY tests
require `/dev/ptmx`. The GitHub Actions workflow runs these checks on Rust
1.89.0; it has not been executed on GitHub yet.

## Installation

### Arch Linux package

The repository includes a `PKGBUILD` under `packaging/` for `rusbguard-tui
0.2.0-1`, depending on `glibc`, `gcc-libs`, `usbguard` and `dbus`. It installs
only:

- `/usr/bin/rusbguard-tui` (0755)
- `/usr/share/doc/rusbguard-tui/README.md`
- `/usr/share/licenses/rusbguard-tui/LICENSE`

Generate the deterministic source archive from the release commit and verify it
against the `sha256sums` value in `packaging/PKGBUILD` before building:

```sh
git archive --format=tar --mtime=2026-12-26T00:00:00+0000 --prefix=rusbguard-tui-0.2.0/ HEAD \
  | bsdtar -cf - --format=ustar @- \
  | gzip -n > packaging/rusbguard-tui-0.2.0.tar.gz
cd packaging
makepkg --cleanbuild
sudo pacman -U rusbguard-tui-0.2.0-1-x86_64.pkg.tar.zst
```

Release archive details and the publication process are in
[docs/packaging.md](docs/packaging.md). The package does not edit
`/etc/usbguard/`, Polkit rules, user groups or service state.

### From source

```sh
cargo build --release --locked
sudo install -Dm0755 target/release/rusbguard-tui /usr/local/bin/rusbguard-tui
```

Run the application as a normal desktop user without `sudo`.

### Read-only check

```sh
rusbguard-tui --version
rusbguard-tui --help
rusbguard-tui --probe
```

`--probe` performs one headless read-only D-Bus query and prints device/rule
counts, `ImplicitPolicyTarget`, parsed device identities and reject-check
status. It does not request any mutation.

## Usage and keys

| Key | Action |
| --- | --- |
| `1`..`5` | Devices, Events, Rules, Diagnostics, Topology |
| `Tab`, `Shift+Tab` | Next or previous tab |
| `Up`, `k` / `Down`, `j` | Move selection |
| `a` / `b` | Request temporary allow/block for the selected device on Devices or Topology |
| `x` | Request removal of the selected session rule on Rules |
| `i`, `Enter` | Toggle device details on Devices or Topology |
| `Left`, `Right` | On Topology: collapse/expand or move to parent/first child |
| `Space` | On Topology: toggle fold of the selected node |
| `PageUp`, `PageDown` | Scroll details, an open modal or help |
| `v` | Toggle temporary sensitive-data reveal for the current tab |
| `h` | Review a mutation hold |
| `?` | Open scrollable help |
| `r` | Request an immediate refresh |
| `q`, `Ctrl+C` | Quit when no mutation or hold is active |

Confirmation modals focus Cancel first; outcome and hold modals focus Close
first. Arrow keys, Tab and Shift+Tab move focus. A non-color `[ label ]` marker
with a pointer (`▶`) shows focus, Enter activates the focused control and Esc
cancels or closes. Rule removal requires typing the exact rule ID before
Confirm is enabled. Quit is blocked while a mutation is in flight or a hold is
active.

The header shows D-Bus connection, data freshness and hold/reveal status. The
footer shows mutation state, context keys and a reveal warning. Events marks
signal gaps and dropped history rows. Diagnostics reports the authorization
model, display/SSH/tmux/TERM facts, `pkttyagent` availability and guidance; it
does not infer a running agent from `DISPLAY` or `WAYLAND_DISPLAY`.

## Privacy, topology and color

- Serial numbers, device hashes, parent hashes and raw policy rules are masked
  by default across tabs, events, diagnostics, errors and modals. Pressing `v`
  reveals them only for the current tab and resets on tab change. Hashes and
  descriptors are identifying values, not secrets or trust proofs; masking
  reduces accidental screen disclosure.
- Topology and metadata are informational. Sysfs metadata is read only after
  validating the USBGuard `via-port` path and matching `idVendor`/`idProduct`.
  Missing, incomplete or mismatched sysfs never hides a USBGuard device and
  never grants authorization. Interfaces attach to their USB device and have no
  separate action. Non-USB dock functions such as DisplayPort Alt Mode are not
  fabricated as USB devices.
- Colors use the terminal default foreground/background, ANSI semantic colors
  when enabled, and reverse/bold modifiers for selection and focus. Automatic
  detection honors non-empty `NO_COLOR`, empty or `dumb` `TERM`, non-TTY
  output, `COLORTERM` truecolor and `*256color` TERM values. Manual overrides
  are `--color <auto|never|always|16|256|truecolor>` and
  `RUSBGUARD_TUI_COLOR`.

## Validation and limitations

Release evidence and reproduction details are in [evidence/README.md](evidence/README.md)
and [docs/validation.md](docs/validation.md):

- Rust/Cargo 1.89.0 formatting, Clippy with `-D warnings`, locked all-target
  and doc tests and GNU/static musl release builds pass.
- Disposable Alpine 3.23 VM validation of the 0.2.0 binary with USBGuard
  1.1.4-r1 and virtual USB devices passed privacy/missing-agent denial,
  `pkttyagent` allow/block and cancellation, signal recovery, reconnect,
  timeout hold, daemon loss during a mutation and reject-rule handling. The
  Alpine live VM uses a documented test-only Polkit rule because it has no
  logind session.
- A prior disposable Arch Linux VM run covered local tty logind sessions and
  default Polkit policy; it was not re-run during final closure.
- `makepkg --cleanbuild` with the full test suite in `check()`, isolated
  `unshare -r` pacman install/upgrade/remove and non-root binary checks passed.
  The owner-installed host package was verified with `pacman -Qkk`, matching
  package hashes, non-root `--version`/`--help`, read-only `--probe` and PTY
  smoke; probe output and USBGuard service state stayed unchanged.
- Read-only host `--probe` returned 16 devices and 16 rules with zero reject
  candidates or parse errors. No host USB authorization mutation was performed.
- Not validated: physical TTY, real host SSH PTY sessions, host default-policy
  Polkit mutation prompts, the Arch VM suite during final closure, real
  hardware docks or large real-device topology trees, graphical Polkit agents,
  aarch64, future USBGuard versions and GitHub-hosted CI. Do not assume
  production readiness or full hardware validation.

Benchmark methodology and measured Rust/Go results are in
[docs/benchmarks.md](docs/benchmarks.md) and `evidence/benchmarks/`. The Go
comparison uses a zero-device CLI stub for UI overhead only; live
Rust-versus-Go backend and mutation benchmarks were not measured.

## Documentation

- [Documentation index](docs/index.md)
- [Architecture](docs/architecture.md)
- [Security model](docs/security.md)
- [Validation and evidence](docs/validation.md)
- [Benchmarks](docs/benchmarks.md)
- [Arch packaging and release process](docs/packaging.md)
- [Permanent device policy audit](docs/permanent-policy-audit.md)
- [Release notes for v0.2.0](docs/release-notes-v0.2.0.md)
- [Validation and benchmark evidence](evidence/README.md)
- [Project TODO and roadmap](TODO.md)

The earlier development name `usbguard-tui-rs` appears only in older private
checkouts and historical notes; the public project, package and executable name
is `rusbguard-tui`.

## License

MIT. See [LICENSE](LICENSE).
