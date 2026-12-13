# Sea

## Sea

Modules `sea` (`src/crates/opensh-sim/src/sea.rs`: sea state, wave field, data keys) and
`physics::waves` (`src/crates/opensh-sim/src/physics/waves.rs`: hull motion). Wave model:
ADR 0015, `documentation/ocean.md`. Tests: `tests/sea.rs`.

**The sea.** `SimState::sea` (`sea::Sea`) holds the sea state, the field seed and the data's
wave keys. Missions: `Sea::from_weather` = a fully developed wind sea at `U₁₀` = `WindSpeed`
blowing towards `WindHeading` (from/to Unknown, ADR 0015; taken as "towards", `x` = sin,
`z` = −cos of the compass heading); seed = `SimState::seed`. The slice scenario uses
`SLICE_WEATHER` (5 m/s towards 180°, the game's stand-in). Default (`SimState::new`): not
modelled, nothing moves with waves and sensors keep the game's sea state.
`SimState::set_sea_state` replaces it (e.g. the game's `--wind`). The field is built on
first use (about 20 ms release; `Sea::prepare` builds it up front) and shared read-only by
clones (`Arc`). The simulation queries a pruned `SurfaceSampler` of 512 components
(`SIM_SAMPLER_BUDGET`; 85–89 % of the variance at 3–15 m/s: the strongest components are the
long, high waves that move hulls).

**The renderer must build the identical field:** `WaveField::new(OceanParams::new(sea_state),
seed)` with `sea_state = state.sea.sea_state()` and `seed = state.sea.seed()` (=
`SimState::seed`), positions = mission-frame `(x, z)`, time = `Tick::seconds()` of the
snapshot's tick. With the default `OceanParams` both fields are bit-identical (ADR 0015); a
different seed, wind direction mapping or cascade set makes the hulls ride invisible waves.

**Data keys** (`sea::WaveConfig::load`, `Sim.cfg [Mech]`; `notes/content/rules/sim.md`):

| Key | Stock / OAE / GWX | Reading in OpenSH |
|-----|-------------------|-------------------|
| `Waves amplitude` | 0.5 / 0.7 / 0.5, [0,1] | Gain of the hull response: the motion is that fraction of the filtered surface motion (1 = the hull follows the filtered waves fully). Scales heave, pitch and roll, not the sea (ADR 0015). *Data; the reading is an assumption.* |
| `Waves attenuation` | 0.03 / 0.06 / 0.03, >= 0 | The smallest decay rate with depth (1/m): a dived boat's orbital motion takes each wave component × `exp(−max(k, a)·d)` (see Submerged below), so waves longer than 210 m (`k` < 0.03) decay as if they were 210 m long. A surface ship's (and an awash boat's surface share) motion × `exp(−max(a, k_p)·d)` of the reference-point depth (≈ 1 afloat). *Assumption:* the file gives no unit and the note leaves depth or speed open; 0.03 /m is the wavenumber `k = 2π/λ` of a 210 m wave, the longest waves of the strongest mission wind, whose orbital motion decays exactly as `exp(−k·d)`; a speed reading has no physical counterpart. Until 2026-12-13 it decayed the whole surface motion with the reference-point depth (0.83 at periscope depth): the owner found a dived boat moving far too much. |

**Hull response** (`HullResponse::for_ship`, per class at spawn). From the data: cfg
`Length`, `Width`, `Draft`, the mass (`obj_Hydro.mass` / surfaced displacement) and
`obj_Hydro.gc_height`, read as KG, the centre of gravity above the keel (stock submarines
hold half their draught, merchants about their draught; Likely). Public ship-theory
approximations *(guess where marked)*: block coefficient `C_b = m/(ρLBT)` (0.35..0.9),
waterplane `C_wp = (1 + 2C_b)/3`, `KB = T(5/6 − C_b/(3C_wp))` (Morrish), waterplane inertias
`C_wp²LB³/12` and `C_wp²BL³/12`, `GM = KB + BM − KG` (no `gc_height`: KG = T for ships, T/2
for submarines). Ships' GM is clamped to the type's band *(history / naval architecture,
`simulation/physics-review-ships.md`)*: merchants and other types 0.03–0.07 B (laden; no loading state
yet), escorts and destroyers (types 0–5, 12) 0.06–0.10 B, cruisers 0.05–0.09 B, carriers and
battleships 0.05–0.09 B of a waterline beam of 0.9 × the cfg beam (bulges, *guess*);
submarines ≥ 0.02 B. `HullResponse::kg` = `KB + BM − GM` (consistent with the clamp) feeds the
heel in turns and damage. Natural periods: heave `2π√((1 + 1.0)m/(ρgC_wpLB))`, pitch with a
radius of gyration 0.25 L and added inertia 1.0, roll `2π·0.4B/√(g·GM)` *(guesses: added
mass, gyradii)*; at least 1.5 s. Damping ratios 0.25 heave, 0.25 pitch, 0.08 roll *(guess)*.

| Class (stock) | Heave | Pitch | Roll | GM |
|---------------|------:|------:|-----:|---:|
| Type VIIC (67.4 × 5.3 × 4.8 m, 761 t, KG 2.4) | 5.2 s | 5.7 s | 4.4 s | 0.92 m |
| C2 cargo `KLS` (140.5 × 19.5 × 7.8 m, 14 225 t, KG 6.5) | 7.3 s | 7.2 s | 13.4 s | 1.37 m (data 1.47, band top) |

**Motion.** Three centreline stations (stern, midship, bow at −0.4 L, 0, +0.4 L) give the
surface height and slope (`SurfaceAt::sample_reference`; the horizontal displacement is
ignored, a second-order height error). Excitations: heave = `(h_a + 2h_m + h_f)/4`; pitch =
`atan((h_f − h_a)/0.8L)`; roll = `atan` of the mean downward slope to starboard at the three
stations. Each drives `ẍ + 2ζωẋ + ω²x = ω²·g·e(t)` with the gain `g = Waves amplitude ×
exp(−max(attenuation, k_p)·depth)` afloat (semi-implicit Euler at the 1/20 s tick; a dived
boat: below). The stations are sampled
at 4 Hz (`SAMPLE_TICKS` = 5, phase spread by unit id) at the position and time of the next
sample (dead reckoning 0.25 s ahead) and interpolated linearly in between, so the input is
never late. Pitch ±20° and roll ±40° at most. The long hull's stations average out waves
shorter than itself: the C2 pitches about 0.4 times as much as the VIIC.

**Submerged and awash** (`WaveSea::mode_submarine`, `waves::Ride`; 2026-12-13, the owner:
"affected by waves even when fully submerged way too much"). A floating hull follows the
surface through its waterplane; a dived boat has none and moves with the water around it:
linear deep-water waves move a particle at depth `d` by `η·e^{−kd}` per component, so the
short sea dies within metres and only the long swell reaches periscope depth. Model:
- *Waterplane share* `w(d_ref)` (`waterplane_share`): 1 up to the surfaced tolerance
  (0.5 m), linearly to 0.1 when the deck is under (reference depth 1.3 m, `DECK_HEIGHT`,
  *historical* VIIC), then to 0 when the tower top goes under (the model's tower top, stock
  VIIC 5.72 m). `TOWER_WATERPLANE` 0.1 is a *guess* (tower about 3 × 8 m).
- *Excitation* `e = w·g_s·e_surface + (1 − w)·A·e_orbital`, `g_s` the afloat gain at the
  reference depth, `A` = `Waves amplitude`. `e_orbital`: the same three stations and
  formulas on the orbital displacement at the hull's centre (`d_c` = reference depth + half
  the surfaced draught; VIIC at periscope depth 9.8 m, at 50 m on the gauge 47.8 m),
  each component × `exp(−max(k, Waves attenuation)·d_c)` (`SurfaceAt::height_slope4_below`,
  components below 1e-4 skipped). Roll takes 0.2 of the orbital slope across
  (`SUBMERGED_ROLL_SHARE`, *guess*: the pressure on a round hull acts through its axis).
- *Damping* `ζ = w·ζ_surface + (1 − w)·(0.7, 0.7, 0.5)` (`SUBMERGED_DAMPING`, *guess*: no
  resonance once the waterplane is gone); periods as afloat.
- A surfaced boat (`w` = 1) and every surface ship ride exactly as before (bit-identical).
- Not sampled when `A·(w·f(d_ref) + (1 − w)·f(d_c))·H_s` < 1 cm, `f` = `exp(−max(a, k_p)·d)`.

Stock-like VIIC (tests `submerged_motion_decays_with_depth`, seed 11, 60 s + 300 s; heave
and pitch head to sea, roll beam on; RMS heave m / pitch ° / roll °), before → after:

| Wind (`H_s`) | Surfaced | Periscope depth (12 m) | 25 m | 50 m |
|--------------|----------|------------------------|------|------|
| 5 m/s (0.56 m) | 0.036 / 0.07 / 1.24 (unchanged) | 0.004 / 0.008 / 0.15 → 0.002 / 0.004 / 0.006 | 0 → 0 | 0 → 0 |
| 10 m/s (2.25 m) | 0.154 / 0.70 / 3.12 (unchanged) | 0.090 / 0.41 / 1.82 → 0.047 / 0.17 / 0.08 | 0.035 / 0.16 / 0.72 → 0.024 / 0.08 / 0.03 | 0.006 / 0.03 / 0.12 → 0.007 / 0.02 / 0.006 |
| 15 m/s (5.05 m) | 0.489 / 1.40 / 3.05 (unchanged) | 0.385 / 1.10 / 2.40 → 0.249 / 0.52 / 0.19 | 0.254 / 0.73 / 1.59 → 0.156 / 0.29 / 0.11 | 0.115 / 0.33 / 0.72 → 0.068 / 0.11 / 0.04 |

In the heavy sea the peak waves are about 180 m long (`k_p` 0.034): their orbital motion is
still 19 % at the hull's 48 m, so the heave at 50 m keeps 14 % of the surfaced heave (7 cm
RMS); pitch keeps 8 %, roll 1 %. The periscope at periscope depth dips more often in a storm
(the boat no longer rises with the crests): 13 % of the time at 15 m/s (was 8 %).

The result is an **offset on the calm-water pose**: `Body` keeps the pose physics and damage
integrate (depth, surfaced/submerged, hit boxes, sensors read it), `PhysicsState::waves(id)`
returns the offset (`WavePose`) and the water at midship, and `Snapshot::capture` adds the
offset to `UnitView` `position.y`, `pitch` and `roll`. `PlayerView::keel_depth` stays the
calm depth. No offset while damage owns the pose (a sinking unit, a flooding ship).

Numbers (tests `motion_grows_with_wind_and_long_ships_pitch_less`, `real_sea_slice_classes`;
stock classes, stopped, head sea for pitch, beam sea for roll, seed 11, 300 s; significant
amplitude = 2 × RMS, max in brackets):

| Wind (`H_s`) | VIIC pitch | VIIC roll | C2 pitch | C2 roll |
|--------------|-----------:|----------:|---------:|--------:|
| 5 m/s (0.56 m) | 0.1° (0.2°) | 2.5° (4.2°) | 0.03° (0.05°) | 0.1° (0.2°) |
| 10 m/s (2.25 m) | 1.4° (2.3°) | 6.2° (10.8°) | 0.6° (0.9°) | 0.6° (0.9°) |
| 15 m/s (5.05 m) | 2.8° (4.1°) | 6.1° (10.7°) | 1.3° (2.0°) | 4.6° (5.6°) |

Heave (significant): VIIC 0.07 / 0.31 / 0.98 m, C2 0.03 / 0.36 / 0.68 m. The VIIC's roll
saturates above 10 m/s: in a fully developed sea the wave slope at a period well below the
peak (its 4.4 s roll period) no longer grows with the wind; the C2's 13.4 s roll meets the
15 m/s peak (11.2 s). The pruned sampler adds to that (with 2048 components the VIIC rolls
6.4° / 6.8°).

**Speed loss in waves** (surface ships and surfaced boats; statistical, every unit and tick,
no point queries): the engines' maximum speed × `1 − 0.9·f·H_s²/L` (at most 60 % loss), `f` =
1 head to sea, 0.55 abeam, 0.1 running before it *(guess: added resistance grows with the
wave height squared and falls with the length)*. Stock C2 at flank in 15 m/s: 0.84 of flank
head to sea, 0.91 abeam, 0.98 before the sea; the VIIC loses about a third head to sea.

**Sensors** (`sensors.rs`; with a modelled sea only):
- Sea state for the visual waves term = the WMO (Douglas) code of `H_s` (interpolated:
  5 m/s 2.1, 10 m/s 3.8, 15 m/s 5.5), replacing the game's `SensorEnvironment::sea_state`.
- Periscope: blind while the water at midship covers the head (`periscope_dipped`); the head
  stands at the model's head above the reference point (housed head + extension × travel,
  "Periscopes" Head; the fallback guess only for a class without a model) and moves with
  the boat's depth and heave. A VIIC at periscope depth heading into the sea is under water 0 % of the
  time at 5 and 10 m/s, 8 % at 15 m/s (test `periscope_dips_in_a_high_sea`).
- Broaching: a boat below the surface is seen while its tower top (the model's height above
  the calm reference point, `SubmarineParams::tower_height`, plus heave) is above the local water (`tower_exposure`); the
  silhouette height is the exposed part (at most 2.5 m).
- Crests hide low targets: range × `1 − k·0.6·min(1, H_s/(2·visible height))` (`k` = the
  visual waves factor, `wave_masking`; *guess* 0.6). At 15 m/s: a surfaced boat (2.5 m) × 0.52,
  a merchant (9 m) × 0.87.
- Hydrophone noise from the sea state: later (`[Hydrophone] Waves factor`).

**Cost and degradation policy.** Per sampled unit and tick 4.8 µs (release, 50 units
around the player at 15 m/s, `stress_sea_50_units`; 3 point queries of 512 components every
5 ticks plus the shared rotation of the components each tick; measured before the
four-lane query, which cuts the hull sampling by about 4×, see "Performance"); a unit not
sampled costs nothing measurable. The simulation never reads the time compression (ADR 0010), so the
policy depends on the state only:
- Sampled: the player's boat, and every unit within 15 km of it (`DETAIL_RANGE`; all units
  when there is no player). Beyond, the motion dies out with the hull damping (cosmetic,
  out of sight).
- Not sampled: boats deep enough that the estimate above × `H_s` < 1 cm (about 110 m at
  5 m/s, 185 m at 15 m/s), calm or unmodelled seas, torpedoes. A boat below the surfaced
  tolerance costs a second, decayed station query per sample (components decayed below
  1e-4 skipped, so it is cheaper the deeper).
- At ×1024 (20 480 ticks/s) the player alone costs about 0.1 s of CPU per wall second. 50
  units within 15 km cost about 5 s/s on top of the rest of the tick (sensors alone are
  2–4 s/s then): the effective compression drops, as ADR 0010 asks (budget, not
  breakage). Ships near the player are contacts, which drop the compression to ×8 anyway
  (Attention).

**To measure black-box in the original:** roll and pitch of the boat and of a large
merchant at wind 5, 10 and 15 m/s, head and beam seas (amplitude and period); whether
`Waves amplitude` changes them; boat motion at periscope depth and at 50 m (decay with
depth); periscope dipping and tower broaching at periscope depth in a storm; speed made
good head to sea in a storm; whether sea state shortens sighting ranges of a surfaced boat.

**Open:** the sim sampler's pruning keeps the strongest components, not the ones a hull
responds to (a response-weighted selection or a cheaper multi-point query belongs in
`opensh-ocean`); swell and the wind's from/to; roll damping that grows with amplitude
(bilge keels); deck wetness; hydrophone and radar waves factors; the dived boat's motion is the
orbital displacement through the afloat response filter (no forces: added mass, the
planes and depth keeping are not modelled); the depth gauge reads the calm keel depth, so
it does not swing in a seaway (the original's swings 4–6 m surfaced, `notes/observed/handling/orders.md`).
