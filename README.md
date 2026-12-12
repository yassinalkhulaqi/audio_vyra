# AURIVO

> Real-time voice processing for the desktop.

AURIVO is a low-latency, live-playable effects chain built in Rust. Speak into your microphone, hear the processed signal on your output device, and shape it with dynamics, tone, modulation, pitch and vocal character — all from a small Tauri desktop app.

The codebase is a workspace with a **pure-DSP core**, a **real-time-safe audio engine** and a **thin desktop shell**. It runs on Windows, macOS and Linux wherever `cpal` and Tauri 2 are supported.

---

## Why AURIVO?

- **Live, not offline.** Start the duplex stream and hear edits as you make them.
- **Real-time safe by design.** The audio callback never allocates or blocks: parameters cross the UI/audio boundary through atomics and `RtParam` snapshots, and shared state is read with `try_lock`.
- **One source of truth.** A single serialisable `AppState` carries every parameter, effect order, bypass flag and EQ band. Presets and session dumps are the same shape.
- **No frontend build step.** The UI is plain HTML, CSS and JS in `apps/desktop/dist`.
- **Tested at the edges.** DSP property tests, WAV round-trips, state matrices and CLI integration tests all run in CI.

---

## Quick start

```bash
# 1. Check the library crates (no Tauri system dependencies needed)
cargo build -p aurivo-core -p aurivo-dsp -p aurivo-audio-engine

# 2. Run the desktop app
cargo run -p aurivo-desktop
```

In the app: pick your input and output devices (or leave both lists empty for the system defaults), press **Start**, and speak. Use the sidebar to bypass or reorder effects, drag sliders to tweak them live, and press **Stop** when you are done.

| Key | Action |
|-----|--------|
| `Space` | Start / stop the engine |
| `R` | Start / stop recording |
| `M` | Mute / unmute monitoring |

Requires Rust stable (edition 2021), a platform audio stack supported by `cpal` (WASAPI / CoreAudio / ALSA), Tauri 2 prerequisites, and F32-capable input/output devices. Non-F32 defaults are rejected with a `Stream` error.

---

## Features

| Area | What you get |
|------|--------------|
| Device I/O | Enumerate input/output devices, start/stop a duplex stream, pick by name or use defaults |
| Dynamics | Input gain, noise gate, compressor, output peak limiter |
| Tone | High-pass filter and multiband parametric EQ (peaking, shelves, low-pass, high-pass) |
| Time-based | Feedback delay with damping, Freeverb-style reverb |
| Distortion | tanh soft clip, hard clip, fuzz, bitcrush + downsample |
| Modulation | Chorus, flanger, phaser, vibrato |
| Pitch | Granular pitch shifter (±24 semitones) with linear interpolation |
| Vocal FX | Ring modulator, robotizer, vowel formant bank (A/E/I/O/U morph), tremolo |
| Visualizer | FFT spectrum with log-frequency axis, RMS history, peak and clip indicator |
| Recording | Record the processed mono signal to WAV, play it back with rate/channel adaptation |
| Presets | Versioned full-state JSON presets, bundle import/export, eight factory presets |
| Config | Full session state and device selection persisted in the platform config directory |
| Telemetry | Overruns, underruns, lock-contention skips, buffered latency |
| CLI | Inspect and validate presets, diff state dumps, read WAV headers |

Signal flow:

```text
input -> downmix -> gain -> gate -> compressor -> high-pass -> delay -> reverb
       -> distortion -> modulation -> EQ -> pitch -> vocal FX -> limiter
       -> mono ring buffer -> resample -> output gain/mute -> speakers
```

The meter and spectrum analyzer tap the processed mono signal.

---

## Workspace layout

```text
vyra/
├── Cargo.toml                         # workspace root (resolver 2)
├── README.md                          # this file
├── AGENTS.md                          # commands and conventions for humans + agents
├── CONTRIBUTING.md                    # branch, commit and test expectations
├── CHANGELOG.md
├── docs/                              # guides, ADRs, roadmap, support
├── scripts/                           # local gate + helper scripts
├── crates/
│   ├── aurivo-core/                   # shared types: errors, AudioConfig, DeviceInfo, LevelMeter
│   ├── aurivo-dsp/                    # pure DSP, no I/O and no external dependencies
│   │   ├── src/                       # gain, gate, compressor, limiter, filter, pipeline,
│   │   │                              # delay, reverb, distortion, modulation, eq, pitch,
│   │   │                              # vocal, analysis, denormal, validate, rt_param, ...
│   │   └── tests/                     # basic, effects, bypass, rt_safety, correctness, property
│   ├── aurivo-audio-engine/           # cpal streams, ring buffer, recorder, sync API
│   │   └── src/                       # lib, chain, channels, audio_path, resampler, latency,
│   │                                  # rt_stats, recorder, state, control, automation
│   └── aurivo-cli/                    # diagnostic CLI for presets, state and WAV files
└── apps/desktop/
    ├── dist/                          # index.html + styles.css + app.js (no bundler)
    └── src-tauri/                     # Tauri commands, presets, config, path validation
```

### Crate responsibilities

- **`aurivo-core`** — shared types and errors. No audio logic.
- **`aurivo-dsp`** — dependency-free processors. Every processor implements `AudioProcessor { name, process, bypass, set_bypass }` and composes through `ProcessingPipeline`. Shared parameters use atomics or `RtParam` caches so the audio callback never blocks.
- **`aurivo-audio-engine`** — owns the host, streams, mono ring buffer, meter, analyzer, recorder, resampler and the synchronous API used by Tauri.
- **`aurivo-cli`** — offline inspection of the JSON and WAV files the app produces.
- **`aurivo-desktop`** — thin Tauri 2 command wrappers plus preset, config and path persistence.

---

## Using the app

1. **Start** — pick input/output (or leave the lists empty for defaults), press **Start** or hit `Space`.
2. **Gain** — drag *Gain dB* (−24…+24); applied live through a lock-free atomic.
3. **Levels** — the bar tracks RMS; the peak readout and `CLIP` flag show headroom; *Reset clip* clears the flag.
4. **Effects** — each section has live sliders; the sidebar toggles bypass and reorders the chain (buttons or drag and drop).
5. **Output** — set *Out gain*, check *Mute* (or press `M`) to control monitoring; the limiter catches peaks.
6. **Recorder** — press `R` or *Record*, save the processed mono signal as WAV, then play it back.
7. **Presets** — save, load, delete, install factory presets, or export/import a JSON bundle.
8. **Session state** — dump/apply the complete `AppState` JSON for debugging or sharing.
9. **Stop** — tears down all streams and stops recording and playback.

---

## Architecture notes

- **Real-time safety** — no blocking parameter lock in the callback. Effects use `RtParam` snapshots with `try_lock` and a last-known-good cache; the chain and analyzer also use `try_lock`; counters expose skipped stages in the UI. Callback buffers are allocated at stream start.
- **Mono DSP** — interleaved input is downmixed explicitly, processed once, stored mono in the ring buffer, then expanded to the output channel count. Resampling happens on the mono stream before expansion.
- **Sample rates** — the audio path reports both device rates and resamples when they differ. Effects that depend on time receive a rate at construction; device-rate reconciliation is detailed in [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md).
- **Persistence** — config and preset writes are atomic (temp file + rename). All user-supplied file paths are validated to stay inside the app config directory.
- **Errors** — engine methods return `aurivo_core::Result`; Tauri commands return a structured `CommandError` (`{ kind, detail }`) and the UI shows it as a toast.

Decisions are recorded in [`docs/decisions/`](docs/decisions/): pure DSP, a single mono ring buffer, non-blocking parameters and no frontend bundler.

---

## Verification

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --workspace --release
```

- **DSP** — processor behaviour plus silence/finite/extreme-parameter property tests.
- **Engine** — chain reorder/bypass state, state round-trips, WAV round-trips, resampler continuity, latency and contention counters.
- **Desktop** — preset migration, validation, bundles, config round-trips, path safety.
- **CLI** — preset inspect/validate/list, state check/diff and WAV header integration tests.

On machines where the C: drive is full, set `CARGO_HOME` to a directory with free space and invoke the rustup shim directly; see [`AGENTS.md`](AGENTS.md).

---

## Diagnostic CLI

```bash
cargo run -p aurivo-cli -- help
cargo run -p aurivo-cli -- preset validate path/to/preset.json
cargo run -p aurivo-cli -- state diff before.json after.json
cargo run -p aurivo-cli -- wav info recording.wav
cargo run -p aurivo-cli -- effects
```

Full command reference: [`docs/CLI.md`](docs/CLI.md).

---

## Documentation

| Guide | Contents |
|-------|----------|
| [Quick start](docs/QUICK-START.md) | First run, device setup, common workflows |
| [User guide](docs/USER-GUIDE.md) | Every control and effect explained |
| [Architecture](docs/ARCHITECTURE.md) | Streams, chain, buffers, parameter flow |
| [Audio quality](docs/AUDIO-QUALITY.md) | Latency, resampling, denormals, clipping |
| [Testing](docs/TESTING.md) | Test layers and how to run them |
| [Performance](docs/PERFORMANCE.md) | Real-time budget and telemetry |
| [FAQ](docs/FAQ.md) | Common problems and answers |
| [Security](docs/SECURITY.md) | Path validation and file handling |
| [Development](docs/DEVELOPMENT.md) | Local setup and scripts |
| [Contributing](CONTRIBUTING.md) | Branches, commits and review checklist |
| [Roadmap](docs/ROADMAP.md) | Remaining work |
| [Improvement plan](docs/IMPROVEMENT-PLAN.md) | Historical workstreams |
| [Glossary](docs/GLOSSARY.md) | DSP and audio terms |
| [Support](docs/SUPPORT.md) | Reporting problems |

---

## Contributing

Create a focused branch from `main`, keep the DSP crate pure, never allocate or block in an audio callback, add a test and a changelog line for every behaviour change, and run the full verification gate before opening a PR. See [`CONTRIBUTING.md`](CONTRIBUTING.md) and [`AGENTS.md`](AGENTS.md).

---

## Roadmap

High-value items include real MIDI device input, per-parameter automation curves with phase persistence, audio-rate chain rebuilding, per-channel DSP, end-to-end recording latency compensation, a formal accessibility audit, localisation completeness and installer packaging. See [`docs/ROADMAP.md`](docs/ROADMAP.md) for the full prioritised list.

---

## License

No license file yet. Until one is added, all rights are reserved by the repository owner.
