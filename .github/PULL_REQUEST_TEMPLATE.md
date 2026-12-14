## Summary

<!-- What does this PR change and why? One or two sentences. -->

## Type

- [ ] Feature
- [ ] Bug fix
- [ ] Tests only
- [ ] Documentation
- [ ] Refactor / chore

## Checklist

- [ ] `cargo fmt --all` is clean
- [ ] `cargo clippy --workspace --all-targets -- -D warnings` passes
- [ ] `cargo test --workspace` passes
- [ ] `cargo build --workspace` passes
- [ ] A test was added for every bug fix or new behaviour
- [ ] `CHANGELOG.md` has a line for user-visible changes
- [ ] No allocation, blocking or synchronous logging was added to an audio callback
- [ ] `aurivo-dsp` gained no I/O or OS dependency
- [ ] User-supplied paths still go through `apps/desktop/src-tauri/src/paths.rs`

## Related issues

<!-- Closes #123 -->
