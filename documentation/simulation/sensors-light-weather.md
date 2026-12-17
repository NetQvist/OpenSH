# Sensors: daylight, visibility and weather

Part of [sensors.md](sensors.md): how light, haze, fog and the weather set the visual range.

## Daylight

Module `sensors::daylight` (`src/crates/opensh-sim/src/sensors/daylight.rs`). The simulation
computes the light itself: `SensorState::sky` holds a `SkyClock { start (Julian Day UT),
origin (mission frame), cloud_cover }`, set by the mission loader (`mission::sky_clock` in
`build_scenario`, so missions and campaign patrols, and in the slice scenarios) from the
mission's start time (in UTC, converted from a mission file's zone time as for the sky, `simulation/missions.md`), the frame's origin and the `Clouds` /
`Precip` levels. `daylight::update` runs first in every tick (before the AI, whose escorts
read the night) and, every 10 simulated seconds (counted from the tick, so deterministic),
sets `environment.daylight` from the sun and moon at the player's position (else the
origin): `opensh_core::astro::sky_state`, the call the renderer's sky makes (`opensh::sky`),
so picture and sensors share one sun. Every consumer reads that daylight: the visual range's
light term, `night_visibility` (the patch settings file), the hull silhouette floor, periscope heads,
torpedo wakes, burning ships' and star shells' light, the escorts' night tactics. Headless
and window runs agree by construction (both step the same state with `step`). Without a
clock (`sky = None`: hand-built states, tests) the daylight stays as set.

| Step | Rule |
|------|------|
| Sun | Horizontal illuminance on a clear day by the geometric sun elevation, log-linear between points *(approximate public figures)*: −18° 10⁻⁴ lux (nothing beyond the starlight), −12° 0.01, −6° 3, −0.8° (sunset) 400, 5° 6300, 10° 16 000, 20° 40 000, 30° 71 000, 60° 100 000, 90° 112 000 lux. |
| Moon | 0.25 lux at the zenith for a full moon *(public figure)* × the phase's brightness (magnitude 0.026 ψ + 4·10⁻⁹ ψ⁴ for the phase angle ψ°, a standard fit: a quarter moon about 0.09 of the full) × sin(elevation); nothing below the horizon. |
| Sky | Starlight and airglow 0.001 lux *(public figure)*. |
| Clouds | Cover from `Clouds` 0/1/2 = 0, 0.5, 1 and at least 0.85 with `Precip` (the renderer's reading); the deck passes 0.2 of the light *(guess)*: light × (1 − cover × 0.8). The cover follows the changing weather ("Weather"). |
| Daylight | (log₁₀ lux + 4) / 7, clamped to 0..1: 0.0001 lux (an overcast moonless night) = 0, 1000 lux (a dull day) = 1 *(guesses)*. Day under any sky 1; sunset 0.94; end of civil twilight 0.64; end of nautical twilight 0.29; clear moonless night 0.14, overcast 0.04; high full moon 0.48. |
| Light by place | `sensors::daylight::place`: at each light update the sun, moon and cloud cover are worked out for the centre of every 5 km world cell (`LIGHT_CELL_M`, *our choice*: the sun moves about 0.05° across it, as in one update) that holds a live unit, the cover the weather's there where it varies by position ("Weather", Position), else the sky's; a cell no unit held at the update is worked out when asked (`place::sky_at`). The visual pass lights each target by its cell's daylight (the data set's moonlight applied as to the environment's); the environment's own daylight (the player's place) stays what the escorts' night tactics, periscope heads, wakes and the night fog factors read. Not saved: rebuilt from the clock, which is. The cells are saved with the sky clock: they are where the units were at the update's first tick and the culling bound reads them every tick, so a resumed game keeps the same light until the next update. |
| Backlight | A hull above the water (a ship, a surfaced boat) is seen by the brighter of its own light and the background behind it on the line of sight (`PlaceSky::backlight_lux`, read as daylight; *ours*, `open-values.md`): the twilight glow over the set or rising sun, the sun's clear-sky light at its depression × 20 (`TWILIGHT_GLOW`) × cos²(bearing − sun azimuth) (towards the sun only), dimmed by the deck as the light is; and the moon's glitter path on the sea, the moon's zenith light at its phase × 10 (`GLITTER_GAIN`) × exp(−(θ / 2σ)²), θ the angle between the line of sight and the moon's mirror image, σ² = 0.003 + 0.00512 × wind at the target (Cox & Munk's slopes, as the drawn glitter), none under a full deck (× (1 − cover)). The background's range is not held to the night outline's 3 km. 50 N 20 W on 1 June 1941 with the sun 8° down (daylight 0.52): a merchant 6.5 km off towards the afterglow is sighted in 42 s, on the opposite bearing not at all (`a_ship_against_the_twilight_glow_is_seen_farther`). A high moon puts its glitter under the observer, not behind a far hull. Culling bounds take the brightest background of any cell (`Shown::with_bounds`, `reach::brightest`). |

Tests: `sensors::daylight::place` unit tests (the glow towards the set sun, the glitter
path under the moon widening with the wind, places 300 km apart at dusk),
`sensors::daylight` unit tests (dawn through the twilights, moon, clouds, the clock),
`tests/it/mission.rs` (a night mission is dark without setting), `opensh` `sky.rs` (the sim's
sun is the drawn sun; dusk) and `tests/it/sim_slice.rs` (a night start in the headless loop).

## Visibility

`SensorEnvironment::visibility` (m) is the sea-level visibility of the weather now:
`opensh_core::visibility` (Koschmieder: the distance at which a dark object keeps 2 % of
its contrast), the one mapping the renderer draws its fog with
(`opensh_render::Weather::effective_visibility_m` delegates to it). The fog level's
visibility (`Fog` 0..3 = 20, 12, 10, 2.1 km: level 0 a guess, level 1 observed in the
original, levels 2 and 3 from the data's sea fog ends; `rendering/weather.md`), rain or snow by `Precip` (heavy
rain 1.5 km, heavy snow 0.5 km *(guesses)*; snow in the Arctic sea type outside June to
September; its extinction grows from none to the table's over the first fifth of the
intensity, `visibility::PRECIP_FADE_IN`, *our choice*, so a trace of rain from the
weather's anomalies is no rain haze) and wind spray (from 11 m/s, full at 25 m/s: 2.5 km *(guesses)*) add as
extinctions. The mission loader sets it (`mission::weather_visibility`, the header's
`SeaType` and month); the game sets the renderer's own number (`opensh::sky::
sensor_visibility`: the sea region at the origin, the wind after `--wind`) in the headless
and window paths alike, and hands it to the watch officer's log (`EventLog::set_visibility`;
far convoys as smoke below 10 km), which feeds the mods' HUD visibility report
(`HudModel::visibility`, `Fog_*` levels, `opensh_ui::hud::fog_level`). While the weather
changes, the weather step rewrites it from the conditions (the region's snow rule kept) and
the log takes the snapshot's `WeatherView::visibility_m` (`EventLog::observe`); deterministic
either way. The fog term of
the range ("Sensors", Range) caps every observer by it, weighted by the data's fog
weight (`Sim.cfg [Visual] Fog factor` × `Sensors.cfg` `Visual fog factor`, read as written and
clamped to 0..1 only where it is a blend weight: stock 1.0 and GWX 1.25 × 1.1 give a full cap,
OAE's 0.8 × 1.0 a partial one that lets some range through the fog): lookouts, AI ships and aircraft, periscopes
both ways. Heavy fog (2.1 km) means a ship is sighted at 1 km and not at 3 km
(`tests/mission.rs::heavy_fog_limits_sighting_to_the_fog_range`).

**Fog patches** (`opensh_core::fog_patches`, one function for the lookouts and the drawn fog,
`rendering/weather.md`; *ours*, `open-values.md`): fog lies in banks. Over the fronts'
fog ("Weather", Position) the fog visibility at a place is divided by 3^(p × patchiness):
p −1 (thin) .. 1 (thick) is value noise on a 6 km world lattice plus a 2.3 km octave at
0.35 (hashes of the scenario's seed), drifting with the fronts and anchored to 0 at the
player's start (a scenario starts in exactly its fog); patchiness is 0 in the clear day's
haze (20 km) and above, 1 from fog level 1 (12 km) down, log-linear between. Kept between
the thickest fog level and clear air. Every dynamic weather has them, fixed missions
included (`DynamicWeather::varies_by_position`), except held weather (the debug panel).
The patches drift over a boat that lies still, so the visibility here changes too; the
snapshot hands them to the picture (`WeatherView::fog_patches`, as patchy as the fronts'
fog at the player). Test `weather::tests::fog_lies_in_patches_that_start_at_the_mission_fog_and_drift`.

## Weather

Module `weather` (`src/crates/opensh-sim/src/weather.rs`), state `SimState::weather`
(`Option<DynamicWeather>`, `None` = the old fixed environment), first in the step
(`weather::update`). Two layers: the **levels** (the mission editor's `Fog` 0..3, `Clouds`
0..2, `Precip` 0..2, wind m/s and heading) are re-drawn every weather interval, and the
**conditions** (fog visibility, cloud cover, the deck's weight, precipitation intensity,
wind, and the sea's wind) follow them at bounded rates, so nothing jumps.

| Step | Rule |
|------|------|
| Rules | `WeatherRules::from_header`: the mission's `WeatherRndInterval` (hours, the editor's 2–96; *data*) and `FogRand`/`CloudsRand`/`PrecipRand`/`WindRand` (0 none, 1 small, 2 large; *data*). All zero: the weather never changes (most stock missions). Campaign patrols (`opensh::campaign::patrol_scenario`): the random campaign layer's starting weather and its interval (5 h in all three sets, *data*), changing freely (`Drift::Patrol`). Observed: the weather changes every few hours in a patrol, and each pack limits how long fog and storms last. |
| Missions | `Drift::Mission`: each level moves at most one step per change, at most `reach` from its start (small 1, large 2; wind 3 / 6 m/s, steps 2 / 3 m/s); a change happens with chance 0.5 / 0.7 *(guesses; the editor's words: how far an item may drift from its start)*. Wind heading has no variation key and stays. |
| Patrols | `Drift::Patrol`: wind a random walk pulled 0.3 of the way to the region's mean (Atlantic 10/8/6 m/s winter/spring-autumn/summer, Mediterranean 6/5/4, Arctic 11/9/7 *(guesses on public climate figures)*), heading ±30°; clouds and rain follow the wind; fog forms by the region's chance (0.02–0.15) in light wind and clears from 8 m/s *(guesses)*. Wind at most 15 m/s (the editor's and OAE's maximum, *data*). |
| Random start | `Tuning::random_start_weather` (OAE, profile `[WEATHER] RandomStart`; the pack's launcher randomises the campaign-start weather, mod-pack documentation): at a patrol's first weather update the campaign layer's starting weather is replaced by a draw of the region's climate (`weather::start::random_start`, *our choice*: wind 0.4–1.6 × the region's mean, any heading, clouds and rain leaning with the wind, fog by the region's chance below 8 m/s). Stock and GWX keep the layer's. |
| Pack limits | `Tuning::bad_weather` (the patch settings file `Val22`/`Val23`, *data*: OAE fog 1 / storm 3 intervals, GWX 3 / 5): after that many intervals in a row fog clears and a storm (wind ≥ 12 m/s, `STORM_WIND` *guess*) breaks to ≤ 10 m/s and at most medium rain. These packs also start the weather timer at a random point of the first interval (GWX's notes); stock starts it at the full interval. |
| Rates | Wind 2 m/s per hour, heading 15°/h, fog visibility by e-folds over 30 min (a full fog in about half an hour), cloud cover 0.5/h, rain 1 level per 20 min *(guesses)*. |
| Sea | The sea's wind lags the weather's: first-order, rising with τ = 3 h, falling with 6 h *(guesses: a sea builds faster than it lies down)*; the simulation's `Sea` is rebuilt when it moved by 0.25 m/s or 2° (`SEA_STEP`, `SEA_HEADING_STEP`), its wind one whole 0.25 m/s step towards the sea's wind (so it changes in even steps whatever the update interval; a jump of two steps or more, such as a restart, a hold, a forced change or a load, is taken at once); the wave field keeps its per-cell random numbers, so the surface grows rather than jumps. Everything reading `state.sea` (hull motion, guns' rough-sea limit, snorkel bands, storm reload, the packs' shallow-running torpedo failure `WaveDepthFailure`) follows it. Away from the boat the sea follows the fronts: the field scaled in height by the sea wind there (`weather::local_sea`, `simulation/sea.md` "Sea by position"), which the hulls ride, the speed loss in waves and the masters' heavy-weather limits read ("Heavy weather"), and the renderer draws. |
| Position | `weather::field` (*guesses*, `open-values.md`): drifting fronts over the region's weather. Value noise on a 60 km lattice (`CELL_M`, a hash of the seed per corner, smoothstep between), drifting downwind at 0.6 × the wind (at least 2 m/s); an anomaly x (−1..1) × amplitude (patrol 1, a mission whose weather may vary 0.5, fixed weather 0: one weather everywhere) shifts the region's conditions: wind and sea wind + 3x m/s, fog visibility ÷ 3^x (between the thickest fog level and clear), rain + 0.4x, clouds + 0.3x. The anomaly is anchored to 0 at the player's start, so a scenario starts in exactly its own weather. "Here" is the player's position: `DynamicWeather::here()`, which the sea, the sky's cover, the environment's visibility, the snapshot's `WeatherView` (picture and sound) and `weather::wind_speed` read; `weather::conditions_at`, `visibility_at`, `wind_at` give it anywhere. The field's drift and anchor are saved (`field.*`, missing in older saves: anchored afresh). |
| Sensors | Each simulated second the conditions here write `SensorEnvironment::visibility` (fog, rain or snow, spray: "Visibility"), the sky's cloud cover ("Daylight") when they moved. The visual sensors scale the visibility to each unit's place (`weather::visibility_at`, fronts and fog patches); each radar reads the clutter of the sea and rain where it is ("Radar", Weather clutter). The sea terms read the sea at each unit: the hydrophone's sea noise and the sonar's waves term the listener's, the visual waves term the observer's, the crests that hide a low target and a periscope's feather the target's, the radar's waves term and swamping the set's own. |
| Deck work | The gun crews' storm limit (`guns::manning::deck_too_rough`) reads the wind at the boat (not the lagging sea's) and its precipitation against the boat's `StormConditions` rain value (*data*: stock 0.1, so any established rain keeps the stock crews below; observed; the rain ramps in and out, so the gun can be manned briefly at a shower's start and end). The contact dialog stays shut then (`opensh::spotting`, `GunGate`): the spotted pop-up is kept away in storms and rain. |
| Weather report | The radio man's "Send weather report" order (string 2907, *data*; the orders bar's button, `opensh_hud::game_hud` `GameOp::WeatherReport`): the weather here in the data's summary (string 4128 with the nearest levels, `weather::levels_of`). Outside a career patrol the radio log's "Weather report sent to headquarters."; on a career patrol the board sends it (`PatrolRequest::WeatherReport`): surfaced "Report sent!" (4811), submerged "Could not send report!" (4812), and in the packs headquarters acknowledges it with "Short-signal received. Expect next status- and weather- news in 24h." (4853, `opensh_campaign::career::hq::weather_reply`; stock has no such line). The reply and that nothing else follows are *our choice*: no set's data ties anything to the report. |
| Report | A change whose severity (fog + clouds/2 + precip + wind/5) moves by 0.5 or more emits `SimEventKind::WeatherChanged { worse, levels }`: the navigator's "The weather is improving!" / "The weather is changing for the worse!" (strings 4714 / 4715 and their voice lines, *data*) and the weather summary (string 4128 with the set's level names 4100–4122, *data*). |
| Save | `weather/save.rs`: the rules, start, target, conditions, next change, forced changes, runs (the `Persist` trait, "sim weather"). Restore resumes the same sequence. |
| Testing | `DynamicWeather::force(tick, levels)` sets the target at a tick (`--weather-at "t=0:fog; t=2400:storm"`); the conditions still follow at their rates. |
| Debug hold | `DynamicWeather::hold` (`weather::held`, from the debug panel's `Command::Debug(DebugCommand::HoldWeather)`, `game/debug-panel.md`): fog 0..3, clouds 0..2, precipitation 0..2 with rain or snow (snow anywhere), wind 0..20 m/s (past the data's 15) and heading. While held the conditions are pinned to these values at once (the sea's wind too, so the sea is rebuilt at the next second), the fronts by position are off, and the natural targets go on being drawn underneath without reports; released (`None`), the conditions return to the natural target at the usual rates. Saved (`held`, missing in older saves: none). |

Ships slow in heavy weather by a rule of our own (`simulation/sea.md` "Heavy weather";
observed: no memory of AI convoys changing speed with the weather; no set's data has a
rule). Tests `an_escort_in_a_gale_front_hears_and_sees_worse` (synthetic) and
`real_sea_sensors_by_position` (stock: a Flower in the roughest place of a patrol's fronts,
sea state 4.5, hears a dived VIIC 800 m off in 21 s, in the calmest, 3.2, in 17 s; sees a C2
at 6 km there in 16 s, not at all in the rough), `a_unit_reads_the_sea_where_it_is`,
Tests: `weather::tests` (intervals, bounded rates, variation reach,
fixed weather, sea steps, pack limits, patrol determinism, save, Arctic snow, fog patches),
`weather::field::tests` (anchored to zero, varies away, worse where positive, drifts) and
`opensh` `tests/it/real_weather.rs` (30 winter days of patrol weather in the three sets:
144 changes, wind ≤ 15 m/s, the packs' fog and storm lengths).
