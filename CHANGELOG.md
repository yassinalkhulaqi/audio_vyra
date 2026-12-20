# Changelog

All notable changes to this project are documented here. The format follows
Keep a Changelog and the project adheres to Semantic Versioning from v0.1.0.

## [Unreleased]

### Added

- UI accessibility and localisation pass: Spanish locale, every static
  control has an associated label or `aria-label`, the transport status is a
  live region, and tests enforce that every `data-i18n` key is translated in
  all locales and every `label for` points at an existing control.
- Optional `criterion` benchmarks for every effect and the full chain
  (`cargo bench -p aurivo-dsp --bench criterion_dsp`); the default
  dependency-free bench harness is unchanged.

- Spectrum display settings: peak-hold decay and log/linear frequency scale
  are configurable in the UI and persisted in local storage.
- Undo/redo history depth is configurable at runtime (`History::with_limit`,
  `set_limit`, engine and Tauri `set_history_limit`), and the app now exposes
  Checkpoint / Undo / Redo controls with a depth input.
- Recording latency compensation is now end-to-end: stopping a take freezes
  the buffered-latency estimate as a sample offset and saving trims it from
  the front of the file, so the recording lines up with what was monitored.
  The UI shows the applied offset.
- Automation is now part of `AppState`: tempo, routes, LFO shape, rate,
  depth, phase, bypass state and tempo division persist through
  `get_state`/`set_state`, the session config and presets (preset format v4;
  older presets load with empty automation). Routes are sanitized before
  reaching DSP math, and the UI exposes a per-route LFO phase control.
- Offline render/export: `AudioEngine::render_offline` processes a buffer
  through the effect chain without audio streams at the file's sample rate.
  The CLI gains `aurivo render <in.wav> <state.json> <out.wav>` (mono export)
  and the desktop app a Render button.
- Recording latency compensation is now end-to-end: stopping a take freezes
  the buffered-latency estimate as a sample offset and saving trims it from
  the front of the file, so the recording lines up with what was monitored.
  The UI shows the applied offset.
- Deterministic property-style tests for `AppState` round-trips in
  `aurivo-audio-engine` (`tests/state_property.rs`, no new dependencies):
  hundreds of hostile states per property assert that `state()` output is
  finite and within every parameter descriptor range, that sanitising is a
  fixed point, that chain order and bypass flags survive serialisation, and
  that extreme inputs are rejected or clamped.

### Security

- Dependency audit (`cargo audit`): `ringbuf` 0.4.8 -> 0.5.3
  (RUSTSEC-2026-0293, double free/use-after-free on a panicking `Drop`),
  `serde_json` 1.0.157 (RUSTSEC-2026-0649/0650/0659), `url` 2.5.9
  (RUSTSEC-2026-0592) and `cookie` 0.18.4 (RUSTSEC-2026-0594). No
  vulnerabilities remain; the remaining advisories are unmaintained or
  unsound transitive crates from the Tauri/GTK stack with no fixed
  upgrade available.
- Preset directories and preset-bundle files from the UI are now resolved
  through `paths.rs` under the app config directory like every other
  user-supplied path; bundle file names pass through `safe_file_name`
  (`resolve_file_under`). Previously these commands accepted arbitrary
  absolute or `..` paths, contradicting `docs/SECURITY.md`.
- `save_preset` rejects structurally invalid presets and `import_bundle`
  skips them, using the previously test-only `presets::validate`.

### Fixed

- Skip link text was the browser-default blue on the dark panel (contrast
  1.9:1, fails WCAG AA); it now uses the panel text color.
- CI workflow was unparseable: a committed merge-conflict marker in
  `.github/workflows/ci.yml` meant GitHub Actions could not run it. Resolved
  and validated as YAML.
- `aurivo-cli wav info` could panic with a division by zero on a
  malformed WAV whose `fmt` chunk declares fewer than 8 bits per sample;
  frame count now falls back to 0.
- The MIDI Tauri commands (`handle_midi`, `midi_learn`, `midi_cancel_learn`,
  `midi_tempo`) no longer panic when the engine mutex is poisoned; they use
  the shared poison-safe lock.
- Linux packaging: `bundle.category` was `AudioVideo`, which the Tauri 2
  bundler rejects (`invalid category`); use `Music`. The `deb` bundle now
  builds locally (`AURIVO_0.1.0_amd64.deb`, 2.8 MiB, installs
  `/usr/bin/aurivo-desktop`).
- `aurivo-dsp` snapshot tests were not portable: exact FNV hashes of
  quantised samples flip when platform `sin`/`cos` differ in the last bit.
  They now compare peak, RMS and per-block RMS with a 0.1% tolerance, so
  `cargo test --workspace` passes on Linux again (it failed on `main`).
- Saving a recording to a subdirectory failed because the parent directory
  was never created; `save_recording` now creates it with `ensure_dir`.
- Desktop crate failed the workspace clippy gate (dead code in `paths.rs`
  and `presets.rs`, `derivable_impls`, `unnecessary_sort_by`,
  `manual_is_multiple_of`). The helpers are now used in production paths.
- CI never ran clippy on the desktop crate; both desktop jobs now run
  `cargo clippy -p aurivo-desktop --all-targets -- -D warnings`.
- Audio callbacks no longer resize scratch buffers, the resampler's pending
  buffer is fixed-capacity, and WAV playback is lock-free.
- Tauri commands return structured `CommandError` values and recover from
  poisoned engine locks instead of panicking.
- Desktop crate failed to build on `main`: Tauri 2 NSIS `installMode`
  `perUser` is not a valid variant; use `currentUser`.
- Session config is now a **versioned envelope** (`version`,
  `CONFIG_FORMAT_VERSION = 1`); legacy flat configs (top-level `gain_db`
  + device names) are migrated on load; `version` 0 upgraded; newer
  versions rejected; non-finite `params` dropped; atomic write unchanged.
- Tauri UI no longer fails at startup because the global API is enabled and
  initialization waits for `DOMContentLoaded`.
- Command argument keys use the camelCase names Tauri expects.
- `get_state`/`set_state` now serialise and restore chain order, bypass states
  and the exact EQ band list.
- `stop()` tears down playback and recording in addition to the duplex streams.
- Reordering effects no longer desynchronises bypass flags.
- `AudioProcessor::bypass()` reports the real state for every effect.
- Resampling happens on the mono stream before channel expansion.
- Effect processors are rebuilt at the real device sample rate on stream
  start, preserving shared handles, chain order and bypass states.
- WAV playback adapts the file's sample rate and channel count.
- Denormal flushing no longer discards audible low-level audio.
- Compressor and gate time constants and ratios are sanitised.
- Formant filters glide between coefficients instead of resetting each block.
- Pitch shifting uses linear interpolation between grain samples.
- User-supplied file paths are validated against the app config directory.
- Non-finite parameters can no longer poison effect state: gain, delay, filter,
  EQ, reverb, modulation, distortion, pitch, vocal and limiter now sanitise
  values at the point of use.
- Preset and config writes are atomic (temporary file + rename).

### Added

- Production release pipeline (`.github/workflows/release.yml`): verify job
  (tag/version match, fmt, clippy, tests), a build matrix for Linux x64,
  Windows x64 and macOS arm64/x64, per-platform artifact validation, a
  SHA-256 manifest and tag-gated GitHub release publishing with install
  notes. Manual dispatch builds without publishing.
- `docs/BUILDING.md` (build and package from source) and
  `docs/PLATFORM_SUPPORT.md` (platforms, architectures, signing status).
- Soak tests: the full 12-stage chain for 60 seconds of audio (finite,
  bounded output) and 10 seconds of hostile full-scale input.
- Measured DSP baseline in `docs/PERFORMANCE.md` (full chain 148.5 ns/sample
  at 48 kHz on a 4-vCPU VM, ~0.7% of one core).
- The recorder buffer is preallocated when recording starts and `push` never
  allocates; recording stops at capacity and counts dropped samples.
- Contributor project files: pull-request template, bug-report and
  feature-request issue forms, Dependabot configuration and a code of
  conduct.
- **Refresh devices** button in the transport panel; the device list no
  longer needs an app restart after plugging hardware in. Device enumeration
  errors are shown as toasts, and saving a recording confirms with a toast.
- Parameter descriptor registry (`aurivo_audio_engine::params`) that
  sanitises untrusted state and is exposed through `parameter_schema`.
- Workspace-shared metadata, lints (`unsafe_code` forbidden) and a thin-LTO
  release profile.
- Markdown link checker (`scripts/check-links.mjs`).
- Deterministic JSON-state fuzz tests: random JSON into `apply_state`
  (engine) and `apply_preset` pure core (migrate + validate +
  preset_to_state + apply_state); no panic; no non-finite output.
  `serde_json` dev-dep on `aurivo-audio-engine`.
- Optional true brick-wall **look-ahead** on the final `limiter` stage:
  `PeakLimiter::set_lookahead_ms` (default `0` = original zero-latency
  path bit-identical); preallocated delay; output never exceeds ceiling;
  NaN/inf safe; `added_latency_ms`; reset + `rebuild_at_rate` preserve
  lookahead + bypass; `AudioProcessor::set_lookahead_ms` (default
  no-op) + `ProcessingPipeline`/`EffectChain` forwarding +
  `AudioEngine::set_limiter_lookahead_ms`. Stage name + 12-stage order
  unchanged. Added latency equals the look-ahead window.
- Preset collision policy: `presets::save_with(dir, preset, overwrite)`
  + `presets::exists` (sanitised-name match); no silent overwrite
  (`io::ErrorKind::AlreadyExists`); atomic write preserved; `save_preset`
  Tauri command accepts `overwrite: Option<bool>` (default false); UI
  asks to confirm before overwriting.
- Real MIDI device input: `aurivo-audio-engine::midi_input` (`midir`
  0.11) `list_inputs`, `connect(port_index, on_bytes)` (on `midir`'s
  thread, not the audio RT callback; errors not panics; no-MIDI-hardware
  safe). Feeds existing `AudioEngine::handle_midi` + control routing +
  MIDI learn + tap-tempo. Desktop `MidiState` + commands
  `midi_list_inputs`, `midi_connect`, `midi_disconnect`, `handle_midi`,
  `midi_learn`, `midi_cancel_learn`, `midi_tempo`.
- MIT `LICENSE`; `license = "MIT"` on every crate (was no license / all
  rights reserved).
- Tempo-synced automation: a shared BPM with musical divisions per route,
  exposed through the engine API alongside free-running LFOs.
- `RtParam` lock-free parameter snapshots and `try_lock` everywhere in the
  audio path, with contention counters surfaced in the UI.
- Peak limiter as the final chain stage.
- Optional mid/side-style stereo widening on two-channel output, driven by a
  complementary all-pass pair that preserves the mono sum.
- Latency telemetry (buffered milliseconds) and peak level readout.
- Drag-to-reorder effect chain and keyboard shortcuts (Space, R, M).
- Undo/redo history, A/B state slots with crossfade and recording latency
  compensation helpers.
- Toast notifications, focus styles and reduced-motion support.
- Transport-agnostic MIDI parser with running status, control routing through
  the existing control map, MIDI learn and tap-tempo estimation.
- Versioned preset bundles with import/export, validation and eight factory
  presets.
- Windowed-sinc anti-alias filtering before downsampling, enabled
  automatically when the device rates differ.
- Property-style DSP tests, WAV round-trip tests and state-matrix tests.
- Deterministic fuzz suite over arbitrary parameter bit patterns and
  concurrent parameter writers, plus golden output checksums and a
  dependency-free DSP microbenchmark.
- CI matrix covering Windows, macOS and Linux for the library crates and a
  macOS desktop build alongside the existing Windows one.
- Architecture decision records and contributor documentation.
- Platform install guide and SHA-256 release manifest script.

### Changed

- Tauri bundle targets now include RPM and AppImage alongside deb, msi,
  nsis, app and dmg.
- `docs/INSTALLING.md` became `docs/INSTALLATION.md`, expanded with
  per-platform install, uninstall, checksum and troubleshooting sections; the
  README gained a Download and install section.
- Application icon redrawn as a waveform mark on a rounded tile
  (`scripts/generate-icons.mjs`) and `icon.ico` now carries real
  16/32/48/256 px PNG entries instead of a single 16 px image.
- `AudioEngine` split into focused modules; the public facade is unchanged.
- Documentation reconciled with the code (stale MIDI/automation non-goals,
  test-layer claims, roadmap and improvement plan).
- `docs/ROADMAP.md` reconciled with shipped work + in-flight branches;
  stale open items corrected.
- CI now runs the full gate on Windows, macOS and Linux: `fmt --check`;
  `clippy --workspace --all-targets -D warnings`; `test --workspace`;
  `build --workspace` + release libs; Tauri/ALSA system deps; DSP
  fuzz/snapshot + JSON-state fuzz; bench compile; security audit;
  desktop checked+tested on all three OSes. Pre-existing
  `aurivo-desktop` clippy debt cleaned.
- Frontend split into `index.html`, `styles.css` and `app.js`.
- Effect chain contains twelve stages including the limiter.
- Runtime effect registry with stable names, descriptors and builders for
  adding, removing and moving stages without a rebuild.
- README rewritten to describe the current system.
- README restructured into a world-class front page with quick start, feature
  matrix, architecture, verification, CLI reference and documentation index.

## [0.1.0] - initial release

- Duplex audio engine with eleven effect stages.
- Tauri 2 desktop shell with vanilla JS frontend.
- JSON presets and session state.
