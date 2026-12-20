# Roadmap

This file records what is **already shipped** and what **remains**, grouped by
value and risk so items can be picked up independently. It is reconciled against
`CHANGELOG.md` and the current `main`. Nothing here is a promise of order; every
item is one focused branch (see `CONTRIBUTING.md`).

> Branch prefixes: `feature/` `fix/` `test/` `docs/<short-name>`.
> Before starting, run the full gate (`AGENTS.md`); merge order matters only
> where noted.

## Already shipped (was listed as open; verified in code + tests)

These roadmap items are **done on `main`**; do not re-open them:

- **Pure DSP core**, single mono ring buffer, non-blocking parameters, no
  frontend bundler (ADRs in `docs/decisions/`).
- **Device-rate chain rebuild** — processors rebuilt at the real device rate on
  stream start; `from_shared` constructors; shared handles, order and bypass
  preserved (`tests/rate_rebuild.rs`).
- **Anti-alias filtering** — 31-tap Hann-windowed sinc before downsampling,
  enabled automatically when rates differ.
- **A/B compare** — two `AppState` snapshots + crossfade (`history.rs`,
  engine `ab_*`, `tests/ab_history.rs`).
- **Recording latency compensation** — the buffered-latency estimate is
  frozen when a take stops and trimmed from the saved file, end to end.
- **Effect slot registry** — runtime registry, stable names, descriptors,
  builders; add/remove/move stages (`registry.rs`, `tests/registry.rs`).
- **Spectrum settings** - peak-hold decay and log/linear frequency scale are
  configurable in the UI and remembered per machine.
- **History depth** - undo/redo depth is runtime-configurable (`History::with_limit`
  / `set_limit`, engine + Tauri commands) and the app exposes
  Checkpoint/Undo/Redo.
- **Offline render / export** — `AudioEngine::render_offline` runs the chain
  without streams; `aurivo render <in.wav> <state.json> <out.wav>` in the CLI
  and a Render button in the app.
- **Automation** — tempo-synced automation with musical divisions; shared BPM;
  free-running LFOs; LFO phase per route exposed in the UI; the whole bank
  persisted in `AppState` and presets v4.
- **MIDI** — transport-agnostic parser (running status, sysex skip, realtime),
  control routing, **MIDI learn**, **tap-tempo**, transport events, and real
  `midir` device input bridged into the app.
- **Benchmarks** — dependency-free DSP microbenchmark; CI compiles benches.
- **Fuzz tests** — deterministic fuzz over arbitrary parameter bit patterns,
  concurrent writers, golden checksums; JSON-into-state fuzzing.
- **Snapshot tests** — golden output buffers per effect.
- **Property tests** — deterministic property suite for `AppState`
  round-trips (`state_property.rs`, no `proptest` dependency by design).
- **Localisation** — static UI strings extracted; English, French and Spanish; every `data-i18n` key is covered by a test (JS-generated strings remain).
- **Accessibility** — accessible markup, focus order, reduced-motion,
  skip link, labelled controls (label/for or aria-label, enforced by a test),
  `docs/` accessibility notes.
- **Config format** — versioned config envelope with legacy migration.
- **Presets** — collision-safe save with explicit `overwrite`, bundle
  import/export, factory presets.
- **Look-ahead limiter** — optional true brick-wall look-ahead on the final
  `limiter` stage (name/12-stage order unchanged).
- **CI** — full workspace gate on Linux, macOS and Windows; actions pinned to
  SHAs with least-privilege permissions; `cargo audit` security job;
  formatter check is blocking.
- **License** — MIT (`LICENSE`, `license` on every crate) and the README
  rewrite.

## High value, low risk

1. **Factory preset artwork** — replace generated placeholder icons with
   designed artwork before a public release.

## High value, medium risk

2. **Per-channel DSP** — process input channels independently instead of
   downmixing; UI choice between mono and stereo operation.
3. **`criterion` benches** — real `criterion` benches for the DSP chain and
   per-effect cost in release.
4. **Accessibility audit** — verify labels, focus order, screen-reader
   announcements in the WebView.
5. **Localisation completeness** — extract remaining UI strings; add more
   languages.

## Quality

6. **Windows/macOS/Linux real-device smoke tests** (manual checklist in
   `docs/TESTING.md`; optional self-hosted runners).

## Packaging & release

7. **Installer packaging** — Linux `deb`/`rpm`/AppImage verified locally
   (install + launch + uninstall smoke test); Windows `msi`/`nsis` and macOS
   `dmg` are produced by the release workflow and still need a first real CI
   run. See `docs/INSTALLATION.md` and `docs/PLATFORM_SUPPORT.md`.
8. **Code signing + notarization**; update channel; `docs/RELEASING.md`.

## Explicitly out of scope for now

- CLAP/VST plugin hosting
- Mobile targets
- Cloud preset sync
- Speech-to-text or transcription
