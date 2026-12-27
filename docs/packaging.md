# Packaging and release process

The Arch Linux package name, project name and executable are `rusbguard-tui`;
the Rust library identifier is `rusbguard_tui`. Version `0.2.0` is a
development-stage `0.x` release, not a production-readiness claim.

## Package metadata

`packaging/PKGBUILD` defines:

- `pkgname=rusbguard-tui`, `pkgver=0.2.0`, `pkgrel=1`, `arch=('x86_64')`
- License: MIT
- Runtime dependencies: `glibc`, `gcc-libs`, `usbguard`, `dbus`
- Build dependencies: `cargo`, `rust`
- Installed files: `/usr/bin/rusbguard-tui` (0755),
  `/usr/share/doc/rusbguard-tui/README.md` and
  `/usr/share/licenses/rusbguard-tui/LICENSE`
- No install script; the package does not edit `/etc/usbguard/`, Polkit rules,
  user groups, services or other host configuration.

`Cargo.toml` uses the same name, version, license, repository URL, homepage and
MSRV 1.89, with `publish = false`.

## Deterministic source archive

The release source archive is generated from the release commit with:

```sh
git archive --format=tar --mtime=2026-12-26T00:00:00+0000 \
  --prefix=rusbguard-tui-0.2.0/ HEAD \
  | bsdtar -cf - --format=ustar @- \
  | gzip -n > rusbguard-tui-0.2.0.tar.gz
```

Fixed timestamps, normalized ustar metadata (dropping Git's pax global header
with the commit ID) and `gzip -n` make the archive reproducible.
`.gitattributes` exports everything except `packaging/`, because the PKGBUILD
contains the archive checksum. Documentation, evidence and TODO are part of
the reproducible source archive. Two regenerations must be byte-identical and
the SHA-256 must equal the `sha256sums` entry in `packaging/PKGBUILD`;
`makepkg --verifysource` verifies that relationship.

## Build and install locally

Place the generated `rusbguard-tui-0.2.0.tar.gz` next to `packaging/PKGBUILD`
as `packaging/rusbguard-tui-0.2.0.tar.gz`, then:

```sh
cd packaging
makepkg --cleanbuild
sudo pacman -U rusbguard-tui-0.2.0-1-x86_64.pkg.tar.zst
```

The package `check()` step runs the locked Rust test suite, including
private-bus and PTY tests. The build requires a working Rust 1.89-or-newer
toolchain and cached or reachable Cargo dependencies. `bsdtar` is provided by
`libarchive`/`base-devel` on Arch Linux.

For a source-only install, build with `cargo build --release --locked` and
install `target/release/rusbguard-tui` as a normal executable.

## Verification evidence

- `makepkg --cleanbuild` built `rusbguard-tui 0.2.0-1` from the deterministic
  archive and passed all 216 tests in `check()`.
- An isolated `unshare -r` pacman root verified install, file modes, package
  queries, upgrade to a test `0.2.0-2` package and removal
  (`REMOVED_CLEAN`, `QUERY_NOT_FOUND`). Runtime dependencies were assumed in
  the empty root and hooks were disabled for that test.
- The owner-authorized host reinstall used `pkexec /usr/bin/pacman -U` with the
  locally built package. Installed file hashes match the package, ownership is
  `root:root`, `pacman -Qkk` reported 0 altered files, and non-root
  `--version`, `--help`, `--probe`, PTY smoke and service/probe state checks
  passed.
- Details and hashes are recorded in
  [`evidence/release/package-validation.log`](../evidence/release/package-validation.log),
  [`evidence/release/host-install.log`](../evidence/release/host-install.log)
  and [`evidence/release/metadata-validation.log`](../evidence/release/metadata-validation.log).

## Release and AUR status

The GitHub repository has not been published yet; no remote, tag or release
asset exists in this checkout. AUR publication is not available until the
maintainer account can be registered and publication is explicitly authorized.
Do not treat this document as authorization to push, tag, create a release,
upload artifacts or publish to the AUR.

When publication is authorized, the release procedure is:

1. Confirm the release commit and that the working tree and publication branch
   are clean; confirm no pre-sanitization history is present.
2. Regenerate the deterministic archive, verify two regenerations match and
   verify its SHA-256 against `packaging/PKGBUILD` with
   `makepkg --verifysource`.
3. Push the clean `main` branch, create and push the `v0.2.0` tag, create the
   GitHub release and upload that exact archive.
4. For the AUR, generate `.SRCINFO` from the same `PKGBUILD` and submit it only
   after registration and explicit authorization.

Do not publish from an unverified or altered archive.
