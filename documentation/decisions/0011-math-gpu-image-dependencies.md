# 0011 — Math, GPU and image dependencies

**Status:** Accepted (2026-12-11)

**Context:** Phase 1 needs vector math, a GPU API (ADR 0001: wgpu, Vulkan first), a window
library and image encoding for headless screenshots (ADR 0006). All dependencies must be
GPL-3-compatible (ADR 0002).

**Decision:**
| Need | Crate | Licence |
|------|-------|---------|
| Vector/matrix math | `glam` (f32 `Vec3`/`Mat4`/`Quat`) | MIT / Apache-2.0 |
| GPU | `wgpu` | MIT / Apache-2.0 |
| Blocking on GPU futures (headless, tools) | none: a ~15-line `block_on` (`std::task::Wake` and thread park) in `opensh-render` (`context.rs`) | n/a |
| Plain-old-data casts for GPU buffers | `bytemuck` | Zlib / MIT / Apache-2.0 |
| Window and events | `winit` 0.30 (stable line) | Apache-2.0 |
| Screenshot encode (PNG for comparison, JPG for keeping) | `image` with only `png`, `jpeg` features | MIT / Apache-2.0 |
| Debug/tool text overlay glyphs (viewer help, search; not the game UI, which uses the original fonts) | `font8x8` (public-domain 8×8 table), added 2026-12-11 | MIT |

- Versions live in `[workspace.dependencies]` (`src/Cargo.toml`).
- Engine-internal frame: **right-handed, +Y up, metres**. The original's left-handed
  10 m-unit frame (`notes/formats/dat/README.md`) is converted once, in `opensh-assets`, by
  `p_engine = (10x, 10y, −10z)` and `M_engine = C·M_orig·C⁻¹` with `C = diag(10, 10, −10)`.
  The mirror flips the sign of cross products, so the original outward normal
  `(v2 − v0) × (v1 − v0)` becomes `(v1 − v0) × (v2 − v0)` in the engine frame: with the
  original index order kept, faces are **counter-clockwise front faces** (no reordering).
  `opensh-formats` stays raw; `opensh-render` never sees original conventions.
- TGA decoding stays our own (`opensh-formats::tga`); `image` is only an encoder.

**Consequences:** Upgrading wgpu/winit is a deliberate change touching only
`opensh-render`/`opensh-app`. Other libraries (ECS, UI, audio) get their own ADRs when needed.
