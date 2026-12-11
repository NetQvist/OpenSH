# Architecture

OpenSH is a Rust workspace under `src/`: layered library crates plus thin executables.
Full decision and rules: `decisions/0006-workspace-layout.md`.

```
 executables   opensh (game)   opensh-viewer   opensh-inspect   ...tools
                     \               |               /
 layer 5                         opensh-app  (window/event loop, headless runner)
 layer 4                   opensh-sim            opensh-ui
 layer 3          opensh-render    opensh-audio    opensh-input
 layer 2                         opensh-assets
 layer 1          opensh-formats   opensh-vfs      opensh-config
 layer 0                         opensh-core
```

A crate depends only on crates in lower layers. `opensh-inspect` needs only layers 0–2.

| Crate | Kind | Status |
|-------|------|--------|
| `opensh` | bin | skeleton (prints its data root) |
| all others | lib / bin | planned |

Design principles:
- Like OpenMW, the engine is data-driven and the original data stays the source of truth;
  OpenSH ships no original content.
- Executables are thin; all reusable logic is in libraries.
- Faithful gameplay and data, improved visuals (`decisions/0009-modern-renderer.md`).
- Multithreaded: job system, separate simulation/render/audio threads, fixed-step
  deterministic simulation handing immutable snapshots to the renderer, multi-rate
  simulation for robust high time compression (`decisions/0010-multithreaded-engine.md`).
- Nothing requires a window: render, audio and simulation have headless paths, and every
  visual tool can render deterministically to PNG for screenshot checks.
