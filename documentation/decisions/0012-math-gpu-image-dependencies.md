# 0012 — Math, GPU and image dependencies

**Status:** Accepted (2026-12-11)

**Context:** Phase 1 needs vector math, a GPU API (ADR 0001: wgpu, Vulkan first), a window
library and image encoding for headless screenshots (ADR 0006). All dependencies must be
GPL-3-compatible (ADR 0002).

**Decision:**
| Need | Crate | Licence |
|------|-------|---------|
| Vector/matrix math | `glam` (f32 `Vec3`/`Mat4`/`Quat`) | MIT / Apache-2.0 |
| GPU | `wgpu` | MIT / Apache-2.0 |
| Blocking on GPU futures (headless, tools) | `pollster` | MIT / Apache-2.0 |
| Plain-old-data casts for GPU buffers | `bytemuck` | Zlib / MIT / Apache-2.0 |
| Window and events | `winit` 0.30 (stable line) | Apache-2.0 |
| Screenshot encode (PNG for comparison, JPG for keeping) | `image` with only `png`, `jpeg` features | MIT / Apache-2.0 |

- Versions live in `[workspace.dependencies]` (`src/Cargo.toml`).
- Engine-internal frame: **right-handed, +Y up, metres**. The original's left-handed
  10 m-unit frame (`notes/formats/dat.md`) is converted once, in `opensh-assets`, by
  negating Z and scaling by 10 (this mirrors, so triangle winding is reversed there too).
  `opensh-formats` stays raw; `opensh-render` never sees original conventions.
- TGA decoding stays our own (`opensh-formats::tga`); `image` is only an encoder.

**Consequences:** Upgrading wgpu/winit is a deliberate change touching only
`opensh-render`/`opensh-app`. Other libraries (ECS, UI, audio) get their own ADRs when needed.
