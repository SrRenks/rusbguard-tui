# Changelog

All notable changes follow [Keep a Changelog](https://keepachangelog.com/en/1.1.0/)
and [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.7.3] - 2026-12-30

### Changed

- Expanded the semantic color hierarchy across Device details, Events, Rules and Diagnostics: cyan field labels and bold cyan section/table headers, default text for info content, green for allow/fresh/insert/session values, yellow for unknown/pending/stale/removal/temporary values, red for block/reject/errors/revealed data, magenta for internal placement, and dim text for masked, missing or secondary values.

## [0.7.2] - 2026-12-30

### Changed

- Keyboard Help is reorganized into color-separated sections (General, Devices, Search, Events and Rules, Filter modals, Modals and pending operations, Safety notes) with aligned key and description columns, width-aware wrapping and clamped scrolling.
- Terminal resizing now reflows the active screen and clamps scrollable modal offsets on SIGWINCH/Event::Resize.
- Compact terminal mode supports 40x10 and larger Termux/SSH or split-pane sizes: one-line tabs, compact status/footer text, reduced Devices/Events/Rules columns and compact filter modals; below 40x10 shows the minimum-size notice with quit keys.

## [0.7.1] - 2026-12-30

### Changed

- Footer now shows only operation/update status and `? Help`; full keybindings live in the scrollable Help modal.
- Pending-operation quit flow avoids the Polkit/hold soft lock: `q`/`Ctrl+C` cancel unconfirmed offers, temporary TTY Polkit prompts cancel authentication and return to the TUI, and already-dispatched requests or active holds open a default-Wait modal with an explicit Quit anyway choice.
- Pending-operation and hold quit warnings state that closing cannot revert a mutation already sent to USBGuard.

### Fixed

- `Ctrl+C` during the temporary TTY Polkit prompt now cancels only the pending authentication and returns to the live TUI instead of exiting the process; `SIGHUP` and `SIGTERM` still perform full shutdown cleanup.
- `q`/`Ctrl+C` no longer leave the TUI stuck when external Polkit authorization is waiting or a mutation hold is unresolved; users can wait or choose explicit Quit anyway and reconcile USBGuard state on the next start.

## [0.7.0] - 2026-12-30

### Changed

- Search now renders as an inline footer bar while the active view stays visible and updates live as you type.
- Placement colors use higher-contrast bold Green for `E` external and bold Magenta for `I` internal; unknown is bold Yellow and root hub stays muted.
- Topology views use box-drawing tree connectors (`├──`, `└──`, `│`) with `[+]`/`[-]` folds, `[hub]` tags and `>` selection.

## [0.6.0] - 2026-12-30

### Added

- Devices table now starts with a colored single-character `Place` column (`E` external, `I` internal, `R` root hub, `?` unknown) and hides `VID:PID` on narrow tables.
- Devices column filters (`f`), placement order toggle (`o`), column presets (`c`), live filter match counts, context-dimming for tree ancestors, and placement summaries in confirmation and permanent-policy warning modals.
- Events and Rules column filters on `f` with live match counts: Events by kind, target, device presence and rule presence; Rules by target, persistence, provenance and parse status.
- Inspector shows up to four recent session events for the selected device, respecting reveal masking.

### Changed

- Tree views use ASCII connectors, `[+]`/`[-]` fold markers and a muted `[hub]` tag instead of geometric symbols; row and modal selection markers use `>`.

## [0.5.0] - 2026-12-29

### Added

- Device placement information in Devices and Inspector details: internal, external, hub/dock and unknown classification with connect-type, sysfs removable and port-path evidence.
- Global `/` search filtering Devices (tree and list), Events, Rules and Diagnostics, with privacy-aware matching and selection skipping hidden rows.
- Default Devices ordering with external devices at the top and internal devices at the bottom, including tree sibling ordering.
- Responsive Devices layout that moves the Inspector below the table/tree on vertical terminals.

### Changed

- README now documents release package updates, source updates and the planned AUR publication after registrations reopen.

## [0.4.0] - 2026-12-29

### Added

- `--auth-agent auto` default TTY Polkit fallback that starts a temporary
  `pkttyagent` bound to the exact application process without `--fallback`,
  prints account-password instructions, suspends and restores the TUI around
  the prompt, and reaps the agent after one confirmed temporary mutation.
- `Shift+A` and `Shift+B` manual permanent-policy warning with the selected
  device identity and exact USBGuard CLI command, shown only when
  `usbguard --version` reports 1.1.4.
- New-device label pulse animation and a single square marker for hubs/docks
  in the topology tree.

### Changed

- Diagnostics, help, README and documentation describe the default auto Polkit
  agent selection, the `--auth-agent external` override and read-only manual
  permanent warnings.

## [0.3.0] - 2026-12-27

### Added

- `t` toggles the Devices view between tree and flat list.
- Tree view is the default Devices view, showing root hubs, hubs, docks,
  composite devices and down-stream devices in one hierarchy.

### Changed

- Device actions, details, privacy masking and hub warnings now operate in
  both Devices views.
- Devices tree rows use the same columns, status colors, reject notes and
  inspector layout as the flat list, with tree connectors and fold markers in
  the Device column.
- Moved retained validation evidence under `docs/evidence/` with index pages
  and updated references, leaving the repository root limited to project,
  build, source, test and documentation entries.
- Expanded the README as the project entry point; removed duplicated command
  and validation-limit sections from the checklist and roadmap; grouped release
  logs by version and removed the obsolete 0.2.0 history-validation log.
- Documentation restructured around getting started, architecture, security,
  validation, roadmap and decision records.
- Root documentation now includes this changelog; superseded release notes and
  the standalone TODO file were removed.

### Removed

- Separate Topology tab and the `5` tab shortcut.

## [0.2.0] - 2026-12-27

### Added

- First public release of the Rust USBGuard D-Bus terminal interface.
- Guarded temporary allow and block actions with confirmation, preflight,
  reconciliation and outcome-unknown hold.
- Session-only rule removal, privacy masking, tree topology view, terminal
  color modes, diagnostics and Arch packaging.
- Unit, D-Bus contract, PTY, compile-fail and disposable VM validation
  evidence.

### Security

- Permanent device allow and block remain disabled after the USBGuard 1.1.4
  API audit; existing daemon rules are not removable.

[Unreleased]: https://github.com/SrRenks/rusbguard-tui/compare/v0.7.3...HEAD
[0.7.3]: https://github.com/SrRenks/rusbguard-tui/releases/tag/v0.7.3
[0.7.2]: https://github.com/SrRenks/rusbguard-tui/releases/tag/v0.7.2
[0.7.1]: https://github.com/SrRenks/rusbguard-tui/releases/tag/v0.7.1
[0.7.0]: https://github.com/SrRenks/rusbguard-tui/releases/tag/v0.7.0
[0.6.0]: https://github.com/SrRenks/rusbguard-tui/releases/tag/v0.6.0
[0.5.0]: https://github.com/SrRenks/rusbguard-tui/releases/tag/v0.5.0
[0.4.0]: https://github.com/SrRenks/rusbguard-tui/releases/tag/v0.4.0
[0.3.0]: https://github.com/SrRenks/rusbguard-tui/releases/tag/v0.3.0
[0.2.0]: https://github.com/SrRenks/rusbguard-tui/releases/tag/v0.2.0
