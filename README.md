# usbguard-tui-rs

USBGuard terminal UI over D-Bus, written in Rust. The visible TUI is still
read-only: the guarded mutation backend, action guard, engine and worker are
implemented and tested below the UI, but mutation controls and confirmation
screens are not exposed until Increment 4.

The final project and AUR package name is **`usbguard-tui-rs`**. It is not
published to the AUR or crates.io yet.

## Current status

- Backend: system D-Bus (`org.usbguard1`) through zbus only. No CLI fallback,
  native IPC client, libqb transport, direct socket or systemd call. The
  read-only port and the separate token-only mutation port are both present.
- Domain/engine: device-rule parsing, device hash validation, connection
  generation, snapshot freshness, reject-candidate analysis, single-use action
  tokens, canonical engine state, fresh preflight, reconciliation and the
  outcome-unknown mutation hold.
- Worker: owns the engine and canonical state, publishes read-only state
  snapshots, verifies service readiness before a connected view, watches
  `NameOwnerChanged`, records signal-queue gaps, and keeps processing signals
  and bounded commands while a long mutation is in flight.
- TUI: four read-only tabs (`Devices`, `Events`, `Rules`, `Diagnostics`), a
  read-only inspector, explicit stale/disconnected indication, and terminal
  sanitization. There are no allow/block/reject action keys yet.
- Events: five USBGuard signal subscriptions plus the D-Bus owner watcher feed
  a bounded in-memory history. Signals invalidate state and trigger
  reconciliation; snapshots remain authoritative. Dropped signal batches are
  recorded as gaps. No history is written to disk.
- Temporary allow/block and provenance-restricted rule removal are implemented
  in the backend and engine only; permanent device actions, append/remove for
  existing rules, parameter writes, NixOS export and configuration editing are
  not exposed. UI privacy reveal and root refusal remain Increment 4 work.
- The application never requires root and never invokes `sudo`. It does not
  enable, configure, or modify USBGuard, Polkit, D-Bus, or systemd.

The conservative reject check ignores rule conditions because the daemon's
`listDevices("match ...")` selector query does not evaluate them. A device is
shown as `clear`, `candidate`, `unknown`, or `pending`; candidates and failed
probes disable allow actions in the engine. The visible TUI has no action key
yet, so no allow path is exposed there.

## Requirements

- Linux, Arch Linux first (x86_64 validated for packaging; other architectures
  are not yet validated).
- A running USBGuard 1.1.4 daemon and the `org.usbguard1` D-Bus service.
- A normal D-Bus/Polkit environment for reads. The default USBGuard policy
  allows `listDevices`, `listRules`, and `getParameter` for an active local
  session; a denied or inactive session is reported as stale data, not guessed.
- Rust 1.89 or newer only if building from source. Rust/Cargo 1.89.0 is the
  verified MSRV and the version used for the recorded Phase 1 evidence.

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

- Domain, engine, worker, backend and TUI unit tests.
- 7 private-bus integration tests. They start a private `dbus-daemon`, expose a
  fake `org.usbguard1` service with the real methods, paths, all five signal
  contracts, and error names, and drive the production zbus client. Additional
  private-bus mutation and owner-change tests live with the backend modules.
- 12 compile-fail doctests for token privacy, non-`Clone`, private construction
  and raw-ID mutation rejection.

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

See TODO.md for the living roadmap, docs/phase2/index.md
for the latest increment verification, and
docs/phase1-evidence.md for the Phase 1 baseline. In short:

- Real Rust/Cargo 1.89.0 tests, clippy, release build, and static musl build:
  **pass**.
- Private-bus D-Bus contract tests: **pass**.
- Real USBGuard 1.1.4 in a disposable Alpine 3.23 QEMU VM: `listDevices`,
  `listRules`, `getParameter`, target-rewritten reject candidate query, and a
  serial-console TUI smoke run **pass**.
- Real Arch-host D-Bus service, non-root Polkit reads in the VM, and
  real-daemon signal delivery remain **unverified** and are not claimed as
  passing. Guarded mutation UI controls, privacy masking/reveal, UID 0 refusal
  and real non-root mutation validation remain pending Increment 4/5 work.

Raw logs are in evidence/.

## Documentation

- Documentation index
- Project TODO and roadmap tracker
- Phase 1 quality audit and audit findings
- Phase 2 planning and verification: specification, state and execution contract, risk matrix, implementation plan and increment evidence

## License

MIT. See [LICENSE](LICENSE).
