# Sea

## Sea

Modules `sea` (`src/crates/opensh-sim/src/sea.rs`: sea state, wave field, data keys) and
`physics::waves` (`src/crates/opensh-sim/src/physics/waves.rs`: hull motion). Wave model:
`documentation/ocean.md`. Tests: `tests/it/sea.rs`; real data, measured against the
drawn sea: `tests/it/real_sea.rs` (`real_sea_slow_heavy_motion`).

**The sea.** `SimState::sea` (`sea::Sea`) holds the sea state, the field seed and the data's
wave keys. Missions: `Sea::from_weather` = the mission wind sea (`SeaState::observed`: a
young, steep sea, `H_s` 0.45 / 3.0 / 5.0 m and peak wavelength 18 / 65 / 95 m at
3 / 10 / 15 m/s; `documentation/ocean.md` "Spectrum") at `U₁₀` = `WindSpeed`
coming from `WindHeading` (*data*: the German weather report, string 4128; the sea runs
along `x` = −sin, `z` = cos of the compass heading); seed = `SimState::seed`. The slice scenario uses
`SLICE_WEATHER` (5 m/s from 0°, the game's stand-in). Default (`SimState::new`): not
modelled, nothing moves with waves and sensors keep the game's sea state.
`SimState::set_sea_state` replaces it (e.g. the game's `--wind`). The field is built on
first use (about 20 ms release; `Sea::prepare` builds it up front) and shared read-only by
clones (`Arc`). The simulation queries two pruned `SurfaceSampler`s of the same field: a
cheap one of 512 components (`SIM_SAMPLER_BUDGET`; 84–89 % of the variance at 10–15 m/s)
for every hull but the player's boat, and a detailed one of 2048 (`DETAIL_SAMPLER_BUDGET`,
97–99 %) for the boat itself (every hull when there is no player). The cheap one's dropped
variance is not only short waves: its heave excitation differs from the drawn sea's by a
third of the signal (VIIC, 15 m/s: 0.28 m RMS against 0.79 m), so a hull close to the
player may ride waves a little unlike the ones drawn around it. That is the price of the
tick: the other hulls on the detailed sea were 55–60 % of a convoy tick (`simulation/performance.md`).

**The renderer must build the identical field:** `WaveField::new(OceanParams::new(sea_state),
seed)` with `sea_state = state.sea.sea_state()` and `seed = state.sea.seed()` (=
`SimState::seed`), positions = mission-frame `(x, z)`, time = `Tick::seconds()` of the
snapshot's tick. With the default `OceanParams` both fields are bit-identical; a
different seed, wind direction mapping or cascade set makes the hulls ride invisible waves.

**Data keys** (`sea::WaveConfig::load`, `Sim.cfg [Mech]`):

| Key | Stock / OAE / GWX | Reading in OpenSH |
|-----|-------------------|-------------------|
| `Waves amplitude` | 0.5 / 0.7 / 0.5, [0,1] | The share of the drawn sea's heights and slopes the hulls meet (*data*; `waves::Ride::amplitude`): their heave, pitch and roll, and the water their sections and screws are judged against (`WaveView::hull_surface`, `WaveView::slope`). The drawn sea is not scaled, nor the water the periscopes, snorkel and tower meet (`WaveView::surface`), so a hull heaves less than the water drawn round her. The waves' vertical speed in the flow is not part of the model. It plays no part in the sensors, the lookouts' torpedo sighting or the prematures: they take the sea figure in metres (*rule*; "Sensors" below). |
| `Waves attenuation` | 0.03 / 0.06 / 0.03, >= 0 | The fade of the waves a hull meets with her reference point's depth `d` (m): × `1 / (1 + 1.85·(a·d)²)` (`waves::depth_fade`, `WaveConfig::depth_factor`; the 1.85 *reference*), gentler than an exponential near the surface: 1 afloat; with the deck under at 5 m 0.96 in stock and GWX, 0.86 in OAE. |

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
mass, gyradii)*; at least 1.5 s. Damping ratios 0.25 heave, 0.25 pitch, 0.08 roll *(guess)*;
the roll's grows with the roll's amplitude now, `+ 0.5·√(φ² + (φ̇/ω)²)` per radian
(`ROLL_DAMPING_GROWTH`, *guess*: bilge and casing eddies, the quadratic roll damping as an
equivalent linear ratio; 20° of roll is damped about three times as much as a small roll),
which keeps a short-period hull off wild resonant rolls.

| Class (stock) | Heave | Pitch | Roll | GM |
|---------------|------:|------:|-----:|---:|
| Type VIIC (67.4 × 5.3 × 4.8 m, 761 t, KG 2.4) | 5.2 s | 5.7 s | 4.4 s | 0.92 m |
| C2 cargo `KLS` (140.5 × 19.5 × 7.8 m, 14 225 t, KG 6.5) | 7.3 s | 7.2 s | 13.4 s | 1.37 m (data 1.47, band top) |

**Motion.** Three centreline stations (stern, midship, bow at −0.4 L, 0, +0.4 L) give the
surface height and slope. Near the player (the detailed sampler) they are the heights the
renderer draws over those points: the drawn surface is displaced sideways (choppy waves), so
the reference points under the stations are found by fixed-point steps of
`x₀ = x − D(x₀)` (`SurfaceAt::height_slope4xg_drawn_from`; without them the heave
excitation is off by 0.10 m RMS at 15 m/s): one step (`WARM_ITERATIONS`) from the
displacement the last sample found at the same stations (`WaveRow::warm_start`, saved with
the row), two (`DRAWN_ITERATIONS`) from the stations themselves when there is no such
sample (the first, or after a pause). One warm step lands closer to the drawn height than
two cold ones (a station at 10 m/s in a 15 m/s wind: 0.8 against 1.2 mm RMS,
`warm_one_step_beats_cold_two_steps_along_a_track`). The other hulls sample the cheap
query at the reference points themselves. Excitations: heave = `(h_a + 2h_m + h_f)/4`; pitch =
`atan((h_f − h_a)/0.8L)`; roll = `atan` of the mean downward slope to starboard at the three
stations, each from the drawn heights and slopes × `Waves amplitude` (`A`, *data*; stock and
GWX ½, OAE 0.7). Each drives `ẍ + 2ζωẋ + ω²x = ω²·g·e(t)` with the gain `g` = the depth fade
of `Waves attenuation`, 1 afloat: the hull meets `A` of the drawn sea, her heave exactly `A`
times the full sea's and her pitch very nearly (semi-implicit Euler at the 1/20 s tick; a
boat going under: below; tests `a_hull_in_a_sea_of_half_amplitude_heaves_half_as_much`,
`waves_amplitude_scales_the_hull_motion`). The stations are
sampled
at 4 Hz (`SAMPLE_TICKS` = 5, phase spread by unit id) at the position and time of the next
sample (dead reckoning 0.25 s ahead; farther hulls less often, below) and interpolated
linearly in between, so the input is
never late. A tick's samples are taken after the hulls have moved, from one evaluation of
each surface, the stations of several hulls through the components together, eight SIMD
lanes to a pass (`physics::sample_waves`, `waves::sample_stations`,
`SurfaceAt::height_slope4xg_drawn`): each lane is to the bit a sample of its hull alone,
and a pass costs far less than the three or four four-lane passes it replaces. On the
worker pool the samples were slower on a loaded machine (a stalled helper holds the tick),
so they stay on the tick's thread. Pitch ±20° and roll ±40° at most. The long hull's stations average out waves
shorter than itself: the C2 pitches about 0.4 times as much as the VIIC.

**Submerged and awash** (`WaveSea::mode_submarine`, `waves::Ride`:
the wave motion matters on the surface, submerged the boat is not affected by the waves).
A floating hull follows the surface through its waterplane; a dived boat has none and does
not move with the waves at all: no heave, pitch or roll at periscope depth or deeper, so no
bobbing of the hull, the periscope head or the depth gauge.
- *Waterplane share* `w(d_ref)` (`waterplane_share`): 1 up to the surfaced tolerance
  (0.5 m), linearly to 0.1 when the deck is under (reference depth 1.3 m, `DECK_HEIGHT`,
  *historical* VIIC), then to 0 when the tower top goes under (the model's tower top, stock
  VIIC 5.72 m). `TOWER_WATERPLANE` 0.1 is a *guess* (tower about 3 × 8 m).
- *Excitation* `e = w·g·e_surface` (`e_surface` from `A` × the drawn sea): a boat diving or
  surfacing rides the waves less and less as she goes under.
- *Damping* `ζ = w·ζ_surface + (1 − w)·(0.7, 0.7, 0.5)` (`SUBMERGED_DAMPING`, *guess*): the
  motion left from the surface dies out without overshoot as she goes under.
- *The water over a dived boat* is still sampled while her masts can meet it: down to the
  reference depth `max(periscope depth − draught, tower) + 6 m + H_s` (`sensing_depth`,
  `SENSE_REACH` *guess*; VIIC at 15 m/s: 18.5 m, keel 23 m). The periscopes, snorkel and
  tower read it (Sensors below); the hull does not.
- A surfaced boat (`w` = 1) and every surface ship ride as afloat.

The sea's mean suction near the surface (`simulation/depth/trim-snorkel-and-crash-dive.md`, Sea) still pulls a dived
boat up: a slow force on her depth keeping, not wave motion. In the game's strongest wind
(15 m/s) the trim tanks hold her at periscope depth; at 20 m/s (beyond the missions' 15)
a VIIC at Ahead Slow cannot hold 11–13 m and comes up awash.

The result is an **offset on the calm-water pose**: `Body` keeps the pose physics and damage
integrate (depth, surfaced/submerged, hit boxes, sensors read it), `PhysicsState::waves(id)`
returns the offset (`WavePose`) and the water at midship, and `Snapshot::capture` adds the
offset to `UnitView` `position.y`, `pitch` and `roll`. `PlayerView::keel_depth` stays the
calm depth. A ship rides the sea on her buoyant body's pose while she floats, flooding or
lost; once her deck amidships is under the calm sea the motion dies out of her with its own
damping (`damage-ships.md`, Buoyant body). No offset on a lost boat (her founder motion owns
her pose).

Numbers, stock classes from the data, stopped, head sea, bow-quartering sea (45° off the
bow) and beam sea, seed 11, 240 s after 60 s, the mission sea, the hull meeting the drawn sea
whole (`Waves amplitude` 1; `real_sea_slow_heavy_motion`; RMS / peak; heave m, pitch and
roll °). At a set's amplitude the heave is that share of these, the pitch very nearly, the
roll a little more than that share (its damping grows with the roll):

| Wind (`H_s`, `T_p`) | Unit | Heave | Pitch | Roll |
|---|---|---|---|---|
| 10 m/s (3.0 m, 6.5 s) | VIIC head | 0.38/1.25 | 1.69/6.0 | 3.6/9.4 |
| | VIIC beam | 1.07/3.99 | 1.93/4.9 | 7.5/24.2 |
| | C2 (`KLS`) beam | 0.64/1.69 | 0.64/2.0 | 0.8/2.2 |
| 15 m/s (5.0 m, 7.8 s; the storm) | VIIC head | 0.93/2.84 | 3.13/9.5 | 5.3/14.3 |
| | VIIC bow-quarter | 1.29/3.61 | 2.71/7.9 | 7.6/19.9 |
| | VIIC beam | 1.45/4.84 | 2.46/6.7 | 7.7/26.2 |
| | Flower corvette beam | 1.36/4.60 | 2.40/6.6 | 4.0/10.6 |
| | Clemson destroyer beam | 1.13/3.15 | 1.75/5.6 | 6.6/16.9 |
| | C2 head / beam | 0.76/2.49 / 1.42/4.03 | 1.25/3.5 | beam 1.6/3.7 |
| | King George V beam | 1.43/4.55 | 1.03/3.0 | 1.0/2.8 |
| 20 m/s (7.5 m, 9.1 s; beyond the missions) | VIIC head | 1.79/5.50 | 4.83/13.8 | 6.5/16.2 |
| | VIIC beam | 2.21/5.99 | 3.50/9.7 | 8.2/24.8 |

At periscope depth (11, 12, 13 m) and deeper up to 15 m/s: no wave motion (exactly 0); at
20 m/s a VIIC at Ahead Slow comes up awash (below) and moves a little (0.1 m heave RMS).

Against the drawn sea (the full field, nearly every component, at the displaced points),
15 m/s, VIIC: the drawn water at midship the simulation uses is off by 0.17 m RMS (0.10 m at
10 m/s); the drawn wave RMS at the hull is 1.0–1.3 m. At `Waves amplitude` 1 the heave of
the hull is about 0.8 of the wave's head to sea, its pitch 3.1° RMS (peaks 9–10°), its roll 7.7° RMS beam on (peaks
about 26°). The mission sea's waves (65–95 m at 10–15 m/s) are about the VIIC's length, so
she pitches and rolls more than in a fully developed sea of the same wind (200 m waves at
15 m/s) and the sea comes over her deck more often. Green water (at `Waves amplitude` 1;
at a set's smaller amplitude the hull heaves less against the whole drawn water, so more
often): the drawn water stands over the fore deck (1.3 m above the waterline at 0.45 L) 30 % of the time head to sea at 15 m/s,
19 % at 10 m/s; over the C2's and the battleship's fore deck
mark 28–34 % (their decks stand higher than this mark; the figure only compares the hulls).
At 10 m/s the waves' period (6.5 s) is near the VIIC's heave and pitch periods (5.2, 5.7 s):
she rides the crests and now and then shows her keel. Synthetic classes in a fully developed
sea (`motion_grows_with_wind_and_long_ships_pitch_less`) show the same trends.

**No speed loss in waves**: no rule slows a ship or a boat in waves; only the hull's own forces and a screw out of the water
cost way. A submarine's six sections each meet the resistance ahead by their own keel depth
under the local water the hull meets (`A` × the drawn sea at the section's place along the
hull, against the hull's heave and pitch there; the size a *guess*,
`step::sections_in_waves`), so a section buried in a crest meets up to the submerged
value and a pitching hull meets more on average; her screws are judged against the same
water (`step::screw_immersion`). The waves' vertical speed in the flow is not part of the
model. A VIIC at flank in the 11.2 m/s head sea (stock's `A` ½) holds 15.8-16.4 kn, mean
16.1 (target 14-16, mean 15.1; test `observed_flank_acceleration_surfaced`). A stock C2 at flank in 15 m/s makes her full
flank at any heading to the sea (test `no_rule_slows_a_ship_in_waves`).

**Sea by position** (`weather::local_sea`, `opensh_core::sea_scale`): the weather has no
fronts (`simulation/sensors-light-weather.md`, "Weather", Position), so the scene's one wave
field, the sea of the wind at the player's boat, is the sea everywhere: the height scale is 1,
`Row::sea_scale` stays 1, the snapshot carries a uniform lattice block, and the sensors read the
field's sea state. The machinery below (scaled field, wave-length levels, lattice) stays for a
sea that varies by place; where it did, the sea there was that field scaled in
height by the ratio of the two winds' significant heights on the mission sea's curve
(`opensh_ocean::observed_hs`, at most 3, `MAX_SCALE` *guess*). The waves grow longer with
it too (a developed sea's height and length both go with the wind squared): the field is
drawn and ridden at the wave-length levels 2^(k/4), ¼× to 4×, the two round the scale
cross-faded with the r.m.s. height kept (`sea_scale::length_levels`, the contract in
`rendering/ocean/water-look.md`, "Sea by position"); the direction is the field's (*our
simplification*: no second field; the fronts move the wind by at most ±3 m/s). The ratio is exact at the corners of a world lattice of 5 km cells and blended
bilinearly between them; each simulated second it is reviewed for every hull
(`Row::sea_scale`, saved; aircraft too, for the sea under them), which then rides the field at
its levels (its stations sampled at world / length, heights × amplitude, slopes × amplitude /
length; a hull in a cross-fade samples both levels, `waves::Stations::second`; test
`waves::level_tests`), loses speed in waves of `H_s` × it, senses the water with it, and whose
sensors read the sea state of `H_s` × it (`local_sea::unit_sea_state`; "Sensors" below). The snapshot carries the 12 × 12 corners
round the player's boat (`Snapshot::sea_scale`, ±27 km), which the renderer draws with
(`rendering/ocean/water-look.md`, "Sea by position"), so a ship rides the water drawn round it. One sea
everywhere (scale 1): no dynamic weather, fixed or held weather, a calm field.
`significant_height_at` gives the sea's height anywhere. Cost (release): 0.3 µs per hull per
simulated second (4 lattice corners), 7 µs per snapshot (144 corners). The sensors read the hulls'
reviewed scales, not the fronts: the 321-unit sensors tick (stock convoy copies, patrol fronts)
is unchanged by it, 316–358 µs median against 334–360 µs reading one sea.

**Heavy weather** (`physics::heavy_weather`).
Stock and OAE: no rule slows a ship or a boat in wind or waves; a convoy in a gale keeps its
ordered speed, and only the hull's own motion in the waves and a screw out of the water cost
way. GWX only (`Tuning::wind_cuts_orders`, profile `[WEATHER] WindCutsOrders`; fixed in the
pack's patch, no data key): the ordered speed of every computer-controlled ship and boat is
cut by the wind where she is, to 0.85 of the order from 10 m/s and to 0.70 from 14 m/s (the
wind in whole metres a second: 13.9 counts as 13), for orders ahead between 1.5 and 40 m/s.
It cuts the order (a speed order, or the telegraph step's speed), so the screws turn for the
lower speed and she settles there, at any heading and whatever her length; the order itself
stands. Reviewed each simulated second (`Row::storm_cap`, the share kept). The player's boat
is spared. A convoy's speed of advance is cut the same way, so its ships keep station
("Convoys", Guide). A C2 at flank in a 17 m/s gale: stock 1.00 of flank, GWX 0.70. Tests
`only_gwx_cuts_a_ships_order_in_the_wind`, `real_sea_storm_slowing` (GWX's cut on stock
ships), `stress_convoy_keeps_station_in_a_gale_under_gwx_wind_cut`, `heavy_weather::tests`.

**Sensors** (`sensors.rs`; with a modelled sea only):
- Sea state for the sensors' sea terms = the WMO (Douglas) code of `H_s` (interpolated:
  5 m/s 2.8, 10 m/s 4.3, 15 m/s 5.5), replacing the game's `SensorEnvironment::sea_state`,
  read where each unit is (the field's `H_s` × the hull's sea scale): the observer's for the
  waves terms of the detection rule (eyes, hydrophone, sonar, radar) and radar swamping;
  the target's for a periscope's feather. Crests hide nothing beyond the rule's waves term.
- The sea figure: the sea's mean rise or fall in metres, `H_s` / 4 × √(2/π) of that sea
  state (`sensors::detect::wave_figure`; the sea state maps back to `H_s` exactly,
  `detect::significant_height_of`): about 0.6 m at 10 m/s and 1.0 m at 15 m/s. One figure
  for the enemy's waves terms, the crew's wave height, the lookouts' torpedo-track
  sighting and the magnetic prematures (*rule*).
  The crew's rough sea (`ROUGH_SEA_STATE` 4, `H_s` 2.5 m: guns unmanned without the class
  data, `BadWeather` fatigue) starts at about 8.7 m/s.
- Periscope: blind while washed: the drawn water at midship comes within 0.25 `H_s` of the
  head, and 1 s after (`simulation/sensors-periscopes-acoustic.md`, Periscopes, Own view); the head stands at
  the model's head above the reference point (housed head + extension × travel,
  "Periscopes" Head; the fallback guess only for a class without a model) and moves with
  the boat's depth only (a dived hull does not heave). Stock VIIC at 12 m on the gauge,
  scope fully up: washed 0.6 % of the time at 10 m/s, 13 % at 15 m/s (13 m: 9.5 % and 45 %).
  The fallback head (1 m above calm water) is under water 0 / 0.5 / 17 % of the time at
  5 / 10 / 15 m/s (test `periscope_dips_in_a_high_sea`).
- Broaching: a boat below the surface is seen while its tower top (the model's height above
  the calm reference point, `SubmarineParams::tower_height`, plus heave) is above the local water (`tower_exposure`); the
  silhouette height is the exposed part (at most 2.5 m).
- The hydrophone's and the sonar's waves terms from the listener's sea state
  (`simulation/sensors-periscopes-acoustic.md`, "Acoustic sensors").

**Cost and degradation policy.** Per sampled unit and tick, release, 50 units round the
player at 15 m/s (`stress_sea_50_units`, a busy machine, so rough): about 2 µs with the
cheap sampler (four-lane query of 512 components every 5 ticks plus the shared rotation of
the components each tick) and about 9 µs with the detailed one (2048 components, two
four-lane displacement passes and the height pass; one displacement pass from a warm start); a unit not sampled costs nothing
measurable. The simulation never reads the time compression, so the policy
depends on the state only:
- Sampled: the player's boat and every unit in its sight: within 15 km of it
  (`DETAIL_RANGE`) and within 1.25 × the sea-level visibility at the boat (`SIGHT_MARGIN`,
  `weather::visibility_at`; all units when there is no player); the detailed sea for the
  boat only (all units when there is no player). Out of sight the motion dies out with the
  hull damping. The farther hulls are sampled less often (`waves::RATES`, by the distance
  from the boat): every 5 ticks (4 Hz) to 1.5 km, every 20 ticks (1 s) to 6 km, every 30
  ticks (1.5 s) beyond, each for the time of its next sample and interpolated in between as
  at 4 Hz. Their motion comes out a little smaller, the interpolation cutting the crests:
  a C2 lying in a 12 m/s sea heaves, pitches and rolls 4–5 % less sampled every second
  and 9–12 % less every 1.5 s (`far_hulls_are_sampled_less_often_and_ride_alike`). The
  slower rates sample only on every fifth tick (spread by unit id), so their surfaces are
  evaluated on those ticks alone. A ship's wave motion is drawn only; a boat's also moves
  her screws and snorkel head and shows her tower (`simulation/sensors.md`), so a far AI
  boat's are a little coarser too.
- Not sampled: ships out of play (`simulation/detail-levels.md`, "Detail levels": they run
  kinematically or ride a convoy's group, with no wave motion at all); dived boats below
  `sensing_depth` (their hulls do not move with the waves and their masts cannot reach
  them), hulls whose gain × `A` × `H_s` < 1 cm, calm or unmodelled seas, torpedoes. A dived boat above `sensing_depth` costs the same station query (only
  the midship water is used).
- At ×1024 (20 480 ticks/s) the player alone costs about 0.2 s of CPU per wall second. 50
  units within 15 km cost about 2–5 s/s on top of the rest of the tick, 50 within 3 km
  about 10 s/s (sensors alone are 2–4 s/s then): the effective compression drops (budget, not breakage). Ships near the player are contacts, which drop the
  compression to ×8 anyway (Attention).

**To check:** roll and pitch of the boat and of a large
merchant at wind 5, 10 and 15 m/s, head and beam seas (amplitude and period); boat motion
at periscope depth and at 50 m (decay with depth); periscope dipping and tower broaching at periscope depth in a storm; speed made
good head to sea in a storm; whether sea state shortens sighting ranges of a surfaced boat.

**Open:** the cheap sampler's pruning keeps the strongest components, not the ones a hull
responds to (a response-weighted selection belongs in `opensh-ocean`); swell and the wind's
from/to; deck wetness as a game effect (the drawn water over the fore deck is there, nothing
reads it); hydrophone and radar waves factors; the depth gauge reads the calm keel depth, so
it does not swing in a seaway (target swings 4–6 m surfaced); the drawn hull heaves `A` of
the drawn water near her (the renderer draws the sea whole), so crests rise over her deck
and troughs bare more of her than the water she meets.
