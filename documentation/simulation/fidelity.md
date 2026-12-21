# Fidelity

Module `fidelity` (`src/crates/opensh-sim/src/fidelity.rs`). Where OpenSH offers more than one
behaviour for something that changes the balance of play, the fidelity setting chooses which one
runs. It lives in `SimState::fidelity` (set with `SimState::set_fidelity` before the first tick),
is saved with the simulation (`../saves.md`, "What is in it") and so travels with patrol saves and
replays (`../game/replays.md`).

The setting has three parts:

- a **profile**, which gives every extra its default;
- the **escort doctrine**, how escorts hunt;
- **overrides**: switches set on or off whatever their default says.

Beside them it holds the **pack defaults** (`Fidelity::pack_defaults`): the pack options the
data profile carries, each with the state the data profile ships it in. They are filled from the
data set's tuning when a game starts or loads (`opensh::profile::install_tuning`,
`Tuning::pack_defaults`), never saved, and no part of the setting's equality: the same data
gives the same defaults.

Systems ask `Fidelity::on(Switch)`: the override if there is one, else the switch's default
(`Fidelity::default_of`: an extra's by the profile, a pack option's by the pack defaults, off
where the data profile does not carry it). Each switch's row below names the system that reads
it. The escort doctrine is read by the escorts (below).

Units never damage or sink themselves, stall or loop in any setting: such behaviour is never
offered behind a switch (*ours*). Faults that go against what the data says (a misread flag, a
condition testing the wrong value) are fixed in every setting and never behind a switch either.

## Profiles

| Profile | Text name | Switches on by default |
|---------|-----------|------------------------|
| Faithful (the default) | `faithful` | no extra; the pack options as the data profile ships them |
| OpenSH+ | `opensh+` (also `opensh_plus`) | the extras; the pack options as the data profile ships them |

Other profile names are refused.

## Escort doctrine

| Doctrine | Text name | Meaning |
|----------|-----------|---------|
| Faithful (the default) | `faithful` | the escorts' standard hunt: random rack and K-gun clocks, a lead by crew skill, a remembered contact that drifts to a stop, measured attack speeds, waiting escorts stopped, 15 kt searches; a convoy's screen keeps station, sweeping out now and then (`convoys.md`, "Screen") |
| Hard | `hard` | a harder hunt (*ours*): sticks centred on the aim, a full intercept lead, tracks kept from bearings, committed flank runs, band-working while waiting or reacquiring, a star shell a minute while attacking; a convoy's screen weaves about its stations |

The escorts read the doctrine as a table (`asw::Tactics::of`, `asw::Tactics::in_force`;
`escorts/hunt-and-plans.md`, "Escort doctrine", has every row). The listener tactic, the
star-shell hold-back, the torpedo alarm's datum and the rules that keep escorts from hurting
themselves, stalling or circling are the same under both.

## Switch kinds

| Kind | Default |
|------|---------|
| extra | on only in OpenSH+ (OpenSH's own enhancements) |
| pack option | the data profile's shipped state in both profiles unless set (a data set's optional rule; off where the data profile does not carry it) |

Bug fixes are no kind: they apply in every setting and never have a switch.

## Pack options

A data set's optional rules are pack options. The data profile's tuning
(`opensh::profile::load_tuning`, `opensh_sim::tuning::Tuning`; `../game/data-profile.md`)
keeps the values of every option it carries, read from the data first and the profile's keys
after, and the state it ships each in (`Tuning::ship`, `PackOptions`): an option is carried
where its values differ from stock's, and shipped off where the profile's key says so
(`[DIVING] SnorkelRule`, `[SENSORS] PeriscopeRule`, `[DAMAGE] DieselOverload`,
`[TORPEDOES] WaveDepthFailure`, the older `[SENSORS] HydrophoneDeafOnSnorkel`) or for every
set (the night-vision cut and the aircraft's homing torpedoes). The tuning handed over ships
each option in that state.

`Tuning::with_pack_options(&Fidelity)` applies the player's choices: each carried option takes
its carried values when on (its override, else the shipped state) and its neutral values when
off, stock's (`Tuning::default`: repair factor 1, no rounding, no snorkel rule, ...). It runs
once when a game starts and again after a load (`opensh::profile::install_tuning`, from the
window's loading, the headless start and a replay's playback), never per tick. The night-vision
cut and the aircraft's homing torpedoes keep their values in the tuning and are read by their
systems through `Fidelity::on` while the game runs. With every default the tuning is exactly
the shipped one, so a game nobody set apart plays as the data profile ships it. Stock carries
no option.

The profile's other rules stay fixed per data profile: the fixes (the crash dive's tank, the
radar after high waves), the type depths, the wolfpack eye, the data's own switches in its
tuning file (the crash dive's keel water, the random crush depth), and the rules outside the
simulation's tuning (the compression rules, the officers' reports, the living world's
U-tanker, wolfpack reports and headquarters' replies; `../game/data-profile.md`).

## Switches

Each switch has a stable snake-case text name (`--switch <name>=on|off`, the scenario file's
`switch` lines, saves). Unknown names are refused.

| Switch | Kind | When on | Used by |
|--------|------|---------|---------|
| `realistic_damage_factors` | extra | the realistic-vulnerability and realistic-sinking realism switches also scale the damage taken and the sinking time (tunables `damage.realistic_vulnerability`, `damage.realistic_sinking_factor`) | `damage::vulnerability`, the ships' flooding pace (`damage-ships.md`, Sinking pace) |
| `charge_deafening` | extra | every depth-charge burst deafens the sonars and hydrophones near it for a while | `sensors::acoustic::disturbance_time`: the 400 m blanket in any set, for the data set's time (OAE's tuning file, 60 s) or else the tunable `sensors.charge_deafening_time` (60 s); off, no set has it (OAE's charges act through the enemy impairment totals, `sensor-factors.md`, Impairment totals; `sensors-periscopes-acoustic.md`, Disturbance) |
| `crew_efficiency_diving_steering` | extra | the command room's crew efficiency scales diving and steering | `crew::efficiency` (`crew.md`, Diving and Steering): off, 1 for both |
| `crew_trim_compensation` | extra | the crew pumps the trim tanks against flood water and follows the silent-running pump rules | `physics::vertical::crew_trim` (`depth/trim-snorkel-and-crash-dive.md`, Out of trim): off, the trim tanks stay half full |
| `air_costs` | extra | torpedo launches and diesel starts use compressed air, and the compressor leaks | `supplies` (`supplies.md`, Compressed air): off, no such costs |
| `campaign_air_weather` | extra | the weather keeps campaign aircraft on the ground or shortens their patrols | the campaign's air sessions (`opensh::campaign::world::air_options` → `AirSessionOptions::weather`, `../campaign/air-patrols.md`, "Options") |
| `campaign_air_takeoff_delay` | extra | campaign aircraft take off after a delay | the air sessions (`AirSessionOptions::takeoff_delay`) |
| `campaign_air_direction_finding` | extra | direction-finding fixes on the boat's radio messages send campaign aircraft to her | the air sessions (`AirSessionOptions::direction_finding`) |
| `ai_gunnery_warmup` | extra | AI gunners range in with a growing accuracy, with an extra vertical error and the sea's share on the laying | `guns` (`firing::ai_error_scale`, an AI ship's rounds at ships and boats): the ranging (10 × falling to 1 × over 40 volleys at a target), a vertical error and the sea's share on the laying (`guns.md`, "AI gunnery"; tunables `guns.ai_ranging_start`, `guns.ai_ranging_volleys`, `guns.ai_elevation_error`) |
| `aircraft_damage_abort` | extra | a damaged aircraft breaks off its attack | `air` (`aircraft.md`, Damage: at half damage) |
| `auto_repair_team` | extra | the repair team goes to the worst damage without an order | `damage::repair` (`damage-control.md`, "The team's place"): off, the team stays idle until the player sends it |
| `ping_betrayal` | extra | the echo sounding and the boat's own active sonar pings make enemy hydrophones detect her | `sensors::acoustic` (`Command::SonarPing`, `Command::EchoSounding`): every hydrophone within the sonar's range × the tunable `sensors.ping_betrayal_reach` (1.5) detects her (`sensors-periscopes-acoustic.md`, Player sonar, Echo sounding) |
| `merchant_flight` | extra | merchants flee from a threat | `ai` (`ai.md`, Alarm): an alerted unarmed merchant on her own route runs from her threat to 10 km on zig-zag legs; off, she keeps her route (an alerted merchant's flank speed and the torpedo dodge run either way) |
| `convoy_emergency_turns` | extra | a convoy turns away from the side a torpedo hit | `convoy::reactions` (`convoys.md`, Emergency turn): off, the convoy holds its course after a hit (the hit still counts, and members dodge and leave as ever) |
| `convoy_scatter` | extra | a convoy scatters after repeated hits | `convoy::reactions` (`convoys.md`, Scatter): after repeated hits with no escort left, or at a surface raider in sight; off, the convoy never scatters |
| `hq_sinking_replies` | extra | headquarters radios a line on each sinking: a new tonnage category of the patrol, a large single sinking, a wrong ship | the career's kill count (`opensh::campaign::career`, `opensh_campaign::career::hq::replies`; `../campaign/careers/requests-at-sea.md`, "Headquarters' replies"): in the sets whose strings carry the lines (the packs); off, nothing is sent when a ship sinks |
| `deck_work_enemy_watch` | extra | under the packs' deck-reload rule an enemy held near the boat stops the deck transfer and the crew secures the deck | `weapons::stores::deck_work_allowed` (`weapons/torpedo-room.md`, Stores and moves): a hostile ship, aircraft or surfaced boat the boat holds within the tunable `weapons.deck_work_enemy_range` (10 km, *guess*) refuses a transfer (`EnemyNear`) and breaks a running one off like a crash dive; off, only the crash-dive order breaks the work off (name A?) |
| `mid_patrol_refit` | extra | ports, foreign ports and supply ships alongside refit the boat in full (torpedoes, fuel, repairs, guns) and the patrol goes on | the living world's docking (`opensh::campaign::world`, `opensh_campaign::world::DockKind::docks` / `refits`; `../campaign/living-world.md`, "Resupply"): a port's dock prompt and a supply ship lain beside start the 30-minute refit; off, a port's dock prompt only ends the patrol ("Dock at") or lets it go on unrefitted, a supply ship is no docking, and the boat is refitted by ending the patrol; the U-tanker's supply from the end page is the same either way (name and Faithful default A?) |
| `crew_life` | extra | men walk to and from their seats, tired men move slower and faces show the crew's morale and fatigue | the crew figures, a presentation rule read by the game, not the simulation (`opensh::world::crew::Crews::set_life` → `CrewCues::life`, outside and in the rooms; `../rendering/crew-life.md`, "Crew life"): walking at the walking clip's stride, tired men's clips up to 20 % slower, scared faces at low morale and drooping lids; off, men appear and go at their seats, clips play at speed 1 and faces follow the graphs' `FacialChangeSet` and blinks alone |
| `two_pingers_heard` | extra | the player hears the pings of two enemy ships at a time, not one | `sensors::acoustic::ping_sounds` (`PINGING_SHIPS_EXTRA`; `sensors-periscopes-acoustic.md`, Pings): the boat hears the two best pinging ships and both show as pinging; off, one ship; every ship's sonar detects either way |
| `generated_mission_preset` | extra | generated battles take OpenSH's own composition: a template's leg in six months, the seats in a line at the chosen range | the multiplayer battle builder (`opensh::net_game::battle`, `opensh_campaign::generated::Composition::of`; `../campaign/generated.md`, "The preset"): off, the search of the campaign's layers (186 days, a spot 100 km or more before the route's end over water deeper than 20 m, the seats 2 to 6 km ahead) |
| `mission_weather_as_written` | extra | a single mission's weather follows its own change interval and drift limits instead of the seasonal rule | `weather::update` (`sensors-light-weather.md`, Weather, "Rules"): a single mission changes at its file's `WeatherRndInterval` (0: never by itself) and each change stays within the `*Rand` steps of the start, the wind within `WindRand` × 5 m/s (tunable `weather.wind_rand_step`); off, and in campaign patrols, the seasonal intervals and free walk |
| `transit_compression` | extra | time compression may go above the data's maximum on the navigation map while nothing calls for attention | the game's compression control, not the simulation (`opensh::profile::CompressionLimits::transit`, `opensh::sim_thread`, `opensh::compression_watch::CompressionWatch::transit_ceiling`; `../game/threads.md`, "Time compression"): the levels ×2048, ×4096 and ×8192 above the data's `Maximum`, only with no compression ceiling held and no contact held, cut by every attention rule; off, the levels end at the data's `Maximum`. It changes no outcome (the simulation runs the same ticks at any compression); a fidelity extra, saved and agreed with the others (A?: a plain game setting would serve as well) |
| `convoy_reroute` | extra | a convoy that was attacked turns onto another route the data gives it | the campaign's placements and the convoys in play (`opensh::campaign::world::WorldRun::convoy_reroutes`, `opensh_campaign::Campaign::reroute`, `opensh_sim::convoy::ConvoyState::settle_jump`; `../campaign/living-world.md`, "Reroutes after attacks"): after a sinking, a torpedo hit or the player's contact report a convoy takes the way of its next branch (a forward `Loop` of the data) that keeps farther from the attack, in and out of play; off, every branch takes its roll. Every set's random layer carries such branches |
| `reactive_air_cover` | extra | air patrols over an area grow after the boat is sighted there | the campaign's air sessions (`opensh::campaign::world::air_sighting_boost` → `AirPatrols::reactive`; `../campaign/air-patrols.md`, "Reactive air cover"): a sighting multiplies the sessions' chance in its two-digit grid square by the tunable `air.sighting_boost` (1.5), back to 1 over `air.sighting_decay_days` (3); the data's bases, ranges and aircraft stay; off, no factor |
| `escort_group_sharing` | extra | escort groups pass a held contact to other escort groups nearby, which send help | `asw::escort::group_share` (`escorts/hunt-and-plans.md`, Group sharing): while a ship of an escort group holds a hostile boat by her own sensors, every other escort group of her side within the tunable `asw.group_share_radius` (20 km, *guess*) that is not hunting sends its nearest free escort to search a reported fix up to the tunable `asw.group_share_error` (1 km, *guess*) off, one helper per group at a time, under the escort doctrine in force; off, other groups hear of a held boat only by the spread of a new detection and the torpedo alarm |
| `pack_night_vision_cut` | pack option | at night the player's lookouts see less by the data set's night factor (never the enemy's eyes) | `sensors::observer::night_cut`: the player-side observers' visibility × 1 down to `Tuning::night_visibility` (the packs 0.5) as the sun sinks from 0° to −15°; both packs ship it off (GWX's shipped state taken as off, A?; `sensors-light-weather.md`, Night-vision cut) |
| `pack_air_homing_torpedoes` | pack option | aircraft carry homing torpedoes from the data set's date | the profile's `[AIRCRAFT]` values (`Tuning::air_homing`: OAE from 1 July 1943, 600 s search, 75 % of the hull; stock and GWX none), which apply only with this option on; OAE ships it off (`aircraft.md`) |
| `pack_repair_time` | pack option | equipment repairs take the data set's longer times | `Tuning::equipment_repair_factor` (the patch settings file's `Val1`, else `[REPAIR] EquipmentFactor`); off 1 (`damage-control.md`) |
| `pack_range_rounding` | pack option | the weapons officer's range for the TDC is rounded to steps that grow with the distance | `Tuning::estimate_range` (`[REPORTS] RangeSteps`; `tdc`); off, exact. The officers' spoken reports keep the profile's rounding |
| `pack_snorkel_rule` | pack option | on the snorkel the telegraph is capped, lower in a wind and closed in a gale | `Tuning::snorkel_wind` (the patch settings file's `Val20`/`Val21`; `depth/trim-snorkel-and-crash-dive.md`); OAE ships it on, GWX off (`[DIVING] SnorkelRule`); off, no cap |
| `pack_periscope_speed` | pack option | above the data set's speeds the periscope view blurs and the periscopes are lowered | `Tuning::periscope_blur_speed`, `periscope_max_speed` (`Val18`/`Val19`, else `[SENSORS] PeriscopeBlurSpeed`, `PeriscopeMaxSpeed`); OAE ships it on, GWX off (`[SENSORS] PeriscopeRule`); off, never |
| `pack_hydrophone_block` | pack option | the player's hydrophone hears nothing near the surface or while the diesels drive the boat | `Tuning::hydrophone_block_depth` (`[SENSORS] HydrophoneBlockDepth`; `sensors-periscopes-acoustic.md`); OAE; off, no block |
| `pack_storm_reload` | pack option | tube reloads stop near the surface in a wind above the boat's storm limit | `Tuning::storm_reload` (`Val24`, else `[TORPEDOES] StormReloadDepth`; `weapons/torpedo-room.md`); off, never held |
| `pack_fog_warning` | pack option | the watch warns of the heaviest fog setting in or lifting near the surface, and time compression drops | `Tuning::attention` `fog_change`, `fog_change_near_surface` (`[COMPRESSION RULES] FogChange`, `FogChangeNearSurface`; `attention.md`); off, no warning and no fog cap |
| `pack_diesel_overload` | pack option | diesels run hard may be damaged | `Tuning::diesel_overload` (`Val9`..`Val16`); both packs ship it off (`[DAMAGE] DieselOverload`); off, never |
| `pack_collision_damage` | pack option | a collision with a ship does the data set's larger hull damage to the boat | `Tuning::boat_collision_factor` (`Val17`, else `[REPAIR] BoatCollisionFactor`: OAE 16, GWX 8); off 1 |
| `pack_oxygen` | pack option | the crew breathes renewable air and then bottled oxygen instead of the CO2 model | `Tuning::air` (`[AIR]`; `supplies.md`); off, stock's CO2 model |
| `pack_weather_rules` | pack option | the weather changes by the data set's own rules | `Tuning::weather` (but its wind rates, the environment data's) and `polar_wind_floor` (`[WEATHER]`; `sensors-light-weather.md`, Weather); off, the seasonal rule |
| `pack_torpedo_launch_failure` | pack option | a torpedo set shallow in a seaway fails at firing, with the data set's failure rates | `Tuning::torpedo.wave_depth_failure` (carried with the patch settings file's failure periods; OAE ships it on, GWX off, `[TORPEDOES] WaveDepthFailure`); off, no failure at firing |
| `pack_deck_reload` | pack option | deck-container reloads hold the speed down, keep the boat from diving and take time to secure after a crash dive | `Tuning::external_reload`, `dive_waits_for_transfer` (`[TORPEDOES]`; `weapons/torpedo-room.md`); off, none of it |
| `pack_silent_depth_creep` | pack option | rigged for silent running deep, the ordered depth slowly creeps down | `Tuning::silent_depth_creep`, `silent_creep_depth` (`[DIVING]`); OAE; off, no creep |
| `pack_electric_floor` | pack option | the electric motors draw a least power from the battery while the screws turn | `Tuning::electric_floor_kw` (`[BATTERY] ElectricFloorKw`, 22 kW in both packs); off 0 |
| `pack_random_start_weather` | pack option | a campaign patrol starts in a random weather of its region | `Tuning::random_start_weather` (`[WEATHER] RandomStart`; OAE); off, the campaign layer's |
| `pack_random_sensors` | pack option | the enemy's sonar and hydrophone ranges and the thermal layer's depth vary per patrol | `Tuning::sensor_factors` `random_sonar`, `random_thermocline` (`[SENSORS] RandomSonar`, `RandomThermocline`; OAE); off 0 |
| `pack_charge_push` | pack option | a near depth charge pushes the boat off her depth | `Tuning::charge_push` (`[DIVING] ChargePush`; GWX 3 m); off 0 |
| `pack_wind_cuts_orders` | pack option | the wind cuts the ordered speed of computer-controlled ships and boats | `Tuning::wind_cuts_orders` (`[WEATHER] WindCutsOrders`; GWX); off, never |

## Setting it

- Headless: `--fidelity faithful|opensh+`, `--escorts faithful|hard`,
  `--switch <name>=on|off` (repeatable), or the scenario file's `fidelity`, `escorts` and
  `switch` lines (`../game/running.md`). A `--switch` wins over the file's line for the same
  switch.
- A run's trace header lists the profile, the doctrine, every switch's state and the overrides
  (`../game/running.md`, "Trace").
- The window: the player chooses the profile (Faithful or OpenSH+), the escort doctrine
  (Faithful or Hard escorts) and per-switch overrides on the options' Advanced realism page
  (`../game/front-end.md`); it is kept in the settings file's `[Fidelity]`, the pack options
  per data profile in `[Fidelity.<profile>]` (`../game/settings.md`, "Game rules"). The page
  offers every extra and the pack options only where the active data profile carries their
  values. New single missions, academy courses and career patrols start with it; a running
  game keeps the setting it started with, and a loaded save or replay its own.
- Multiplayer: the host's setting, with its tunable overrides, is part of the lobby message
  and of the battle's start save, so every machine runs the host's
  (`../game/multiplayer.md`, "Game rules").

## Saves

The `sim` section's `fidelity` member: `{"profile": "opensh+", "escorts": "hard",
"overrides": {"air_costs": false}}`. A save without the member loads as the default (Faithful,
faithful escorts, no overrides); a save naming an unknown profile or switch is refused. The
pack defaults are not saved: the load fills them from the data set's tuning again (the save's
data profile check guarantees the same data).

## Tests

`fidelity.rs` unit tests (each kind's default in both profiles, overrides, names parsed and
printed, unknown names refused, the saved form, the pack defaults);
`tuning.rs` unit tests (`each_pack_option_off_gives_the_neutral_tuning`,
`shipped_state_is_the_default_and_overrides_turn_options_on_and_off`,
`stock_carries_no_option`); `opensh` `profile/tests.rs`
`pack_options_default_to_each_profiles_shipped_state` (the built-in profiles: the defaults
give the shipped tuning in both profiles); `menu.rs`
`a_new_games_pack_options_apply_at_the_start_and_after_a_load`; real data
`real_profile_tuning` (per set the defaults are the shipped state, a save round trip with an
override);
`save/tests.rs` `fidelity_and_tunables_save_and_a_save_without_them_loads_the_defaults`;
`asw/doctrine.rs` `each_doctrine_has_its_table`; the settings file, the Game rules page, a
new game's save and the lobby (`../game/settings.md`, "Game rules";
`../game/multiplayer.md`, "Tests"); `campaign/world.rs`
`the_air_sessions_take_the_campaign_air_extras`,
`the_reactive_air_cover_is_an_extra_with_its_tunables`.
