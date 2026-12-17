# Tuning

## Tuning (per data set)

Module `tuning` (`src/crates/opensh-sim/src/tuning.rs`; ADR 0019 step 3). Values and switches
the data cannot express but a data set expects of its engine (the mod packs' executable
patches). The simulation never asks which set runs: the executable resolves each value (data
first, then `opensh-app/profiles/<id>.ini`) and calls `SimState::set_tuning` before the first
tick. `Tuning::default()` is stock: every default equals the constant it replaces, so runs
without tuning are unchanged.

| Field | Used by | Stock | Profile key |
|---|---|---|---|
| `attention` (`AttentionCaps`) | "Attention" | the constants | `[TIME COMPRESSION]` (data `Main.cfg` in the packs) |
| `attention.fog_change`, `attention.fog_change_near_surface` | "Attention": fog setting in or lifting | none | `[COMPRESSION RULES] FogChange`, `FogChangeNearSurface` (OAE 16 near the surface, GWX 16) |
| `crew` (`CrewTuning`) | crew fatigue ("Crew"): idle engine room as rest space, immunity by the German Cross | off, nobody | `[CREW] IdleEnginesRest` (GWX), `FatigueImmune` (OAE officers, GWX all), `FatigueImmuneQualified` (OAE) |
| `disturbance_time` | acoustic sensors | 60 s | `[SENSORS] DisturbanceTime` (OAE: data) |
| `hydrophone_deaf_on_snorkel` | acoustic sensors | off | `[SENSORS] HydrophoneDeafOnSnorkel` |
| `equipment_repair_factor`, `realistic_repair_factor`, `repair_estimate_step` | damage control (equipment repairs only; every repair with realistic repair on; the page's compartment clocks) | 1, 2, none | the patch settings file `Val1` (packs: 60, data) else `[REPAIR] EquipmentFactor`; `[REPAIR] RealisticFactor`; `[REPAIR] EstimateStep` (OAE, GWX: 3600 s) |
| `silent_seepage` (`SilentSeepage { depth, rate }`) | damage (`boat_upkeep`: while rigged for silent running below `depth` keel, `rate` × √(keel / depth) m³/s seeps in, shared by the intact compartments; the boat grows heavy until the crew pumps anyway, "Physics") | none | `[REPAIR] SilentSeepageDepth`, `SilentSeepageRate` (OAE 100 m, 0.0002 m³/s = `damage::SILENT_SEEPAGE_RATE`, a guess) |
| `torpedo.failure_periods`, `torpedo.wave_depth_failure` | torpedo failures | history, off | `[TORPEDOES] FailurePeriods`, `WaveDepthFailure` |
| `storm_reload` | tube reloads (`weapons::reload_rates`: stop while wind ≥ `wind` and the boat's depth < `depth`) | none | `[TORPEDOES] StormReloadWind`, `StormReloadDepth` |
| `dive_waits_for_transfer` | dive orders while a deck transfer runs (`physics::refuse_dives`, "We must wait N minutes to dive") | off | `[TORPEDOES] DiveWaitsForTransfer` (OAE, GWX true) |
| `external_reload` (`ExternalReload { slow_only, secure }`) | deck transfers (`weapons`, "Deck containers"): only at Ahead Slow or slower; an enemy coming near or a crash dive breaks the transfer off, and dives wait a drawn securing time | none | `[TORPEDOES] ExternalReloadSlowOnly`, `ExternalReloadSecure` (OAE, GWX: true, 240,780 s; mod-pack documentation) |
| `crash_dive_keel` | crash dive in shallow water (`depth.md`, "Crash dive in shallow water") | none | data first: OAE's global tuning file `Minimum depth under keel crash dive` (4 m) with its switch; else `[DIVING] CrashDiveKeel` |
| `silent_depth_creep` | silent running below the seepage depth: the ordered depth follows the boat down (`depth.md`) | off | `[DIVING] SilentDepthCreep` (OAE true) |
| `charge_push` | near depth charges push the boat off her depth (`damage.md`, "Jolt") | 0 | `[DIVING] ChargePush` (GWX 3 m, *guess*) |
| `air_homing` (`AirHoming { from, search, hull_share }`) | aircraft homing torpedoes (`aircraft.md`) | none | `[AIRCRAFT] HomingTorpedoFrom`, `HomingTorpedoSearch`, `HomingTorpedoHullShare` (OAE 19430701, 600 s, 0.75; mod-pack documentation) |
| `fixed_front_radar` | a fixed forward radar beside a rotating one (`sensors-radar.md`, "Radar") | off | `[SENSORS] FixedFrontRadar` (OAE true) |
| `periscope_max_speed` | periscopes (lowered above it, "Periscopes") | none | `[SENSORS] PeriscopeMaxSpeed` (knots; OAE 7.5, GWX 7.0; the packs' patch settings file `Val19`) |
| `periscope_blur_speed` | periscope view blurred above it ("Periscopes") | none | `[SENSORS] PeriscopeBlurSpeed` (knots; OAE 5.0, GWX 4.5; the patch settings file `Val18`) |
| `air` (`supplies::AirModel`) | the air aboard ("Supplies") | CO2, 40 h | `[AIR] OxygenModel`, `RenewableFactor`, `BottledFactor` (OAE oxygen, 3.5, 1; GWX oxygen, 2, 2.5; mod-pack documentation) |
| `sensor_factors` (`sensors::factors::SensorFactors`) | enemy sensors by year, near the surface, shallow water, thermal layers, moonlight (`sensor-factors.md`) | none | none: OAE's global tuning file in `data/Cfg/` (data), read in `opensh::profile::sensor_factors`; the random options `[SENSORS] RandomSonar`, `RandomThermocline` (OAE 0.15, 0.25; *our choice*) |
| `random_start_weather` | a patrol's starting weather (`sensors-light-weather.md`, Weather: Random start) | off (the campaign layer's) | `[WEATHER] RandomStart` (OAE true; mod-pack documentation) |
| `polar_wind_floor` | the lowest wind of a weather change in far northern waters (`sensors-light-weather.md`, Weather: Changes) | 7.5 m/s (stock, GWX; twoteam/behaviour_spec_two_team.md 5.1 (A)) | `[WEATHER] PolarWindFloor` (OAE 5) |
| `radar_resumes_after_waves` | the boat's radar after high waves (`sensors-radar.md`, Radar: High waves) | off (stays off) | `[SENSORS] RadarResumesAfterWaves` (OAE, GWX true; mod-pack documentation) |
| `night_visibility` | every visual range × (1 − (1 − value) × (1 − daylight)), for every observer: the player's lookouts and the enemy's (the observed choice) | 1 | `[SENSORS] NightVisibility` (OAE and GWX 0.5; the patch settings file `Val2`) |

Per pack: `notes/content/mods/oae-behaviour.md`, `notes/content/mods/gwx-behaviour.md`. Tests: `tuning.rs` unit
tests, `tests/it/tuning.rs`.
