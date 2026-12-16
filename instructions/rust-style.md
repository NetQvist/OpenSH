# Rust conventions

Rust mechanics: workspace, crates, dependencies, errors. Design-level conventions:
`code-conventions.md`; shared helpers: `shared-code/README.md`; tests: `testing.md`; the checks before
reporting or committing: `test-runs.md`.

## Workspace and crates
- Cargo workspace root: `src/Cargo.toml`. Crates live in `src/crates/<name>`, named `opensh-*`
  (the executable crate is `opensh`).
- Edition 2024, MSRV 1.95 (`rust-version` in the workspace), x86-64.
- `unsafe` only in `opensh-memtrack`, each use justified in a comment and in the docs.
- Crate layout and layering per ADR 0006 (`documentation/architecture.md`). Create crates
  when first needed. A crate depends only on lower layers.
- Create a new crate's `src/lib.rs` (or `main.rs`) **before** its `Cargo.toml`: the workspace
  takes every folder under `crates/`, and a manifest without a target breaks the build for
  every other session and agent working in parallel.
- Adding a new crate: update `documentation/architecture.md` (diagram + table) in the same
  commit.
- Integration tests: one test binary per crate, `tests/it/main.rs` with a module per area
  (`testing.md`, "Layout"). Build profiles, debug info and the linker (`src/Cargo.toml`,
  `src/.cargo/config.toml`) are tuned for build speed (`documentation/building.md`, "Build
  speed"); measure before changing them.

## Dependencies and lints
- Versions in `[workspace.dependencies]`, crates use `dep.workspace = true`; lints via
  `[workspace.lints]` and `lints.workspace = true`. Beyond clippy's defaults the workspace
  warns on `unwrap_used`, `redundant_clone` and `float_cmp` (fatal under `-D warnings`):
  outside tests use `expect("why it holds")` or `?`; an exact float comparison that is
  meant (a sentinel, a fast path, an unchanged value) carries
  `#[expect(clippy::float_cmp, reason = "...")]`. Tests may unwrap and compare floats
  exactly (`clippy.toml`; `#![cfg_attr(test, allow(clippy::float_cmp))]` at each crate root,
  `#![allow(clippy::float_cmp, clippy::unwrap_used)]` atop each test binary: add them to a
  new crate or test binary).
- Licences of new dependencies must be GPL-3-compatible (ADR 0002). New or updated
  dependencies must pass `cargo deny check` (policy `src/deny.toml`) and `cargo audit`; do not
  add allowed licences without checking the ADR.

## Errors and logging
- Parsers never panic on bad input; return `Result` with descriptive errors (`thiserror`
  enums in libraries, `anyhow` in the binary). Errors carry context (offset, path, record
  type), added where it is known (`map_err` at the record/file boundary); never `unwrap` on
  data.
- Libraries log via `log`/`tracing`, never `println!`; executables may print their
  user-facing output to stdout and errors to stderr.

## Formatting
- Format single files with the workspace edition: `rustfmt --edition 2024 <files>` (bare
  `rustfmt` defaults to 2015 and rejects let chains).

## Game data
- Keep paths case-insensitive when resolving game data (original data was authored on Windows).
