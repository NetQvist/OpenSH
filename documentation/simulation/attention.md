# Attention

## Attention (time-compression slow-down)

Module `attention` (`src/crates/opensh-sim/src/attention.rs`; ADR 0010 "event-driven
slow-down"). The simulation decides, the game applies: at the end of each tick
`attention::update` reads the tick's events and appends `SimEventKind::Attention { reason,
max_compression }`; physics adds the depth report. The game lowers its compression to
`attention::limit(events)` (the lowest `max_compression`) when it is higher. Only the
player's situation counts; the simulation never reads the compression, so runs are equal at
any compression. Values: *(data)* = OAE/GWX `Main.cfg` `[TIME COMPRESSION]` (stock ships no
such file; the keys read as the highest compression per situation, Likely;
`notes/content/rules/career.md`).

| Reason | When | Max |
|--------|------|----:|
| `EnemyContact { target }` | the player gains a contact on a unit of another side than the boat's | 8 *(data: `EnemyDetected=8`)* |
| `Damaged` | the player's boat is damaged | 1 *(data: `CriticalDamage=1`, applied to any damage: guess)* |
| `Explosion { distance }` | an explosion within 2000 m *(guess)* | 1 *(guess)* |
| `TorpedoLaunched { shooter, torpedo }` | another unit fires within 5000 m *(guess: hydrophone distance)* | 1 *(guess)* |
| `TorpedoImpact { torpedo, target, detonated }` | the player's torpedo hits or duds | 1 *(guess; the data's event camera for impacts, `EventCamera.cfg [TorpedoImpact]`, says impacts are watched)* |
| `Sunk { unit }` | the player's boat or one of its contacts sinks | 1 *(guess)* |
| `Collision { other }` | the player's boat touches another hull (`SimEventKind::Collision`) | 1 *(guess, as `Damaged`)* |
| `DepthReached { depth }` | a depth order (or crash dive) that moved the boat more than 1 m is reached (0 = surfaced) | 8 *(guess, at the data's report level `RadioReport=8`)* |
| `MissionMessage { critical }` | a mission message reaches the player (`SimEventKind::MissionMessage`) | 8 *(data: `RadioReport=8`, a radio message)*; 1 when marked critical *(guess)* |
| `MissionStatus { status }` | the mission is accomplished or failed (`MissionStatusChanged`; the boat's loss is `Sunk`) | 8 *(data: `RadioReport=8`)* |
| `FogChanged { fog }` | fog sets in or lifts at a weather change (`SimEventKind::FogChanged`, `weather`); only with a data set's `AttentionCaps::fog_change`, and with `fog_change_near_surface` only at periscope depth or shallower | none in stock; OAE and GWX 16 (profile `[COMPRESSION RULES] FogChange`, `FogChangeNearSurface` OAE) |

Not raised: reaching an ordered course (it completes within about a minute and would undo a
compression the player just chose for a long leg); proximity of units the player has not
detected (the manual names proximity to ships or land as a cause; contacts cover ships
without revealing undetected ones; land is a game-side trigger, below). The original's values read as
caps while a situation lasts; OpenSH only drops at the onset (the player may raise it again).
The caps come from `SimState::tuning.attention` (`tuning::AttentionCaps`; default the
constants above), which the game fills from the data set (`EnemyDetected`, `CriticalDamage`,
`RadioReport` for a reached depth and for mission messages and status changes,
`AttentionCaps::radio_report`; "Tuning").

The game adds rules of its own on top (`opensh::profile::CompressionLimits`, applied by the
simulation thread and the window; profile `[COMPRESSION RULES]`, empty in stock):
a headquarters radio message of a career patrol drops compression to `RadioMessage` (OAE
16; `PatrolStreamer::after_tick` reports it); the player's minimum (`MinimumKey`, both
packs 128, toggled by Shift+N, the packs' fixed key on `Toggle_minimum_compression`,
`game/controls.md`) keeps contacts (ships and aircraft) and the
contact dialog from dropping compression below it while compression is at it or above,
which is only on the navigation map; the contact dialog's rule (`DialogLaterCap`,
`DialogResetHours`, OAE: `game/hud.md` "Contact dialog"); and the GWX fatigue rule
(`FatigueUpTo3DRender`: above the data's `3DRender`, ×32, the thread orders
`Command::HoldFatigue` when the compression crosses it, which sets the saved
`CrewState::fatigue_held`; fatigue then neither builds nor recovers, "Crew"). That last rule
makes a run depend on its compression, by the data set's design.
To measure in the original: which events drop compression, to which level, and whether the
level is held while the situation lasts. Tests: `tests/attention.rs`.

## Game-side triggers

`opensh::compression_watch` (`CompressionWatch`, kept by the simulation thread next to the
attention caps) drops compression from the simulation's state, read only after each tick,
never written: the simulation's results are the same with it or without it (test). Each
trigger drops once at its onset; the player may raise compression again; it re-arms only
when the situation has cleared. The first check after a start or a load only learns the
situation, so a patrol that starts in port does not drop at once.

| Trigger | When (checked) | Max |
|---------|----------------|----:|
| Land | land or water shallower than 5 m within 2000 m of the player's boat (the floor of `SeabedSource`, the world relief: the boat's point and 12 bearings on rings of 500, 1000, 2000 and 3000 m; every 10 s of game time); re-armed when none is within 3000 m. A harbour is land close by. | `LandProximity` *(data: packs 128; stock 4 from its user-folder settings file)* |
| Hunted | an enemy holds the boat (`attention::player_detected`: on its sensors or radar, an escort hunting her, an aircraft attacking her; every second); re-armed after 120 s without | `HunterState` *(data: 32 in all sets)* |

No message line: no set's strings have one for a drop (GWX's only compression lines are the
minimum key's). Without land data (`--no-land`) the land trigger never fires. Not done: the
data's `PrayState`, `CrewEfficiency`, `SoundEffects`, `CharacterAnim` and `Particles` caps
(meanings unknown or presentation-bound), OAE's damping for fast units (its global tuning
file). Ranges, shallows depth and re-arm times are our choices (`documentation/open-values.md`).
Tests: `compression_watch` unit tests.

`attention::player_detected(state)` (read-only, not an attention event) answers whether an
enemy has the player's boat detected now: a live unit of the other side holds her on its
sensors, an escort hunts her, or an aircraft attacks her or holds her on radar. The game
publishes it with every snapshot; leaving the mission then surrenders the boat
(`game/patrols.md`, "Leaving a mission").
