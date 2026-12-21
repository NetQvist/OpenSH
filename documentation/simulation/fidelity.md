# Fidelity

Module `fidelity` (`src/crates/opensh-sim/src/fidelity.rs`). Where OpenSH offers more than one
behaviour for something that changes the balance of play, the fidelity setting chooses which one
runs. It lives in `SimState::fidelity` (set with `SimState::set_fidelity` before the first tick),
is saved with the simulation (`../saves.md`, "What is in it") and so travels with patrol saves and
replays (`../game/replays.md`).

The setting has three parts:

- a **profile**, which gives every switch its default;
- the **escort doctrine**, how escorts hunt;
- **overrides**: switches set on or off whatever the profile says.

Systems ask `Fidelity::on(Switch)`: the override if there is one, else the profile's default for
the switch's kind. Each switch's row below names the system that reads it. The
escort doctrine is read by the escorts (below).

Units never damage or sink themselves, stall or loop in any setting: such behaviour is never
offered behind a switch (*ours*). Faults that go against what the data says (a misread flag, a
condition testing the wrong value) are fixed in every setting and never behind a switch either.

## Profiles

| Profile | Text name | Switches on by default |
|---------|-----------|------------------------|
| Faithful (the default) | `faithful` | none |
| OpenSH+ | `opensh+` (also `opensh_plus`) | the extras |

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
| pack option | off in both profiles unless set (a data set's optional rule) |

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
| `pack_night_vision_cut` | pack option | at night the player's lookouts see less by the data set's night factor (never the enemy's eyes) | `sensors::observer::night_cut`: the player-side observers' visibility × 1 down to `Tuning::night_visibility` (the packs 0.5) as the sun sinks from 0° to −15°; both packs ship it off (`sensors-light-weather.md`, Night-vision cut) |
| `pack_air_homing_torpedoes` | pack option | aircraft carry homing torpedoes from the data set's date | the profile's `[AIRCRAFT]` values (`Tuning::air_homing`: OAE from 1 July 1943, 600 s search, 75 % of the hull; stock and GWX none), which apply only with this option on; OAE ships it off (`aircraft.md`) |

## Setting it

- Headless: `--fidelity faithful|opensh+`, `--escorts faithful|hard`,
  `--switch <name>=on|off` (repeatable), or the scenario file's `fidelity`, `escorts` and
  `switch` lines (`../game/running.md`). A `--switch` wins over the file's line for the same
  switch.
- A run's trace header lists the profile, the doctrine, every switch's state and the overrides
  (`../game/running.md`, "Trace").
- The window: the player chooses the profile (Faithful or OpenSH+), the escort doctrine
  (Faithful or Hard escorts) and per-switch overrides on the options' Game rules page; it is
  kept in the settings file's `[Fidelity]` (`../game/settings.md`, "Game rules"). The page
  offers every extra and the pack options only where the active data profile carries their
  values. New single missions, academy courses and career patrols start with it; a running
  game keeps the setting it started with, and a loaded save or replay its own.
- Multiplayer: the host's setting, with its tunable overrides, is part of the lobby message
  and of the battle's start save, so every machine runs the host's
  (`../game/multiplayer.md`, "Game rules").

## Saves

The `sim` section's `fidelity` member: `{"profile": "opensh+", "escorts": "hard",
"overrides": {"air_costs": false}}`. A save without the member loads as the default (Faithful,
faithful escorts, no overrides); a save naming an unknown profile or switch is refused.

## Tests

`fidelity.rs` unit tests (each kind's default in both profiles, overrides, names parsed and
printed, unknown names refused, the saved form);
`save/tests.rs` `fidelity_and_tunables_save_and_a_save_without_them_loads_the_defaults`;
`asw/doctrine.rs` `each_doctrine_has_its_table`; the settings file, the Game rules page, a
new game's save and the lobby (`../game/settings.md`, "Game rules";
`../game/multiplayer.md`, "Tests"); `campaign/world.rs`
`the_air_sessions_take_the_campaign_air_extras`.
