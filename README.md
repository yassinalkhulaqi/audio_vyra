<p align="center">
  <img src="apps/desktop/src-tauri/icons/icon.png" width="120" alt="AURIVO icon" />
</p>

<h1 align="center">AURIVO</h1>

<p align="center"><strong>Free, open-source real-time voice processor for the desktop.</strong><br/>
A low-latency, live-playable effects chain written in Rust, wrapped in a Tauri&nbsp;2 desktop app.</p>

<p align="center">
  <a href="https://github.com/yassinalkhulaqi/audio_vyra/actions/workflows/ci.yml"><img src="https://github.com/yassinalkhulaqi/audio_vyra/actions/workflows/ci.yml/badge.svg" alt="CI" /></a>
  <img src="https://img.shields.io/badge/Rust-stable-dea584?logo=rust&logoColor=white" alt="Rust stable" />
  <img src="https://img.shields.io/badge/Tauri-2-24C8DB?logo=tauri&logoColor=white" alt="Tauri 2" />
  <img src="https://img.shields.io/badge/platforms-Linux%20%7C%20macOS%20%7C%20Windows-4c8eda" alt="Linux, macOS, Windows" />
  <img src="https://img.shields.io/badge/edition-2021-black" alt="Rust edition 2021" />
  <img src="https://img.shields.io/badge/license-MIT-blue" alt="MIT license" />
</p>

<p align="center">
  <a href="#quick-start">Quick start</a> ·
  <a href="#features">Features</a> ·
  <a href="#architecture">Architecture</a> ·
  <a href="#documentation">Documentation</a> ·
  <a href="#diagnostic-cli">CLI</a> ·
  <a href="#contributing">Contributing</a>
</p>

---

AURIVO is a live voice-processing application: speak into your microphone, hear
the processed signal on your output device, and shape it with dynamics, tone,
time-based, modulation, pitch and vocal effects - all editable in real time from
a small Tauri desktop window.

The codebase is a Rust workspace with a **pure-DSP core**, a **real-time-safe
audio engine** and a **thin desktop shell**. It runs on Windows, macOS and Linux
wherever `cpal` and Tauri 2 are supported.

## Download and install

<p>
  <img src="https://img.shields.io/badge/Windows-10%2F11%20x64-0078D4?logo=windows&logoColor=white" alt="Windows 10/11 x64" />
  <img src="https://img.shields.io/badge/macOS-10.15%2B%20arm64%20%7C%20x64-000000?logo=apple&logoColor=white" alt="macOS arm64 and x64" />
  <img src="https://img.shields.io/badge/Linux-Ubuntu%2022.04%2B%20x64-FCC624?logo=linux&logoColor=black" alt="Linux x64" />
</p>

Download the installer for your platform from the
[Releases](https://github.com/yassinalkhulaqi/audio_vyra/releases) page. No Rust,
Cargo, Node.js or developer tools are needed to install or run AURIVO.

| Platform | Installer | How to install |
|----------|-----------|----------------|
| Windows 10/11 (x64) | `AURIVO_<version>_x64-setup.exe` (NSIS) or `.msi` | Run the installer and launch AURIVO from the Start menu |
| Linux (x64) | `AURIVO_<version>_amd64.AppImage`, `.deb` or `.rpm` | Run the AppImage, or `sudo apt install ./AURIVO_*.deb` |
| macOS 10.15+ (arm64 / x64) | `AURIVO_<version>_<arch>.dmg` | Open the DMG and drag AURIVO.app into Applications |

Requirements: Windows 10/11 with WebView2, macOS 10.15+, or a modern Linux
desktop with WebKitGTK 4.1 (the AppImage is self-contained), plus a microphone
and an output device for live processing.

> The first official release has not been published yet. Until it is, build
> from source - see [Quick start](#quick-start) and
> [`docs/BUILDING.md`](docs/BUILDING.md).

Verify downloads against the `SHA256SUMS.txt` attached to every release
(`sha256sum -c SHA256SUMS.txt`), and see
[`docs/INSTALLATION.md`](docs/INSTALLATION.md) for detailed instructions,
uninstall steps and troubleshooting.

<details>
<summary><strong>Contents</strong></summary>

- [Download and install](#download-and-install)
- [Why AURIVO?](#why-aurivo)
- [Features](#features)
- [Quick start](#quick-start)
- [Keyboard shortcuts](#keyboard-shortcuts)
- [Architecture](#architecture)
- [Using the app](#using-the-app)
- [Diagnostic CLI](#diagnostic-cli)
- [Development](#development)
- [Troubleshooting](#troubleshooting)
- [Documentation](#documentation)
- [Security](#security)
- [Roadmap](#roadmap)
- [Contributing](#contributing)
- [License](#license)

</details>

## Why AURIVO?

- **Live, not offline.** Start the duplex stream and hear edits as you make them.
- **Real-time safe by design.** The audio callback never allocates or blocks:
  parameters cross the UI/audio boundary through atomics and `RtParam`
  snapshots, and shared state is read with `try_lock`.
- **One source of truth.** A single serialisable `AppState` carries every
  parameter, effect order, bypass flag and EQ band. Presets and session dumps
  are the same shape.
- **No frontend build step.** The UI is plain HTML, CSS and JS in
  `apps/desktop/dist`.
- **Tested at the edges.** DSP property tests, golden vectors, WAV
  round-trips, state matrices, JSON fuzzing and CLI integration tests.

## Features

| Area | What you get |
|------|--------------|
| Device I/O | Enumerate input/output devices, start/stop a duplex stream, pick by name or use the system defaults |
| Dynamics | Input gain, noise gate, compressor, output peak limiter (optional true look-ahead) |
| Tone | High-pass filter and multiband parametric EQ (peaking, shelves, low-pass, high-pass) |
| Time-based | Feedback delay with damping, Freeverb-style reverb |
| Distortion | tanh soft clip, hard clip, fuzz, bitcrush + downsampling |
| Modulation | Chorus, flanger, phaser, vibrato |
| Pitch | Granular pitch shifter (±24 semitones) with linear interpolation |
| Vocal FX | Ring modulator, robotizer, vowel formant bank (A/E/I/O/U morph), tremolo |
| Visualizer | FFT spectrum with log-frequency axis, RMS history, peak readout and clip indicator |
| Recording | Record the processed mono signal to WAV, play it back with rate/channel adaptation |
| Presets | Versioned full-state JSON presets, collision-safe saves, bundle import/export, eight factory presets |
| Config | Full session state and device selection persisted in the platform config directory |
| Telemetry | Overruns, underruns, lock-contention skips, buffered latency |
| MIDI | Transport-agnostic MIDI parser, control routing, MIDI learn, tap tempo, device input |
| CLI | Inspect/validate presets, diff state dumps, read WAV headers |

## Quick start

| Requirement | Notes |
|-------------|-------|
| Rust stable (edition 2021) | `rustup` recommended |
| Platform audio stack | WASAPI (Windows), CoreAudio (macOS), ALSA (Linux) |
| [Tauri 2 prerequisites](https://v2.tauri.app/start/prerequisites/) | WebView + C toolchain |
| F32-capable input and output | Other default formats are rejected with a `Stream` error |

```bash
# 1. Build the library crates (no Tauri system dependencies needed)
cargo build -p aurivo-core -p aurivo-dsp -p aurivo-audio-engine

# 2. Run the desktop app
cargo run -p aurivo-desktop
```

In the app: pick your input and output devices (or leave both lists empty for
the system defaults), press **Start**, and speak. Use the sidebar to bypass or
reorder effects, drag sliders to tweak them live, and press **Stop** when done.

> Non-F32 default device formats are rejected with a `Stream` error rather than
> silently converted.

### Keyboard shortcuts

| Key | Action |
|-----|--------|
| `Space` | Start the engine |
| `Shift` + `Space` | Stop the engine |
| `R` | Start / stop recording |
| `M` | Mute / unmute monitoring |

Shortcuts are ignored while typing in an input, select or text area.

## Architecture

```mermaid
flowchart LR
  Mic([Microphone]) -->|cpal input| Downmix[Downmix to mono]
  Downmix --> Chain
  subgraph Chain[Effect chain - reorderable at runtime]
    direction LR
    Gain --> Gate --> Compressor --> Highpass --> Delay --> Reverb --> Distortion --> Modulation --> EQ --> Pitch --> Vocal --> Limiter
  end
  Chain --> Ring[(Mono ring buffer)]
  Ring --> Resample[Resample to output rate]
  Resample --> Out[Output gain / mute]
  Out -->|cpal output| Speakers([Speakers])
  Ring -. tap .-> Meter[Meter + FFT spectrum]
```

The meter and spectrum analyzer tap the processed mono signal. Resampling
happens on the mono stream before channel expansion; anti-alias filtering is
enabled automatically when device rates differ.

### Workspace

```text
audio_vyra/
├── Cargo.toml                    # workspace root (resolver 2)
├── README.md                     # this file
├── AGENTS.md                     # commands and conventions for humans + agents
├── CONTRIBUTING.md               # branch, commit and test expectations
├── CHANGELOG.md
├── docs/                         # guides, ADRs, roadmap, support
├── scripts/                      # local gate + helper scripts
├── crates/
│   ├── aurivo-core/              # shared types: errors, AudioConfig, DeviceInfo, LevelMeter
│   ├── aurivo-dsp/               # pure DSP, no I/O and no external dependencies
│   ├── aurivo-audio-engine/      # cpal streams, ring buffer, recorder, sync API
│   └── aurivo-cli/               # diagnostic CLI for presets, state and WAV files
└── apps/desktop/
    ├── dist/                     # index.html + styles.css + app.js (no bundler)
    └── src-tauri/                # Tauri commands, presets, config, path validation
```

### Crate responsibilities

- **`aurivo-core`** - shared types and errors. No audio logic.
- **`aurivo-dsp`** - dependency-free processors. Every processor implements
  `AudioProcessor { name, process, bypass, set_bypass }` and composes through
  `ProcessingPipeline`. Shared parameters use atomics or `RtParam` caches so the
  audio callback never blocks.
- **`aurivo-audio-engine`** - owns the host, streams, mono ring buffer, meter,
  analyzer, recorder, resampler and the synchronous API used by Tauri.
- **`aurivo-cli`** - offline inspection of the JSON and WAV files the app
  produces.
- **`aurivo-desktop`** - thin Tauri 2 command wrappers plus preset, config and
  path persistence.

Decisions are recorded in [`docs/decisions/`](docs/decisions/): pure DSP, a
single mono ring buffer, non-blocking parameters and no frontend bundler.

## Using the app

1. **Start** - pick input/output (or leave the lists empty for defaults), press
   **Start** or hit `Space`.
2. **Gain** - drag *Gain dB* (-24…+24); applied live through a lock-free atomic.
3. **Levels** - the bar tracks RMS; the peak readout and `CLIP` flag show
   headroom; **Reset clip** clears the flag.
4. **Effects** - each section has live sliders; the sidebar toggles bypass and
   reorders the chain (buttons or drag and drop).
5. **Output** - set *Out gain*, check *Mute* (or press `M`) to control
   monitoring; the limiter catches peaks.
6. **Recorder** - press `R` or **Record**, save the processed mono signal as
   WAV, then play it back.
7. **Presets** - save, load, delete, install factory presets, or export/import a
   JSON bundle.
8. **Session state** - dump/apply the complete `AppState` JSON for debugging or
   sharing.
9. **Stop** - tears down all streams and stops recording and playback.

## Diagnostic CLI

```bash
cargo run -p aurivo-cli -- help
cargo run -p aurivo-cli -- preset validate path/to/preset.json
cargo run -p aurivo-cli -- state diff before.json after.json
cargo run -p aurivo-cli -- wav info recording.wav
cargo run -p aurivo-cli -- effects
```

Full command reference: [`docs/CLI.md`](docs/CLI.md).

## Development

```bash
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --workspace --release
```

Conventions that keep the audio path safe:

- audio callbacks must not allocate or block - use `RtParam` or atomics for
  parameters shared with the UI, and `try_lock` for shared state;
- keep `aurivo-dsp` pure (no I/O, no OS dependencies);
- every new effect implements `AudioProcessor` and is added to the chain in
  `AudioEngine::new`;
- parameter values from JSON are untrusted and pass through
  `aurivo_dsp::validate` before DSP math;
- user-supplied paths are resolved under the app config directory by
  `apps/desktop/src-tauri/src/paths.rs`;
- persistence writes are atomic (temporary file + rename);
- add a test for every bug fix.

See [`AGENTS.md`](AGENTS.md) and [`CONTRIBUTING.md`](CONTRIBUTING.md).

### Testing

- **DSP** - processor behaviour, golden fingerprints, silence/finite/extreme
  parameters, property and fuzz tests.
- **Engine** - chain reorder/bypass state, state round-trips, WAV round-trips,
  resampler continuity, latency and contention counters.
- **Desktop** - path safety, preset migration/validation/bundles, config
  round-trips, preset-JSON fuzzing.
- **CLI** - preset inspect/validate/list, state check/diff and WAV headers.

Details and manual hardware checks: [`docs/TESTING.md`](docs/TESTING.md).

## Troubleshooting

| Symptom | What to check |
|---------|---------------|
| `Stream` error when pressing Start | The default device format must be F32; try another input/output device |
| No monitoring sound | **Mute** is off, output device and system volume are correct, and the level meter moves |
| Crackles or dropouts | Watch overruns/underruns in **Audio health**; close CPU-heavy apps or prefer a device with a larger buffer |
| Device list is stale after plugging hardware | Restart the app - devices are enumerated at startup |
| Skipped effects under load | The `skips` counters in **Audio health** show lock contention on the audio thread |

More answers in [`docs/FAQ.md`](docs/FAQ.md); report problems via
[`docs/SUPPORT.md`](docs/SUPPORT.md).

## Documentation

| Guide | Contents |
|-------|----------|
| [Quick start](docs/QUICK-START.md) | First run, device setup, common workflows |
| [Installation](docs/INSTALLATION.md) | Installers per platform, uninstall, troubleshooting |
| [Building](docs/BUILDING.md) | Build and package from source |
| [Platform support](docs/PLATFORM_SUPPORT.md) | Supported platforms, architectures, signing status |
| [User guide](docs/USER-GUIDE.md) | Every control and effect explained |
| [Architecture](docs/ARCHITECTURE.md) | Streams, chain, buffers, parameter flow |
| [Audio quality](docs/AUDIO-QUALITY.md) | Latency, resampling, denormals, clipping |
| [Testing](docs/TESTING.md) | Test layers and how to run them |
| [Performance](docs/PERFORMANCE.md) | Real-time budget and telemetry |
| [Security](docs/SECURITY.md) | Path validation and file handling |
| [Development](docs/DEVELOPMENT.md) | Local setup and scripts |
| [Releasing](docs/RELEASING.md) | Versioning and release artifacts |
| [FAQ](docs/FAQ.md) | Common problems and answers |
| [Glossary](docs/GLOSSARY.md) | DSP and audio terms |
| [Roadmap](docs/ROADMAP.md) | Remaining work |
| [Improvement plan](docs/IMPROVEMENT-PLAN.md) | Historical workstreams |
| [Support](docs/SUPPORT.md) | Reporting problems |
| [Contributing](CONTRIBUTING.md) | Branches, commits and review checklist |

## Security

AURIVO validates every user-supplied path against the app config directory,
treats preset and session JSON as untrusted input and sanitises non-finite
parameters before they reach DSP math. See [`docs/SECURITY.md`](docs/SECURITY.md)
for the controls in place and how to report an issue privately.

## Roadmap

High-value items include per-channel DSP, automation curves, offline render,
criterion benchmarks, accessibility audit completion and installer packaging.
See [`docs/ROADMAP.md`](docs/ROADMAP.md) for the prioritised list.

## Contributing

Create a focused branch from `main`, keep the DSP crate pure, never allocate or
block in an audio callback, add a test and a changelog line for every behaviour
change, and run the full verification gate before opening a PR. See
[`CONTRIBUTING.md`](CONTRIBUTING.md).

## License

[MIT](LICENSE) - free to use, modify and distribute with attribution. See
[`LICENSE`](LICENSE) for the full text.

## Credits

Built with [Rust](https://www.rust-lang.org/), [Tauri](https://tauri.app/),
[cpal](https://github.com/RustAudio/cpal) and
[ringbuf](https://github.com/agerasev/ringbuf). Thanks to every contributor and
to the open-source audio community.
