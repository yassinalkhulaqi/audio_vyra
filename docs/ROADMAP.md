# Roadmap

This file records what is **already shipped**, what is **in flight on a
branch**, and what **remains**, grouped by value and risk so items can be picked
up independently. It is reconciled against `CHANGELOG.md` and the current
`main`. Nothing here is a promise of order; every item is one focused branch
(see `CONTRIBUTING.md`).

> Branch prefixes: `feature/` `fix/` `test/` `docs/<short-name>`.
> Before starting, run the full gate (`AGENTS.md`); merge order matters only
> where noted.

## Already shipped (was listed as open; verified in code + tests)

These roadmap items are **done on `main`**; do not re-open them:

- **Pure DSP core**, single mono ring buffer, non-blocking parameters, no
  frontend bundler (ADRs in `docs/decisions/`).
- **Device-rate chain rebuild** — processors rebuilt at the real device rate on
  stream start; `from_shared` constructors; shared handles, order and bypass
  preserved (`tests/rate_rebuild.rs`). *(was #6)*
- **Anti-alias filtering** — 31-tap Hann-windowed sinc before downsampling,
  enabled automatically when rates differ. *(was #8)*
- **A/B compare** — two `AppState` snapshots + crossfade (`history.rs`,
  engine `ab_*`, `tests/ab_history.rs`). *(was #11)*
- **Recording latency compensation** — helpers on `AppState` snapshots.
  *(was #12, partial; see below)*
- **Effect slot registry** — runtime registry, stable names, descriptors,
  builders; add/remove/move stages (`registry.rs`, `tests/registry.rs`).
  *(was #13)*
- **Automation** — tempo-synced automation with musical divisions; shared BPM;
  free-running LFOs (shape/rate/depth); automation v2. *(partial #14; see below)*
- **MIDI** — transport-agnostic parser (running status, sysex skip, realtime),
  control routing, **MIDI learn**, **tap-tempo**, transport events, and real
  `midir` device input bridged to the engine (`midi_input.rs`). *(was #10)*
- **Benchmarks** — dependency-free DSP microbenchmark; CI compiles benches.
  *(partial #16; `criterion` still open)*
- **Fuzz tests** — deterministic fuzz over arbitrary parameter bit patterns,
  concurrent writers, golden checksums. *(was #17; JSON-into-state fuzzing also
  shipped)*
- **Snapshot tests** — golden output buffers per effect. *(was #18)*
- **Localisation** — UI strings extracted; English + French. *(partial #20)*
- **Accessibility** — accessible markup, focus order, reduced-motion,
  `docs/` accessibility notes; `feature/ui-v3-accessibility-i18n`. *(partial #19;
  formal audit still open)*
- **Config migration** — versioned config envelope + legacy migration, with
  corrupt files quarantined. *(was #4)*
- **Preset collision policy** — no silent overwrite; explicit `overwrite`.
  *(was #5)*
- **Look-ahead limiter** — optional true brick-wall look-ahead on the final
  `limiter` stage; the default stays zero-latency. *(was #9)*
- **CI matrix** — full workspace gate on Windows, macOS and Linux. *(was #1)*
- **Real MIDI input** — `midir` device input + Tauri event bridge.
  *(completes #10)*
- **README rewrite and MIT license** — `LICENSE` plus `license = "MIT"` on
  every crate.

## In flight

Nothing: every branch from the previous roadmap pass is now merged into
`main`.

## High value, low risk

1. **Formatter compliance** — `cargo fmt --all` then make `fmt --check`
   blocking. *(verified already clean on `main`)*
2. **Factory preset artwork** — replace generated placeholder icons with
   designed artwork before a public release.
3. **CI audit** — `cargo audit` / `cargo deny` on the workspace.

## High value, medium risk

4. **Per-channel DSP** — process input channels independently instead of
   downmixing; UI choice between mono and stereo operation. *(was #7)*
5. **Automation curves** — expose LFO **phase** + **shape** per route in
   presets/`AppState`; `AutomationBank` currently exposes
   shape/rate/depth/enabled but **not phase**, and automation is **not**
   persisted in `AppState`. *(was #14; verify current v2 persistence first)*
6. **`criterion` benches** — real `criterion` benches for the DSP chain and
   per-effect cost in release. *(was #16)*
7. **Recording latency compensation** — align recorded file with monitored
   signal using the buffered-latency estimate end-to-end. *(was #12)*
8. **Accessibility audit** — verify labels, focus order, screen-reader
   announcements in the WebView. *(was #19)*
9. **Localisation completeness** — extract remaining UI strings; add more
   languages. *(was #20)*

## Features

10. ~~**Real MIDI input**~~ - done: `midir` device input is bridged to the
    engine.
11. **Spectrum peak-hold settings** — configurable decay and log-frequency
    resolution.
12. **Runtime-resizable history**, configurable undo depth.
13. **Offline render / export** — render `AppState` chain to WAV faster than
    real time (CLI + app).

## Quality

14. ~~**Real-time allocation removal**~~ — done: callback scratch buffers are
    preallocated, the resampler pending buffer is bounded and the recorder
    stops at its preallocated capacity (see `docs/PERFORMANCE.md`).
15. **Property-based testing** via `proptest` for state round-trips.
16. **Windows/macOS/Linux real-device smoke tests** (manual checklist in
    `docs/TESTING.md`; optional self-hosted runners).

## Packaging & release

17. **Installer packaging** — Linux `deb`/`rpm`/AppImage verified locally
    (install + launch + uninstall smoke test); Windows `msi`/`nsis` and macOS
    `dmg` are produced by the release workflow and still need a first real CI
    run. See `docs/INSTALLATION.md` and `docs/PLATFORM_SUPPORT.md`.
18. **Code signing + notarization**; update channel; `docs/RELEASING.md`.
19. ~~**License**~~ — MIT added (`LICENSE`, `license` on every crate).

## Explicitly out of scope for now

- CLAP/VST plugin hosting
- Mobile targets
- Cloud preset sync
- Speech-to-text or transcription
