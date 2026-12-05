# Finalization plan — making AURIVO the best it can be

This is the working plan for finishing the current workstreams, merging the
remaining branches **without losing any work**, and listing what the project
still needs afterwards. It is written against `origin/main` at `d7b5397`
(PRs #57/#58/#59 already merged).

---

## 1. Current state (verified)

- **Already on `origin/main`:** `fix/tauri-nsis-install-mode`,
  `docs/reconcile-roadmap`, `test/fuzz-json-state`.
- **Seven branches still to merge** (all local + pushed to `origin`):
  1. `docs/finalization-plan` — this document.
  2. `docs/best-readme` — best README front page.
  3. `docs/license` — MIT `LICENSE` + `license = "MIT"` on all 5 crates.
  4. `fix/config-migration` — versioned config envelope + legacy migration.
  5. `feature/preset-collision-policy` — no silent overwrite; UI confirm.
  6. `feature/lookahead-limiter` — optional brick-wall look-ahead on the final
     `limiter` stage (default `0` = original bit-identical path).
  7. `feature/ci-full-matrix` — full gate on 3 OSes + clippy-clean desktop.
  8. `feature/real-midi-input` — `midir` device input + Tauri bridge.

> **Naming is still unresolved:** source folder `vyra/`, GitHub repo
> `audio_vyra`, product `AURIVO`, crates `aurivo-*`, app `aurivo-desktop`.
> Nothing is renamed here; the README and roadmap document the mismatch.

---

## 2. Merge strategy (conflict-free where possible; best version otherwise)

Merge in the order above into an **integration branch** first; resolve conflicts
there; verify; only then fast-forward `main`. Never discard one side of a
conflict — keep both changes, then re-check with tests.

### Expected conflicts and the intended resolution

| Area | Branches | Resolution |
|------|----------|------------|
| `CHANGELOG.md` | all | Keep **every** entry under `[Unreleased]`, grouped under `Fixed` / `Added` / `Changed`. No duplicate lines. |
| `apps/desktop/src-tauri/src/config.rs` | `fix/config-migration` ↔ `feature/ci-full-matrix` | Keep the **versioned envelope** (`version`, `CONFIG_FORMAT_VERSION = 1`, `parse`/`migrate_value`, legacy migration) **and** `#[allow(clippy::derivable_impls)]` on the manual `Default` (needed because `version = 1` cannot be derived). |
| `apps/desktop/src-tauri/src/presets.rs` | `feature/preset-collision-policy` ↔ `feature/ci-full-matrix` | Keep `exists` + `save_with` + collision-safe `save_preset`, **and** `#[allow(dead_code)]` on `validate` (now actually used by fuzz tests) + `sort_by_key`. |
| `apps/desktop/src-tauri/src/main.rs` | fuzz (already merged) ↔ `preset-collision-policy` ↔ `real-midi-input` | Keep the existing `fuzz_preset_json` module, `save_preset` `overwrite`, `MidiState`, all 6 new MIDI commands, and every `invoke_handler` entry. |
| `crates/aurivo-audio-engine/Cargo.toml` / `apps/desktop/src-tauri/Cargo.toml` | license ↔ fuzz ↔ real-midi | Keep `license = "MIT"`, `serde_json` dev-dep, and `midir = "0.11"` together. |
| `Cargo.lock` | fuzz, real-midi | Regenerate with `cargo check --workspace`; commit the resolved lock. |
| `docs/ROADMAP.md` | already merged; other branches may mention roadmap | Keep reconciled roadmap; update in-flight lines to "shipped" at the end. |

### Rules during conflict resolution

1. Preserve **real-time safety**: no allocation or blocking in audio callbacks;
   params validated; `try_lock`; atomic persistence; paths via `paths.rs`.
2. Preserve **12-stage chain** with `limiter` final (`documentation.rs` tests).
3. Preserve **backwards compatibility** (legacy config, presets, `save` API).
4. Every behaviour change already has a `CHANGELOG.md` entry — keep them.
5. `cargo fmt --all` after resolution.

---

## 3. Verification gate (must be green before pushing `main`)

```powershell
$env:CARGO_HOME='D:\opencode\cargo-home'; $env:CARGO_INCREMENTAL='0'
$c = "$env:USERPROFILE\.cargo\bin\cargo.exe"
& $c fmt --all -- --check
& $c clippy --workspace --all-targets -- -D warnings
& $c test --workspace
& $c build --workspace
```

Plus the explicit fuzz targets (`--test fuzz_json_state`, `--test fuzz`,
`--test snapshots`) and `cargo bench -p aurivo-dsp --no-run`.
If any command fails, fix on the integration branch before merging to `main`.

---

## 4. What the project still needs to be "best" (after this merge)

Prioritised, honest remaining work — each one a focused branch, not started
here so the merge stays reviewable:

1. **Decisions from the owner (blocking for release):**
   - Confirm **MIT vs Apache-2.0** (MIT currently implemented) and copyright
     holder.
   - Pick a **canonical name** (`AURIVO` vs `vyra` vs `audio_vyra`); optionally
     rename the repo/crates/app consistently.
2. **Wire new features into the UI + telemetry:**
   - `feature/lookahead-limiter`: UI control, `AppState` field, preset
     round-trip, factory presets, and include `added_latency_ms` in buffered
     latency telemetry.
   - `feature/real-midi-input`: UI device list/connect/disconnect + MIDI learn
     controls; real-device smoke test on Windows/macOS/Linux.
3. **Audio features still open:**
   - **Per-channel DSP** (mono vs stereo operation; `channels.rs` groundwork →
     engine stereo path → UI).
   - **Automation curves**: expose LFO **phase** + shape per route in
     `AppState`/presets (`AutomationBank` currently has shape/rate/depth/enabled,
     not phase; automation is not in `AppState`).
   - **Spectrum peak-hold** settings (decay, log-frequency resolution).
4. **Quality / release:**
   - `criterion` benches with per-effect release cost.
   - Accessibility audit (labels, focus order, screen-reader announcements).
   - More locales beyond English + French.
   - Factory preset artwork (replace generated placeholders).
   - Installer packaging check (`msi`/`nsis`, `dmg`, `deb`), code signing,
     notarization, update channel.
   - `cargo audit` / `cargo deny` policy file (CI audit job already added).
5. **Process:**
   - Keep the full gate blocking in CI; keep ADRs + docs updated for every
     behaviour change; add tests for every bug fix.

---

## 5. Definition of done for this plan

- [x] Plan written and committed.
- [ ] All 7 remaining branches merged into an integration branch with conflicts
      resolved keeping both sides.
- [ ] `cargo fmt --all -- --check`, `clippy --workspace --all-targets -D
      warnings`, `test --workspace`, `build --workspace` green.
- [ ] `main` fast-forwarded from the verified integration commit.
- [ ] Report delivered: what merged, what conflicts were resolved, what remains.
