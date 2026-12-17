# Pull request / remote branch audit

> Historical snapshot - may be outdated; see the repository root for current status.

`gh` is not installed in this environment, so GitHub PR metadata (review
state, checks, open/closed) could not be queried. The snapshot's "19 PRs"
matches the 19 remote branches not merged into `origin/main`; each was
inspected through its local diff (`git diff origin/main...origin/<branch>`).
61 other remote branches are already merged into `main`.

Classification is based on the diff and the repository's own gates. Branches
were **not** merged in this pass unless the "Disposition" column says so -
merging is a local, reversible operation, but each integration still needs
its own verification run.

| Branch | Ahead / files | What it does | Class | Disposition |
|--------|---------------|--------------|-------|-------------|
| `docs/best-readme` | 2 / 2 | README rewrite | OUTDATED | `main` already has a rewritten README; not integrated |
| `docs/license` | 2 / 7 | Adds MIT `LICENSE` + manifest fields | BLOCKED | Owner has not chosen a license; the brief forbids adding one. Not integrated |
| `docs/repo-truth-pass` | 3 / 9 | Markdown link checker + docs reconciliation | USEFUL | **INTEGRATED** on `completion/10-docs-truth` |
| `feature/audio-engine` | 7 / 9 | Points at shared integration tip `dffb0cf` | DUPLICATE | Same tip as 4 other branches; superseded |
| `feature/ci-full-matrix` | 3 / 5 | Full workspace CI matrix (fmt/clippy/test/build on 3 OSes, audit job) | USEFUL | **INTEGRATED** on `completion/05-ci-matrix`; its dead-code `#[allow]`s were dropped because the helpers are now used |
| `feature/cli` | 7 / 9 | Points at `dffb0cf` | DUPLICATE | Superseded |
| `feature/desktop-ui` | 7 / 9 | Points at `dffb0cf` | DUPLICATE | Superseded |
| `feature/dsp-effects` | 7 / 9 | Points at `dffb0cf` | DUPLICATE | Superseded |
| `feature/lookahead-limiter` | 2 / 5 | Optional true look-ahead limiter, tested | USEFUL | **INTEGRATED** on `completion/02-lookahead-limiter`; one clippy fix (`unnecessary_min_or_max`) added after the merge |
| `feature/preset-collision-policy` | 2 / 4 | No silent preset overwrite; confirm dialog; tested | USEFUL | **INTEGRATED** on `completion/04-preset-collision`; combined with path sandboxing and validation |
| `feature/real-midi-input` | 2 / 7 | `midir` device input + Tauri bridge | USEFUL (hardware-gated) | **INTEGRATED** on `completion/11-midi-input`; compiles and its unit tests pass, but real device input is unverified (no MIDI hardware) |
| `feature/tests` | 7 / 9 | Points at `dffb0cf` | DUPLICATE | Superseded |
| `fix/config-migration` | 2 / 2 | Versioned config envelope + legacy migration, tested | USEFUL | **INTEGRATED** on `completion/03-config-migration`; conflict in `config.rs` resolved to keep the versioned envelope *and* the shared atomic write |
| `fix/rt-callback-allocations` | 3 / 12 | Chunked callback processing, bound resampler buffer, lock-free WAV playback | USEFUL | **INTEGRATED** on `completion/07-rt-callback` (includes the engine module split) |
| `infra/workspace-lints-and-profiles` | 1 / 6 | Workspace lints, shared deps, release profile (LTO) | USEFUL | **INTEGRATED** on `completion/09-workspace-lints` |
| `refactor/engine-module-split` | 1 / 11 | Splits the engine facade into modules | USEFUL | **INTEGRATED** via the `fix/rt-callback-allocations` chain |
| `refactor/error-taxonomy` | 2 / 4 | Structured command errors, poison-safe locking | USEFUL | **INTEGRATED** on the `completion/07` chain; added an `Invalid` variant for preset validation |
| `refactor/parameter-registry` | 4 / 15 | Parameter descriptor registry + schema command | USEFUL | **INTEGRATED** on `completion/08-parameter-registry` |
| `release/v0.2.0-candidate` | 20 / 34 | Integration of the module split, registry, errors, workspace lints, docs and a real Tauri-CLI release workflow | USEFUL / CONFLICTING | **PARTIAL**: its release-workflow fix was cherry-picked (`e44a61b`); the rest is redundant now that its constituent branches are integrated |

## Notes

- The five branches at `dffb0cf` are a single stale integration commit, not
  independent work; they should be closed rather than merged.
- `docs/license` must not be merged without the owner's decision, even though
  its content is a conventional MIT license.
- `release/v0.2.0-candidate` fixes the release-workflow finding (A6) in this
  pass's architecture audit; it is the recommended next integration target.
- Every useful branch is now integrated, including `feature/real-midi-input`
  (runtime device input still unverified - no MIDI hardware). Each
  integration was followed by fmt, clippy and the workspace test gate.
