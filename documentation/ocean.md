# Ocean wave model (`opensh-ocean`)

One deterministic wave field, shared by the simulation and the renderer. The decision and
its rationale are in `decisions/0015-ocean-wave-model.md`. This file covers the API, the data
layouts, accuracy, timings and tests.

## Pipeline

```
SeaState (wind U₁₀ + direction + fetch, optional swell)
   └─ DirectionalSpectrum   PM / JONSWAP × Mitsuyasu spreading, f64
        └─ WaveField::new(params, seed)   h₀(k) per cascade cell, quantised ω
             ├─ evaluate_into(t, grids, threads)  → FieldGrids (renderer upload)
             └─ SurfaceSampler::new(field, budget) → .at(t) → sample(pos) (simulation)
```

| Item | Content |
|------|---------|
| Frame | Engine frame (ADR 0011): +Y up; the wave plane is `(x, z)`, with `x` = east and `z` = south (ADR 0014). Directions are vectors of travel, i.e. where the wind blows *to*. |
| Units | Metres, seconds, rad/m. Wind is `U₁₀` in m/s. |
| Time | `f64` seconds, exact from ticks (`tick as f64 / 20.0`, ADR 0016). The field repeats after `loop_period` (3600 s). |
| Positions | World `DVec2` `(x, z)` in `f64`; each cascade reduces exactly into its patch (`rem_euclid`). |
| Seed | `u64`. Same `(params, seed)` gives a bit-identical field. |

## Spectrum (`spectrum`)

| Part | Formula / source | Parameters |
|------|------------------|------------|
| Fully developed wind sea | Pierson–Moskowitz 1964 | `α = 0.0081`, `β = 0.74`, `U₁₉.₅ = 1.026 U₁₀`, `ω_p = 0.877 g/U₁₉.₅` |
| Fetch-limited wind sea | JONSWAP, Hasselmann et al. 1973 | `ω_p = 22 (g²/(U F))^⅓`, `γ = 3.3`, `σ = 0.07/0.09`, `α` set so that `H_s = 1.6·10⁻³ √(gF/U²) U²/g`; switches to PM once `ω_p ≤ ω_p,PM` |
| Observed wind sea (`Fetch::Observed`, `SeaState::observed`: the game's sea) | JONSWAP shape, `H_s` and peak wavelength per wind from the table below (*our fit* to the original, `notes/observed/presentation/sea-state.md`) | `γ = 3.3`; `ω_p = √(g·2π/λ_p)`; `α` set so the spectrum carries `H_s`; Mitsuyasu spreading with `s_p` at most 25 |
| Swell | JONSWAP shape | `H_s`, `T_p`, direction, `γ` (default 5), constant `s` (default 25) |
| Spreading | `N(s) cos^{2s}(θ/2)`, Mitsuyasu et al. 1975 | `s_p = 11.5 (ω_p U/g)^{−2.5}`, `s ∝ (ω/ω_p)^5` below the peak and `(ω/ω_p)^{−2.5}` above |
| Dispersion | deep water | `ω = √(g k)`, `g = 9.81` |

Helpers: `pierson_moskowitz_hs/peak_period`, `jonswap_hs/peak_period`,
`observed_hs`, `observed_peak_wavelength`, `deep_water_wavelength`; `DirectionalSpectrum::{significant_height, peak_period, variance,
frequency_density, wavenumber_density}`.

Reference values, all tested:

| Wind | `H_s` | `T_p` | Peak wavelength |
|------|-------|-------|-----------------|
| 3 m/s | 0.20 m | 2.2 s | 8 m |
| 5 m/s (editor default) | 0.56 m | 3.75 s | 22 m |
| 10 m/s | 2.25 m | 7.5 s | 88 m |
| 15 m/s (mission maximum) | 5.05 m | 11.2 s | 197 m |
| 10 m/s, 100 km fetch | 1.62 m | 6.2 s | 61 m |

**The observed sea** (`SeaState::observed`; what missions get, `simulation/sea.md`): the
original's sea is a young, steep sea, higher and shorter than a fully developed one at the
same wind (its 10 m/s sea shows steep faces and whitecaps, its 15 m/s sea hides a surfaced
boat at 85 m from a 30 m eye). `H_s` and the peak wavelength are fitted at the observed
wind steps (3, 10, 15 m/s) and interpolated linearly between the rows; below 1 m/s `H_s ∝ U²`
at 10 m, above 20 m/s `H_s ∝ U²` and `λ_p ∝ U`. The rows between the steps are not
observed (open). The wavelengths stay away from the VIIC's heave and pitch periods at the
observed steps (5.2 and 5.7 s: 42 and 51 m; with 52 m at 10 m/s the hull rode the crests in
resonance, keel out). The heights are above the Beaufort scale's probable heights for open
seas (2 m at 10 m/s, 4 m at 15 m/s; `notes/history/weather-and-sea.md`): the observation
wins (`instructions/provenance.md`).

| Wind | `H_s` | Peak wavelength (`T_p`) | Fully developed (PM) |
|------|-------|-------------------------|----------------------|
| 1 m/s | 0.08 m | 10 m (2.5 s) | 0.02 m, 1 m |
| 3 m/s (observed) | 0.45 m | 18 m (3.4 s) | 0.20 m, 8 m |
| 5 m/s | 1.1 m | 32 m (4.5 s) | 0.56 m, 22 m |
| 8 m/s | 2.2 m | 50 m (5.7 s) | 1.44 m, 56 m |
| 10 m/s (observed) | 3.0 m | 65 m (6.5 s) | 2.25 m, 88 m |
| 12 m/s | 3.8 m | 76 m (7.0 s) | 3.23 m, 126 m |
| 15 m/s (observed) | 5.0 m | 95 m (7.8 s) | 5.05 m, 197 m |
| 20 m/s | 7.5 m | 130 m (9.1 s) | 8.98 m, 351 m |

## Field (`field`)

`OceanParams::new(sea)` sets the defaults below. The default patch sizes divide the world's
43,200 km east-west wrap (ADR 0014). Keep that property when changing them.

| Cascade | Patch | Cells | Cell size | Band (wavelength) |
|---------|------:|------:|----------:|-------------------|
| 0 | 2000 m | 256² | 7.8 m | > 62.5 m |
| 1 | 270 m | 256² | 1.05 m | 8.4–62.5 m |
| 2 | 37.5 m | 256² | 0.15 m | 0.29–8.4 m |

- Each band edge sits at 8 cells per wavelength of the coarser cascade
  (`samples_per_wavelength`). The next cascade therefore starts at its 4th to 8th harmonic.
- Each wavevector `k = 2πm/L`, with `|m| < n/2` and the Nyquist row and column left out,
  is one travelling wave.
  - Its amplitude is `h₀ = σ (ξ₁ + iξ₂)`, with `σ = √(Ψ(k) Δk²)/2`.
  - So the expected variance per cell is `Ψ Δk²`.
- Time evolution: `h̃(k,t) = h₀(k) e^{−iωt} + conj(h₀(−k)) e^{iωt}`.
- Horizontal displacement: `D = λ Re Σ i k̂ h̃ e^{ik·x}`.
  - This makes crests sharper and troughs flatter (tested).
  - The Jacobian `(1+Dxx)(1+Dzz) − Dxz²` falls below 0 where the surface folds.
- `set_sea_state` keeps the random numbers of every cell.
- Limits: 1 to 8 cascades (`MAX_CASCADES`); resolutions are powers of two from 4 to 4096;
  patch sizes must strictly decrease.

### Grids for the GPU (`FieldGrids`, `CascadeGrids`)

| Array | Texel | Suggested format |
|-------|-------|------------------|
| `displacement` | `(Dx, h, Dz, ∂Dx/∂z)` | `Rgba32Float` (or `Rgba16Float` at a quality cost) |
| `derivatives` | `(∂h/∂x, ∂h/∂z, ∂Dx/∂x, ∂Dz/∂z)` | `Rgba32Float` / `Rgba16Float` |

- Arrays are row-major: cell `(ix, iz)` is at index `iz·n + ix`, with reference point
  `(ix, iz)·L/n`.
- Patches tile; sample them with `Repeat` addressing.
- The surface point is `x₀ + (Dx, h, Dz)`.
- Normal: `normalize(T_z × T_x)`, with `T_x = (1+Dxx, hx, Dxz)` and
  `T_z = (Dxz, hz, 1+Dzz)`.
- Sum the cascades in the shader. The renderer adds the hulls' own waves on top (one
  height map round the hull nearest the camera, `documentation/rendering/hulls-in-water.md`, "Hulls in
  the water"), read at the mip level of the mesh's spacing like the cascades so the same
  water draws the same from any camera distance; the simulation's queries below do not
  include them.
- Foam can come from the Jacobian.
- `CascadeGrids::sample` (bilinear) and `FieldGrids::sample_reference` read the grids on the
  CPU; `FieldGrids::displacement_reference` (and `_mix`, and the window's
  `SeaGrids::displacement_reference`) read only the displacement grids, for callers that
  need the displacement and height alone: the same values to the bit at half the cost
  (the game's effects find the surface over a point with four such reads: the hulls'
  waterline wash and the boat's piercing span, about 0.3 ms a frame for 41 hulls with the
  full sample).
- `WaveField::initial_spectrum(i)` gives `h₀` and the integer frequency steps for a future
  GPU FFT. The GPU needs only `t_frac = frac(t / loop_period)` per frame; the phase of a cell
  is `frac(steps · t_frac)` turns.

## Simulation queries (`surface`)

- `SurfaceSampler::new(&field, SamplerBudget)` keeps the strongest components. Ties are
  broken by cascade and cell, so the selection is deterministic.
- `.at(time)` rotates each component once. Then:
  - `sample(pos)` solves `x₀ + D(x₀) = pos` with 4 fixed-point steps;
  - `sample_reference(x₀)` samples at a reference point;
  - `height(pos)` returns the height only;
  - `displacement(x₀)`;
  - `texels(x₀)` returns values in the grid layout.
  - `height_slope4([x₀; 4])` returns height and slope at four points in one pass, one SIMD
    lane per point (`trig::sincos_turns4`), bit-identical to `sample_reference` per point
    (the simulation's hull stations far from the player).
  - `displacement4([x₀; 4])`: the horizontal displacement at four points in one pass.
  - `height_slope4_drawn([pos; 4], iterations)`: the height the drawn (displaced) surface
    has over four world points, the reference points found by `iterations` four-lane
    fixed-point steps (the water at a periscope, 2 steps: `simulation/sea.md` "Sea").
  - `height_slope4xg_drawn_from([[pos; 4]; G], start, iterations)`: the same for `G`
    groups in one pass per step, the steps started from `pos − start` (a guess of the
    displacement, such as the one found a moment before), and the displacement of the last
    step (the next guess); a zero `start` is to the bit `height_slope4xg_drawn` (the
    player's boat's hull stations: one step from the last sample's displacement).
  - `height_slope4_below([x₀; 4], depth, floor)`: the same for the wave motion `depth`
    metres down, each component × `exp(−max(k, floor)·depth)` (linear deep-water orbital
    decay; components decayed below `DEPTH_CUTOFF` = 1e-4 skipped); `depth` ≤ 0 is exactly
    `height_slope4` (not used by the simulation: a dived boat does not move with the
    waves).
- `SurfaceSample` holds `reference`, `displacement`, `height`, `slope`, `normal`,
  `velocity` (surface particle `(∂Dx/∂t, ∂h/∂t, ∂Dz/∂t)`) and `jacobian`.
- Accuracy:
  - **All components** (`SamplerBudget::ALL`): equals the FFT grids at the nodes to `f32`
    rounding (< 1e-4 m, tested). Between nodes it is the exact trigonometric
    interpolation.
  - **Pruned:** RMS height error is `rms_height_error() = √(dropped variance)`; the test
    matches it to within ±50 %.
  - Kept variance by component budget (default cascades, seed 1):

  | Wind | 256 | 512 | 1024 | 2048 (default) | 4096 |
  |------|-----|-----|------|----------------|------|
  | 3 m/s | 74 % | 85 % | 92 % | 97 % (RMS 4.6 % `H_s`) | 99 % |
  | 5 m/s | 72 % | 86 % | 96 % | 99 % (2.5 %) | 99.7 % |
  | 10 m/s | 70 % | 85 % | 95 % | 99 % (3.0 %) | 99.9 % |
  | 15 m/s | 77 % | 89 % | 97 % | 99 % (2.2 %) | 99.9 % |

- Bilinear grid sampling: at the band edge (8 cells per wavelength) the error is at most
  `1 − cos(π/8)` ≈ 8 % of that wave's amplitude, and much less for the waves that carry
  the energy.

## Display between evaluations

The renderer gets grids for the window's shown time every frame without an FFT per frame:
the sea worker evaluates ahead of it and the window blends the two sets around the shown
time texel by texel (`opensh_app::sea::blend_grids`; `game/rendering.md`, "Sea"). The blend is not the
field at that time (each wave's phase is linear in `ω·t`, a texel blend is not), but sets
are one evaluation or a fifth of the request lead apart, whichever is longer (about 5–20 ms
simulated at ×1): a wave of period `P` loses at most `1 − cos(π·Δt/P)` of its amplitude half
way, about 1 % for the shortest default waves (0.29 m, `P` ≈ 0.43 s) at `Δt` = 20 ms. At high compression the sets
are further apart in simulated time and the shortest ripples soften between them.

## Reproducibility

- `sincos_turns` (crate-internal) is a polynomial in turns, built from adds and multiplies
  only, and uses exact magic-constant rounding.
  - Error < 2e-7.
  - Bit-identical on any IEEE-754 machine.
- Phases are reduced in `f64` before the cast to `f32`.
- The FFT is an iterative radix-2 transform with a fixed order. Its jobs are independent,
  so `evaluate_into` is bit-identical for 1…N threads (tested).
- Platform `libm` is used only at set-up: spectrum, Box–Muller, twiddles. See ADR 0013
  (deferred `libm`).

## Timings

Release build, 16-thread desktop CPU, best of 10–30 runs. Other heavy processes were running,
so the numbers are upper bounds.

| Work | 1 thread | 16 threads |
|------|---------:|-----------:|
| `WaveField::new`, 3 × 256² | 11 ms | — |
| `evaluate_into`, 3 × 256² | 12 ms | 5 ms |
| `WaveField::new`, 3 × 512² | 50–75 ms | — |
| `evaluate_into`, 3 × 512² | 72 ms | 14 ms |
| `SurfaceSampler::new` (2048 comps) | 7–15 ms | — |
| `sample` with inversion, 2048 comps | ~50–100 µs/point | — |
| `sample_reference`, 2048 comps | ~15–30 µs/point | — |
| `sample` with inversion, 256 comps | ~13 µs/point | — |

At 1024 time compression the simulation cannot sample every hull point every tick. How
ship motion is computed at high compression is a simulation decision (ADR 0015, Deferred).

## Tests

- Run them with `cargo test -p opensh-ocean` (31 unit tests).
- FFT: compared with a naive DFT (1D and 2D) for lengths 2–256; thread counts agree bit for
  bit.
- Spectrum:
  - `ln Γ`;
  - the shape integral (PM gives 1/5);
  - spreading normalisation;
  - textbook `H_s`/`T_p` (PM at 10 and 20 m/s, JONSWAP at 100 km fetch);
  - swell height and period;
  - `∫∫Ψ dk` equals the variance.
- Field:
  - Parseval: the grid's mean `h²` equals `Σ|h̃|²`;
  - the cells reproduce the spectrum within 3 %;
  - one realisation is within 15 %;
  - `H_s` over seeds, for 3–15 m/s, is within 6 %.
- The observed sea at 3, 10 and 15 m/s: the table's `H_s` and peak wavelength, the spectrum
  and the drawn field (4 seeds, within 6 %) carrying them, higher and shorter than PM at 10
  and 15 m/s, monotone in the wind (`observed_sea_per_wind_step`).
- Direct sum equals the FFT at the nodes for `t` = 0, 13.25 s and 10⁷ s.
- Tiling in space and time; far-from-origin queries; the date-line wrap with the default
  patches.
- Bit-identical output across runs and thread counts; the seed matters.
- `set_sea_state` equals a fresh field.
- Choppy crests are compressed. Waves travel downwind, for both wind directions.
- The inversion lands within 5 mm.
- The error of a pruned sampler matches the prediction.
- A calm sea is flat; bad parameters are rejected.
- Perf group: `cargo test -p opensh-ocean --release -- --ignored --nocapture stress_ocean`
  - `stress_ocean_fft_256` and `stress_ocean_fft_512`;
  - `stress_ocean_direct_sampling`;
  - `stress_ocean_sampler_budget_table`.
- Visual check: `cargo run -p opensh-ocean --release --example ocean_png -- ../tools/local/ocean 10 30`
  - writes `height_<wind>ms.png` (grey, ±0.6 `H_s`) and `normal_<wind>ms.png` for a 512 m
    window;
  - checked by eye at 5, 10 and 15 m/s: crests run across the wind, their spacing is about
    the peak wavelength, and there are no tile seams.

Rendering of the surface: the "Ocean" section of `documentation/rendering/ocean/README.md`.
