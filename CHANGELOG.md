# Changelog

All notable changes to this project are documented here. The format follows
Keep a Changelog and the project adheres to Semantic Versioning from v0.1.0.

## [Unreleased]

### Fixed

- Audio callbacks no longer resize scratch buffers, the resampler's pending
  buffer is fixed-capacity, and WAV playback is lock-free.
- Tauri commands return structured `CommandError` values and recover from
  poisoned engine locks instead of panicking.
- Desktop crate failed to build on `main`: Tauri 2 NSIS `installMode`
  `perUser` is not a valid variant; use `currentUser`.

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

- Parameter descriptor registry (`aurivo_audio_engine::params`) that
  sanitises untrusted state and is exposed through `parameter_schema`.
- Workspace-shared metadata, lints (`unsafe_code` forbidden) and a thin-LTO
  release profile.
- Markdown link checker (`scripts/check-links.mjs`).
- Deterministic JSON-state fuzz tests: random JSON into `apply_state`
  (engine) and `apply_preset` pure core (migrate + validate +
  preset_to_state + apply_state); no panic; no non-finite output.
  `serde_json` dev-dep on `aurivo-audio-engine`.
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

- `AudioEngine` split into focused modules; the public facade is unchanged.
- Documentation reconciled with the code (stale MIDI/automation non-goals,
  test-layer claims, roadmap and improvement plan).
- `docs/ROADMAP.md` reconciled with shipped work + in-flight branches;
  stale open items corrected.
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
