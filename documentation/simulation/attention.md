# Attention

## Attention (time-compression slow-down)

Module `attention` (`src/crates/opensh-sim/src/attention.rs`). The simulation decides, the game applies: at the end of each tick
`attention::update` reads the tick's events and appends `SimEventKind::Attention { boat,
reason, max_compression }`; physics adds the depth report. The game lowers its compression to
`attention::limit(events)` (the lowest `max_compression`) when it is higher. Only the
player's situation counts; the simulation never reads the compression, so runs are equal at
any compression. With several player boats (multiplayer) each boat's situations
raise their own events, `boat` naming it, in id order (`attention::limit_where(events,
boat)` keeps the boats wanted: a host all, a display its own); the stealth reading per boat
is `attention::boat_detected` / `detection_time` (`player_detected` / `player_detection_time`:
the first boat's). Values: *(data)* = OAE/GWX `Main.cfg` `[TIME COMPRESSION]` (stock ships no
such file; the keys read as the highest compression per situation, Likely).

| Reason | When | Max |
|--------|------|----:|
| `EnemyContact { target }` | the player gains a contact on a unit, of any side (neutral and friendly too; one cut at that moment, the player may raise the compression again at once) | 8 *(data: `EnemyDetected=8`; `AirEnemyDetected=1` for an aircraft)* |
| `Damaged` | the player's boat is damaged | 1 *(data: `CriticalDamage=1`, applied to any damage: guess)* |
| `Explosion { distance }` | an explosion within 2000 m *(guess)* | 1 *(guess)* |
| `TorpedoLaunched { shooter, torpedo }` | another unit fires within 5000 m *(guess: hydrophone distance)* | 1 *(guess)* |
| `TorpedoImpact { torpedo, target, detonated }` | the player's torpedo hits or duds | 1 *(guess; the data's event camera for impacts, `EventCamera.cfg [TorpedoImpact]`, says impacts are watched)* |
| `Sunk { unit }` | the player's boat or one of its contacts sinks | 1 *(guess)* |
| `Collision { other }` | the player's boat touches another hull (`SimEventKind::Collision`) | 1 *(guess, as `Damaged`)* |
| `DepthReached { depth }` | a depth order (or crash dive) that moved the boat more than 1 m is reached (0 = surfaced) | 8 *(guess, at the data's report level `RadioReport=8`)* |
| `MissionMessage { critical }` | a mission message reaches the player (`SimEventKind::MissionMessage`) | 1, critical or not |
| `DieselOverload` | one of the player's diesels fails from running hard (`SimEventKind::DieselOverloadFailure`, every failure, destroying or not; only with the diesel overload rule on) | 1 |
| `MissionStatus { status }` | the mission is accomplished or failed (`MissionStatusChanged`; the boat's loss is `Sunk`) | 8 *(data: `RadioReport=8`)* |
| `FogChanged { fog }` | only with a data set's `AttentionCaps::fog_change`. With `fog_change_near_surface` (both packs): the watch's fog warning (below); without it: fog sets in or lifts at any weather change, at any depth (`SimEventKind::FogChanged`, `weather`) | none in stock; OAE and GWX 16 (profile `[COMPRESSION RULES] FogChange`, `FogChangeNearSurface`) |
| `BottlesOpened` | the player's boat opens her oxygen bottles (`SimEventKind::BottlesOpened`, the packs' air model, `supplies.md`), once per opening | 1 *(reference)* |
| `EscortsOutOfCharges` | the escorts run out of depth charges and are blinded (`SimEventKind::EscortsOutOfCharges`, sent only when the data set's rule names a message id other than 0; every player boat; `escorts/attack-and-charges.md`, Out of charges) | 1 *(reference)* |

**Fog warning.** At a weather change that moves the weather level (`SimEventKind::
WeatherLevelChanged { from, to }`, `weather`: natural and forced changes, none while the weather is
held) into or out of the heaviest fog, level 3 (`HEAVIEST_FOG_LEVEL`; *data*: the sky scene's
fog table `EnvSim.FogDistances[]` has its shortest fog ends in the fourth entry in stock,
OAE and GWX), `attention::update` gives each player boat whose keel is shallower than her
type's depth + 2 m (`FOG_WARNING_MARGIN`, *reference*; the type depths
`Tuning::pack_type_depth`, profile `[SENSORS] PackTypeDepth`: II 12, VII 13, IX 13.6, XXI 16 m,
*reference*, so 14 / 15 / 15.6 / 18 m; the type the crew layout's) the watch's warning
`SimEventKind::FogWarning { unit, setting_in }`, and the compression cut above with it.
Changes between the lighter levels, deeper boats and sets without type depths (stock) give
neither. `FogChanged` itself is still emitted for its other readers.

Not raised: reaching an ordered course (it completes within about a minute and would undo a
compression the player just chose for a long leg); proximity of units the player has not
detected (contacts cover ships
without revealing undetected ones; land is a game-side trigger, below). An event drops
compression once (the player may raise it again); the situations that last hold a ceiling
on the game side (below).
The caps come from `SimState::tuning.attention` (`tuning::AttentionCaps`; default the
constants above), which the game fills from the data set (`EnemyDetected`, `CriticalDamage`,
`RadioReport` for a reached depth and for status changes,
`AttentionCaps::radio_report`; "Tuning").

The game adds rules of its own on top (`opensh::profile::CompressionLimits`, applied by the
simulation thread and the window; profile `[COMPRESSION RULES]`):
a campaign news message of a career patrol (the campaign's radio messages,
`PatrolStreamer::after_tick` reports it) drops compression to `RadioMessage`
(`CompressionLimits::news_cap`): stock ×1 (*reference*, also the value without the key),
`none` in both packs, which keep compression (*reference*); nearby radio contact reports
keep their own `RadioReport` cut (below); the player's minimum (`MinimumKey`, both
packs 128, toggled by Shift+N, the packs' fixed key on `Toggle_minimum_compression`,
`game/controls.md`) keeps contacts (ships and aircraft) and the
contact dialog from dropping compression below it while compression is at it or above,
which is only on the navigation map; the contact dialog's rule (`DialogLaterCap`,
`DialogResetHours`, `game/hud.md` "Contact dialog"): after the first dialog, which drops to
×1, the later ship dialogs within the reset time cap compression at OAE's ×128 (mod-pack
documentation) or, in GWX (`DialogLaterCap=none`, `opensh::profile::NO_CAP`, 6 hours;
*guess*: the pack's documents do not state the rule's form), keep it; aircraft dialogs
always drop to ×1, and in stock every dialog does; and the fatigue rule of every set
(`FatigueUpTo3DRender`: above the data's `3DRender`, ×32, the thread orders
`Command::HoldFatigue` when the compression crosses it, which sets the saved
`CrewState::fatigue_held`; fatigue then neither builds nor recovers, "Crew"). That last rule
makes a run depend on its compression, by the data set's design.
To measure: which events drop compression, to which level, and whether the
level is held while the situation lasts. Tests: `tests/it/attention.rs` (the fog warning only
for level 3 and only shallower than 15 m on a VII, a forced change into and out of level 3
warning a surfaced boat), `tests/it/supplies.rs` (the bottles' drop to ×1 once).

## Game-side triggers

`opensh::compression_watch` (`CompressionWatch`, kept by the simulation thread next to the
attention caps) holds a ceiling on the compression from the simulation's state while a
situation lasts, with the levels of the data's `[TIME COMPRESSION]` caps: raising the compression past
it does not take (the thread holds the asked level at the ceiling and publishes the level
held, so the HUD shows it), the compression drops to it when the situation starts, and when
the situation ends nothing raises it by itself: the player may raise it again. The state is
read only after each tick, never written: the simulation's results are the same with it or
without it (test). The ceiling is the lowest of the situations that hold; it holds from the
first check after a start or a load (a patrol that starts in port is near land). The events'
one-off drops (above) stay as they are on top.

| Situation | When (checked) | Ceiling |
|-----------|----------------|--------:|
| Land | the sea floor ahead comes within 5 m of the keel (`KEEL_CLEARANCE`): the floor of `SeabedSource` (the world relief) sampled every 100 m along the course, in the direction the boat moves, out to 200 m plus 200 s of travel at her speed (`land_ahead`; every second of game time). No hold: turning away clears it at once. A harbour is land close by. | `LandProximity` *(data: packs 128; stock 4 from its user-folder settings file)* |
| Detected | an enemy holds the boat (`attention::player_detected`: on its sensors or radar, an escort hunting her, an aircraft attacking her; every second); no hold time | `HunterState` *(data: 32 in all sets)* |
| Pray | an enemy escort hunts the boat (target her, not on patrol) or an enemy's depth charge is in the water within 2000 m (`prayed_on`; every second; the range *ours*), or the boat is hunted (`attention::player_hunted`, "Hunted state" below; every second; `CompressionWatch::player_hunted`, apart from the `HunterState` check, Detected) | `PrayState` *(data: 8 in all sets; the cap while hunted *reference*)* |
| Contacts | none: a new contact cuts once through its attention event (above), the data's `EnemyDetected` / `AirEnemyDetected`, not below the player's minimum while it is on; nothing is held while the contact lasts | – |
| Radio report | a radio contact report about something within 100 km of the boat (`RADIO_REPORT_RANGE_M`, measured from the boat; the campaign's `WorldRun::take_radio_cut`) cuts once, only when the report creates a new entry of the radio contact plot (a refresh of a standing entry cuts nothing) | `RadioReport` *(data: 8)* |
| Damage | damage still going on: a fire aboard (`FireState::burning`) or flooding not under control (`DamageState::flooding_unchecked`: a leak or hole the crew is still working on, or water the pumps cannot keep up with; a breach the pumps hold does not count, as breaches are only sealed in port; every second; *our reading*) | `CriticalDamage` *(data: 1)* |
| Worn-out crew | a compartment other than the quarters, with living men, at no efficiency (`EfficiencyLevel::None`) while the same men rested (fatigue at their rank's minimum) would work it (every 10 s; *our reading*) | `CrewEfficiency` *(data: 1)* |

**Supplies running out.** The compression drops to ×1 once as the battery, the fuel, the HP air
or the breathing air falls to 10 %, and again as it is gone at 5 % (*reference*;
`opensh::supply_cut`, looked at every second); nothing is held.

**Transit levels.** With the extra `transit_compression` (`fidelity.md`; on in OpenSH+) the
compression may go above the data's `Maximum` up to ×8192 on the navigation map
(`game/threads.md`, "Time compression"). They are free only while nothing calls for
attention: no situation in the table above holds and the boat's sensors hold no contact on
any unit of any side (`contact_held`: on her eyes, hydrophone, sonar or radar; checked every
second with the hunt and the damage, only while the transit levels are on). Otherwise
`CompressionWatch::transit_ceiling` holds them at the data's `Maximum` (the data's levels
below it stay free while only a contact is held); `CompressionWatch::held`, the lowest of
both, is what the thread holds. Every situation and every one-off cut (the attention
events, the radio rules) brings a transit level down to its own level, as it does from the
data's levels; when the cause ends nothing raises it again. Without the switch the thread
holds every compression at the data's `Maximum`.

No message line: no set's strings have one for a drop (GWX's only compression lines are the
minimum key's). Without land data (`--no-land`) the land ceiling never holds. Every
mission message, critical or not, drops the compression to ×1 (`AttentionReason::MissionMessage`);
a mission accomplished or failed drops it to `RadioReport`. A campaign news message of a
career patrol drops it to the profile's `RadioMessage` rule: ×1 in stock, no drop in the
packs (`none`); the message carries no position, so no distance rule applies to it.
OAE's damping of fast units at high compression (its global tuning file: units above 50 kt slowed by 0.5 per doubling past a ceiling near the boat) is switched off by its own data (`Switch TC fix on or off` 0) and is not applied when a mod layer switches it on: it keeps fast units from stepping past the detection checks, and OpenSH's sensors check every tick at any compression (the profile logs the switch, `opensh::profile`). Ranges, shallows depth,
the look-ahead's sample spacing, the depth charges' range and the readings of damage and crew are our choices
(`documentation/open-values.md`). Tests: `compression_watch` and `sim_thread` unit tests
(the transit levels: `the_transit_levels_are_free_only_while_nothing_calls_for_attention`,
`without_the_transit_switch_the_levels_end_at_the_data_maximum`,
`with_the_transit_switch_8192_runs_on_the_map_with_nothing_held`,
`a_contact_or_land_ahead_cuts_the_transit_levels_to_the_watch_ceiling`).

The data's switches above set levels (`CompressionLimits::sound_effects`, `character_anim`,
`particles`; stock 2 / 4 / 8, the packs 2 / 4 / 32), applied by the window each frame:
above `SoundEffects` no one-shot sound effect starts (`GameAudio::set_one_shot_max`; loops,
beds and voices go on); above `CharacterAnim` the crew's clips on show play out and hold, on the bridge
and in the rooms, while their graphs move on without starting new ones (`Crews::set_quick`,
`CrewCues::quick`; `rendering/animation-crew.md`); above `Particles` no particle effect is drawn (`EffectsSettings::particles` off;
the effects' state still advances). `3DRender` keeps the 3D views at or below it
(`game/data-profile.md`).

`attention::player_detected(state)` (read-only, not an attention event) answers whether an
enemy has the player's boat detected now: a live unit hostile to her (`asw::hostile_units`) holds her on its
sensors, an escort hunts her, or an aircraft attacks her or holds her on radar. The game
publishes it with every snapshot; leaving the mission then surrenders the boat
(`game/patrols.md`, "Leaving a mission").

## Hunted state

`attention::hunted(state, player)` (read-only, pure; `player_hunted` for the first player
boat) says whether the boat is hunted now. The game publishes it with every snapshot
(`PlayerView::hunted`); the music's tension sets follow it (`game/sound.md`, "Music") and
the compression watch holds `PrayState` while it lasts (above). The rule (*reference*;
`hunted_by` over plain inputs):

- the boat is submerged (`SubmarineParams::surfaced` false); a surfaced boat is never hunted;
- and a hostile unit (`asw::hostile_units`: the other side, or a neutral while the boat is
  an offender to it, `escorts/contacts-and-crews.md`, "Neutrals"; ships, merchants as well
  as warships, boats and aircraft; not torpedoes) that the player knows is in sight at any range (a current
  visual contact: held and seen within the last `IN_SIGHT_TICKS`, the held contacts'
  re-evaluation period, *ours*), or is held by any of his sensors (eyes, hydrophone, sonar,
  radar), seen or not, within 1 km (`HUNTED_HELD_RANGE`), or is the TDC's locked target
  (the selected target, A?); damage plays no part in this test;
- or, once damage is recorded on the boat (`damage_recorded`), any hostile unit within
  4.5 km (`HUNTED_DAMAGED_RANGE`), known or not (A?: as written, any hostile).

Damage recorded (A?: any hull or equipment damage since the mission started) is read from
the damage the boat carries: hull structure lost or water aboard, a compartment damaged,
flooded or destroyed, or an equipment item damaged or destroyed (*ours*). Hull structure is
only restored in port or by a supply boat, so hull damage counts for the rest of the patrol;
an item repaired in full at sea no longer counts.

Being detected by an enemy (`player_detected`) is a different test: it holds `HunterState`
and decides a surrender, not the music or `PrayState`.
