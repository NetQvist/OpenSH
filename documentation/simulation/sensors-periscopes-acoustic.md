# Sensors: periscopes and acoustic sensors

Part of [sensors.md](sensors.md): the periscope as an observer and a target, hydrophone and sonar.

## Periscopes

Module `sensors::periscope` (`src/crates/opensh-sim/src/sensors/periscope.rs`), state in
`state.sensors.periscopes`. Data:
every boat has an attack and an observation periscope (`Basic.cfg` equipment slots 0/1,
`.sns` `O02`/`O03` → `Periscope`); the keys raise or lower them while held or all the way
(`Rise_periscope` with the repeat flag, `Rise_whole_periscope`, ...: PgUp/PgDn and
Insert/Delete, Ctrl = whole; OpenSH: PgUp/PgDn, `game/controls.md`).
The attack head is small and hard to see, the observation head large, and a
raised periscope is the easier to see the higher it stands, so it is kept low and up no
longer than needed. The conning tower's `.sim` gives each periscope's travel and raise time
(`obj_Extensible` `max_height`, `ext_time`): stock every boat 5 m in
10 s; OAE 5 m in 10 s (IX observation 5.5 m); GWX VIIC attack 5 m in 16.7 s and observation
2.5 m in 8.3 s, IIA 5 / 16.7 and 3 / 8.3, IX 5 / 16.7 both. The masts move 1.3 times
faster than `ext_time` says (`RAISE_SPEED_FACTOR`, *tuning*; stock 5 m in 7.7 s, 0.65 m/s;
`open-values.md`). No data file gives a periscope's
seen size or a detection probability: those numbers below are guesses (`open-values.md`).

| Step | Rule |
|------|------|
| State | Per boat and scope a `Mast { extension 0..1, ordered }`; boats spawn with both lowered. `Command::Periscope { scope, extension }` orders a share of the travel (a damaged scope, equipment health 0, stays down). Masts move over their `ext_time` / `RAISE_SPEED_FACTOR` (`MastSpec::full_time`, loaded per class by `periscope::load_masts` from the boat's assembled model, the last tower of its `.eqp`, into `SubmarineParams::masts`; a class without tower data, e.g. the synthetic test boats, uses the stock 5 m / 10 s). An order may stop a mast part way (`Command::Periscope` with the present share: the game's `periscope stop`, `Action::PeriscopeStop`). AI boats raise the attack periscope at periscope depth and lower it deeper. |
| Head | Height above the reference point = the model's housed head (the tube's top at rest, `MastSpec::housed_head`) + extension × `max_height`, the same head the renderer draws (`World::mast_head`); above the local water = that − depth + heave − wave surface. A class without a model: 1 m above the water fully raised at the ordered periscope depth (`PERISCOPE_EYE_HEIGHT`, *guess*) less (1 − extension) × travel. With the data a stock VIIC at 12 m on the gauge (reference 7.47 m deep under the keel datum) holds its raised head 5.26 + 5 − 7.47 ≈ 2.8 m above the water ("Depth datum"). |
| Lowering | A raised periscope is lowered when its fully raised head would be more than 2 m under while the boat sinks faster than 0.15 m/s (`AUTO_LOWER_SINK_RATE`, *guess*: the boat dives; held at a depth the player can raise it with the head under water, which shows the water), when it stops working, the boat dies, or above `Tuning::periscope_max_speed` (OAE 7.5 kn, GWX 7.0 kn; stock none). Above `Tuning::periscope_blur_speed` (OAE 5.0 kn, GWX 4.5 kn; stock none) `PeriscopeView::blurred` is set: the game says the view is blurred and blurs the scene (`opensh::periscope::scene_blur`, `Renderer::set_scene_blur`). Both speed rules act only near periscope depth: with the gauge (keel depth) no shallower than `periscope::SPEED_RULE_DEPTH` by boat type, 8 / 9 / 9.6 / 12 m for the II / VII / IX / XXI (the crew layout's type, a boat without one as the VII; `speed_rule_applies`; which type is which a *guess*), so a boat on the surface or awash keeps her scopes at any speed. Values: the packs' patch settings file (data; `Val19`, `Val18`), read in `opensh::profile::load_tuning`; profile stand-ins `[SENSORS] PeriscopeMaxSpeed` / `PeriscopeBlurSpeed` only when the file is missing. A raise these rules refuse (the mast down) or a raised scope they lower is reported once per order for the player's boat (`SimEventKind::PeriscopeStopped { scope, reason: StopReason::{TooFast { limit }, Diving, Damaged}, refused }`); the game logs it (`game/event-log.md`, "Event log"). A XXI's periscope that will not rise (OAE) is this speed limit: the XXI goes 17 kn submerged and coasts down slowly (from flank, still 9-10 kn a minute after Ahead Slow). Real data (`real_periscopes_rise_on_every_boat`, stock/OAE/GWX, all 53 submarine classes held stopped at their periscope depth): both scopes rise in their `ext_time`; classes without tower data (OAE/GWX Type XIV and XXIII, GWX's AI VIIC/41, foreign boats) use the fallback; raised attack head out of the water: XXI stock 1.23 m, OAE 2.61 m, GWX 0.61 m. |
| Own view | Through the higher raised working periscope with its head above the water (eye = head height, ≥ 0.1 m); blind while it is washed: a wave comes within `WASH_RUN_UP` 0.25 × `H_s` of the head (run-up on the tube and spray, *guess*), and for `WASH_CLEAR_TIME` 1 s after the water falls away. The water is the drawn sea at midship (`physics::waves`, the detailed sampler at the displaced point); the dived hull does not heave, so only the waves move the water against the head. Stock VIIC, attack scope fully raised, the drawn sea (`real_sea_slow_heavy_motion`): washed at 11 / 12 / 13 m on the gauge (head 3.8 / 2.8 / 1.8 m above calm water) 0 / 0 / 1.6 % of the time at 10 m/s, 2.9 / 13 / 43 % at 15 m/s; the head itself under the water 0 / 0.6 / 6 % at 15 m/s. `PlayerView::periscopes` (`PeriscopeView { extension, ordered, head_height, head_above_reference, sees, washed, working, blurred }`; `washed` drives the game's "periscope head under water" note). The station's picture agrees: its camera sits at `head_above_reference` (under the sea level when the head is under: the under-water look); black only while lowered or out of action (`game/periscope-and-tdc.md` Periscope and TDC). |
| Exposure | What the enemy's eyes see of a dived boat: only the raised masts above the water, every raised mast at once (the figures *guesses*): each its whole model box (`MastSpec::section`, the tube node's subtree box, no separate head; 0.3 m each way where the model gives none, `HEAD_WIDTH`, *guess*), fore-and-aft length × (1 − \|cos\|) + breadth × (1 − \|sin\|) of the line of sight's angle off the bow, over the height its tip stands above the higher of the eye's band (stock 0 m, packs 0.1 m) and the tower's top (`periscope::masts`, `sight::SeenParts`); a fully raised periscope standing a few metres out shows one to a few square metres. No feather, wake, standard or swirl adds to it; the eyes have no minimum area (`MinSurface` 0, as read). It runs through the enemy's detection rule ("Sensors", Detection rule: area against `Enemy surface factor`, the speed term, light, fog, waves; no horizon), so the data sets' factors apply (OAE's `Enemy surface factor` 100 m², stock 400, GWX 350). Each round with a mast up is a fresh draw. Radar: an escort's set sees the same masts' area less its `MinSurface` (`asw::radar`). The crew's rule keeps the masts' side-on and end-on areas blended by the aspect (`periscope::exposure`). |

Numbers (`tests/it/periscope.rs`; stock factors, the eye's band as stock's
`AI_Visual` 8000 m, a stopped escort with a 20 m mast, day, sea state 2, the synthetic boat's
attack periscope fully raised without a model: head 1 m out, 0.3 m wide, 0.3 m², area term
0.027): at 1200 m never seen (the strength stays under the sensitivity); at 300 m within
7–193 s (16 seeds, median 43 s), at 600 m median 111 s, at 1000 m 5 of 16 within 20 min;
20 s looks every 90 s seen at 300 m for 5 of 8 seeds, never at 1200 m; at night (light 0.1)
or in sea state 6 not even at 300 m; a cargo ship sees exactly as the escort (same eye). The
rule has no lookout factor by ship type and no feather term; speed counts only through the
target speed term (×1.1 at 5 kn). The rule's rough figure for half a square metre
at 1200 m: stock about ten minutes on average, OAE (area factor 100, light factor 1.3) 30–50
s. OAE's `Enemy surface factor` makes a periscope about
twice as visible as stock.

## Acoustic sensors

Module `sensors::acoustic` (`src/crates/opensh-sim/src/sensors/acoustic.rs` state and orders;
`acoustic/config.rs` sets and configuration, `acoustic/model.rs` pure model functions,
`acoustic/detection.rs` the tick: a per-unit precompute, then per listener a hydrophone
pass and a sonar pass), state in
`state.sensors.acoustic`. Sets: `AcousticSet` (range, target/sensor heights, bearing and
elevation windows, `Sensitivity`) from `AI_Sensors.dat` / `Sensors.dat`;
defaults: escorts (`UnitType` 0..4) the generic
`AI_Hydrophone` + `AI_Sonar`, submarines the boat hydrophone; `asw::equip` puts the dated
unit fits in. Constants: `AcousticConfig::load(vfs)` (`Sim.cfg` `[Hydrophone]`, `[Sonar]`,
`Sensors.cfg` families, `Contacts.cfg` classes; defaults = stock).

| Step | Rule |
|------|------|
| Noise | `unit_noise` (what the enemy hears), the cube law: the screws' share of their rated revolutions (`snapshot::shaft_share`) cubed × the power of the engine driving them. A boat's (`boat_noise`, `AcousticConfig::boat_noise`) follows the data's hydrophone `Sensitivity` S (`Sim.cfg [Hydrophone]`, *data*: stock 0.03, the packs 0.04): the propeller term ÷ (her electric-motor power ÷ S × 0.0741 *(reference)*, about 2.47 × the motor power in stock and 1.85 × in the packs) ÷ her number of screws (the `.sim`'s propeller list, one without it), plus a constant 1.3 × S *(reference)* (stock 0.039, the packs 0.052) unless rigged for silent running. A stock VIIC (two screws) on her motors: 0.24 at full revolutions, 0.064 at half, 0.039 stopped; the packs 0.32, 0.086, 0.052; the diesels × their power over the motors'. Every other ship's ÷ 2.24 MW, a ship whose `.sim` has no `eng_power` at the default 2000 bhp (×0.67 at full revolutions, `DEFAULT_SHIP_POWER`), a ship whose `.sim` lists no propeller a vanishing 10⁻⁶ (`SILENT_SHIP_NOISE`). No speed, cavitation, depth or pump term. `PlayerView.noise` uses it. `radiated_noise` (a noise by speed) serves only tests. |
| Hydrophone | Heard within the set's band (`MaxRange`) by the detection rule ("Sensors", Detection rule): the enemy's with the `Sim.cfg` `[Hydrophone]` keys (a set's own `Sensitivity` overrides; noise = `unit_noise` ÷ `Noise factor`; the listener's own speed and the sea figure, the sea's mean rise or fall in metres), the crew's with the `Sensors.cfg` hydrophone terms and the set's base rate (stock `BalkonGerat` 340° ÷ 16° × 0.95 ÷ 30 s ≈ 0.67/s), the noise term the revolutions threshold. Bearing and elevation windows of the set *(data)*: the escorts' sets cover 135° either side of the bow (OAE and GWX `AI_Hydrophone` 130°), so a boat trailing in the arc straight astern is not heard; Height band: `MinHeight` and `MaxHeight` are heights above the sea surface (negative below it), and a set hears or pings only a target with some part of its body (keel to top) inside the band; that part's height sets the sonar's area (`acoustic::band_part`, `covers`). Stock's AI sets all have −300 to −10 m *(data)*, so a surfaced boat (keel a few metres down) is never heard or pinged and a boat at periscope depth shows only her lowest metres; the packs' general `AI_Hydrophone` has −300 to 0 m and hears any hull below the waterline, a surfaced boat included. A sweeping crew set (a `SweepArc`) with realistic sensors on hears only inside its sweep's window (`acoustic::in_sweep_window`: the beam runs over the starboard, then the port sector once per `SweepPeriod`; the base rate is the rate inside it, stock 0.67/s, about 0.03/s on average); the player's sound signal is what the set picks up, whatever the window. The boat's hydrophone set carries `RPMDetLevel` (stock 0.25 *(data: `Sensors.dat`)*): a ship at or below that share of its full revolutions (speed / class top speed, *ours*) is not heard at all; the AI sets have none. The boat's set works only with the listener's keel 8 m or more below the sea (`sensor depth`, *data*), so a surfaced boat hears nothing. Hydrophone health scales the rate. |
| Sonar | Every enemy sonar looks at every detection round, whether or not its ship hunts or pings: on station in a convoy's screen, on patrol, hunting. Pinging is only the sound and the report ("Pings" below). The player's own sonar looks only while switched on (`set_sonar_active`). Decoys are targets of their own for the enemy's sonars (`sensors-radar.md`, "Decoy lure"). The echo by the detection rule with the `Sim.cfg` `[Sonar]` keys (area = the target's width across the line of sight, its length side on and beam end on, × the height of its body inside the set's height band; own speed, sea) within the set's band; a sweeping crew set only inside its sweep's window, as the hydrophone; elevation window 90..100° → blind closer than ≈ 5.7 × depth difference *(data)*; sonar health scales the rate. |
| Help | An enemy hydrophone or sonar gains a target at its rate × 200 (no floor) while another sensor of the same ship holds it: her eyes or radar, or the other acoustic set (`detect::Known::Helped`, *reference*); its own strength must still be above S. The eyes and the radar have the same help from the hydrophone and the sonar ("Sensors", Detection rule). |
| Keeping | A held track of the crew's stays `Decay` 150 s (`Sensors.cfg`) after the last detection; the enemy's hydrophone keeps it only the 3 s grace (`Contacts.cfg`'s imprecise 600 s is the player's map contacts'; "Sensors", Keeping). A sonar track stays the `Sim.cfg` `[Sonar]` `Lose time` (30 s) for the crew; the enemy's sonar keeps it 3 s and can slip at each round with the chance round ÷ `Lose time` ("Sensors", Detection rule). Fixes: `hydrophone_fix`, `sonar_fix` (`Fix { position, velocity, at }`); hydrophone fixes are bearing-only for the AI (range drawn 0.6..1.4 ×, `asw`). |
| Disturbance | A depth-charge explosion deafens no one in stock and GWX: `acoustic::disturbance_time` is the data set's `Tuning::disturbance_time` (0 in stock and GWX; OAE: its tuning file's duration, 60 s, *data*), and an escort's hydrophone and sonar keep their normal rate beside her own pattern. Where the time is not 0, each detonation deafens both sets within 400 m (`DISTURBANCE_RADIUS`, *guess*) for that time. The extra `charge_deafening` (`fidelity.md`) gives a set without a time the tunable `sensors.charge_deafening_time` (60 s, *guess*). With `Tuning::hydrophone_deaf_on_snorkel` (OAE) a boat's hydrophone hears nothing while its diesels run on the snorkel. |
| Player reports | `SoundContact { observer, contact }` when the boat's hydrophone gains a hostile contact and when its description changes (≥ 120 s apart; the event log reports only the first, `game/event-log.md`): `SoundContactView { target, bearing (relative), class (Merchant/Warship by unit type), speed (Stationary/Slow/Medium/Fast/VeryFast by `Contacts.cfg` thresholds), closing (the range falls), aspect (Closing / MovingAway / Constant: the boat within 60° of the contact's bow or stern, `aspect_of`), range (Short ≤ 1 km / Medium ≤ 3 km / Long) }` — for example "Warship, moving fast, moving away, bearing 014, long range". |
| Pings | The ping the player hears is tied to the enemy sonar's own result, not to the ship's hunt (`acoustic::ping_sounds`, after every sensor has looked; "The ping the player hears"). A ship's ping is heard while its sonar works at its depth, the boat lies within the set's `MaxRange`, the ship's chosen target is the boat, and its sonar either has her or gave her a strength above S in its last round (`SonarLook`, recorded by the sonar pass for the player boats; not saved). The chosen target is always one of the ship's contacts (`asw::escort::has_contact`): one of her sensors holds the boat, or she remembers her or took her from another unit within the lost-contact time (a hunt of an alarm's datum counts for any hostile boat, *our reading*); a ship with no contact of the boat never pings her, however strong her sonar's reading, so a screen escort's sonar, looking all the time, pings only once something has detected the boat; a ship hunting another boat does not ping this one. The sonar has her while its contact is held: in its last round, or in the 3 s grace while none of the ship's other sensors (eyes, radar, hydrophone; the enemy has no sensor that hears the boat's radar) has her. A boat with no hull in the set's height band (a surfaced boat against every stock set and the packs' named sets, −300 to −10 m *(data)*) gets strength 0, so the pinging stops at once when the ship sees her, else after the grace at most, and stays stopped while the ship keeps her by eye or radar and fires on her; it starts again once she dives back into the band. At most two ships ping a boat (`PINGING_SHIPS`): those whose sonar has her first, then the higher strength, then the nearer. Each enemy ship's pinging state (`AcousticState::sonar_active`, the snapshot's sonar flag) is set by this choice every pass: true while she is one of the ships the boat hears pinging. A ship starting to ping, the first time or after any stop, is heard one interval later (at that moment's range and catch), then every interval; a ship that stops for want of any contact of the boat holds her countdown where it stood and goes on from there, so her first ping after regaining the boat can come sooner. A stopped ship keeps no standing among the two (keeping her last standing until she pings again, a *guess*, is not built). The interval: 1 s + 1.35 s per km of range, 2 s longer while the sonar has not caught her (`ping_interval`). Each heard ping is a `PingHeard { by, target, loudness }`: 100 − 21 × the share of the set's range, without a catch 88–94 % of that drawn per ping (`ping_loudness`; the hydrophone station's 3 louder and hearing it only inside the boat and at that station are not yet built). The ping clock per ship is saved. |
| Pinged | The report "Enemy is pinging us", with a heard ping: `Pinged { by, target }`, at most every 180 s *(our choice)*. |
| Player's hydrophone | Each acoustic update lists what the player's hydrophone hears this pass (`AcousticState::heard`, `HydrophoneSignal { target, bearing (true), range, reach }`; `margin` = 1 − range / reach): every unit the pass detects, before track keeping, so the same ranges, arcs, depths, snorkel deafness and disturbance apply. With several player boats `heard` is the first boat's and the others' are kept by boat (`AcousticState::heard_by(boat, first)`; saved only when there are any). The snapshot carries the viewer's (`PlayerView::hydrophone`) for the sound station's headphones (`game/sound.md`, "Hydrophone station"); the station itself changes nothing in the simulation. |
| Player sonar | `Command::SonarPing { bearing }` (one ping): `SonarEcho { bearing, range }` per target in the beam, the range × (1 ± 5 %) drawn per echo (`PING_RANGE_ERROR`, *reference*; seeded by the tick, the target and the pinger). The error is the same on every ping, however many went before; the pings per target are still counted and saved. No enemy hydrophone hears the ping: escorts hear only the boat's propellers. With the extra `ping_betrayal` every hydrophone within 1.5 × the sonar's range (the tunable `sensors.ping_betrayal_reach`, *guess*) detects the boat at once. |
| Echo sounding | `Command::EchoSounding` (the navigator's "Depth under keel"): betrays nothing; with the extra `ping_betrayal` it betrays the boat as her own ping does (the sonar's range, else the enemy sonar's 4 km, × 1.5). The sounded depth `acoustic::sounded_depth` is the depth under the keel × (1 ± 5 %) drawn per sounding (`SOUNDING_ERROR`, *reference*, unverified). The navigator's report reads it from the snapshot (`PlayerView::sounded_depth_under_keel`, drawn for the snapshot's tick); the depth-under-keel gauge and the sound cues read the exact depth (`PlayerView::depth_under_keel`). |
| Silent running | `Command::SilentRunning(bool)`: removes only the boat's constant noise term (Noise above); her propellers sound as before. If faster than slow, the boat is put to `Slow` (`asw::expand_orders`). |

The hydrophone follows the detection rule: the range line
reaches 0 only at `MaxRange`, so the boat's 20 km set hears any ship above `RPMDetLevel`
within its band, the farther the slower (`tests/it/hydrophone.rs`, stand-in classes: a
merchant at 8 of 10 kn 0.37/s at 8 km, 0.03/s at 19 km; a destroyer at 17 of 32 kn 0.16/s at
10 km, at 10 kn 0.035/s, at 5 kn not at all; own speed 8 kn × 0.78, 15 kn × 0.58). Each ship
is heard on its own revolutions (no summing).

The enemy's hydrophone and sonar by the same rule (`tests/it/asw.rs`, a stopped escort, the
boat 60 m deep beam on, stock keys): the hydrophone within 90 s hears 2 and 4 kt not even at
200 m, 5 kt to 400 m, 7 kt to 900 m, 9 kt to 1500 m, a boat rigged for silent running not at
all; the sonar gains a stopped boat at 60 m broadside on (echo area across × her
height inside the band) at 500 m and 1000 m after about 30 s, 2000 m 48 s, 3000 m 250 s,
not at 4500 m.

Tests: `tests/it/asw.rs` (the enemy's hydrophone by depth, speed and silent running; sonar
gain; player report of a merchant abeam), `tests/it/hydrophone.rs`, `tests/it/pings.rs` (the
pings' interval, loudness and report, the pinging state; one decoy draws one of two pinging
escorts and never one that only listens; none on a surfaced boat, the pinging stopping within the
grace once she surfaces, one interval after she dives back; none before the ship has a contact
of the boat; an escort's hydrophone beside a pattern of charges, deafened only by the extra; no
enemy hears the boat's ping or sounding unless `ping_betrayal` is on; the ping's range error
within 5 % and no smaller on the tenth ping than on the first); real data
`real_asw_surfaced_boat_is_not_pinged` (per set: a destroyer holding a dived VIIC on sonar
loses her within seconds of her surfacing and stops pinging while its eyes or radar have her;
the set's general `AI_Hydrophone` hears her exactly when its band reaches the surface); unit
tests in the module (`only_the_hull_inside_the_band_is_heard`, `heard_pings_follow_range_and_catch`,
`boat_noise_follows_the_data_sensitivity`, `charge_deafening_only_where_tuned_or_switched_on`,
`sounded_depth_lies_within_five_percent`; `acoustic::detection`:
`another_sensor_holding_the_target_speeds_the_hydrophone_200_times`); `tests/it/convoy.rs`
`a_screen_sonar_finds_a_boat_at_periscope_depth_before_any_ping` (a screen escort with only a
sonar gains a boat at periscope depth creeping by at 3 kt 600 m off, no ping heard before).

To measure: hydrophone ranges by speed and depth, the effect of silent
running, sonar gain time and blind range, how often "pinging us" repeats.

## Crew efficiency flags

`Sensors.cfg` `[SensorParameters]` has one `<sensor> uses crew efficiency` flag per sensor:
visual, radar, hydrophone, sonar, radar warning and radio direction finding. OpenSH reads each
as written, a `true` with tabs before its comment included, in every data set: the crew's
efficiency scales every sensor whose flag is true. As the data has them *(data)*: stock true for
the hydrophone, the sonar and the radar warning, false for the visual, the radar and the
direction finder; OAE and GWX true for all six. The readers: `crew::CrewSensorSwitches` (visual;
hydrophone, which the sonar follows, both the radio room's sound man),
`sensors::radar::RadarFamily::uses_crew`, `sensors::warning::WarningFamily::uses_crew`. OpenSH
has no radio direction-finding sensor on the boat, so that flag is read by no rule. Real data:
`tests/it/real_sensor_flags.rs` (`real_sensor_flags_read_as_written`: each flag as the raw text
writes it, and each reader's switch the same, in every set).
