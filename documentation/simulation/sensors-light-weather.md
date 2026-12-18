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
light term, `night_visibility` (the patch settings file), periscope heads,
torpedo wakes, burning ships' and star shells' light, the escorts' night tactics. Headless
and window runs agree by construction (both step the same state with `step`). Without a
clock (`sky = None`: hand-built states, tests) the daylight stays as set.

| Step | Rule |
|------|------|
| Sun | Horizontal illuminance on a clear day by the geometric sun elevation, log-linear between points *(approximate public figures)*: −18° 10⁻⁴ lux (nothing beyond the starlight), −12° 0.01, −6° 3, −0.8° (sunset) 400, 5° 6300, 10° 16 000, 20° 40 000, 30° 71 000, 60° 100 000, 90° 112 000 lux. |
| Moon | 0.25 lux at the zenith for a full moon *(public figure)* × the phase's brightness (magnitude 0.026 ψ + 4·10⁻⁹ ψ⁴ for the phase angle ψ°, a standard fit: a quarter moon about 0.09 of the full) × sin(elevation); nothing below the horizon. **It is not added to the sky's light**: the moon lights nothing and gives lookouts no help in stock and GWX (twoteam/behaviour_spec_two_team.md 5.5 (A); observed: no moonlit scene at 22:00 on 15 January 1941, `notes/observed/presentation/daylight.md`). A set's own moonlight (OAE, from its patch settings, `factors::Moonlight`) comes in only through the moon's weight on the visual detection and the drawn light (`NightLook`), and the glitter path below. |
| Sky | Starlight and airglow 0.001 lux *(public figure)*. |
| Clouds | Cover from `Clouds` 0/1/2 = 0, 0.5, 1 and at least 0.85 with `Precip` (the renderer's reading); the deck passes 0.2 of the light *(guess)*: light × (1 − cover × 0.8). The cover follows the changing weather ("Weather"). |
| Daylight | (log₁₀ lux + 4) / 7, clamped to 0..1: 0.0001 lux (an overcast moonless night) = 0, 1000 lux (a dull day) = 1 *(guesses)*. Day under any sky 1; sunset 0.94; end of civil twilight 0.64; end of nautical twilight 0.29; clear moonless night 0.14, overcast 0.04; high full moon 0.48. |
| Light on a target | What the detection rules read as the light on a target (`sensors::daylight::envlight`; twoteam/ai_escorts_spec_two_team.md 2.4 "The light on the target" (A), answers_round5_detect AI 2.6 (A)): the scene's ambient light plus the sun's light, each the luminance 0.3 r + 0.59 g + 0.11 b (0..1) of its `EnvColors` colour (`AmbientLightColor`; `SunLightColor` × `SunLightMultiplication`) at the sun's altitude where the target is, linear between the table's keys and the lowest key (stock −15°) holding below it, colour and multiplier alike. The ambient light's own intensity is taken as 1 (A?). The sun's term is weighted by the smooth half-cosine ½ (1 − cos(altitude) × cos(the sun's bearing − the bearing from the observer to the target)), the altitude taken no lower than −15° (`envlight::SUN_FLOOR_DEG`, A?: the scene's lowest sun elevation): about 0.98 with the sun behind the observer, ½ abeam or overhead, about 0.02 looking towards it. Stock's clear night: 0.073 towards the sun, 0.105 abeam, 0.136 behind the observer; OAE's sun light is black at its lowest key (about 0.046, ambient only), GWX's too (about 0.022). The moon is no light source (A?: a moonlit night is a moonless one; the data set's own moonlight factor, OAE's, still applies on top). Fires and star shells add their own light: `fire::FIRE_NIGHT_LIGHT` × the fire's glow and `asw::FLARE_LIGHT` from each burning shell within `asw::FLARE_RADIUS`, undimmed inside it (values *guesses*), each weighted ½ as a light on or above the target (`LAMP_WEIGHT`, *ours*: the half-cosine of a light overhead; the lights' own positions are not followed). One table per mission: the mission file's `SeaType` through `Env.cfg` `[EnvColors]` (`SeaType00` Atlantic, `SeaType80` Mediterranean, `SeaType150` Arctic; `SensorState::sea_type`, set by the mission loader, read in `asw::equip`), not by position; campaign patrols and the built-in scenarios use 0, the Atlantic table (the campaign files say `SeaType=0` in all three sets, D). In OAE and GWX the three files hold the same tables, so only stock's choice changes anything. The weather type by the cloud cover: clear below 0.3, broken to 0.85, overcast from there (*ours*, as the drawn sea's). Without a table (no data) the sky's daylight below lights the targets. |
| Light by place | `sensors::daylight::place`: at each light update the sun, moon and cloud cover are worked out for the centre of every 5 km world cell (`LIGHT_CELL_M`, *our choice*: the sun moves about 0.05° across it, as in one update) that holds a live unit, the cover the weather's there where it varies by position ("Weather", Position), else the sky's; a cell no unit held at the update is worked out when asked (`place::sky_at`). The visual pass lights each target by its cell's light (below, "Light on a target"; without a light table the cell's daylight, the data set's moonlight applied as to the environment's); the environment's own daylight (the player's place) stays what the escorts' night tactics, periscope heads, wakes and the night fog factors read. Not saved: rebuilt from the clock, which is. The cells are saved with the sky clock: they are where the units were at the update's first tick and the culling bound reads them every tick, so a resumed game keeps the same light until the next update. |
| Backlight | `PlaceSky::backlight_lux` gives the brightness of the background on a line of sight (the twilight glow over the set or rising sun × 20, `TWILIGHT_GLOW`, cos² towards the sun; the moon's glitter path where the set has its own moonlight, × 10, `GLITTER_GAIN`; *ours*). The detection rule does not read it: its light term is the light where the target is. |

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
original, levels 2 and 3 from the data's sea fog ends; `rendering/weather.md`), rain by `Precip` (heavy
rain 1.5 km *(guess)*; rain in every sea and month, the Arctic included: no snow in any set,
twoteam/behaviour_spec_two_team.md 5.6 (A); its extinction grows from none to the table's over the first fifth of the
intensity, `visibility::PRECIP_FADE_IN`, *our choice*, so a trace of rain from the
weather's anomalies is no rain haze) and wind spray (from 11 m/s, full at 25 m/s: 2.5 km *(guesses)*) add as
extinctions. The mission loader sets it (`mission::weather_visibility`); the game sets the renderer's own number (`opensh::sky::
sensor_visibility`: the sea region at the origin, the wind after `--wind`) in the headless
and window paths alike, and hands it to the watch officer's log (`EventLog::set_visibility`;
far convoys as smoke below 10 km), which feeds the mods' HUD visibility report
(`HudModel::visibility`, `Fog_*` levels, `opensh_ui::hud::fog_level`). While the weather
changes, the weather step rewrites it from the conditions and
the log takes the snapshot's `WeatherView::visibility_m` (`EventLog::observe`); deterministic
either way. The fog term of
the range ("Sensors", Range) caps every observer by it, weighted by the data's fog
weight (`Sim.cfg [Visual] Fog factor` × `Sensors.cfg` `Visual fog factor`, read as written and
clamped to 0..1 only where it is a blend weight: stock 1.0 and GWX 1.25 × 1.1 give a full cap,
OAE's 0.8 × 1.0 a partial one that lets some range through the fog): lookouts, AI ships and aircraft, periscopes
both ways. Heavy fog (2.1 km) means a ship is sighted at 1 km and not at 3 km
(`tests/mission.rs::heavy_fog_limits_sighting_to_the_fog_range`).

**The fog is uniform** (twoteam/behaviour_spec_two_team.md 5.3 (A)): one fog level over the
whole sea at a time, for the lookouts and the picture alike; no patches, banks or fronts. The distance tables (ship and sea fog ends) stay.

## Weather

Module `weather` (`src/crates/opensh-sim/src/weather.rs`), state `SimState::weather`
(`Option<DynamicWeather>`, `None` = the old fixed environment), first in the step
(`weather::update`). Two layers: the **levels** (the mission editor's `Fog` 0..3, `Clouds`
0..2, `Precip` 0..2, wind m/s and heading) are re-drawn every weather interval, and the
**conditions** (fog visibility, cloud cover, the deck's weight, precipitation intensity,
wind, and the sea's wind) follow them at bounded rates, so nothing jumps.

| Step | Rule |
|------|------|
| Rules | The weather changes in every mission and patrol whatever the mission file says (twoteam/behaviour_spec_two_team.md 5.1 (A)): `WeatherRules::from_header` ignores `WeatherRndInterval` and the `*Rand` keys (`Drift::Mission`), `WeatherRules::patrol()` is `Drift::Patrol`, `WeatherRules::default()` is `Drift::Fixed` (tools and tests; forced changes still work). The first change comes one whole interval after the start (the packs start the timer at a random point of it). |
| Intervals | `weather::interval_hours(month)`: about 96 h (four days) in mid-winter (January), about 9 h in mid-summer (July), geometric on a cosine of the month between, never under 5 h (5.1 (A); the curve and the northern seasons are *our choice*; no month: April). |
| Changes | `change::free_step`, the same in missions and patrols: the wind uniform from its floor to 15 m/s (`MAX_WIND`, *data*), any heading, the cloud level any of 0..2, rain 0..`clouds` (none under clear sky) (5.1 (A), the weights *our choice*). The wind floor is `WIND_FLOOR` 0.5 m/s, in the Arctic sea type `Tuning::polar_wind_floor` (7.5 m/s, OAE 5 m/s through the profile's `[WEATHER] PolarWindFloor`; 5.1 (A)); only the Arctic is known to be far north, and no region is far south. |
| Fog | The fog level follows the sky (`change::fog_for_sky`, 5.2 (A)): clear or partly cloudy 0..1, overcast 1..3, rain always 3; a change never brings heavy fog under a clear sky (a mission may start that way). The pack limits below cut after it. |
| Random start | `Tuning::random_start_weather` (OAE, profile `[WEATHER] RandomStart`; the pack's launcher randomises the campaign-start weather, mod-pack documentation): at a patrol's first weather update the campaign layer's starting weather is replaced by a draw of the region's climate (`weather::start::random_start`, *our choice*: wind 0.4–1.6 × the region's mean, any heading, clouds and rain leaning with the wind, fog by the region's chance below 8 m/s). Stock and GWX keep the layer's. |
| Pack limits | `Tuning::bad_weather` (the patch settings file `Val22`/`Val23`, *data*: OAE fog 1 / storm 3 intervals, GWX 3 / 5): after that many intervals in a row fog clears and a storm (wind ≥ 12 m/s, `STORM_WIND` *guess*) breaks to ≤ 10 m/s and at most medium rain. These packs also start the weather timer at a random point of the first interval (GWX's notes); stock starts it at the full interval. |
| Rates | Wind the whole 0..15 m/s range in 5 minutes (`WIND_RATE`; "within minutes", 5.1 (A), the rate *our choice*), heading a half turn in 5 minutes, fog visibility by e-folds over 30 min (a full fog in about half an hour), cloud cover 0.5/h, rain 1 level per 20 min *(guesses)*. |
| Sea | The sea's wind lags the weather's: first-order, rising with τ = 3 h, falling with 6 h *(guesses: a sea builds faster than it lies down)*; the simulation's `Sea` is rebuilt when it moved by 0.25 m/s or 2° (`SEA_STEP`, `SEA_HEADING_STEP`), its wind one whole 0.25 m/s step towards the sea's wind (so it changes in even steps whatever the update interval; a jump of two steps or more, such as a restart, a hold, a forced change or a load, is taken at once); the wave field keeps its per-cell random numbers, so the surface grows rather than jumps. Everything reading `state.sea` (hull motion, guns' rough-sea limit, snorkel bands, storm reload, the packs' shallow-running torpedo failure `WaveDepthFailure`) follows it. The sea is one everywhere (`weather::local_sea`, `simulation/sea.md` "Sea by position"). |
| Position | None: the weather is uniform everywhere, with no fronts or patches (twoteam/behaviour_spec_two_team.md 5.3 (A); the earlier drifting fronts of wind, cloud and rain are removed). `DynamicWeather::here()`, `conditions_at`, `visibility_at` and `weather::wind_at` all give the region's conditions; the sea, the sky's cover, the environment's visibility, the snapshot's `WeatherView` (picture and sound) and `weather::wind_speed` read them. Saves from before keep loading: their `field.*` keys are ignored. |
| Sensors | Each simulated second the conditions here write `SensorEnvironment::visibility` (fog, rain or snow, spray: "Visibility"), the sky's cloud cover ("Daylight") when they moved. The visibility is the same at every place; each radar reads the clutter of the sea and rain where it is ("Radar", Weather clutter). The sea terms read the sea at each unit: the hydrophone's sea noise and the sonar's waves term the listener's, the visual waves term the observer's, the crests that hide a low target and a periscope's feather the target's, the radar's waves term and swamping the set's own. |
| Deck work | The gun crews' storm limit (`guns::manning::deck_too_rough`) reads the wind at the boat (not the lagging sea's) and its precipitation against the boat's `StormConditions` rain value (*data*: stock 0.1, so any established rain keeps the stock crews below; observed; the rain ramps in and out, so the gun can be manned briefly at a shower's start and end). The contact dialog stays shut then (`opensh::spotting`, `GunGate`): the spotted pop-up is kept away in storms and rain. |
| Weather report | The radio man's "Send weather report" order (string 2907, *data*; the orders bar's button, `opensh_hud::game_hud` `GameOp::WeatherReport`): the weather here in the data's summary (string 4128 with the nearest levels, `weather::levels_of`). Outside a career patrol the radio log's "Weather report sent to headquarters."; on a career patrol the board sends it (`PatrolRequest::WeatherReport`): surfaced "Report sent!" (4811), submerged "Could not send report!" (4812), and in the packs headquarters acknowledges it with "Short-signal received. Expect next status- and weather- news in 24h." (4853, `opensh_campaign::career::hq::weather_reply`; stock has no such line). The reply and that nothing else follows are *our choice*: no set's data ties anything to the report. |
| Report | A change whose severity (fog + clouds/2 + precip + wind/5) moves by 0.5 or more emits `SimEventKind::WeatherChanged { worse, levels }`: the navigator's "The weather is improving!" / "The weather is changing for the worse!" (strings 4714 / 4715 and their voice lines, *data*) and the weather summary (string 4128 with the set's level names 4100–4122, *data*). |
| Save | `DynamicWeather` derives its save (`sim.weather`): the rules, start, target, conditions, next change, forced changes, runs. Restore resumes the same sequence. |
| Testing | `DynamicWeather::force(tick, levels)` sets the target at a tick (`--weather-at "t=0:fog; t=2400:storm"`); the conditions still follow at their rates. |
| Debug hold | `DynamicWeather::hold` (`weather::held`, from the debug panel's `Command::Debug(DebugCommand::HoldWeather)`, `game/debug-panel.md`): fog 0..3, clouds 0..2, precipitation 0..2 with rain or snow (snow anywhere), wind 0..20 m/s (past the data's 15) and heading. While held the conditions are pinned to these values at once (the sea's wind too, so the sea is rebuilt at the next second), the fronts by position are off, and the natural targets go on being drawn underneath without reports; released (`None`), the conditions return to the natural target at the usual rates. Saved (`held`, missing in older saves: none). |

Ships slow in heavy weather by a rule of our own (`simulation/sea.md` "Heavy weather";
observed: no memory of AI convoys changing speed with the weather; no set's data has a
rule). Tests: `weather::tests` (seasonal intervals, bounded rates, large changes with the fog by the
sky and the wind floors, a mission with no variation keys still changing, fixed weather, sea
steps, pack limits, patrol determinism, save, rain not snow in the Arctic, uniform fog),
`opensh` `tests/it/real_weather.rs` (30 winter days of patrol weather in the three sets:
wind ≤ 15 m/s, the packs' fog and storm lengths).
