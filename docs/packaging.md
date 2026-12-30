---
title: "Packaging and release"
description: "Build the deterministic source archive, Arch package and release artifacts"
status: "Published"
owner: "SrRenks"
last_updated: "2026-12-29"
review_cycle: "quarterly"
audience: "maintainers, packagers"
tags: ["packaging", "arch", "release"]
---
<!-- type: how-to -->

# Packaging and release

This page describes the Arch Linux package, deterministic source archive and
release artifacts for `rusbguard-tui` 0.7.2.

## Package metadata

`packaging/PKGBUILD` defines:

| Field | Value |
| --- | --- |
| Package | `rusbguard-tui` |
| Version | `0.7.2-1`, `x86_64` |
| License | MIT |
| Runtime dependencies | `glibc`, `gcc-libs`, `usbguard`, `dbus` |
| Build dependencies | `cargo`, `rust` |
| Installed files | `/usr/bin/rusbguard-tui`, `/usr/share/doc/rusbguard-tui/README.md`, `/usr/share/licenses/rusbguard-tui/LICENSE` |

The package has no install script and does not modify `/etc/usbguard/`, Polkit
rules, user groups or service state. `Cargo.toml` uses the same name, version,
license and repository URL, with `publish = false` and MSRV 1.89.

## Deterministic source archive

Generate the archive from the release commit:

```sh
$ git archive --format=tar --mtime=2026-12-29T00:00:00+0000 \
    --prefix=rusbguard-tui-0.7.2/ HEAD \
  | bsdtar -cf - --format=ustar @- \
  | gzip -n > rusbguard-tui-0.7.2.tar.gz
```

Fixed mtime, normalized ustar metadata and `gzip -n` make the archive
reproducible. `.gitattributes` excludes only `/packaging`, because the PKGBUILD
records the archive checksum. Documentation, evidence, changelog and roadmap
are included. Two regenerations must match byte-for-byte and the SHA-256 must
equal `sha256sums` in `packaging/PKGBUILD`; verify with `makepkg --verifysource`.

## Build and install

Place the archive beside the PKGBUILD, then build:

```sh
$ cp rusbguard-tui-0.7.2.tar.gz packaging/
$ cd packaging
$ makepkg --cleanbuild
$ sudo pacman -U rusbguard-tui-0.7.2-1-x86_64.pkg.tar.zst
```

`check()` runs the locked Rust test suite, including private-bus and PTY tests.
The build requires Rust 1.89 or newer and available Cargo dependencies. For a
source-only install, use `cargo build --release --locked` and install
`target/release/rusbguard-tui` as a normal executable.

## Verification

- `makepkg --cleanbuild` builds `rusbguard-tui 0.7.2-1` and runs all 281 tests in
  `check()`.
- The generated package contains only `/usr/bin/rusbguard-tui`,
  `/usr/share/doc/rusbguard-tui/README.md` and
  `/usr/share/licenses/rusbguard-tui/LICENSE`, plus directories.
- `makepkg --verifysource` validates the archive checksum.
- An isolated `unshare -r` pacman root verifies install, file modes, hashes and
  removal without changing the host package database.
- Release checksums and validation records are kept under
  [`docs/evidence/release/`](evidence/release/).

## Release procedure

Publication requires explicit owner approval.

1. Confirm the release commit, clean working tree, tests and archive checksum.
2. Push `main`, create and push tag `v0.7.2`, and create the GitHub release with
   the exact verified archive.
3. For the AUR, once new account registrations reopen after the AUR malware
   incident and separate owner approval is given, copy `PKGBUILD` into the AUR
   repository, generate `.SRCINFO` with `makepkg --printsrcinfo`, commit and
   push.

The repository is at <https://github.com/SrRenks/rusbguard-tui>. The AUR package
is not published yet; registrations are closed following the AUR malware
incident and publication is planned when they reopen.

---

## See also

- [Validation](validation.md)
- [Getting started](getting-started.md)
- [Changelog](../CHANGELOG.md)

---

[← Back to docs index](index.md)
