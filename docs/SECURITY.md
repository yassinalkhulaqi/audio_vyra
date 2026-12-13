# Security notes

AURIVO writes user files and receives untrusted JSON from presets and session
dumps. This document records the controls in place.

## Path handling

Every path supplied by the UI goes through `apps/desktop/src-tauri/src/paths.rs`:

- absolute paths are rejected,
- parent-directory traversal (`..`) is rejected,
- only normal path components are accepted,
- resolved paths must remain under the app config directory.

This covers recording/playback files, the preset directory and preset bundle
files (`resolve_under`), and bundle file names, which are additionally
sanitised by `safe_file_name` through `resolve_file_under`. In addition,
`presets::safe_name` limits preset file names to ASCII alphanumerics, dash and
underscore. Recording subdirectories are created with `ensure_dir` inside the
app directory only.

## Atomic writes

Config, preset and preset-bundle writes all go through
`paths::atomic_write`: a temporary file in the same directory followed by
`fs::rename`. A crash during a write leaves the previous file intact.
Temporary files are removed if the rename fails.

## Input validation

- `aurivo_dsp::validate` clamps every parameter that can arrive from JSON
  before it reaches DSP math.
- `ProcessingPipeline::process` replaces non-finite samples with silence.
- Effect modes are clamped to known ranges in the engine setters.
- EQ band frequencies, Q and gains are checked by `presets::validate`.
- `save_preset` rejects a structurally invalid preset and `import_bundle`
  skips invalid entries, so a corrupt or hostile preset cannot enter the
  preset library.

## WebView

`withGlobalTauri` is enabled because the UI has no npm package. The Content
Security Policy is currently disabled (`csp: null`) to allow the inline
stylesheet and script. The UI never evaluates remote content, and dynamic
option lists are built with `document.createElement` and `textContent` rather
than `innerHTML`.

## Dependency auditing

The workspace is checked with `cargo audit` against the RustSec advisory
database in CI. Run it locally with:

```bash
cargo install cargo-audit --locked
cargo audit
```

Known unfixable advisories (unmaintained or unsound transitive crates pulled in
by the Tauri/GTK stack) are reviewed rather than ignored.

## Reporting a security issue

Please report privately to the repository owner with reproduction steps. Do not
open a public issue for an unpatched vulnerability.
