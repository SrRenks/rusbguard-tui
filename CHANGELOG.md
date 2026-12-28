# Changelog

All notable changes follow [Keep a Changelog](https://keepachangelog.com/en/1.1.0/)
and [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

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

[Unreleased]: https://github.com/SrRenks/rusbguard-tui/compare/v0.3.0...HEAD
[0.3.0]: https://github.com/SrRenks/rusbguard-tui/releases/tag/v0.3.0
[0.2.0]: https://github.com/SrRenks/rusbguard-tui/releases/tag/v0.2.0
