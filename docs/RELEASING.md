# Releasing AURIVO

This document describes the release process from a clean checkout to published
installers.

## Prerequisites

- Write access to the repository and permission to create releases.
- Platform toolchains: WebView2 on Windows, WebKit2GTK on Linux, Xcode command line tools on macOS.
- A version tag following semantic versioning, for example `v0.1.0`.

## Versioning

AURIVO follows Semantic Versioning:

- **patch** — bug fixes that do not change behaviour intentionally,
- **minor** — new features or new state fields with backwards-compatible presets,
- **major** — incompatible preset format or audio-path changes.

Update these files before tagging:

1. `apps/desktop/src-tauri/tauri.conf.json` → `version`
2. `crates/*/Cargo.toml` (only when publishing crates)
3. `CHANGELOG.md` → move entries from *Unreleased* into the new section
4. `Cargo.lock` → refresh with `cargo check --workspace`

## Local verification

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --workspace --release
```

Smoke test the built app:

- start the engine with default devices,
- confirm levels and spectrum move while speaking,
- save and reload a preset,
- record, save and play back a WAV,
- stop and confirm recording stops.

## Icons

Installer icons are generated from a deterministic source script:

```bash
node scripts/generate-icons.mjs
```

It writes the PNG sizes, the multi-size Windows `.ico` and the Tauri icon inputs
under `apps/desktop/src-tauri/icons/`. Commit the regenerated files after
changing the design.

## Tagging

```bash
git tag -a v0.1.0 -m "AURIVO 0.1.0"
git push origin v0.1.0
```

The `Release` workflow (`.github/workflows/release.yml`):

1. **verify** - checks out the tag, rejects a tag that does not match the
   `tauri.conf.json` version, then runs format, clippy and the workspace tests;
2. **build** - a matrix over Linux x64 (`ubuntu-22.04`), Windows x64,
   macOS arm64 (`macos-14`) and macOS x64 (`macos-13`): installs platform
   dependencies, builds the installers with the Tauri CLI, validates that the
   expected artifacts exist and are non-empty, and uploads them;
3. **publish** - only for `v*.*.*` tags: collects the installers, writes
   `SHA256SUMS.txt`, and creates the GitHub release with generated notes plus the
   installation template.

`workflow_dispatch` runs the verify and build jobs without publishing.

## Bundle outputs

| Platform | Output |
|----------|--------|
| Windows | `AURIVO_<version>_x64-setup.exe` (NSIS) and `AURIVO_<version>_x64_en-US.msi` |
| macOS | `AURIVO.app` and `AURIVO_<version>_<arch>.dmg` |
| Linux | `AURIVO_<version>_amd64.deb`, `AURIVO-<version>-1.x86_64.rpm`, `AURIVO_<version>_amd64.AppImage` |

## Bundle outputs

| Platform | Output |
|----------|--------|
| Windows | MSI and NSIS installers under `target/release/bundle` |
| macOS | `.app` and `.dmg` |
| Linux | `.deb` and AppImage |

## Checksum manifest

The publish job writes `SHA256SUMS.txt` next to the installers with one
`sha256  filename` line per file. For a local artifact directory:

```bash
node scripts/release-manifest.mjs artifacts
```

On Linux and macOS verify with `sha256sum -c SHA256SUMS.txt`; on Windows compare
the hash returned by `Get-FileHash <file> -Algorithm SHA256`.

## Signing

Builds are unsigned until signing secrets are configured (see
`docs/PLATFORM_SUPPORT.md`). Never describe an unsigned build as signed:

- **Windows**: an Authenticode certificate and the corresponding Tauri
  configuration for the NSIS/MSI installers.
- **macOS**: a Developer ID certificate plus notarisation
  (`APPLE_CERTIFICATE`, `APPLE_ID`, `APPLE_TEAM_ID`, ...).

## After publishing

- Confirm every artifact can be downloaded and installed.
- Verify the app starts on a machine with no development tools installed.
- Announce breaking preset changes and provide a migration path.
- Start a new *Unreleased* section in `CHANGELOG.md`.
