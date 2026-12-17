# Execution plan

> Historical snapshot - may be outdated; see the repository root for current status.

Autonomous completion pass over AURIVO. This file is the durable plan; status
lives in [`EXECUTION_STATUS.md`](EXECUTION_STATUS.md) and the findings that
drive it in [`ARCHITECTURE_AUDIT.md`](ARCHITECTURE_AUDIT.md) and
[`TESTING_BASELINE.md`](TESTING_BASELINE.md).

## Constraints

- `main` is never modified. All work happens on `completion/*` branches and is
  integrated on `completion/final-integration`.
- Nothing is pushed. No GitHub PR, release or remote setting is touched.
- License at that time: none. The owner later chose MIT (see `LICENSE`).
- Claims require evidence. A gate is PASS only after it actually ran.

## Environment used for this pass

- Ubuntu 24.04, x86_64, 4 vCPU.
- Rust stable 1.100.1 installed into the user profile for this pass.
- System libraries installed to build the full workspace:
  `libasound2-dev`, `pkg-config`, `libwebkit2gtk-4.1-dev`, `libxdo-dev`,
  `libssl-dev`, `libayatana-appindicator3-dev`, `librsvg2-dev`.
- No audio hardware, no GitHub CLI authentication, no Windows/macOS hosts.

## Workstreams, in priority order

1. **Repository audit and baseline** - record the real state of every gate
   before changing behaviour. Done in `TESTING_BASELINE.md`.
2. **Desktop crate gate failures** - `cargo clippy --workspace --all-targets
   -- -D warnings` fails on `aurivo-desktop` (dead code, a derivable `Default`,
   `sort_by`, `is_multiple_of`). CI never caught this because its clippy job
   excludes the desktop crate.
3. **Path handling security** - preset directory and bundle file paths from
   the UI bypass `paths.rs`, contradicting `docs/SECURITY.md` and `AGENTS.md`.
   Sandbox them under the app config directory, reuse `safe_file_name`, and
   create recording subdirectories with `ensure_dir`.
4. **Atomic write de-duplication** - `config.rs`, `presets.rs` and the export
   command each re-implement the temp-file/rename pattern; route them through
   `paths::atomic_write`.
5. **Preset validation wiring** - `presets::validate` exists but is only used
   by tests. Use it where presets are persisted so a structurally invalid
   preset cannot silently enter the library.
6. **CI alignment** - make CI run the same workspace-wide gate that
   `AGENTS.md` documents, so desktop-crate regressions fail in review.
7. **Remote branch review** - classify the 19 unmerged branches
   (`PULL_REQUEST_AUDIT.md`) and integrate only what is safe and verified.
8. **Documentation** - update `SECURITY.md`, `CHANGELOG.md` and the audit
   files with verified results.

## Definition of done for this pass

- `cargo fmt --all -- --check` passes.
- `cargo clippy --workspace --all-targets -- -D warnings` passes.
- `cargo test --workspace` passes.
- `cargo build --workspace --release` passes on this host.
- Every behaviour change has a test and a changelog line.
- No claim is made for hardware, platforms or CI runs that were not executed.
