# Tuning

## Tuning (per data set)

Module `tuning` (`src/crates/opensh-sim/src/tuning.rs`). Values and switches
the data cannot express but a data set expects of its engine (the mod packs' executable
patches). The simulation never asks which set runs: the executable resolves each value (data
first, then `opensh-app/profiles/<id>.ini`) and calls `SimState::set_tuning` before the first
tick. `Tuning::default()` is stock: every default equals the constant it replaces, so runs
without tuning are unchanged. The data set's optional rules among these fields are pack
options (`fidelity.md`, "Pack options"): `Tuning::pack` keeps the shipped state and the
carried values of each, and `Tuning::with_pack_options` applies the player's choices once
when a game starts or loads (an option off takes the stock value of its fields).

| Field | Used by | Stock | Profile key |
|---|---|---|---|
| `attention` (`AttentionCaps`) | "Attention" | the constants | `[TIME COMPRESSION]` (data `Main.cfg` in the packs) |
| `attention.fog_change`, `attention.fog_change_near_surface` | "Attention": fog setting in or lifting | none | `[COMPRESSION RULES] FogChange`, `FogChangeNearSurface` (OAE and GWX 16, following the watch's fog warning) |
| `disturbance_time` | the extra `charge_deafening`'s blanket time (`sensors::acoustic::disturbance_time`; 0: the tunable `sensors.charge_deafening_time`; without the extra no set has the blanket) | 0 | `[SENSORS] DisturbanceTime` (stock and GWX 0; OAE: data, its tuning file's 60 s) |
| `hydrophone_block_depth` | acoustic sensors: the player's hydrophone block (`sensors::acoustic::hydrophone_block_cause`; `sensors-periscopes-acoustic.md`, Hydrophone block) | none | `[SENSORS] HydrophoneBlockDepth` (OAE `II:7.7,VII:9,IX:9.5,XXI:8.5`, *reference*; the older `HydrophoneDeafOnSnorkel=true` turns it on with those depths) |
| `equipment_repair_factor`, `realistic_repair_factor`, `repair_estimate_step` | damage control (equipment repairs only; every repair with realistic repair on; the page's compartment clocks) | 1, 2, none | the patch settings file `Val1` (packs: 60, data) else `[REPAIR] EquipmentFactor`; `[REPAIR] RealisticFactor`; `[REPAIR] EstimateStep` (OAE, GWX: 3600 s) |
| `torpedo.failure_periods`, `torpedo.wave_depth_failure` | torpedo failures | history, off | `[TORPEDOES] FailurePeriods`, `WaveDepthFailure` |
| `storm_reload` (`StormReload { depth }`) | tube reloads (`weapons::storm_holds_reload`: stop while the wind at the boat is above her own `StormConditions` wind, *data*, and her gauge reads less than `depth`; a boat without that wind is never held) | none | the packs' patch settings file `Val24` (16 m, data), else `[TORPEDOES] StormReloadDepth` |
| `dive_waits_for_transfer` | dive orders while a deck transfer runs (`physics::refuse_dives`, "We must wait N minutes to dive") | off | `[TORPEDOES] DiveWaitsForTransfer` (OAE, GWX true) |
| `external_reload` (`ExternalReload { speed_cap, secure }`) | deck transfers (`weapons/torpedo-room.md`, "Stores and moves", What holds deck work): the telegraph held to `speed_cap` of flank while a transfer or the securing runs (`physics::refuse_dives`); a crash dive breaks the transfer off, and dives wait a securing time drawn in whole seconds | none | `[TORPEDOES] ExternalReloadSpeedCap`, `ExternalReloadSecure` (OAE, GWX: 0.25, 270,781 s; *reference*, profile) |
| `crash_dive_keel` | crash dive in shallow water (`depth/dive-sequence.md`, "Crash dive in shallow water") | none | data first: OAE's global tuning file `Minimum depth under keel crash dive` (4 m) with its switch; else `[DIVING] CrashDiveKeel` |
| `silent_depth_creep` | rigged for silent running with the keel below `silent_creep_depth`, the ordered depth itself grows by the speed band (9 m an hour at up to 1.8 kn, 3.6 m up to 3.3 kn, none faster, to 300 m; *reference*); depth orders are taken as usual and no water seeps in (`depth/trim-snorkel-and-crash-dive.md`) | off | `[DIVING] SilentDepthCreep` (OAE true) |
| `silent_creep_depth` | the keel depth (m) below which the creep acts | 100 (`physics::vertical::CREEP_DEPTH`, *reference*) | `[DIVING] SilentCreepDepth` (OAE 100, *reference*) |
| `electric_floor_kw` | least draw of the first electric screw while the screws turn (`orders-and-power.md`, "Battery") | 0 | `[BATTERY] ElectricFloorKw` (OAE and GWX 22) |
| `charge_push` | near depth charges push the boat off her depth (`damage.md`, "Jolt") | 0 | `[DIVING] ChargePush` (GWX 3 m, *guess*) |
| `air_homing` (`AirHoming { from, search, hull_share }`) | aircraft homing torpedoes (`aircraft.md`) | none | `[AIRCRAFT] HomingTorpedoFrom`, `HomingTorpedoSearch`, `HomingTorpedoHullShare` (OAE 19430701, 600 s, 0.75; profile) |
| `fixed_front_radar` | a fixed forward radar beside a rotating one (`sensors-radar.md`, "Radar") | off | `[SENSORS] FixedFrontRadar` (OAE true), held only while the optional mod that `[SENSORS] FixedFrontRadarMod` names is laid over the data (`opensh_app::mod_options::applied`; OAE's tower option, off by default; empty: no mod needed) |
| `periscope_max_speed` | periscopes (lowered above it, "Periscopes") | none | `[SENSORS] PeriscopeMaxSpeed` (knots; OAE 7.5, GWX 7.0; the packs' patch settings file `Val19`) |
| `periscope_blur_speed` | periscope view blurred above it ("Periscopes") | none | `[SENSORS] PeriscopeBlurSpeed` (knots; OAE 5.0, GWX 4.5; the patch settings file `Val18`) |
| `air` (`supplies::AirModel`) | the air aboard ("Supplies") | CO2, 40 h | `[AIR] OxygenModel`, `RenewableFactor`, `BottledFactor` (OAE oxygen, 3.5, 1; GWX oxygen, 2, 2.5; profile) |
| `sensor_factors` (`sensors::factors::SensorFactors`) | enemy sensors by year, near the surface, shallow water, thermal layers, moonlight, the enemy's night light factor (`sensor-factors.md`) | none | none: OAE's global tuning file in `data/Cfg/` (data), read in `opensh::profile::sensor_factors`; the random options `[SENSORS] RandomSonar`, `RandomThermocline` (OAE 0.15, 0.25; *our choice*) |
| `random_start_weather` | a patrol's starting weather (`sensors-light-weather.md`, Weather: Random start) | off (the campaign layer's) | `[WEATHER] RandomStart` (OAE true; profile) |
| `polar_wind_floor` | the lowest wind of a weather change in far northern waters (`sensors-light-weather.md`, Weather: Changes) | 7.5 m/s (stock, GWX) | `[WEATHER] PolarWindFloor` (OAE 5) |
| `radar_resumes_after_waves` | the boat's radar after high waves (`sensors-radar.md`, Radar: High waves) | off (stays off) | `[SENSORS] RadarResumesAfterWaves` (OAE, GWX true; profile) |
| `pack_type_depth` | the player's radar off below her type's depth and after a load (`sensors-radar.md`, Radar: Type depth and loads); the fog warning's depth gate (`attention.md`) | none | `[SENSORS] PackTypeDepth` (OAE, GWX II 12, VII 13, IX 13.6, XXI 16 m; *reference*) |
| `pack_eye` | the wolfpack eye: an enemy visual record of 29 999 m sees by distance and weather level alone (`sensors.md`, Detection rule: Wolfpack eye) | none (an ordinary eye) | `[SENSORS] PackEyeNear`, `PackEyeFar`, `PackEyeCertain`, all three or none (OAE, GWX 1000 m, 6000 m, 10 000; *reference*) |
| `night_visibility` | the night-vision factor, only with the pack option `pack_night_vision_cut` (off in every set): the player's lookouts' visibility × a factor ramping from 1 at sun height 0° to this at −15°; never the enemy's eyes (`sensors-light-weather.md`, Night-vision cut) | 1 | `[SENSORS] NightVisibility` (OAE and GWX 0.5; the patch settings file `Val2`) |

Tests: `tuning.rs` unit
tests, `tests/it/tuning.rs`.

## Tunables

Module `tunables` (`src/crates/opensh-sim/src/tunables.rs`). OpenSH's own constants (reference
targets, guesses, choices, tunings and fits) that a run may override, each a named entry of one registry, so every
such value is listed, bounded and testable. Values the data carries are never registered: they
are read from the data (`instructions/code-conventions.md`, Layering).

- **Registry** (`REGISTRY`, one `TunableDef` per entry): a stable key `<area>.<name>`, the
  default, the bounds an override must keep, the unit, the value marker (*reference*, *guess*,
  *ours*, *tuning*, *our fit*) and one line on what it does. Each entry has a typed id (`Tunable`);
  systems read `state.tunables.get(Tunable::...)`, never a string key on the tick.
- **Overrides** (`Tunables`, in `SimState::tunables`, set with `SimState::set_tunables` before
  the first tick): only the values a run changes; empty by default, which is every default.
- **Override file** (`--tune <file>`, the scenario file's `tune` line; headless only, the window
  never reads one): one `key = value` per line, `#` starts a comment. An unknown key, a value
  that is not a number or lies outside the bounds, and a key given twice stop the start. The
  key of a tunable that was removed (`sensors.periscope_raise_factor`) is skipped with a
  warning, here and in a save (`tunables::REMOVED`).
- `opensh --list-tunables` prints the registry: key, default, bounds, unit, marker, meaning.
- **Saved** in the sim save's `tunables` member (key → value) only when not empty, so a replay
  or a patrol save of a tuned run reproduces it; a save without the member has no overrides, one
  with an unknown key (other than a removed one) or a value out of bounds is refused. A run's trace header lists them
  (`../game/running.md`, "Trace").

| Key | Default | Bounds | Unit | Marker | Read by |
|-----|---------|--------|------|--------|---------|
| `sensors.corridor_margin` | 50 | 0–500 | m | *reference* | hulls blocking an enemy eye: the sight corridor's extra width at the observer's end (`sensors.md`, "Hulls block sight"; `sensors::blocking::CORRIDOR_MARGIN` is the default) |
| `sensors.charge_deafening_time` | 60 | 0–600 | s | *guess* | how long a depth-charge burst deafens hydrophones and sonars within 400 m with the extra `charge_deafening`, in a set whose tuning gives no time (`sensors::acoustic::disturbance_time`; `DISTURBANCE_TIME` is the default) |
| `sensors.near_surface_max_wind` | 15 | 1–50 | m/s | *reference* | the wind at which the enemy impairment's near-surface hydrophone share is full, none in a calm (`sensor-factors.md`, Near the surface; `sensors::impairment::NEAR_SURFACE_MAX_WIND` is the default) |
| `sensors.moon_albedo` | 1 | 0–10 | × | *reference* | the multiplier on the cube of the moon's phase brightness in the enemy's night light factor, the share capped at 1 after it: a half moon an eighth of a full one (`sensor-factors.md`, Night light factor; `sensors::factors::MOON_ALBEDO` is the default) |
| `weapons.deck_work_enemy_range` | 10000 | 0–100000 | m | *guess* | with the extra `deck_work_enemy_watch`: how near an enemy the boat holds stops her deck transfer (`weapons/torpedo-room.md`, Stores and moves; `DECK_WORK_ENEMY_RANGE` is the default) |
| `sensors.ping_betrayal_reach` | 1.5 | 0–5 | × | *guess* | how far a manual ping or an echo sounding betrays the boat with the extra `ping_betrayal`, as a multiple of the sonar's range (`sensors-periscopes-acoustic.md`, Player sonar; `PING_HEARD_FACTOR` is the default) |
| `sensors.terrain_sample_step` | 100 | 10–1000 | m | *ours* | the spacing of the terrain samples along a player sensor's line of sight (`sensors.md`, Terrain; `sensors::terrain_mask::SAMPLE_STEP` is the default) |
| `sensors.terrain_target_share` | 0.3 | 0–1 | × | *reference* | the share of a target's height above the sea at which a player sensor's line of sight over the terrain ends (`sensors.md`, Terrain; `sensors::terrain_mask::TARGET_SHARE` is the default) |
| `sensors.searchlight_unrecorded_half_angle` | 10 | 0.5–45 | deg | *guess* | half the opening a searchlight without a lamp record (a shore site's) lights within (`searchlights.md`, Beam; `searchlight::UNRECORDED_HALF_ANGLE_DEG` is the default) |
| `physics.crew_trim_capacity` | 0.015 | 0–0.1 | × | *guess* | the crew's trim water against flood water, a share of the submerged mass, with the extra `crew_trim_compensation` (`depth/trim-snorkel-and-crash-dive.md`, Out of trim; `physics::vertical::TRIM_CAPACITY`) |
| `physics.crew_trim_flood_rate` | 100 | 0–1000 | kg/s | *guess* | how fast that trim water floods in (`physics::vertical::TRIM_FLOOD_RATE`) |
| `physics.crew_trim_silent_slip` | 20 | 0–200 | m | *guess* | rigged for silent running, the crew pumps its trim water anyway this far past the ordered depth (`physics::vertical::SILENT_PUMP_SLIP`) |
| `physics.hit_second_shove` | 1 | 0–3 | × | *guess* | a torpedo hit's second shove on the struck hull, a second after the first, as a share of the first (`weapons/firing-and-runs.md`, Hits; `physics::impulse::SECOND_SHOVE_SHARE` is the default) |
| `physics.hit_kick` | 0.5 | 0–3 | × | *guess* | a torpedo hit's vertical kick upward at the hit point, 0.3 s after the first shove, as a share of the torpedo's impulse (`physics::impulse::KICK_SHARE` is the default) |
| `supplies.torpedo_air` | 0.01 | 0–0.1 | × | *guess* | HP air a torpedo launch takes, a share of the bank, with the extra `air_costs` (`supplies.md`, Compressed air; `supplies::TORPEDO_AIR`) |
| `supplies.diesel_start_air` | 0.005 | 0–0.1 | × | *guess* | HP air a diesel start takes, with the extra `air_costs` (`supplies::DIESEL_START_AIR`) |
| `supplies.compressor_leak` | 0.02 | 0–0.5 | ×/h | *guess* | HP air a wrecked compressor loses per hour × its damage, with the extra `air_costs` (`supplies::AIR_LEAK_RATE`) |
| `damage.realistic_vulnerability` | 1.5 | 1–4 | × | *guess* | the player's boat takes this much more damage with "Realistic vulnerability" on, only with the extra `realistic_damage_factors` (`damage.md`, Realistic vulnerability; `damage::REALISTIC_VULNERABILITY` is the default) |
| `damage.realistic_sinking_factor` | 3 | 1–10 | × | *guess* | ships flood this many times slower with "Realistic ship sinking time" on, only with the extra `realistic_damage_factors` (`damage-ships.md`, Sinking pace; `damage::ship::REALISTIC_SINKING_FACTOR` is the default) |
| `damage.lost_hull_opening` | 0.003 | 0–0.05 | × | *our fit* | a lost ship's hull opens to the sea: each compartment takes a hole of this share of its length × the beam at the keel (`damage-ships.md`, Loss; `damage::ship::LOST_OPENING` is the default) |
| `damage.half_opening` | 0.066 | 0–0.5 | × | *our fit* | each half of a ship broken in two takes the sea at its broken end through this share of beam × draught (`damage-ships.md`, Sinking motion; `damage::keel::halves::HALF_OPENING` is the default) |
| `damage.girder_share` | 0.44 | 0.05–1 | × | *guess* | a contact hit within 0.15 L of midships breaks a ship under 120 m without keel data once her damage reaches this share of her hit points (`damage-ships.md`, Break; `damage::ship::GIRDER_SHARE` is the default) |
| `asw.attack_star_interval` | 60 | 10–3600 | s | *guess* | Hard escorts: how often an attacking escort fires a star shell at night (`escorts/contacts-and-crews.md`, Star shells; `asw::escort::STAR_INTERVAL_ENGAGED` is the default) |
| `asw.listener_standoff` | 300 | 0–500 | m | *ours* | how close the listener of an attack plan comes to the remembered contact (`escorts/hunt-and-plans.md`, Group roles; `asw::escort::LISTENER_STANDOFF` is the default) |
| `asw.group_share_radius` | 20000 | 0–100000 | m | *guess* | with the extra `escort_group_sharing`: how far from the ship that holds a contact another escort group's leader takes it (`escorts/hunt-and-plans.md`, Group sharing; `asw::escort::GROUP_SHARE_RADIUS` is the default) |
| `asw.group_share_error` | 1000 | 0–10000 | m | *guess* | with the extra `escort_group_sharing`: the most a receiving group's reported fix lies off the passing ship's own (`escorts/hunt-and-plans.md`, Group sharing; `asw::escort::GROUP_SHARE_ERROR` is the default) |
| `ai.coast_progress_time` | 1200 | 60–7200 | s | *guess* | how long an AI ship following a coast may come no nearer her waypoint before she takes the next one (`ai.md`, AI, Coast; `ai::COAST_PROGRESS_TIME` is the default) |
| `avoid.coast_probe` | 3000 | 500–20000 | m | *guess* | how far the rays reach that choose the side an AI ship rounds the land on (`ai.md`, Collision avoidance, coast routing; `avoid::COAST_PROBE` is the default) |
| `air.homing_check_interval` | 1 | 0.05–60 | s | *guess* | how often an aircraft's homing torpedo checks whether it reaches the boat (`aircraft.md`, Homing torpedoes; `air::homing::CHECK_INTERVAL` is the default) |
| `air.sighting_boost` | 1.5 | 1–10 | × | *guess* | with the extra `reactive_air_cover`: the factor on the campaign air sessions' chance in an area just after the boat was sighted there (`../campaign/air-patrols.md`, "Reactive air cover") |
| `air.sighting_decay_days` | 3 | 0.1–60 | d | *guess* | with the extra `reactive_air_cover`: the days over which that factor falls back to 1, linearly |
| `guns.ai_ranging_start` | 10 | 1–50 | × | *guess* | with the extra `ai_gunnery_warmup`: the factor on an AI surface gun's laying errors at its first volley at a target (`guns.md`, "AI gunnery") |
| `guns.ai_ranging_volleys` | 40 | 1–400 | volleys | *guess* | with the extra `ai_gunnery_warmup`: the volleys at one target after which those errors are settled |
| `guns.ai_elevation_error` | 0.0015 | 0–0.05 | rad | *guess* | with the extra `ai_gunnery_warmup`: an AI gun's added elevation error (σ) for the default crew rating |
| `hq.hull_trouble` | 0.5 | 0–1 | × | *guess* | the hull integrity below which headquarters' status answer counts the boat in trouble (the packs; a run's override wins over the profile's `[HQ REPLIES] HullTrouble`, `../campaign/careers/requests-at-sea.md`, "Status report") |
| `hq.fuel_trouble` | 0.25 | 0–1 | × | *guess* | the fuel share below which the same answer counts the boat in trouble (`[HQ REPLIES] FuelTrouble`) |
| `map.degree_label_inset` | 12 | 0–200 | px | *guess* | how far in from the navigation chart's edge its degree labels stand (layout pixels) where a data set draws them and its profile gives no `[MAP] DegreeLabelInset` (`../game/map-inks-and-tools.md`, "The chart's inks by data set"; no set's profile gives the key, so this default is the packs' inset); the map reads the default when the profile is read, a run's override does not reach the map |
| `stream.straggle_distance` | 5000 | 500–100000 | m | *ours* | a unit of a campaign group in play farther than this from its station in the formation (without one: from the formation's centre) is split into a group of its own that streams by its own position (`../campaign/layers.md`, "Streaming"; `opensh_campaign::STRAGGLE_DISTANCE_M` is the default) |
| `stream.stopped_speed` | 0.25 | 0–5 | m/s | *ours* | a unit of a campaign group in play slower than this while its formation sails on has stopped and is split off the same way (`opensh_campaign::STOPPED_SPEED_MS` is the default) |
| `weather.wind_rand_step` | 5 | 0–15 | m/s | *ours* | with the extra `mission_weather_as_written`: the wind one step of a mission's `WindRand` lets it drift from the start wind (the file gives steps, not m/s; `sensors-light-weather.md`, Weather, "Rules"; `weather::WIND_RAND_STEP` is the default) |

Adding a tunable: one line in the `tunables!` list (doc line, variant, key, default, bounds, unit,
marker), the system reading `state.tunables.get(..)` instead of the constant, and a row here.

Tests: `tunables.rs` unit tests (registry order and bounds, the file's rules, the saved form).
