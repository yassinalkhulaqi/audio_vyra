# Architecture audit

> Historical snapshot - may be outdated; see the repository root for current status.

Evidence-based review of the repository at `main` (d7b5397). Sized at 76 Rust
files (~14.1k lines) plus a 958-line plain-JS/CSS/HTML frontend.

## Shape of the system

```text
aurivo-core        shared types (errors, AudioConfig, DeviceInfo, LevelMeter)
      |
aurivo-dsp         pure processors + pipeline (no I/O dependencies)
      |
aurivo-audio-engine  cpal streams, mono ring buffer, resampler, recorder,
      |              state, control, automation, MIDI parser, history, registry
      +--> aurivo-cli     offline preset/state/WAV diagnostics
      +--> aurivo-desktop Tauri commands + config/preset/path persistence
```

The layering is respected: `aurivo-dsp` has no dependencies at all, and only
`aurivo-audio-engine` and the app crates pull in `cpal`/`tauri`. No `unsafe`
blocks were found anywhere in the workspace.

## Strengths confirmed by inspection

- Real-time discipline is documented and implemented: `RtParam` snapshots,
  `try_lock` in the callback, contention counters, denormal guards.
- One serialisable `AppState` is the single source of truth for presets,
  config and the engine.
- Atomic persistence (temp file + rename) is used for config and presets.
- The workspace builds and its 336 tests pass on a clean Linux host.

## Findings

### A1 - Desktop crate fails the documented clippy gate (high)

`cargo clippy --workspace --all-targets -- -D warnings` fails on
`aurivo-desktop`:

- `paths::safe_file_name`, `paths::atomic_write`, `paths::ensure_dir` and
  `presets::validate` are never used in the binary target - the helpers exist,
  are tested, and are documented in `docs/SECURITY.md` as being in use, but no
  production path calls them;
- `impl Default for Config` is hand-written where `#[derive(Default)]` works;
- `summaries.sort_by(...)` in `presets.rs` allocates a lowercase string per
  comparison;
- `rng.next() % 2 == 0` in the fuzz test module trips `manual_is_multiple_of`.

Root cause of it reaching `main`: the CI clippy job only covers the library
crates (`-p aurivo-core -p aurivo-dsp -p aurivo-audio-engine -p aurivo-cli`),
not the workspace, while `AGENTS.md` documents the workspace-wide command.

### A2 - UI-supplied preset and bundle paths bypass `paths.rs` (high, security)

`docs/SECURITY.md` and `AGENTS.md` state that every user-supplied path goes
through `paths.rs`. Recording and playback paths do (`user_path`), but every
preset command takes a raw `dir: String` (`list_presets`, `save_preset`,
`load_preset`, `delete_preset`, `install_factory_presets`, `export_presets`,
`import_presets`) and the bundle commands take a raw `path: String`
(`export_presets_to_file`, `import_presets_from_file`) which reach
`fs::write`/`fs::read_to_string` directly. A compromised or buggy WebView can
therefore read or write arbitrary files with the user's permissions. The
defaults (`"presets"`, `"presets.json"`) are relative, so sandboxing them under
the app config directory preserves normal behaviour.

### A3 - Recording to a subdirectory fails (medium)

`save_recording` resolves `"sub/recording.wav"` under the config root but
`recorder::write_wav` calls `File::create` without creating the parent
directory, so the save fails with a bare I/O error. `paths::ensure_dir`
already exists for exactly this case and is unused.

### A4 - Atomic write is implemented three times (medium)

`paths::atomic_write`, `config::save` and `presets::save` each implement
temp-file/rename, and `export_presets_to_file` uses a plain `fs::write`.
Duplication means a future fix (fsync, error cleanup) has to be applied in
several places.

### A5 - Preset validation is not enforced (medium)

`presets::validate` detects empty names, non-finite parameters, unknown
effects and invalid EQ bands, but it is only called from tests. Nothing stops
such a preset from being saved or imported.

### A6 - Release workflow does not produce Tauri bundles (medium)

`.github/workflows/release.yml` runs `cargo build -p aurivo-desktop --release`
and then copies `target/release/bundle`, but bundle generation is performed by
the Tauri CLI, not by `cargo build`. The artifact step would silently produce
nothing. (The unmerged branch `release/v0.2.0-candidate` already carries a fix;
it was not merged in this pass - see `PULL_REQUEST_AUDIT.md`.)

### A7 - CSP disabled (accepted risk, documented)

`tauri.conf.json` sets `csp: null` because the frontend is inline. The UI never
loads remote content, but a CSP would be defence in depth. Not changed in this
pass to avoid breaking the no-bundler frontend; documented as residual risk.

## Deliberately not changed

- The mono-DSP architecture (ADR-002) and the no-bundler frontend (ADR-004)
  are recorded decisions, not defects.
- License at that time: none. The owner later chose MIT (see `LICENSE`).
