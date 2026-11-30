# AURIVO

> Real-time voice processing for the desktop.

[![CI](https://github.com/yassinalkhulaqi/audio_vyra/actions/workflows/ci.yml/badge.svg)](https://github.com/yassinalkhulaqi/audio_vyra/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
![Platforms](https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-lightgrey)
![Rust](https://img.shields.io/badge/rust-stable%20edition%202021-orange)

AURIVO is a **low-latency, live-playable effects chain built in Rust**. Speak into your microphone, hear the processed signal on your output device, and shape it live with dynamics, tone, modulation, pitch and vocal character — all from a small Tauri desktop app.

The codebase is a workspace with a **pure-DSP core**, a **real-time-safe audio engine** and a **thin desktop shell**. It runs on Windows, macOS and Linux wherever `cpal` and Tauri 2 are supported.

> The product and crates are named **AURIVO** / `aurivo-*`; the source folder is `vyra/` and the GitHub repository is `audio_vyra`.

---

## Table of contents

- [Why AURIVO?](#why-aurivo)
- [Quick start](#quick-start)
- [Features](#features)
- [Signal flow](#signal-flow)
- [Architecture](#architecture)
- [Using the app](#using-the-app)
- [Diagnostic CLI](#diagnostic-cli)
- [Development & verification](#development--verification)
- [Documentation](#documentation)
- [Roadmap](#roadmap)
- [Contributing](#contributing)
- [Security](#security)
- [Support](#support)
- [License](#license)

---

## Why AURIVO?

- **Live, not offline.** Start the duplex stream and hear edits as you make them.
- **Real-time safe by design.** The audio callback never allocates or blocks: parameters cross the UI/audio boundary through atomics and `RtParam` snapshots, and shared state is read with `try_lock`.
- **One source of truth.** A single serialisable `AppState` carries every parameter, effect order, bypass flag and EQ band. Presets and session dumps are the same shape.
- **No frontend build step.** The UI is plain HTML, CSS and JS in `apps/desktop/dist`.
- **Tested at the edges.** DSP property tests, deterministic fuzzing, golden snapshots, WAV round-trips, state matrices and CLI integration tests all run in CI across three operating systems.

---

## Quick start

### Prerequisites

- **Rust stable** (edition 2021); `rustup` recommended.
- A platform audio stack supported by `cpal`: **WASAPI** (Windows), **CoreAudio** (macOS), **ALSA** (Linux; `libasound2-dev` on Debian/Ubuntu).
- **Tauri 2 prerequisites** for the desktop app (WebView2 on Windows, WebKit on macOS, **WebKit2GTK** on Linux). Only needed to build `aurivo-desktop`; the library crates need none.
- **F32-capable input/output devices.** Non-F32 defaults are rejected with a `Stream` error.

### Build the library crates

```bash
cargo build -p aurivo-core -p aurivo-dsp -p aurivo-audio-engine
```

### Run the desktop app

```bash
cargo run -p aurivo-desktop
```

In the app: pick your input and output devices (or leave both lists empty for the system defaults), press **Start** (`Space`), and speak. Use the sidebar to bypass or reorder effects, drag sliders to tweak them live, and press **Stop** when you are done. **`R`** toggles recording, **`M`** toggles mute.

| Key | Action |
|-----|--------|
| `Space` | Start / stop the engine |
| `R` | Start / stop recording (reset clip flag when idle) |
| `M` | Mute / unmute monitoring |

### Low-disk machines

If the `C:` drive is full, set `CARGO_HOME` to a directory on a drive with free space and call the rustup shim explicitly:

```powershell
$env:CARGO_HOME = 'D:\opencode\cargo-home'
$env:CARGO_INCREMENTAL = '0'
& "$env:USERPROFILE\.cargo\bin\cargo.exe" test --workspace
```

---

## Features

| Area | What you get |
|------|--------------|
| Device I/O | Enumerate input/output devices, start/stop a duplex stream, pick by name or use defaults; F32 required |
| Chain | **12 stages** including a final peak limiter; per-effect bypass; drag-to-reorder (buttons or drag and drop); runtime effect registry |
| Dynamics | Input gain, noise gate, compressor, output peak limiter; optional mastering `LookAheadLimiter` + loudness metering |
| Tone | High-pass filter and multiband parametric EQ (peaking, shelves, low-pass, high-pass); smoothed coefficients |
| Time-based | Feedback delay with damping; Freeverb-style reverb |
| Distortion | tanh soft clip, hard clip, fuzz, bitcrush + downsample; windowed-sinc anti-aliasing before decimation |
| Modulation | Chorus, flanger, phaser, vibrato |
| Pitch | Granular pitch shifter (±24 semitones) with linear interpolation; rebuilt at the real device rate |
| Vocal FX | Ring modulator, robotizer, vowel formant bank (A/E/I/O/U morph), tremolo |
| Stereo | Optional mid/side-style widening on two-channel output preserving the mono sum |
| Visualizer | FFT spectrum with log-frequency axis, RMS history, peak and clip indicator |
| Recording | Record the processed mono signal to WAV; play it back with rate/channel adaptation; recording-latency-compensation helpers |
| Presets | Versioned full-state JSON presets, migration, validation, atomic writes, bundle import/export, **eight factory presets** |
| State | Full session `AppState` dump/apply; **undo/redo history**; **A/B slots with crossfade** |
| Automation | Tempo-synced automation with musical divisions; free-running LFOs (shape/rate/depth) |
| MIDI | Transport-agnostic MIDI parser, control routing, **MIDI learn**, **tap-tempo** estimation |
| Config | Full session state and device selection persisted atomically in the platform config directory |
| Telemetry | Overruns, underruns, lock-contention skips, buffered latency, peak level |
| CLI | Inspect and validate presets, diff state dumps, read WAV headers, list effects |
| UX | Toast notifications, focus styles, reduced-motion support, accessible markup, keyboard shortcuts, **i18n (English + French)** |

---

## Signal flow

```text
input -> downmix -> gain -> gate -> compressor -> high-pass -> delay -> reverb
       -> distortion -> modulation -> EQ -> pitch -> vocal FX -> limiter
       -> mono ring buffer -> resample -> output gain/mute -> speakers
```

The meter and spectrum analyzer tap the processed mono signal. Resampling happens on the mono stream before expansion to the output channel count; a windowed-sinc anti-alias filter is applied before downsampling. Optional mastering tools (`LookAheadLimiter`, loudness meter) run off the live monitoring path. Effect processors are rebuilt at the real device sample rate on stream start, preserving shared handles, chain order and bypass states.

---

## Architecture

### Workspace layout

```text
vyra/                                   # source folder (repo: audio_vyra)
├── Cargo.toml                          # workspace root (resolver 2)
├── README.md                           # this file
├── AGENTS.md                           # commands and conventions for humans + agents
├── CONTRIBUTING.md                     # branch, commit and review expectations
├── CHANGELOG.md                        # Keep a Changelog + SemVer
├── LICENSE
├── docs/                               # guides, ADRs (docs/decisions/), roadmap, support
├── scripts/                            # local gate + helper scripts
├── tests/                              # workspace-level integration tests
├── crates/
│   ├── aurivo-core/                    # shared types: errors, AudioConfig, DeviceInfo, LevelMeter
│   ├── aurivo-dsp/                     # pure DSP, no I/O and no external dependencies
│   │   ├── src/                        # gain, gate, compressor, limiter, filter, pipeline,
│   │   │                               # delay, reverb, distortion, modulation, eq, pitch, vocal,
│   │   │                               # automation, mastering, analysis, denormal, validate, rt_param, ...
│   │   ├── tests/                      # basic, effects, bypass, rt_safety, correctness, property,
│   │   │                               # fuzz, snapshots, rate_rebuild, smoothing, waveforms, ...
│   │   └── benches/                    # dependency-free DSP microbenchmark
│   ├── aurivo-audio-engine/            # cpal streams, ring buffer, recorder, resampler, sync API
│   │   ├── src/                        # lib, chain, channels, audio_path, resampler, latency,
│   │   │                               # rt_stats, recorder, state, control, automation, midi,
│   │   │                               # history, registry
│   │   └── tests/                      # state matrix, WAV round-trips, ab_history, midi, ...
│   └── aurivo-cli/                     # diagnostic CLI for presets, state and WAV files
└── apps/desktop/
    ├── dist/                           # index.html + styles.css + app.js + i18n.js (no bundler)
    └── src-tauri/                      # Tauri commands + persistence (main, config, presets, paths)
```

### Crate responsibilities

- **`aurivo-core`** — shared types and errors. No audio logic.
- **`aurivo-dsp`** — dependency-free processors. Every processor implements `AudioProcessor { name, process, bypass, set_bypass }` and composes through `ProcessingPipeline`. Shared parameters use atomics or `RtParam` caches so the audio callback never blocks.
- **`aurivo-audio-engine`** — owns the host, streams, mono ring buffer, meter, analyzer, recorder, resampler, chain and runtime effect registry, automation, MIDI routing, undo/redo + A/B history, and the synchronous API used by Tauri.
- **`aurivo-cli`** — offline inspection of the JSON and WAV files the app produces.
- **`aurivo-desktop`** — thin Tauri 2 command wrappers plus preset, config and path persistence.

### Real-time safety

No blocking parameter lock in the callback; effects use `RtParam` snapshots with `try_lock` and a last-known-good cache; shared state uses `try_lock`; skipped stages are counted; callback buffers are allocated at stream start; untrusted parameter values are sanitised at the point of use (`aurivo_dsp::validate`).

### Persistence & security

Config and preset writes are **atomic** (temp file + rename). Presets are **versioned** and **migrated**. All user-supplied file paths are validated to stay inside the app config directory. Engine methods return `aurivo_core::Result`; Tauri commands map errors to strings shown as toasts. See [docs/SECURITY.md](docs/SECURITY.md).

### Errors

Engine methods return `aurivo_core::Result`; Tauri commands map errors to strings and the UI shows them as toasts.

---

## Using the app

1. **Start** — pick input/output (or leave empty for defaults), press **Start** or `Space`.
2. **Gain** — drag *Gain dB* (−24…+24); applied live through a lock-free atomic. The meter tracks RMS; peak readout and `CLIP` flag show headroom; `R` resets the clip flag.
3. **Effects** — each section has live sliders; the sidebar toggles bypass and reorders the chain (buttons or drag and drop).
4. **Output** — set *Out gain*, check *Mute* (or `M`); the limiter catches peaks.
5. **Recorder** — press `R` or *Record*, save the processed mono signal as WAV, then play it back.
6. **Presets** — save, load, delete, install factory presets, or export/import a JSON bundle.
7. **Session state** — dump/apply the complete `AppState` JSON; **undo/redo**; **A/B** slots with crossfade.
8. **Automation** — tempo-synced routes and LFOs; **MIDI learn** and **tap-tempo**.
9. **Stop** — tears down all streams and stops recording and playback.

Decisions are recorded in [docs/decisions/](docs/decisions/): pure DSP, a single mono ring buffer, non-blocking parameters and no frontend bundler.

---

## Diagnostic CLI

```bash
cargo run -p aurivo-cli -- help
cargo run -p aurivo-cli -- preset validate path/to/preset.json
cargo run -p aurivo-cli -- state diff before.json after.json
cargo run -p aurivo-cli -- wav info recording.wav
cargo run -p aurivo-cli -- effects
```

Full command reference: [docs/CLI.md](docs/CLI.md).

---

## Development & verification

```bash
cargo fmt --all                                 # format
cargo fmt --all -- --check                      # formatting gate
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --workspace                         # add --release for production
```

Local gate script: `scripts/check.sh` / `scripts/check.ps1`. CI runs the full matrix. See [AGENTS.md](AGENTS.md) for exact commands and the `CARGO_HOME` workaround, and [CONTRIBUTING.md](CONTRIBUTING.md) for workflow.

### Tests

- **DSP** — processor behaviour plus silence/finite/extreme-parameter property tests, deterministic fuzzing, golden snapshots, device-rate rebuild.
- **Engine** — chain reorder/bypass, state round-trips, WAV round-trips, resampler continuity, latency/contention counters, A/B + undo, MIDI routing.
- **Desktop** — preset migration, validation, bundles, config round-trips, path safety, atomic writes.
- **CLI** — preset inspect/validate/list, state check/diff, WAV header integration tests.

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
| [CLI](docs/CLI.md) | Command reference |
| [Installing](docs/INSTALLING.md) | Platform install steps and download verification |
| [Releasing](docs/RELEASING.md) | Versioning, release steps, checksum manifest |
| [Contributing](CONTRIBUTING.md) | Branches, commits and review checklist |
| [Roadmap](docs/ROADMAP.md) | Remaining work |
| [Improvement plan](docs/IMPROVEMENT-PLAN.md) | Historical workstreams |
| [Glossary](docs/GLOSSARY.md) | DSP and audio terms |
| [Support](docs/SUPPORT.md) | Reporting problems |
| [Documentation index](docs/README.md) | All docs |

---

## Roadmap

High-value open items include real MIDI device input, per-channel DSP, a brick-wall look-ahead final limiter, automation curves persisted per route, a full CI matrix, versioned config migration, preset collision policy and packaging. See [docs/ROADMAP.md](docs/ROADMAP.md). Out of scope for now: CLAP/VST hosting, mobile targets, cloud preset sync, speech-to-text/transcription.

---

## Contributing

Create a focused branch from `main`, keep the DSP crate pure, never allocate or block in an audio callback, add a test and a changelog line for every behaviour change, and run the full verification gate before opening a PR. Branch prefixes: `feature/`, `fix/`, `test/`, `docs/`. See [CONTRIBUTING.md](CONTRIBUTING.md) and [AGENTS.md](AGENTS.md).

---

## Security

See [docs/SECURITY.md](docs/SECURITY.md). User-supplied paths are confined to the app config directory, persistence is atomic, untrusted JSON is sanitised, and no secrets belong in the repository.

---

## Support

See [docs/SUPPORT.md](docs/SUPPORT.md). Include OS, device sample rates and channel counts from the **stream info** line, values from **Audio health**, and whether the issue persists after a fresh start.

---

## License

Licensed under the **MIT License**. See [LICENSE](LICENSE).
