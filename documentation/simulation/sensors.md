# Sensors

## Sensors

Module `sensors` (`src/crates/opensh-sim/src/sensors.rs`). Visual (lookouts, bridge,
periscope) below; hydrophone and active sonar in `sensors::acoustic` (next table); the
boats' radar, radar warning receivers and sonar decoys in `sensors::radar`, `::warning`,
`::decoy` ("Radar, warning receivers and decoys"). Constants: `VisualConfig::load(vfs)` reads `data/Cfg/Sim.cfg`
`[Visual]`, `Sensors.cfg` `Visual ...`, `Contacts.cfg` and the sensor libraries'
`Periscope` (`Sensors.dat`) and `AI_Visual` (`AI_Sensors.dat`) sets (defaults = stock);
`asw::equip` (the mission loader) applies it with the acoustic constants. The data sets'
extra factors (moonlight, thermal layers, shallow water, the enemy's sensors by year) and
the `RealisticSensors` switch: `sensor-factors.md`. Props are never contacts: a class with
`ShipParams::contact` false (Sea units without a recognition-manual silhouette, such as
icebergs and buoys, and the packs' `UnitType` 203 wreck and sea life) shows nothing to
sight, hydrophone, sonar or radar (`sensors::is_contact`; `game/periscope-and-tdc.md`,
"Recognition manual"). Environment:
`SensorEnvironment { daylight 0..1, visibility m, sea_state 0..9 }` in
`state.sensors.environment` (default: day, 20 km, sea state 2); the daylight comes from the
mission's sky clock ("Daylight" below), the rest is set by the game. With a modelled sea the
sea state is read where each unit is (`weather::local_sea::unit_sea_state`: the WMO code of the
field's `H_s` × the hull's sea scale, reviewed each simulated second, "Weather", Sea), in place
of the environment's.

| Step | Rule |
|------|------|
| Observers | Live ships (eye at 0.6 × mast *(guess)*, ≥ 5 m; mast from the cfg *(data)*) and submarines: surfaced (depth ≤ 0.5 m) bridge eye 5 m *(guess; historical VIIC tower top 4.7 m above the waterline agrees: notes/history/uboat-performance.md)*; submerged only through a raised periscope whose head clears the water, eye = the head's height (1 m fully raised at periscope depth, "Periscopes"), range capped at the `Periscope` set's `MaxRange` *(data: `Sensors.dat`, stock and OAE 6000 m, GWX 5000 m)*; otherwise blind. |
| Targets | Ships; submarines surfaced, or submerged by a tower breaking the waves or by their raised periscopes ("Periscopes"), whichever shows the larger area; torpedoes and wrecks below the surface are invisible. Silhouette: length × visible height (ships 0.4 × mast, boats 2.5 m *(guesses)*) side on, beam × height end on, blended by the `aspect` weight (0.9). AI observers (ships, aircraft, AI boats) do not see a target lower than the `AI_Visual` set's `MinHeight` *(data: `AI_Sensors.dat`, stock 0, OAE and GWX 0.1 m)*: a periscope head just breaking the surface. |
| Range | the fog term reads the visibility at the target and at the observer, the thicker ("Weather", Position); nominal 20 000 m (`Contacts.cfg` long range; no visual range in the data *(guess)*) × `range factor` 0.5 × √(area / `Enemy surface factor` 400 m²) (0.02..3) × (1 + `enemy speed` 0.2 × speed / 15 kt, ≤ 2) × (eye / 5 m)^(0.5 × `sensor height factor`) × fog (k = fog × family fog: blend to min(range, visibility)) × light (1 − k × (1 − daylight), k = 0.8; the daylight where the target is, "Daylight", Light by place; a ship or a surfaced boat is seen as by daylight 0.7, `SILHOUETTE_NIGHT_LIGHT`, but only out to 3 km, `SILHOUETTE_NIGHT_RANGE` (its outline against the night horizon), both fitted to the night escort observation, "Escorts at night"; beyond, the night's own light, raised by fires and star shells; against the twilight glow over the sun or in the moon's glitter path it is seen by that background's light, to the horizon, "Daylight", Backlight) × waves (`waves_term`: 1 − k × 0.5 × sea state / 9, k = 0.8; the observer's sea); capped by the geometric horizon 3570 m × (√eye + √top). |
| Time | t = `Detection time` 0.5 s × (1 + range / (`Sensitivity` 0.01 × effective range)) (`Sim.cfg`: at sensitivity × range the time doubles; linear reading *(guess)*). Progress builds at 1/t per second while in range and fades out of range (a full progress in 60 s, `PROGRESS_FADE` *(guess)*: a periscope raised again soon is seen sooner); at 1 → `ContactGained`. While progress builds, a track keeps the seconds still needed at its present rate (not saved); `SensorState::time_to_detect` gives the least over sight, hydrophone and sonar (0 when held), and `attention::player_detection_time` the least over the live enemies against the player's boat (`PlayerView::detection_time`, the stealth meter, `ui/hud/model.md`). |
| Keeping | A held contact stays while in range (re-evaluated every 5 ticks, "Performance"); out of range (or the observer blind) it is kept `Decay Time For Precise Sensor Contacts` (60 s) with its last position, then `ContactLost`; a dead observer loses its contacts at once. Within `Visual decay time` (200 s) after a loss, detection runs `already tracking modifier` (600) times faster. |
| Output | `contacts_of(observer)`: held contacts, true bearing and horizontal range (exact) to the last known position; `holds(observer, target)`. Deterministic, no randomness. |
| Pairs | An observer's pass visits only the targets within the widest range any target could have against it (the spatial broad phase, `core.md` "Performance") and the targets whose track is not idle (held, in view, progress or an estimate left); an idle track out of reach would not change. Hydrophone and sonar likewise within the set's maximum range. With many observers the visual passes run on several threads, each on its own observers' rows. Same contacts, events and order as a pass over every pair. |
| Tracks held | Each observer's visual, hydrophone and sonar tracks are a sparse row (`broad::SparseRow`, `sensors::TrackTable`): only the targets it has seen or heard (a track not at its default), in target order; a target in reach that leaves the track at its default gets none. Memory follows the targets each observer meets, not the units a patrol ever streamed in (`core.md`, "Long patrols"). The save writes each row's logical width and its tracks as before. A unit released for good (`SimState::release_units`) loses its own rows, hydrophone and sonar sets, radar, warning receiver and decoy type; every other row drops its idle tracks of released targets (`TrackTable::forget`; a track still held or fading waits for a later release), which no pass visits again and nothing reads (only held tracks are read). A listener out of play keeps no radar intercepts and no room for them. |

History (`notes/history/visibility.md`): convoys were usually first sighted at 10–15 nm
(18–28 km); no allowed source gives single-ship, night or periscope sighting ranges, so the
nominal range stays the data's long contact range.

Numbers (stock values, small merchant 78 m stopped, broadside): effective range from a
surfaced boat's bridge 11.3 km by clear day (12.7 km at 9 kt), from the periscope 7.6 km
(capped at the data's 6 km);
detection at 4 km after 18 s. Clear moonless night (daylight 0.14 from the sky clock):
0.31 × the day range, 3.5 km; at full darkness (daylight 0) 2.3 km by the light, raised to
the 3 km hull outline (`SILHOUETTE_NIGHT_RANGE`); fog bounds it as by day. A surfaced boat
seen from that merchant: 7.3 km by day, 3 km (the outline) by a clear night.

To measure in the original: first-sighting range and delay of a merchant by day, dusk, night,
fog; periscope vs bridge; how long a contact stays on the map after it is out of sight;
detection of a surfaced boat by escorts. Open: whether the data's detection is
probabilistic per check (`already tracking modifier` reads as a probability multiplier);
the real visual range per sensor (`.sns` links `AI_Visual`/`Periscope`); moonlight and
the eye-height factor's form; the mods' crew-efficiency sensor weights (our crew factor
scales the visual range: `Lookouts`, see "Crew"). Combined weights are clamped to
0..1, so the mods' light factors (5.0) make full darkness (daylight 0) blind; the sky clock
gives a clear moonless night 0.14 and an overcast one 0.04 (below), so periscopes stay
faintly visible at night. Real-data check:
`real_sensors_visual_config` (stock equals the defaults; OAE/GWX values as in the notes).

### Daylight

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
| Light by place | `sensors::daylight::place`: at each light update the sun, moon and cloud cover are worked out for the centre of every 5 km world cell (`LIGHT_CELL_M`, *our choice*: the sun moves about 0.05° across it, as in one update) that holds a live unit, the cover the weather's there where it varies by position ("Weather", Position), else the sky's; a cell no unit held at the update is worked out when asked (`place::sky_at`). The visual pass lights each target by its cell's daylight (the data set's moonlight applied as to the environment's); the environment's own daylight (the player's place) stays what the escorts' night tactics, periscope heads, wakes and the night fog factors read. Not saved: rebuilt from the clock, which is. |
| Backlight | A hull above the water (a ship, a surfaced boat) is seen by the brighter of its own light and the background behind it on the line of sight (`PlaceSky::backlight_lux`, read as daylight; *ours*, `open-values.md`): the twilight glow over the set or rising sun, the sun's clear-sky light at its depression × 20 (`TWILIGHT_GLOW`) × cos²(bearing − sun azimuth) (towards the sun only), dimmed by the deck as the light is; and the moon's glitter path on the sea, the moon's zenith light at its phase × 10 (`GLITTER_GAIN`) × exp(−(θ / 2σ)²), θ the angle between the line of sight and the moon's mirror image, σ² = 0.003 + 0.00512 × wind at the target (Cox & Munk's slopes, as the drawn glitter), none under a full deck (× (1 − cover)). The background's range is not held to the night outline's 3 km. 50 N 20 W on 1 June 1941 with the sun 8° down (daylight 0.52): a merchant 6.5 km off towards the afterglow is sighted in 42 s, on the opposite bearing not at all (`a_ship_against_the_twilight_glow_is_seen_farther`). A high moon puts its glitter under the observer, not behind a far hull. Culling bounds take the brightest background of any cell (`Shown::with_bounds`, `reach::brightest`). |

Tests: `sensors::daylight::place` unit tests (the glow towards the set sun, the glitter
path under the moon widening with the wind, places 300 km apart at dusk),
`sensors::daylight` unit tests (dawn through the twilights, moon, clouds, the clock),
`tests/mission.rs` (a night mission is dark without setting), `opensh` `sky.rs` (the sim's
sun is the drawn sun; dusk) and `tests/it/sim_slice.rs` (a night start in the headless loop).

### Visibility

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
the range ("Sensors", Range) caps every observer by it (the data's fog weights are 1 or
more in all three sets, so the cap is full): lookouts, AI ships and aircraft, periscopes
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

### Weather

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
| Weather report | The radio man's "Send weather report" order (string 2907, *data*; the orders bar's button, `opensh::game_hud` `GameOp::WeatherReport`): the weather here in the data's summary (string 4128 with the nearest levels, `weather::levels_of`). Outside a career patrol the radio log's "Weather report sent to headquarters."; on a career patrol the board sends it (`PatrolRequest::WeatherReport`): surfaced "Report sent!" (4811), submerged "Could not send report!" (4812), and in the packs headquarters acknowledges it with "Short-signal received. Expect next status- and weather- news in 24h." (4853, `opensh_campaign::career::hq::weather_reply`; stock has no such line). The reply and that nothing else follows are *our choice*: no set's data ties anything to the report. |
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

### Periscopes

Module `sensors::periscope` (`src/crates/opensh-sim/src/sensors/periscope.rs`), state in
`state.sensors.periscopes`. Data (`notes/content/rules/sensors.md`, "Periscope detection"):
every boat has an attack and an observation periscope (`Basic.cfg` equipment slots 0/1,
`.sns` `O02`/`O03` → `Periscope`); the keys raise or lower them while held or all the way
(`Rise_periscope` with the repeat flag, `Rise_whole_periscope`, ...: PgUp/PgDn and
Insert/Delete, Ctrl = whole; OpenSH: PgUp/PgDn, `game/controls.md`);
the manual: the attack head is small and hard to see, the observation head large, and a
raised periscope is the easier to see the higher it stands, so it is kept low and up no
longer than needed. The conning tower's `.sim` gives each periscope's travel and raise time
(`obj_Extensible` `max_height`, `ext_time`; `notes/formats/sim/objects.md`): stock every boat 5 m in
10 s; OAE 5 m in 10 s (IX observation 5.5 m); GWX VIIC attack 5 m in 16.7 s and observation
2.5 m in 8.3 s, IIA 5 / 16.7 and 3 / 8.3, IX 5 / 16.7 both. The masts move 1.3 times
faster than `ext_time` says (`RAISE_SPEED_FACTOR`; stock 5 m in 7.7 s, 0.65 m/s): observed by
the original stock game (`notes/observed/handling/periscope-raise.md`),
the stock attack head rose about 0.65 m/s, and no reading of the data gives that (the
conflict in `open-values.md`). No data file gives a periscope's
seen size or a detection probability: those numbers below are guesses (`open-values.md`).

| Step | Rule |
|------|------|
| State | Per boat and scope a `Mast { extension 0..1, ordered }`; boats spawn with both lowered. `Command::Periscope { scope, extension }` orders a share of the travel (a damaged scope, equipment health 0, stays down). Masts move over their `ext_time` / `RAISE_SPEED_FACTOR` (`MastSpec::full_time`, loaded per class by `periscope::load_masts` from the boat's assembled model, the last tower of its `.eqp`, into `SubmarineParams::masts`; a class without tower data, e.g. the synthetic test boats, uses the stock 5 m / 10 s). An order may stop a mast part way (`Command::Periscope` with the present share: the game's `periscope stop`, `Action::PeriscopeStop`). AI boats raise the attack periscope at periscope depth and lower it deeper. |
| Head | Height above the reference point = the model's housed head (the tube's top at rest, `MastSpec::housed_head`) + extension × `max_height`, the same head the renderer draws (`World::mast_head`); above the local water = that − depth + heave − wave surface. A class without a model: 1 m above the water fully raised at the ordered periscope depth (`PERISCOPE_EYE_HEIGHT`, *guess*) less (1 − extension) × travel. With the data a stock VIIC at 12 m on the gauge (reference 7.47 m deep under the keel datum) holds its raised head 5.26 + 5 − 7.47 ≈ 2.8 m above the water: the observed 2½-3 m ("Depth datum"). |
| Lowering | A raised periscope is lowered when its fully raised head would be more than 2 m under while the boat sinks faster than 0.15 m/s (`AUTO_LOWER_SINK_RATE`, *guess*: the boat dives; held at a depth the player can raise it with the head under water, which shows the water, observed), when it stops working, the boat dies, or above `Tuning::periscope_max_speed` (OAE 7.5 kn, GWX 7.0 kn; stock none). Above `Tuning::periscope_blur_speed` (OAE 5.0 kn, GWX 4.5 kn; stock none) `PeriscopeView::blurred` is set: the game says the view is blurred and blurs the scene (`opensh::periscope::scene_blur`, `Renderer::set_scene_blur`). Values: the packs' patch settings file (data; `Val19`, `Val18`), read in `opensh::profile::load_tuning`; profile stand-ins `[SENSORS] PeriscopeMaxSpeed` / `PeriscopeBlurSpeed` only when the file is missing. A raise these rules refuse (the mast down) or a raised scope they lower is reported once per order for the player's boat (`SimEventKind::PeriscopeStopped { scope, reason: StopReason::{TooFast { limit }, Diving, Damaged}, refused }`); the game logs it (`game/event-log.md`, "Event log"). The observed "can't raise the periscope on a XXI" (OAE) was this speed limit: the XXI goes 17 kn submerged and coasts down slowly (from flank, still 9-10 kn a minute after Ahead Slow), and the raise was refused without a word. Real data (`real_periscopes_rise_on_every_boat`, stock/OAE/GWX, all 53 submarine classes held stopped at their periscope depth): both scopes rise in their `ext_time`; classes without tower data (OAE/GWX Type XIV and XXIII, GWX's AI VIIC/41, foreign boats) use the fallback; raised attack head out of the water: XXI stock 1.23 m, OAE 2.61 m, GWX 0.61 m. |
| Own view | Through the higher raised working periscope with its head above the water (eye = head height, ≥ 0.1 m); blind while it is washed: a wave comes within `WASH_RUN_UP` 0.25 × `H_s` of the head (run-up on the tube and spray, *guess*), and for `WASH_CLEAR_TIME` 1 s after the water falls away (the lens clears in about 1 s, observed by an agent playing the original stock game, 2026-12-13). The water is the drawn sea at midship (`physics::waves`, the detailed sampler at the displaced point); the dived hull does not heave, so only the waves move the water against the head. Stock VIIC, attack scope fully raised, the drawn sea (`real_sea_heavy_motion`): washed at 11 / 12 / 13 m on the gauge (head 3.8 / 2.8 / 1.8 m above calm water) 0 / 0 / 1.6 % of the time at 10 m/s, 2.9 / 13 / 43 % at 15 m/s; the head itself under the water 0 / 0.6 / 6 % at 15 m/s. `PlayerView::periscopes` (`PeriscopeView { extension, ordered, head_height, head_above_reference, sees, washed, working, blurred }`; `washed` drives the game's "periscope head under water" note). The station's picture agrees: its camera sits at `head_above_reference` (under the sea level when the head is under: the under-water look); black only while lowered or out of action (`game/periscope-and-tdc.md` Periscope and TDC). |
| Exposure | What the enemy's eyes see: each raised head above the water, an equivalent area of 6 m² (attack) or 12 m² (observation) per metre of head out of the water (head, standard and swirl, not their geometric size), plus the feather of a moving boat, 2.5 m² × speed² (m/s), × (1 − sea state / 6) (lost among the white caps) *(guesses, set by the observed rule of thumb below)*; top and visible height = the head. Merchants' lookouts see a periscope at half a warship's range (`MERCHANT_PERISCOPE_LOOKOUT` *(guess, same rule)*). It runs through the visual model above (area against `Enemy surface factor`, the speed weight, light, fog, waves and crest masking, horizon), so the data sets' factors apply: OAE's `Enemy surface factor` 100 m² (stock 400, GWX 350) doubles a periscope's range against stock. Detection accumulates over the exposure time (the detection time grows with range; progress fades while the scope is down). Radar: a periscope echo only while a head is above the water. |

Calibration: the observed rule of thumb (from play; a rule of thumb, not data):
by day in a calm sea an alert escort usually spots a periscope left up longer than a quick
look inside about 1000–1500 m, sooner when the boat makes more than 3–4 kn; looks of
10–20 s with the head barely clear at creeping speed usually pass unseen; night, heavy seas
and poor visibility shrink the distances a great deal; merchant lookouts are much less sharp
than escorts'. Numbers (`tests/periscope.rs`; stock factors, a stopped escort with a 20 m
mast, day, sea state 2, attack periscope fully raised): at 1200 m sighted after 43 s at
2 kn and 29 s at 5 kn; at 2000 m after 45 s at 5 kn, never at 2 kn; 15 s looks every 90 s at
2 kn: never; at night (daylight 0.1) or in sea state 6 not at 1200 m (at night seen at
400 m); a cargo ship not at 1200 m, at 500 m yes; head raised to 0.25 m: not at 1200 m; a
stopped periscope not at 2000 m. These use the synthetic boat (head 1 m out fully raised, 10 s
raise; 1200 m: 46.5 s at 2 kn, 32.8 s at 5 kn; 2000 m at 5 kn: 48.8 s; 20 s looks every 90 s
at 2 kn: never); a data boat's head stands higher (row "Head"). OAE's `Enemy surface factor` makes a periscope about
twice as visible as stock.

### Acoustic sensors

Module `sensors::acoustic` (`src/crates/opensh-sim/src/sensors/acoustic.rs` state and orders;
`acoustic/config.rs` sets and configuration, `acoustic/model.rs` pure model functions,
`acoustic/detection.rs` the tick: a per-unit precompute, then per listener a hydrophone
pass and a sonar pass), state in
`state.sensors.acoustic`. Sets: `AcousticSet` (range, target/sensor heights, bearing and
elevation windows, `Sensitivity`) from `AI_Sensors.dat` / `Sensors.dat`
(`notes/content/units/asw-library.md`); defaults: escorts (`UnitType` 0..4) the generic
`AI_Hydrophone` + `AI_Sonar`, submarines the boat hydrophone; `asw::equip` puts the dated
unit fits in. Constants: `AcousticConfig::load(vfs)` (`Sim.cfg` `[Hydrophone]`, `[Sonar]`,
`Sensors.cfg` families, `Contacts.cfg` classes; defaults = stock).

| Step | Rule |
|------|------|
| Noise | `radiated_noise` = max((speed / 15 kt)², 0.001); warships × min(1, speed / 15 kt)^1.45 (`WARSHIP_QUIET_EXPONENT`: turbines quiet when slow) *(guess, fitted to observed account below)*; × 0.5 submerged (electric) *(guess)*; × 2 above the cavitation speed 4 kt × √(1 + keel / 10 m) *(guess)*; × 0.25 rigged for silent running *(guess)*. `unit_noise` (what the enemy hears): a snorkelling boat counts as on diesels (not × 0.5), and running pumps add 0.1 *(guess; review item 2: slow and noisy)*. `PlayerView.noise` uses it. |
| Hydrophone | Range = set range × `range factor` × min(1, noise / sea noise)^(`noise factor` × family) × (1 − `speed` × min(own speed / 15 kt, 2)^1.5) × hydrophone health; sea noise = 1 + waves × family waves × max(0, sea state − 2)² (the listener's sea) *(form and exponents guesses, fitted to observed account below)*. Bearing and elevation windows of the set *(data)*: the escorts' sets cover 135° either side of the bow (OAE and GWX `AI_Hydrophone` 130°), so a boat trailing in the arc straight astern is not heard (`notes/content/units/asw-library.md`); AI sets hear only targets 10 m or more below the sea. Time as visual (`Detection time` 1 s, `Sensitivity` 0.03). |
| Sonar | Only while pinging (`set_sonar_active`; escorts ping when they hunt, a convoy's screen once the convoy is alerted: `escorts.md`, "Screen alert"). Range = set range × (echo area / `surface` 200 m²)^(0.25 × `aspect`) (side area L × B, end area B²) × (1 − (own speed / 20 kt)⁴) × waves × sonar health, capped at the set range. Elevation window 90..100° → blind closer than ≈ 5.7 × depth difference *(data)*; time 20 s × (1 + r / (0.03 × range)). |
| Keeping | A held track stays `Decay` 150 s (`Sensors.cfg`) after the last detection; an interrupted track's progress fades over one detection time *(guess)*. Fixes: `hydrophone_fix`, `sonar_fix` (`Fix { position, velocity, at }`); hydrophone fixes are bearing-only for the AI (range drawn 0.6..1.4 ×, `asw`). |
| Disturbance | Each detonation deafens both sets within 400 m for `Tuning::disturbance_time` (stock 60 s *(guess; manual: explosions spoil the acoustics for a while)*; OAE: its tuning file's duration *(data)*). With `Tuning::hydrophone_deaf_on_snorkel` (OAE) a boat's hydrophone hears nothing while its diesels run on the snorkel. |
| Player reports | `SoundContact { observer, contact }` when the boat's hydrophone gains a hostile contact and when its description changes (≥ 120 s apart): `SoundContactView { target, bearing (relative), class (Merchant/Warship by unit type), speed (Stationary/Slow/Medium/Fast/VeryFast by `Contacts.cfg` thresholds), closing, range (Short ≤ 1 km / Medium ≤ 3 km / Long) }` — the manual's "Warship, moving fast, moving away, bearing 014, long range". |
| Pings | A pinging sonar pings once per the data's sonar `Detection time` (`Sim.cfg` `[Sonar]`: stock 20 s, OAE 12 s, GWX 10 s; *our reading*: the data's only timing for the active sonar, no set gives a sweep period), the first as it starts (`ping_due`; the last ping per unit is saved). Each ping of an enemy within 1.5 × the set's range of the player's boat is a `PingHeard { by, target }` (the ping sound). |
| Pinged | The report "Enemy is pinging us", with a heard ping: `Pinged { by, target }`, at most every 180 s *(from third-party gameplay video 1, ADR 0017, `notes/observed/reference/video1-message-log.md`: an old stock-game recording, about 15 years old, patch level unknown, so it ranks below our own and the observed observations; the report repeats about every 3 game minutes)*. |
| Player's hydrophone | Each acoustic update lists what the player's hydrophone hears this pass (`AcousticState::heard`, `HydrophoneSignal { target, bearing (true), range, reach }`; `margin` = 1 − range / reach): every unit the pass detects, before track keeping, so the same ranges, arcs, depths, snorkel deafness and disturbance apply. The snapshot carries it (`PlayerView::hydrophone`) for the sound station's headphones (`game/sound.md`, "Hydrophone station"); the station itself changes nothing in the simulation. |
| Player sonar | `Command::SonarPing { bearing }` (one ping): `SonarEcho { bearing, range ± 10 % }` per target in the beam; every hostile hydrophone within 1.5 × range hears it at once. |
| Silent running | `Command::SilentRunning(bool)`: noise × 0.25; if faster than slow, the boat is put to `Slow` (`asw::expand_orders`). |

Hydrophone calibration: observed account (ranks above guesses, below the data
and observations): a merchant at 7–9 kn in calm water is heard out to about 8–12 km; a convoy
no further than its loudest ship; a destroyer at 17 kn or more at the set's full 20 km, at
5 kn on a search about 3 km; rough seas cut ranges further; own speed: no sudden deafness,
about 1/5 of the reach lost at 8 kn and 1/2 at 15 kn. With the stock constants (noise factor
× family 0.5, so range ∝ speed) the boat's 20 km set gives: merchant 7 / 8 / 9 kn 9.3 / 10.7 /
12.0 km; destroyer 17 kn 20 km, 5 kn 3.0 km; merchant 8 kn 10.7 km calm, 6.6 km at sea state
6, 5.0 km at 8; own speed 8 kn × 0.81, 15 kn × 0.50 (`tests/hydrophone.rs`). Each ship is
heard on its own noise (no summing), so a convoy is heard as far as its loudest ship. Before
this change the own-speed term was linear (8 kn × 0.73) and the waves term at most × 0.9.
The data's own values (`Sim.cfg` `[Hydrophone]`, `Sensors.cfg`) still set the factors; the
added exponents only shape them.

Tests: `tests/asw.rs` (2 kt boat heard at 400 m but not 900 m, 7 kt at 1500 m not 2500 m,
silent 2 kt only at 200 m; sonar gains a stopped boat at 1000 m in ≈ 190 s, not under the
beam at 200 m nor at 4500 m; player report of a merchant abeam); unit tests in the module.

To measure in the original: hydrophone ranges by speed and depth, the effect of silent
running, sonar gain time and blind range, how often "pinging us" repeats.

### Radar, warning receivers and decoys

Modules `sensors::library` (the sets and the fit), `sensors::radar`, `sensors::warning`,
`sensors::decoy` (`src/crates/opensh-sim/src/sensors/`). Data: `notes/content/units/boat-electronics.md`.
Observed rules: radar and each warning receiver are fits bought for
renown with date windows; a receiver reports only that enemy radar is out there and
roughly whether it grows stronger, no bearing (Metox no more precise than that); Bold draws
escorts on active sonar for a short while, hydrophone listeners not for long, nothing against
a ship right overhead; own radar reports only contacts within its sweep and range and lets
enemy receivers pick the boat up.

**Library and fit.** `ElectronicsLibrary::load(vfs)` reads `data/Library/Sensors.dat`
`SensorData` controllers of `SensorType` 1 (radar) and 4 (warning receiver), named by the
set's root node *(data: the packs put the controller on a child node)*; `MaxRange`,
`PreciseRange`, `Surface`, `SweepPeriod`, `SweepArc` (beam), `ProbInsideArc`, `Revolving`,
the `Bearing` windows (relative, clockwise; merged across north: the fixed forward array
±20°), sensor heights. Decoys: `Sensors.sim` `BoldType1..5` nodes, each an `amun_Bold`
(`life_time` in minutes, 5 / 7.5 / 10 / 12.5 / 15 *(data: matches the menu descriptions'
"3–5 .. 12–15 minutes")*, `surface` 250–350 m², `noise` 0) with a `wpn_BoldsLauncher`
(`bolds_count` 10, `eject_speed` 5 m/s). Names the tables use but `Sensors.dat` lacks are
looked for in the other library files (`resolve_missing`); a set there is also filed under
a wanted name found on its controller's node chain (the packs' FuMB 37 sets hang below
another root: OAE's second sensor file, GWX's snorkel equipment file). Checked on the real
data (`real_electronics`): OAE's three FuMB 37 sets (VII, IX, IXD2) and GWX's VII set
resolve (7250 m, receivers); GWX's table also names IX and IXD2 sets that no GWX library
file holds, so those boats get no snorkel receiver (the data's gap). Enemy radars: `AI_Sensors.dat` radar sets with their `MinSurface`.
`EquipmentTable` reads `Basic.cfg` `[EQUIP4]` (radar), `[EQUIP5]` (receivers), `[EQUIP6]`
(decoys): menu string id, date, per boat type/version the set name. The boat's fit is the
career's `fit::BoatFit` (`SimState::fit`, slots `Radar`, `RadarWarningReceiver`,
`DecoyLauncher`) or, without a career, `BoatFit::year_default` (`[SUBMARINE_AMMO<n>]`
`Radar_<year>0` etc.). `library::equip(vfs, state, date)` (the mission loader, after
`asw::equip`) loads all and fits the player's boats; `library::refit(state)` re-applies a
changed `SimState::fit`; `fit_unit` fits one boat (a radar slot holding a receiver set, GWX's
`FuMO391`, fits the receiver). `fit_with_tower` then adds what comes with the tower and the
snorkel: the snorkel head's receiver (below) and the fixed forward radar beside a rotating
one (below).

| Step | Rule |
|------|------|
| Radar on/off | `Command::Radar(RadarCommand::Power(bool))`; off at the start. Works only surfaced (depth ≤ 0.5 m) with set (slot 6) and aerial (slot 3) health > 0; health = min of the two × the radio crew's efficiency when `Sensors.cfg` `Radar uses crew efficiency` is true *(data: packs true, stock false)*. |
| Sweep | All-round sets turn once per `SweepPeriod` (15 s); sets with windows sweep them forth and back over one period (GEMA 5 s). `RadarCommand::Focus { bearing }` rests the beam on a relative bearing (clamped into the windows; dwell 1 s per check, `FOCUS_DWELL` *(guess)*); `Sweep` resumes. |
| Range | max range × `Radar` family `range factor` × (echo / `Surface`)^¼ (≤ 1) × health, capped by the radar horizon 4120 m × (√aerial + √target top); the echo first passes the weather's clutter (next row). Echo: ships length × 0.4 × mast side on (end on by `aspect`), surfaced boats length × 2.5 m, a snorkel 0.5 m², a raised periscope 0.1 m², aircraft 16 m² (`air`). Aerial 6 m *(guess: tower top)*. |
| Weather clutter | `sensors::clutter` (*ours*: the data's `Radar waves factor` and `Radar fog factor` are 0 in every set, so the range takes nothing from the weather; `open-values.md`): at the set, sea clutter from the sea state where it is (0 at sea state 2, 1 at 6) and rain clutter from the precipitation there (`clutter::at_unit`). The clutter's echo at range r is 10 m² × sea × exp(−(r / R)²), R = 4 km × √(aerial / 10 m), plus the rain's 0.2 / 3 / 8 m² (metre / 10 cm / 3 cm) × rain; a target's echo a counts as a² / (a + clutter), and rain takes 0 / 10 / 30 % off the range by band. A ship's or a surfaced boat's echo barely changes; a periscope (0.1 m²) or a snorkel near the set in a rough sea, or under a 3 cm set in heavy rain, is lost. The boats' own sets are metre sets; escorts' and aircraft's sets (`asw::radar`, `air::radar_sweep`) take their band from `MinSurface` ("Bands") and the clutter where they are (an aircraft's aerial is its height, so its sea clutter reaches far). The radar page shows it as speckle (`opensh::radar_page`: the sea's thick round the centre to its reach, `RadarView::clutter_range`, the rain's over the whole scope). |
| High waves | A surfaced boat's radar is swamped from sea state 6 where it is (`SWAMP_SEA_STATE`, *guess*): it does not work, and in stock it is switched off (ordered on again by hand). With `Tuning::radar_resumes_after_waves` (the packs, profile `[SENSORS] RadarResumesAfterWaves`; mod-pack documentation, `notes/content/mods/oae-behaviour.md`, `gwx-behaviour.md`) it stays on and works again when the sea falls. |
| Detection | A target is checked when the beam crosses its bearing; it is gained with `ProbInsideArc` (0.95) per crossing → `RadarContact` event (once per new track). Tracks are held for max(family `decay` 150 s, 2 periods) after the last echo. Only contacts inside the windows and range: the fixed forward array sees nothing abeam. |
| Fixed forward radar beside a rotating one | With `Tuning::fixed_front_radar` (OAE: its towers carry both, mod-pack documentation; stock off) a boat whose radar revolves also keeps the newest fixed forward set of its `[EQUIP4]` table by the date (not revolving, not all round: GEMA, ±20°) (`RadarState::front_radar`). It shares the radar's switch, health and contacts and sweeps its own window at its own period while the main set sweeps or rests; its echoes join the main set's tracks. Shown on the tower with the main set (`documentation/rendering/moving-parts.md`, "Fitted conning tower"); the packs' radar keys (continuous sweep, radar off) are the interface's. |
| Aerial | `RadarState::aerial(id)`: the beam (relative bearing, clockwise from the bow) of a switched-on set that revolves (`Revolving`), else `None`; the snapshot's `UnitView::radar_aerial` turns the set's aerial on the tower (`documentation/rendering/moving-parts.md`, "Radar aerials"). |
| Emission | A radar on and working radiates (`RadarState::emitting`): enemy receivers hear it as a metre-band set. |
| Receiver | On from the start (`Command::RadarWarning(bool)`). Hears every enemy radar on and in range (ships' `asw` sets, aircraft radars, AI boats' radars) of a band it covers, out to its `MaxRange` × the `Radar Warning` family factor (1) × health (slot 40 × radio crew where the data says so); aerial up only surfaced (snorkel-head sets also snorkelling). A boat with a snorkel also gets the snorkel head's receiver of its `[EQUIP5]` table by the date (`EquipmentTable::snorkel_receiver`: the newest item whose set works on the snorkel, the packs' FuMB 37 from October 1944; stock's tables have none) (`WarningState::snorkel_receiver`); it shares the switch and listens while the boat snorkels when the bought set cannot. Scans every `SweepPeriod`. Reports `RadarSignal` with the number of radars heard, a strength 0..1 (1 − range / reach of the strongest) and its trend since the last report (`New`, `Stronger` past +0.05, `Steady`, `Weaker`; `TREND_STEP` *(guess)*); a new signal at once, a stronger one at most once a minute (`REPORT_INTERVAL` *(guess)*). **No bearing.** Signals drop after the family's decay (30 s). |
| Bands | Enemy sets by their data `MinSurface`: 1.5 → metre waves, 0.3 → 10 cm, 0.03 → 3 cm *(our reading; history agrees: ASV I/II metre, ASV III and Type 271 10 cm)*; `MinSurface` 0 (stock generic set) metre *(guess)*. Receivers by name: Metox and Borkum metre *(data descriptions: Borkum 3–0.75 m; history: Metox ~1.5 m)*, Naxos 10 cm *(description 9–12 cm)*, Tunis 3 cm *(description)* and 10 cm *(guess)*; others (packs' snorkel sets, GWX's) all bands *(guess)*. |
| Decoy launch | `Command::LaunchDecoy`: refused (`DecoyRefused`) when not fitted, none left, surfaced, launcher (slot 42) destroyed, or within 10 s of the last (`RELOAD_TIME` *(guess)*). A decoy leaves the stern at `eject_speed` and stops in 4 s (`STOP_TIME` *(guess)*), keeps the boat's depth, works `life_time` minutes (`DecoyLaunched`, `DecoyExpired`). |
| Decoy lure | In the acoustic update: an escort whose sonar or hydrophone would gain or hold the boat while one of her decoys is in the water and itself within the set's arc and range (sonar: the decoy's `surface` as the echo) may take the decoy for the boat. Chance per escort and decoy d / (d + b), d = decoy echo, b = the boat's echo area (one roll per pair: `fooled`), then the fix lands on the decoy (the nearest such decoy): sonar for up to 120 s from the first time it took that decoy (`SONAR_LURE_TIME`), after which that pair cannot fool again; a hydrophone only in the first 20 s after the launch (`HYDROPHONE_LURE_TIME`: the fresh bubbling). Never when the escort is within 250 m of the boat horizontally (`OVERHEAD_RANGE`). Plotted apart: a sonar that has followed the decoy for 45 s (`PLOT_APART_TIME`) while the boat lies 200 m or more from it (`PLOT_APART_DISTANCE`) and inside the sonar's coverage takes the still echo for what it is, and that pair cannot fool again (*our choice*: a stopped echo against a moving one). *(Guesses: rule and times; the data's decoy nodes carry only life time, echo surface, noise, count and eject speed.)* |
| Enemy intercept | `sensors::intercept` (*our choice*: no AI unit carries a warning receiver in any set's data): a hostile AI warship or aircraft notices a boat radar emitting within 1.5 × its set's range (`INTERCEPT_RANGE_FACTOR`; one way against the echo's two) and inside the radar horizon (aerial 6 m, ship listener 10 m, an aircraft its height) for 30 s (`NOTICE_TIME`); then it knows the bearing and a range off by up to ±30 % (`RANGE_ERROR`, drawn per listener and minute) until the data's decay for imprecise sensor contacts after the last emission heard (`Contacts.cfg` `Decay Time For Imprecise Sensor Contacts`, 600 s in every set: the hold of a hydrophone bearing, the same kind of fix; *data*, our use). Escorts take it as a hydrophone-grade fix (`asw::escort::best_fix`, quality 0), patrolling aircraft fly to it (`air::patrol_goal`). Checked once a second; saved with the patrol (a save without the table loads with no intercepts). The first listener to notice a boat that no listener held raises `SimEventKind::RadarIntercepted { boat, by }`; for the player's boat the weapons officer reports "We have been detected, sir!" (`Report::RadarDetected`: string 601, OAE "We may have been detected, sir!", GWX's commented out so the stock text; the data's voice line `We_have_been_detected_sir`), in the log, at most once a minute. Telling the player at all is *our choice* (the data has no intercept report). What the data has and what it lacks: the AI sensor library (`AI_Sensors.dat`) holds only visual, radar, hydrophone and sonar sets (types 0–3, no warning receiver) in every set, and the AI sensor settings (`Sim.cfg`) have no receiver section, so who listens, from how far and how soon stay ours. |
| Saves | `RadarState`, `WarningState`, `DecoyState` persist (`sensors/save.rs`): radar on, working, mode, sweep phase, beam (the fixed forward set's too; a save without them restarts its sweep), tracks (an older save's `clutter` is ignored: the weather gives it); receiver on, signals, strength, trend, last report; launcher rounds and last launch, decoys in the water, the lured pairs, the id counter. The sets come back from the fit. |

The lure sits in the acoustic sensors' fix, which the escorts' hunt reads; the escorts read
the radar intercept beside their other fixes. Views: `PlayerView::radar`, `radar_warning`,
`decoys`; `radar::view`, `warning::view`, `decoy::view`.

Numbers (stock): GEMA sees a merchant 7.5 km ahead, a periscope 1.7 km; Metox hears a metric
escort radar at 4 km and nothing of 10 cm sets; Naxos 10 cm sets at 7.5 km. In the scenario
test (escort pinging at 1.2 km, boat 60 m down launching one decoy and creeping off) the
escort's sonar sat on the decoy in 7 of 8 seeds, its first pattern still landed within
70–110 m of the boat. Tests: `tests/electronics.rs` (scenarios), `sensors::clutter` unit tests (small echoes
drown near the set in a rough sea, rain hurts the short waves most), `tests/real_electronics.rs`
(group `real_electronics`: sets, fits by boat and date, ranges, the player's fit, all three
sets).
