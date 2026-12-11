# 0001 — Rust + wgpu, Vulkan first

**Status:** Accepted (2026-12-11); the look is amended by 0009 (modern renderer).

**Context:** The original is a 32-bit Direct3D 9 era engine. We want a modern, safe, portable
64-bit reimplementation.

**Decision:** Rust (x86-64); rendering through `wgpu` with Vulkan as primary backend. Other
wgpu backends (DX12, GL) are allowed as debugging fallbacks.

**Consequences:** Shaders are WGSL. The fixed-function-era look is recreated from data and
observation.
