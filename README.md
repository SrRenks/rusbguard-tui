# usbguard-tui-rs

Read-only USBGuard terminal UI over D-Bus, written in Rust. This is the Phase 1
foundation: inspect USBGuard state without exposing any device-authorization or
policy-mutation operation.

The final project and AUR package name is **`usbguard-tui-rs`**. It is not
published to the AUR or crates.io yet.

## Phase 1 scope

- Backend: system D-Bus (`org.usbguard1`) through zbus only. No CLI fallback,
  native IPC client, libqb transport, or systemd call.
- Domain: device-rule parsing, device hash validation, connection generation,
  snapshot freshness, reject-candidate analysis, and single-use action tokens
  reserved for the future mutation engine.
- TUI: four read-only tabs (`Devices`, `Events`, `Rules`, `Diagnostics`), a
  read-only inspector, explicit stale/disconnected indication, and terminal
  sanitization. There are no allow/block/reject action keys.
- Events: five D-Bus signal subscriptions feed a bounded in-memory history.
  Signals trigger reconciliation; snapshots remain authoritative. No history is
  written to disk.
- No device authorization, policy append/remove, parameter write, NixOS export,
  or configuration editing is implemented. Device serials and hash values are
  hidden by default.
- The application never requires root and never invokes `sudo`. It does not
  enable, configure, or modify USBGuard, Polkit, D-Bus, or systemd.

The conservative reject check ignores rule conditions because the daemon's
`listDevices("match ...")` selector query does not evaluate them. A device is
shown as `clear`, `candidate`, `unknown`, or `pending`; candidates and failed
probes would disable allow actions once mutations exist. No action is available
in Phase 1, so no allow path exists.

## Requirements

- Linux, Arch Linux first (x86_64 validated for packaging; other architectures
  are not yet validated).
- A running USBGuard 1.1.4 daemon and the `org.usbguard1` D-Bus service.
- A normal D-Bus/Polkit environment for reads. The default USBGuard policy
  allows `listDevices`, `listRules`, and `getParameter` for an active local
  session; a denied or inactive session is reported as stale data, not guessed.
- Rust 1.89 or newer only if building from source. Rust/Cargo 1.89.0 is the
  verified MSRV and the version used for the recorded Phase 1 evidence.

The app never starts or enables services. Standard D-Bus activation semantics
are not suppressed: a method call may trigger normal bus activation if a
`.service` file exists. Service lifecycle and Polkit configuration remain the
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

- 31 domain/backend/TUI unit tests.
- 7 private-bus integration tests. They start a private `dbus-daemon`, expose a
  fake `org.usbguard1` service with the real methods, paths, all five signal
  contracts, and error names, and drive the production zbus client.
- 3 compile-fail doctests for non-`Clone` and private-construction token rules.

Exit after build with `target/release/usbguard-tui-rs`. The binary is also
buildable as a static musl executable with
`cargo build --release --locked --target x86_64-unknown-linux-musl`.

## Arch Linux installation

Admin prerequisites (not performed by the app):

```sh
sudo pacman -S --needed usbguard dbus
sudo systemctl enable --now usbguard.service usbguard-dbus.service
```

On this development host those services were not changed; validation status is
recorded in docs/phase1-evidence.md.

Local source install, without an AUR package:

```sh
cargo build --release --locked
sudo install -Dm0755 target/release/usbguard-tui-rs /usr/local/bin/usbguard-tui-rs
```

Run as the normal desktop user, not with `sudo`:

```sh
usbguard-tui-rs
usbguard-tui-rs --probe   # headless read-only smoke/diagnostic
```

If the D-Bus service is disabled or `usbguard-dbus` cannot activate, the TUI
starts, reports `D-Bus: disconnected` or `D-Bus: connecting`, keeps cached data
marked stale, and does not fall back to the CLI. It never edits service or
Polkit configuration.

## Usage and keys

| Key | Action |
| --- | --- |
| `1`..`4` | Devices / Events / Rules / Diagnostics |
| `Tab`, `Shift+Tab` | Next / previous tab |
| `Up`, `k` / `Down`, `j` | Move selection |
| `r` | Request an immediate read-only refresh |
| `q`, `Ctrl+C` | Quit and restore the terminal |

The header states connection and freshness. The footer shows a stale banner
when data cannot be trusted. The inspector hides serial and hash values.

`--probe` performs one complete read-only connection and prints counts,
`ImplicitPolicyTarget`, parsed device identities, and reject-check status. It
uses the same production D-Bus backend as the TUI.

## Packaging

Arch Linux packaging metadata is added with the release package.

## Verification status

See docs/phase1-evidence.md for commands, counts,
the isolated real-daemon harness, and the remaining gaps. In short:

- Real Rust/Cargo 1.89.0 tests, clippy, release build, and static musl build:
  **pass**.
- Private-bus D-Bus contract tests: **pass**.
- Real USBGuard 1.1.4 in a disposable Alpine 3.23 QEMU VM: `listDevices`,
  `listRules`, `getParameter`, target-rewritten reject candidate query, and a
  serial-console TUI smoke run **pass**.
- Real Arch-host D-Bus service, non-root Polkit reads in the VM, and
  real-daemon signal delivery remain **unverified** and are not claimed as
  passing.

Raw logs are in evidence/.

## Documentation

- Documentation index
- Phase 1 quality audit and audit findings
- Phase 2 planning: specification, state and execution contract, risk matrix and implementation plan

## License

MIT. See [LICENSE](LICENSE).
