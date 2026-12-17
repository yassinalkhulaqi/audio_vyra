# Testing baseline

> Historical snapshot - may be outdated; see the repository root for current status.

Recorded before any change, on `main` (d7b5397), Ubuntu 24.04, Rust 1.100.1.

## Commands and results

| Command | Result | Notes |
|---------|--------|-------|
| `cargo fmt --all -- --check` | PASS | no diff |
| `cargo build --workspace` | PASS | full workspace incl. Tauri on Linux |
| `cargo test --workspace` | **FAIL** | `aurivo-dsp` snapshot tests: `highpass_eighty_hz_is_stable`, `full_default_chain_is_stable`; cargo then aborts, so later suites did not run |
| `cargo clippy --workspace --all-targets -- -D warnings` | FAIL | desktop crate only, see below |
| `cargo build --workspace --release` | not yet run | runs at the end of the pass |

Clippy errors (all in `aurivo-desktop`):

```text
paths.rs:69   dead_code     safe_file_name
paths.rs:89   dead_code     atomic_write
paths.rs:109  dead_code     ensure_dir
presets.rs:155 dead_code    validate
config.rs:19  derivable_impls
presets.rs:253 unnecessary_sort_by
main.rs:674/681/701 manual_is_multiple_of (test module)
```

The library crates are clippy-clean; the desktop crate is excluded from the
CI clippy job, which is why this reached `main`.

## Snapshot failure investigation

- The same two tests fail at the commit that introduced them (`ee5ace7`), so
  this is not a regression from a later change.
- The test hashes samples quantised to 1e-3 with FNV-1a. A probe showed 19 of
  4096 highpass samples sit within 0.01 of a rounding boundary, so a
  last-bit difference in `sin`/`cos` between platforms flips the hash
  completely. The vectors were generated on a platform with different libm
  results and were never portable, despite the file claiming they were.
- Fix: replace the exact hash with a tolerant fingerprint (peak, RMS and
  per-block RMS, 0.1% relative tolerance) and regenerate the vectors on this
  host. The tests still detect meaningful DSP changes but no longer depend on
  platform math.

## Test layers present in the repository

- DSP: unit + integration (`basic`, `effects`, `bypass`, `correctness`,
  `limits`, `mappings`, `property`, `fuzz`, `snapshots`, `smoothing`,
  `rt_safety`, `rate_rebuild`, `waveforms`, `automation_v2`).
- Engine: `state`, `state_matrix`, `control`, `audio_path`, `recorder`,
  `registry`, `midi`, `automation`, `automation_v2`, `ab_history`,
  `engine_behaviour`, `documentation`, `fuzz_json_state`.
- Desktop: path safety, preset migration/validation/bundles, config
  round-trip, preset-JSON fuzz.
- CLI: integration tests for preset/state/WAV commands.

## Not verifiable on this host

- Physical audio input/output and MIDI devices.
- Windows and macOS builds.
- GitHub Actions results (no authenticated access from this session;
  workflows inspected statically only).
- The Tauri WebView UI (no display server); frontend logic reviewed by
  reading the code.
