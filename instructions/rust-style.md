# Rust conventions

Design-level conventions (reuse, shared libraries, modern techniques): `code-conventions.md`.
Test tiers, grouping and when to run them: `testing.md`.

- Cargo workspace root: `src/Cargo.toml`. Crates live in `src/crates/<name>`, named `opensh-*`
  (the executable crate is `opensh`).
- Edition 2024, MSRV 1.95 (`rust-version` in the workspace), x86-64. No `unsafe` unless justified in a comment and docs.
- Crate layout and layering per ADR 0006 (`documentation/architecture.md`). Create crates
  when first needed. A crate depends only on lower layers. Executables stay thin: argument
  parsing and wiring only; logic goes in libraries.
- Dependencies: versions in `[workspace.dependencies]`, crates use `dep.workspace = true`;
  lints via `[workspace.lints]` and `lints.workspace = true`.
- Create a new crate's `src/lib.rs` (or `main.rs`) **before** its `Cargo.toml`: the workspace
  takes every folder under `crates/`, and a manifest without a target breaks the build for
  every other session and agent working in parallel.
- Adding a new crate: update `documentation/architecture.md` (diagram + table) in the same
  commit.
- Parsers: never panic on bad input; return `Result` with descriptive errors (`thiserror` in
  libraries, `anyhow` in the binary). Libraries log via `log`/`tracing`, never `println!`; executables may print
  their user-facing output to stdout and errors to stderr.
- Format parsers get unit tests built from small synthetic byte fixtures we author ourselves
  (never commit original asset bytes). Tests against real `assets/` are `#[ignore]` integration
  tests that read the data root from `OPENSH_DATA` and skip cleanly if unset
  (ADR 0004).
- Licences of new dependencies must be GPL-3-compatible (ADR 0002). New or updated dependencies must pass `cargo deny check` (policy `src/deny.toml`) and `cargo audit`; do not add allowed licences without checking the ADR. Only `opensh-memtrack` may use `unsafe`.
- Run `cargo fmt`, `cargo clippy -- -D warnings`, `cargo test` before committing.
- Before reporting a change, grep it for leftover probes (`println!`, `dbg!`, temporary
  marker comments). Format single files with the workspace edition:
  `rustfmt --edition 2024 <files>` (bare `rustfmt` defaults to 2015 and rejects let chains).
- Keep paths case-insensitive when resolving game data (original data was authored on Windows).
