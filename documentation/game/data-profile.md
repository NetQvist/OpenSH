# Game: data profile

## Data profile

`profile.rs`: the data opens with `opensh_app::data::open_layers` (`--data`,
`--mod`; else `OPENSH_DATA` and `OPENSH_MODS`), the profile is `--profile`, else
`OPENSH_PROFILE`, else detected (`opensh_app::profile::choose`), with the user's override
file next to the settings file. From the data set:

- Time compression limits (`CompressionLimits`, `opensh_app::profile::time_compression_limit`:
  `Main.cfg [TIME COMPRESSION]` in the mod packs, the profile's values for stock):
  `EnemyDetected` caps on an enemy ship contact, `AirEnemyDetected` on an aircraft,
  `CriticalDamage` on damage and collisions (the simulation's own cap for every other
  attention event; a new contact cuts once, damage holds while it lasts), `LandProximity` near land,
  `HunterState` while detected, `CrewEfficiency` with a worn-out station (the game-side
  ceilings, `simulation/attention.md`), `PrayState` (applied: hunted by an escort, depth-charged, or in the hunted state,
  `simulation/attention.md`, "Hunted state"), the switches
  `SoundEffects`, `CharacterAnim` and `Particles` (above them one-shot sounds off, the crew's
  clips played out and held, particles off), `3DRender` above which only the navigation map runs
  (*Likely*; default 32), `Maximum` (default 1024); a key no set has falls back to stock's
  value. The simulation thread applies the caps and ceilings (`SimControl::Limits`), the
  window the switches.
- Optics (`read_optics`, held by each view, `View::optics`): zoom levels and field angle of the attack
  and observation periscopes, the UZO and the binoculars from `data/Library/Cameras.dat`
  (`Optical.ZoomLevels`, `CameraParams.AngularAngle` of the `_Dummy_Cam_*` nodes); the
  stock values where a node has none. With them the profile's `[OPTICS] EngineReticle`
  (`engine_reticle` → `EngineReticle` (`opensh_ui::hud::engine_reticle`), on every optic
  and on the layout HUD, `SetRules::engine_reticle`: the marks the engine draws over the
  view; stock `all`, OAE `none`, GWX `centre,stadimeter`, *reference*;
  `game/periscope-and-tdc.md`, "Engine-drawn reticle").
- Interface and controls (`SetRules`): `[OPTICS] StopwatchItem` (`stopwatch_items`: the
  layout's item ids that work the stopwatch, bound when the HUD loads; OAE and GWX
  `0x260D0004,0x2B0D0004`, stock none) and `[CONTROLS] MouseLookFactor`
  (`mouse_look_factor`: the mouse-look turn per pixel, set on the window's `DragLook`;
  stock and OAE 1, GWX 0.5, *reference*; `game/controls.md`).
- Map (`SetRules::map_tools`, handed to the map when a mission loads): `[MAP] ToolDecimals`,
  `RulerMarks` (`tool_style`) and the chart's inks (`map_colours` → `opensh_map::MapColours`):
  `ToolColour`, `DrawnColour`, `CourseColour` (stock and GWX `136,18,18`, `17,17,17`,
  `30,31,31`; OAE `128,20,19`, `64,58,52`, `12,0,117`, *reference*), `EquatorColour`,
  `MeridianColour`, `DegreeLabelColour`, `DegreeLabelInset` (stock none: the chart's own
  translucent lines, no degree labels; OAE and GWX `255,0,0`, `0,0,255`, labels in the course
  colour, *guess*; no profile gives the inset, the tunable's 12 px holds;
  `game/map-inks-and-tools.md`, "The chart's inks by data set").
- Simulation tuning (`load_tuning` → `opensh_sim::tuning::Tuning`, set on the scenario's
  state before the simulation thread starts, headless before the first tick): the attention
  caps (`EnemyDetected`, `CriticalDamage`, `RadioReport` for a reached depth); the
  depth-charge disturbance time from a data set's global tuning file in `data/Cfg`
  (`opensh_app::profile::GlobalTuning`, the OAE data), else `[SENSORS] DisturbanceTime`;
  `[SENSORS] HydrophoneBlockDepth` (the player's hydrophone block by boat type,
  `II:7.7,VII:9,IX:9.5,XXI:8.5` in OAE, *reference*, empty in stock, none in GWX; the older
  key `HydrophoneDeafOnSnorkel` still loads, true with OAE's depths), `RandomSonar`,
  `RandomThermocline`, `PackTypeDepth`
  (the packs' depth per boat type, `II:12,VII:13,IX:13.6,XXI:16` in OAE and GWX,
  *reference*: the player's radar off below it and after a load, the fog warning's gate),
  `FixedFrontRadar` with `FixedFrontRadarMod` (OAE: only while its optional tower mod, the
  option the profile's `FixedFrontRadarMod` names, is laid over the data;
  `simulation/sensors-radar.md`);
  `PackEyeNear`, `PackEyeFar`, `PackEyeCertain` (the packs' wolfpack eye, `1000`, `6000`,
  `10000` in OAE and GWX, *reference*, all three or none: `simulation/sensors.md`,
  "Detection rule"; stock.ini lists them empty);
  `[WEATHER] RandomStart`, `PolarWindFloor` and the weather's rules (`FixedIntervalHours`,
  `RandomFirstChange`, `ChangeAtStart`, `WindPastMax`, `StormEnd`, `LeastWind`;
  `simulation/sensors-light-weather.md`, "Weather"); `[REPAIR] EquipmentFactor`,
  `RealisticFactor`; `[DAMAGE] DieselOverload` (the diesel overload rule, absent = off: both
  packs ship it off; its values are the patch settings file's); `[BATTERY] ElectricFloorKw`;
  `[DIVING] SilentDepthCreep`, `SilentCreepDepth` (OAE: the silent-running depth creep below
  100 m keel, *reference*; a profile that still names `[REPAIR] SilentSeepageDepth` or
  `SilentSeepageRate` loads with a note in the log, the keys are not read);
  `[TORPEDOES] FailurePeriods`, `WaveDepthFailure`, `StormReloadDepth` (the patch settings
  file's `Val24` first; the storm wind is each boat's own `StormConditions`),
  `ExternalReloadSpeedCap`/`ExternalReloadSecure`;
  `[COMPRESSION RULES] FogChange`, `FogChangeNearSurface` (true in both packs: the cut
  follows the watch's fog warning, `simulation/attention.md`). (The crew's rest and
  decoration rules are the same in every set, no profile keys: `simulation/crew.md`.) The game's own
  compression rules (`CompressionLimits`: `[COMPRESSION RULES]` `RadioMessage` (campaign
  news: stock 1, the packs `none`), minimum key, `DialogLaterCap` (OAE 128, GWX `none`) and
  `DialogResetHours`, fatigue) and the officers' report rules (`report_rules` → `opensh_gamesound::events::ReportRules`,
  `[REPORTS]`, set at data opening), the living world's switches (`world_rules` →
  `opensh_campaign::world::WorldRules`: `[CAMPAIGN WORLD] InterceptOrders`, `Wolfpacks`,
  `PackReports` (the fewest and most contact reports to a wolfpack, 2,12 in both packs,
  *reference*; default 2,24; `world::PackRules::reports`), `BoatKillReports`,
  `GroundingFogLevel`, `CamOneFlight` (GWX), `[REPORTS] ContactReportInterval`,
  `[RESUPPLY] PackTanker` and the U-tanker's values `TankerMinDays`, `TankerFuelShare`,
  `TankerMaxTorpedoes`, `TankerMaxWind`, `TankerHull` (`tanker_rules` →
  `world::ResupplyRules`: 14 days, 0.3 of the tanks, 4, 10 m/s, 5,20 % in both packs,
  *reference*); `campaign/living-world.md`; and `[HQ REPLIES] AcknowledgementOneIn`,
  `SmallBandShare`, `HullTrouble`, `FuelTrouble` → `opensh_campaign::career::hq::HqReplyRules`,
  headquarters' status answer in the packs, `campaign/careers/requests-at-sea.md`; and
  `[GRID CHANGE] Areas`, the new-grid table of a grid request: rows separated by `|`, each
  `<keys>: <grids>`, keys the leading letters of the current grid or `*`, read once with
  the world rules (`WorldRules::grid_areas`, `opensh_campaign::career::requests::GridAreas`;
  a user's override file sets it like any other key) and handed to the run
  (`CareerRun::set_grid_areas`); no profile ships a table, the flotilla's patrol pool
  stands in) come from the same files
  (keys). Keys a
  profile lacks keep the stock defaults.
- Pack options: the data set's optional rules in the simulation tuning are pack options
  (`simulation/fidelity.md`, "Pack options"), each with the state the data profile ships it
  in. `load_tuning` keeps the values of every option the profile carries, also of those it
  ships off (GWX's snorkel winds and periscope speeds, both packs' diesel overload, GWX's
  failure periods for the failure at firing), and `install_tuning` applies the player's
  choices once when a game starts or loads. With every default the tuning is the one the
  profile ships. Shipped state by set (data first, else the profile's keys; stock carries
  none):

  | Option | OAE | GWX |
  |--------|-----|-----|
  | `pack_repair_time`, `pack_collision_damage`, `pack_storm_reload` | on | on |
  | `pack_range_rounding`, `pack_fog_warning`, `pack_oxygen`, `pack_weather_rules`, `pack_deck_reload`, `pack_electric_floor` | on | on |
  | `pack_snorkel_rule`, `pack_periscope_speed`, `pack_torpedo_launch_failure` | on | off |
  | `pack_hydrophone_block`, `pack_silent_depth_creep`, `pack_random_start_weather`, `pack_random_sensors` | on | not carried |
  | `pack_charge_push`, `pack_wind_cuts_orders` | not carried | on |
  | `pack_diesel_overload`, `pack_night_vision_cut` | off | off |
  | `pack_air_homing_torpedoes` | off | not carried |

  The compression rules, the officers' report rules and the living world's switches stay
  fixed per data profile.

Mission and career dates set the simulation's torpedo date (`WeaponsConfig::date`: dated
pistol and depth faults).
