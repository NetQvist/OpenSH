# 0015 — Ocean wave model: one spectral field for simulation and rendering

**Status:** Accepted (2026-12-11); amended (2026-12-13): `Waves amplitude` no longer scales
the hull motion (table in item 5); amended (2026-12-14): a mission's wind gives the observed
sea, not a fully developed one (table in item 5).

**Context:** The sea surface matters to gameplay as well as to the picture:
- **Gameplay:** buoyancy and boat motion, deck wash and periscope dipping, sensor clutter,
  how visible the boat is. Gameplay must be reproducible (ADR 0013) and run headless at any
  time compression (ADR 0010).
- **Rendering:** ADR 0009 asks for a spectral (FFT) ocean driven by wind and sea state.

If simulation and renderer used two different wave models, the boat would ride waves the
player cannot see. The original gives only weather inputs; its sea-surface parameters
belong to its own renderer:
- Missions set `WindSpeed` (m/s, 0..15) and `WindHeading` (degrees; whether "from" or "to"
  is not established) (`notes/formats/mis/README.md`, `notes/manual/mission-editor/mission-parameters.md`).
- `EnvSim.Wind.WavesProperties[4]` holds four wind bands keyed by `WindSpeed` 0..15. Each
  band carries render constants of the original's water shader: vertical `Scale.Y` 0..0.33,
  `BumpScale`, `FresnelCoef`, `SeaSpeed`, `LargeWaves*`, `ReflIntensity`, `WindCoef`
  (`notes/formats/controllers/README.md`; per-band values not yet tabulated).
- `Sim.cfg [Mech] Waves amplitude` (stock 0.5, OAE 0.7, GWX 0.5) scales the wave motion
  applied to ships (Likely). The `Waves factor` keys scale how sea state affects each
  sensor (`notes/content/rules/sim.md`).

Observation agrees with a physical spectrum at the default wind. At the editor's default
5 m/s, a fully developed sea has peak wavelength 22 m and `H_s` 0.56 m. The original's
calm sea shows a 10–30 m swell well under a metre high (observer's screenshots of the
original, 2026-12-11, `notes/observed/presentation/environment.md`).
Its storm shows waves above an escort's bridge (observer's screenshots of the original,
2026-12-11, install not recorded, `notes/observed/presentation/storm.md`); at 15 m/s
`H_s` is 5 m, so the highest waves reach about 10 m. This is a consistency check only; no
parameter was fitted to it.

**Decision:**

1. **Model: a directional wave spectrum from public oceanography.**
   - **Wind sea**, fully developed (default): Pierson–Moskowitz (1964).
   - **Wind sea**, fetch-limited: JONSWAP (Hasselmann et al. 1973):
     - peak frequency from the JONSWAP fit;
     - energy from the fit `H_s = 1.6·10⁻³ √(gF/U²) U²/g`;
     - switches to Pierson–Moskowitz once the fetch is long enough.
   - **Spreading:** `cos^{2s}(θ/2)` with Mitsuyasu (1975) `s(ω)`.
   - **Swell:** an optional JONSWAP part given by `H_s`, `T_p`, direction, `γ` and a
     constant `s`.
   - **Dispersion:** deep-water `ω² = gk`.
   - Wind speed is `U₁₀` in m/s. Direction is the vector the wind blows towards, in the
     engine `(x, z)` plane.
2. **One field: a few periodic FFT cascades.**
   - Default patches: 2000 m, 270 m and 37.5 m, each 256² cells.
     - Every patch size divides the 43,200 km world wrap (ADR 0014), so there is no seam
       at the date line.
     - Each cascade holds only the wavenumbers of its own band. A band ends at 8 cells per
       wavelength; the last runs to its grid's Nyquist limit. No wave is counted twice.
   - Each wavevector is one wave `2 Re[h₀ e^{i(k·x−ωt)}]` (Tessendorf 2001):
     - `h₀` is seeded complex Gaussian noise from a counter-based hash of `(seed, cascade,
       cell)`;
     - the horizontal displacement is the linear Lagrangian (Gerstner) one, factor `λ = 1`.
   - **Frequencies are quantised** to multiples of `2π/3600 s`:
     - the field repeats exactly after an hour;
     - a phase is `frac(n · frac(t/T))` turns: exact in `f64`, and computable in `f32` on
       the GPU from one reduced time.
   - **Changing the sea state** keeps every cell's random numbers. A gradual weather change
     therefore changes the surface gradually.
3. **The split.** The simulation and the renderer each build their own `WaveField` from the
   same `(SeaState, seed)`. That needs no shared mutable state (ADR 0010), and both copies
   are identical.
   - **Renderer:** `evaluate_into(t)` → per cascade, two `Rgba32Float` grids:
     - `(Dx, h, Dz, ∂Dx/∂z)`;
     - `(∂h/∂x, ∂h/∂z, ∂Dx/∂x, ∂Dz/∂z)`.

     This takes 8 real inverse FFTs, packed two per complex transform. A later GPU compute
     pass may run the same transform from `initial_spectrum` (`h₀` and frequency steps,
     uploaded once per sea state). That GPU result equals the CPU result to `f32` rounding.
     It is not bit-identical, which is allowed: the renderer is exempt from reproducibility
     (ADR 0013).
   - **Simulation:** `SurfaceSampler` sums the strongest components of the same field
     directly at query points. This works at any tick without an FFT per tick, which
     matters at high time compression.
     - Default budget: 2048 components, about 97–99 % of the variance for 3–15 m/s. RMS
       height error is 2–5 % of `H_s`, measured.
     - With every component kept, it equals the FFT grids at the nodes.
     - Queries return height, displacement, slope, normal, particle velocity and Jacobian,
       at a reference point or under a world position (4 fixed-point inversion steps).
4. **Reproducibility (ADR 0013).**
   - Spectral set-up is `f64`; synthesis is `f32`.
   - Time evolution and point queries use our own polynomial `sin`/`cos` in turns. It is
     built from adds and multiplies only (no FMA, no library calls), so it is bit-identical
     on any IEEE machine.
   - The FFT has a fixed butterfly order. Its jobs (spectrum per cascade, one 2D FFT per
     packed pair) are independent, so results are bit-identical for any thread count
     (tested).
   - Remaining platform dependence:
     - the one-time spectrum set-up (`exp`, `powf`, `ln`);
     - Box–Muller (`ln`, `sin_cos`);
     - the FFT twiddles (`f64` `sin`/`cos` rounded to `f32`).

     These follow ADR 0013's deferred `libm` decision.
   - World positions are `f64`. Each cascade reduces them exactly into its patch, so
     far-from-origin queries lose nothing. Time is exact seconds from integer ticks
     (`tick / 20`, ADR 0016).
5. **How the original's data maps onto the model.**

   | Original | OpenSH |
   |----------|--------|
   | Mission `WindSpeed` | `U₁₀` directly (Likely; the manual says m/s). The sea of that wind is the observed sea (`SeaState::observed`: `H_s` and peak wavelength fitted to the original's sea at 3, 10 and 15 m/s, `documentation/ocean.md` "Spectrum"; amended 2026-12-14): a fully developed sea drew the original's steep 10 m/s sea as flat ripples and let the boat ride the 200 m waves of 15 m/s where the original's is hidden by them |
   | Mission `WindHeading` | Becomes a direction vector in the simulation; from/to is Unknown until observed |
   | `WavesProperties` bands | Not used for the surface shape; they are the original renderer's constants (`notes/observed/presentation/sea-state.md` lists them; meaning Unknown). The band thresholds may define a sea-state index for the sensor `Waves factor` rules (Open, simulation's decision) |
   | `Waves amplitude` | Loaded, not applied: the hulls follow the drawn sea in full (as a gain it halved the motion, so the hulls no longer rode the waves the player sees; amended 2026-12-13). Its meaning is Unknown |
   | `EnvData` `MaxWaveHeight` and `ChoppyWave` | Not adopted |
   | `SeaFoam` | Input for the deferred foam pass |

**Deferred:**
- Kelvin wakes and bow waves (a separate wake field added by the renderer, with a
  simulation-side wake signature for sensors).
- Foam and breaking: foam from Jacobian < threshold, accumulated over time on the GPU.
- Shallow water (finite-depth dispersion and the TMA spectrum) and shoreline effects.
- Wave–current interaction.
- Spray.
- Second-order (Stokes) corrections.
- A SIMD/SoA direct sampler.
- How the simulation turns surface samples into ship motion at very high time compression
  (simulation design).

**Consequences:**
- `opensh-ocean` is a layer-0 crate (`glam`, `thiserror`), used by both `opensh-sim` and
  `opensh-render`.
- The simulation snapshot carries `SeaState`, seed and time; the renderer rebuilds its field
  when the sea state changes.
- Details, accuracy and timings: `documentation/ocean.md`.
- The from/to meaning of `WindHeading` needs a black-box observation (smoke drift or wave
  direction against a known heading).
