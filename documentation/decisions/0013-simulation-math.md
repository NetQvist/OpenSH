# 0013 — Simulation math: accuracy and performance

**Status:** Accepted (2026-12-11)

**Context:** Simulation, physics, sensors and AI need both accuracy and speed: very high time
compression (ADR 0010), many units, and a large world, about 43,200 km east-west
(`notes/content/world/world.md`). At 20,000 km, `f32` resolves only to about 2 m, which is too
coarse for collisions and torpedo runs. Results should also be reproducible: the same input
must give the same output regardless of thread count. That is needed for testing, and for
multiplayer later (`roadmap.md`).

**Decision:** Choose techniques that buy accuracy and speed together.

1. **`f64` world positions, `f32` local math.** World positions are `f64` (`glam::DVec3`).
   Every computation first subtracts a nearby origin: the unit, the interacting pair, or
   the camera for rendering. The hot math then runs in `f32`. Anything that accumulates
   over long times or distances stays `f64`: navigation, integration of world position,
   long-range sensor geometry.
2. **Fixed simulation time step; simulation time counted in integer ticks.** No float time
   accumulates. Time compression changes how many ticks run, never the step size (ADR 0010).
3. **Reproducible results:**
   - No fast-math flags or features (including glam's `fast-math`).
   - Reductions run in a fixed order that does not depend on scheduling or thread count.
   - The simulation never reads wall-clock time.
4. **SIMD and data layout:**
   - Use glam's SIMD types in hot code (`Vec3A`, `Vec4`, `Mat4`, `Quat`). Plain `Vec3` is
     for storage and interchange.
   - Keep hot simulation data as structures of arrays, processed in chunks that split into
     jobs (ADR 0010).
   - These give the same IEEE results as scalar code, only faster.
5. **Measure before optimising.** Hot paths get perf groups with timings
   (`instructions/testing.md`). Speed-ups that change results need a documented error
   bound and a test.

**Deferred (decide when needed):**
- **Platform-independent transcendentals.** `sin`, `cos`, `exp`, `atan2` and the like from one
  pure-Rust implementation such as the `libm` crate. Platform math libraries can differ
  between systems. Needed for cross-machine lockstep multiplayer; costs some speed.
- **Explicit FMA.** `mul_add` is more accurate and fast on modern CPUs. Rust never contracts
  `a*b + c` on its own, so FMA appears only where written, and must be written consistently.
- **A raised CPU baseline** (AVX2/FMA, `x86-64-v3`) as an optional release build. The default
  build stays at the baseline `x86-64`.
- **Cheap approximations** (for example for audio or visual-only effects), case by case, with
  the error documented.

**Consequences:**
- Simulation types carry an explicit frame: world (`f64`) or local (`f32`). Conversions
  between them live in one shared module, which is created with the first simulation crate.
- Tests run world-scale code near the date line, the poles and far from the origin.
- The renderer is already camera-relative `f32` and is exempt from the reproducibility
  rules.

**Amendment (2026-12-12):** speed-ups that keep results bit-identical need only a
bit-equality test: per-unit terms computed once per tick instead of per pair, conservative
culling bounds checked on squared distances before the exact rule, and SIMD lanes that run
the scalar operations in the same order per lane (`opensh_ocean`'s `sincos_turns4`,
`SurfaceAt::height_slope4`; never a reordered reduction). A lower evaluation rate changes
results and documents its bound (`sensors::HELD_RECHECK_TICKS`; `documentation/simulation/core.md`,
"Performance").
