# Building AURIVO

How to build the app and its installers from source.

## Prerequisites

| Platform | Requirements |
|----------|--------------|
| All | Rust stable (edition 2021), `git` |
| Windows | Visual Studio C++ build tools, WebView2 (included in Windows 10/11) |
| macOS | Xcode command line tools |
| Linux | `libasound2-dev`, `libwebkit2gtk-4.1-dev`, `libgtk-3-dev`, `libayatana-appindicator3-dev`, `librsvg2-dev`, `libxdo-dev`, `libssl-dev`, `pkg-config` |

Linux (Debian/Ubuntu):

```bash
sudo apt-get install -y libasound2-dev libwebkit2gtk-4.1-dev libgtk-3-dev \
  libayatana-appindicator3-dev librsvg2-dev libxdo-dev libssl-dev pkg-config
```

## Build the libraries

```bash
cargo build -p aurivo-core -p aurivo-dsp -p aurivo-audio-engine
```

## Run the desktop app

```bash
cargo run -p aurivo-desktop
```

## Build installers

Install the Tauri CLI once:

```bash
cargo install tauri-cli --version "^2" --locked
```

Then, from the repository root:

```bash
# Native bundles for the current platform
cargo tauri build

# Or pick formats
cargo tauri build --bundles deb,rpm,appimage   # Linux
cargo tauri build --bundles nsis,msi           # Windows
cargo tauri build --bundles app,dmg            # macOS
```

Artifacts land in `target/release/bundle/`:

| Platform | Files |
|----------|-------|
| Windows | `nsis/AURIVO_<version>_x64-setup.exe`, `msi/AURIVO_<version>_x64_en-US.msi` |
| Linux | `deb/AURIVO_<version>_amd64.deb`, `rpm/AURIVO-<version>-1.x86_64.rpm`, `appimage/AURIVO_<version>_amd64.AppImage` |
| macOS | `macos/AURIVO.app`, `dmg/AURIVO_<version>_<arch>.dmg` |

Linux `.rpm` packaging needs `rpmbuild` (`sudo apt-get install rpm` on Ubuntu).
The AppImage bundler downloads `linuxdeploy` on first use, so it needs network
access once.

Cross-compiling installers is not supported: build each platform on its own
host (or use the GitHub Actions release workflow).

## Icons

The icon set is generated deterministically:

```bash
node scripts/generate-icons.mjs
```

This writes the PNG sizes, the multi-size Windows `.ico` and the macOS icon
inputs under `apps/desktop/src-tauri/icons/`. Commit the generated files after
changing the design.

## Versioning

```bash
node scripts/version-bump.mjs 1.0.0
```

updates the Tauri config and every crate manifest. Keep the Git tag, the Tauri
version and `Cargo.toml` in sync; the release workflow refuses to publish when
the tag and `tauri.conf.json` disagree.

## Verification

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --workspace --release
node scripts/check-links.mjs
```

Resource-constrained machines: prefer `cargo build -p <crate>` for the library
crates, and let GitHub Actions do full cross-platform release builds.
