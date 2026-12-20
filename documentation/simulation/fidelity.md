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
the switch's kind. Each switch's row below names the system that reads it; a switch marked "not
yet wired" changes nothing yet: the behaviour it names runs as it does today whatever the
setting says, and the escort doctrine likewise.
the switch's kind. Each switch's row below names its system once it is wired; until then a
switch changes nothing: the behaviour it names runs as it does today whatever the setting says.
The escort doctrine is read by the escorts (below).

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
| Faithful (the default) | `faithful` | the escorts' standard hunt: random rack and K-gun clocks, a lead by crew skill, a remembered contact that drifts to a stop, measured attack speeds, waiting escorts stopped, 15 kt searches |
| Hard | `hard` | a harder hunt (*ours*): sticks centred on the aim, a full intercept lead, tracks kept from bearings, committed flank runs, band-working while waiting or reacquiring, a star shell a minute while attacking |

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
| `charge_deafening` | extra | every depth-charge burst deafens the sonars and hydrophones near it for a while | `sensors::acoustic::disturbance_time`: in a set whose tuning gives no time (stock, GWX), 400 m for the tunable `sensors.charge_deafening_time` (60 s); OAE keeps its tuning file's time either way (`sensors-periscopes-acoustic.md`, Disturbance) |
| `crew_efficiency_diving_steering` | extra | the command room's crew efficiency scales diving and steering | `crew::efficiency` (`crew.md`, Diving and Steering): off, 1 for both |
| `crew_trim_compensation` | extra | the crew pumps the trim tanks against flood water and follows the silent-running pump rules | `physics::vertical::crew_trim` (`depth/trim-snorkel-and-crash-dive.md`, Out of trim): off, the trim tanks stay half full |
| `air_costs` | extra | torpedo launches and diesel starts use compressed air, and the compressor leaks | `supplies` (`supplies.md`, Compressed air): off, no such costs |
| `campaign_air_weather` | extra | the weather keeps campaign aircraft on the ground or shortens their patrols | not yet wired |
| `campaign_air_takeoff_delay` | extra | campaign aircraft take off after a delay | not yet wired |
| `campaign_air_direction_finding` | extra | direction-finding fixes on the boat's radio messages send campaign aircraft to her | not yet wired |
| `ai_gunnery_warmup` | extra | AI gunners range in with a growing accuracy, an extra vertical error and a cap on the hull wear | `guns` (`firing::ai_error_scale`, an AI ship's rounds at ships and boats): the ranging (10 × falling to 1 × over 40 volleys at a target), a vertical error and the sea's share on the laying (`guns.md`, "AI gunnery"; tunables `guns.ai_ranging_start`, `guns.ai_ranging_volleys`, `guns.ai_elevation_error`); the hull-wear cap is not wired |
| `aircraft_damage_abort` | extra | a damaged aircraft breaks off its attack | `air` (`aircraft.md`, Damage: at half damage) |
| `auto_repair_team` | extra | the repair team goes to the worst damage without an order | not yet wired |
| `ping_betrayal` | extra | the echo sounding and the boat's own active sonar pings make enemy hydrophones detect her | `sensors::acoustic` (`Command::SonarPing`, `Command::EchoSounding`): every hydrophone within the sonar's range × the tunable `sensors.ping_betrayal_reach` (1.5) detects her (`sensors-periscopes-acoustic.md`, Player sonar, Echo sounding) |
| `merchant_flight` | extra | merchants flee from a threat | not yet wired |
| `convoy_emergency_turns` | extra | a convoy turns away from the side a torpedo hit | not yet wired |
| `convoy_scatter` | extra | a convoy scatters after repeated hits | not yet wired |
| `pack_night_vision_cut` | pack option | at night the player's lookouts see less by the data set's night factor (never the enemy's eyes) | `sensors::observer::night_cut`: the player-side observers' visibility × 1 down to `Tuning::night_visibility` (the packs 0.5) as the sun sinks from 0° to −15°; both packs ship it off (`sensors-light-weather.md`, Night-vision cut) |
| `pack_air_homing_torpedoes` | pack option | aircraft carry homing torpedoes from the data set's date | the profile's `[AIRCRAFT]` values (`Tuning::air_homing`: OAE from 1 July 1943, 600 s search, 75 % of the hull; stock and GWX none), which apply only with this option on; OAE ships it off (`aircraft.md`) |

## Setting it

- Headless: `--fidelity faithful|opensh+`, `--escorts faithful|hard`,
  `--switch <name>=on|off` (repeatable), or the scenario file's `fidelity`, `escorts` and
  `switch` lines (`../game/running.md`). A `--switch` wins over the file's line for the same
  switch.
- A run's trace header lists the profile, the doctrine, every switch's state and the overrides
  (`../game/running.md`, "Trace").
- The window and the multiplayer lobby do not set it yet: their games run Faithful.

## Saves

The `sim` section's `fidelity` member: `{"profile": "opensh+", "escorts": "hard",
"overrides": {"air_costs": false}}`. A save without the member loads as the default (Faithful,
faithful escorts, no overrides); a save naming an unknown profile or switch is refused.

## Tests

`fidelity.rs` unit tests (each kind's default in both profiles, overrides, names parsed and
printed, unknown names refused, the saved form);
`save/tests.rs` `fidelity_and_tunables_save_and_a_save_without_them_loads_the_defaults`;
`asw/doctrine.rs` `each_doctrine_has_its_table`.
