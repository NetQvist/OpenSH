# Architecture decision records

Short records of *why* we chose something. Don't rewrite a decided record; supersede it with a
new one. Name: `NNNN-short-title.md`.

| # | Title | Status |
|---|-------|--------|
| 0001 | Rust + wgpu, Vulkan first | Accepted |
| 0002 | GPL-3.0-or-later license | Accepted |
| 0003 | Data roots and mod support | Accepted |
| 0004 | Test data policy | Accepted |
| 0005 | Clean-room source policy | Accepted |
| 0006 | Workspace layout: layered libraries, thin executables, headless tools | Accepted (planned) |
| 0007 | Gameplay-level public sources allowed (amends 0005) | Accepted |
| 0008 | Aspect ratios (4:3–21:9) and 2D UI scaling | Accepted |
| 0009 | Modern renderer: improve on the original (amends 0001) | Accepted |
| 0010 | Multithreaded engine, robust high time compression | Accepted |
| 0011 | Math, GPU and image dependencies; engine frame | Accepted |
| 0012 | Historical reference sources allowed (amends 0005) | Accepted |
| 0013 | Simulation math: accuracy and performance | Accepted |
| 0014 | World coordinates: the data's flat map metres, f64 `WorldPos`, f32 local frames | Accepted |
| 0015 | Ocean wave model: spectrum, FFT cascades, one deterministic field for simulation and rendering | Accepted |
| 0016 | Simulation core: state tables, fixed tick order, orders, events, snapshots | Accepted |
| 0017 | User-reviewed gameplay videos allowed as observation (amends 0005) | Accepted |
| 0018 | Audio: cpal output, lewton Vorbis decoding, own real-time mixer | Accepted |
| 0019 | Data layers and profiles: mods over a base, detecting the set, per-profile settings as the last resort (extends 0003) | Accepted |
| 0020 | Audited clean-room rewrites of mod-pack documentation (amends 0005) | Accepted |
| 0021 | Save games are structured, versioned documents (JSON through serde; no memory dumps; upgrade steps per format) | Accepted |
| 0022 | Remove the enforcement hooks and scripts; the clean-room rules stay (amends 0005) | Accepted |
| 0023 | The game's sound and speech in a library crate, `opensh-gamesound` (extends 0006) | Accepted |
| 0024 | Mod packs' documentation, configuration, patch settings and data-file comments may be read for behaviour; nothing about the original's code (amends 0005, 0020) | Accepted |
| 0025 | Multiplayer: host-led lockstep over direct TCP | Accepted |
| 0026 | Two-team clean room: behaviour specifications written by an outside analysis team are a source; the implementing side never sees the original's program (amends 0005) | Accepted |
