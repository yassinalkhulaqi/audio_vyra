# Testing AURIVO

The test suite is split by the kind of guarantee it provides.

## Layers

| Layer | Location | What it proves |
|-------|----------|----------------|
| DSP unit | `crates/aurivo-dsp/src/**` | Individual math helpers (validate, denormal, limiter, automation, control) |
| DSP integration | `crates/aurivo-dsp/tests/basic.rs`, `effects.rs` | Each processor produces the expected shape of output |
| DSP waveform | `crates/aurivo-dsp/tests/waveforms.rs` | Frequency response, delay timing, reverb tail, pitch direction |
| DSP property | `crates/aurivo-dsp/tests/property.rs`, `rt_safety.rs`, `correctness.rs`, `bypass.rs` | Silence stays silent, finite output under hostile input/params, bypass transparency, non-blocking parameter snapshots |
| DSP fuzz | `crates/aurivo-dsp/tests/fuzz.rs` | Deterministic SplitMix64 sweeps over the full f32 bit space, concurrent parameter writers, chain reordering, hostile buffers |
| DSP golden | `crates/aurivo-dsp/tests/snapshots.rs` | Tolerant peak/RMS fingerprints of fixed signals catch coefficient and envelope drift |
| DSP benchmark | `crates/aurivo-dsp/benches/dsp_chain.rs` | Per-effect and full-chain ns/sample on 128-sample blocks |
| Engine integration | `crates/aurivo-audio-engine/tests/*.rs` | Chain/state round-trips, WAV files, resampler continuity, latency counters, automation, control mapping |
| Desktop persistence | `apps/desktop/src-tauri/src/{config,presets,paths}.rs` `#[cfg(test)]` modules | Migration, validation, atomic writes, path safety |

The desktop persistence modules keep their tests inline as `#[cfg(test)]`
modules and run with `cargo test -p aurivo-desktop`, which links the Tauri
runtime. The library crates need no Tauri system dependencies, so they can be
tested on a headless machine (see `docs/DEVELOPMENT.md`).

## Commands

```bash
cargo test --workspace
cargo test -p aurivo-dsp -- --test-threads=1
cargo test -p aurivo-audio-engine waveforms
cargo test -p aurivo-dsp --test fuzz
cargo test -p aurivo-dsp --test snapshots
cargo bench -p aurivo-dsp
```

## Quality hardening

The fuzz suite deliberately writes `NaN`, infinities, subnormals and arbitrary
bit patterns into every parameter handle. It exposed real defects where a
processor's `clamp` propagated a non-finite value into its feedback state; the
fix was to sanitise parameters at the point of use with the `validate::safe_*`
helpers and to add a regression case to `fuzz.rs`. When adding an effect, follow
the same pattern: do not trust a shared handle's contents inside the audio
callback.

Golden vectors compare peak, RMS and per-block RMS with a 0.1% relative
tolerance instead of exact checksums, so platform differences in the last bits
of `sin`, `powf` or `tanh` do not break them. Update a vector only when a
behaviour change is intentional.

The benchmark harness is dependency-free (`harness = false`) so it works
offline. Treat its output as an order-of-magnitude guard, not a precise
measurement; use a release build for comparable numbers.

Run DSP tests single-threaded when debugging shared-handle behaviour to make
failures deterministic.

## Invariants worth protecting

1. **Silence** — a silent input buffer must produce a silent output buffer for
   the whole chain.
2. **Finite output** — non-finite input or parameters must not leak into
   feedback buffers. `ProcessingPipeline::process` sanitises samples.
3. **Bypass** — setting every processor to bypass must be bit-exact
   passthrough.
4. **State round-trip** — `state()` → `apply_state()` → `state()` must preserve
   chain order, bypass states, EQ band count and all parameter values.
5. **Non-blocking audio** — parameter locks use `try_lock`; contention is
   counted rather than waited on.
6. **Atomic persistence** — a failed write must leave the previous file intact
   and no `.tmp` file behind.

## Adding a test

- Put pure DSP tests beside the module with `#[cfg(test)]`.
- Put cross-module behaviour in `crates/aurivo-dsp/tests/`.
- Put engine/state tests in `crates/aurivo-audio-engine/tests/`.
- Add a state round-trip assertion whenever `AppState` gains a field.
- Use deterministic noise (`Rng` in `property.rs`) instead of `rand`.
- Keep audio buffers short: most tests run in milliseconds; the longest
  waveform tests use one second of 48 kHz audio.

## Known limitations

- No dummy cpal host is used; stream start/stop is not exercised in CI.
- FFT magnitude normalisation is internal and not calibrated to dBFS.
- The limiter's look-ahead is optional and off by default (the default chain is
  zero-latency feed-forward); tests assert the ceiling, not perceptual
  transparency.
