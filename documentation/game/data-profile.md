# Game: data profile

## Data profile

`profile.rs` (ADR 0019): the data opens with `opensh_app::data::open_layers` (`--data`,
`--mod`; else `OPENSH_DATA` and `OPENSH_MODS`), the profile is `--profile`, else
`OPENSH_PROFILE`, else detected (`opensh_app::profile::choose`), with the user's override
file next to the settings file. From the data set:

- Time compression limits (`CompressionLimits`, `opensh_app::profile::time_compression_limit`:
  `Main.cfg [TIME COMPRESSION]` in the mod packs, the profile's values for stock):
  `EnemyDetected` caps on an enemy ship contact, `AirEnemyDetected` on an aircraft,
  `CriticalDamage` on damage and collisions (the simulation's own cap for every other
  attention event), `3DRender` above which only the navigation map runs (*Likely*;
  default 32), `Maximum` (default 1024). The simulation thread applies them
  (`SimControl::Limits`).
- Optics (`read_optics`, `periscope::set_optics`): zoom levels and field angle of the attack
  and observation periscopes, the UZO and the binoculars from `data/Library/Cameras.dat`
  (`Optical.ZoomLevels`, `CameraParams.AngularAngle` of the `_Dummy_Cam_*` nodes); the
  stock values where a node has none.
- Simulation tuning (`load_tuning` → `opensh_sim::tuning::Tuning`, set on the scenario's
  state before the simulation thread starts, headless before the first tick): the attention
  caps (`EnemyDetected`, `CriticalDamage`, `RadioReport` for a reached depth); the
  depth-charge disturbance time from a data set's global tuning file in `data/Cfg`
  (`opensh_app::profile::GlobalTuning`, the OAE data), else `[SENSORS] DisturbanceTime`;
  `[SENSORS] HydrophoneDeafOnSnorkel`, `RandomSonar`, `RandomThermocline`;
  `[WEATHER] RandomStart`; `[REPAIR] EquipmentFactor`, `RealisticFactor`;
  `[TORPEDOES] FailurePeriods`, `WaveDepthFailure`, `StormReloadWind`/`StormReloadDepth`;
  `[COMPRESSION RULES] FogChange`; `[CREW] IdleEnginesRest`, `FatigueImmune`,
  `FatigueImmuneQualified`. The game's own
  compression rules (`CompressionLimits`: `[COMPRESSION RULES]` radio, minimum key, dialog,
  fatigue) and the officers' report rules (`report_rules` → `opensh_gamesound::events::ReportRules`,
  `[REPORTS]`, set at data opening), the living world's switches (`world_rules` →
  `opensh_campaign::world::WorldRules`: `[CAMPAIGN WORLD] InterceptOrders`, `Wolfpacks`,
  `BoatKillReports`, `GroundingFogLevel`, `[REPORTS] ContactReportInterval`, `[RESUPPLY]
  PackTanker`; `campaign/living-world.md`) and the transfer rule (`transfer_service`,
  `[CAREER] TransferService`; `campaign/careers.md`) come from the same files
  (keys: ADR 0019; per pack: `notes/content/mods/oae-behaviour.md`, `notes/content/mods/gwx-behaviour.md`). Keys a
  profile lacks keep the stock defaults.

Mission and career dates set the simulation's torpedo date (`WeaponsConfig::date`: dated
pistol and depth faults).
