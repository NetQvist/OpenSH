# Sensors: periscopes and acoustic sensors

Part of [sensors.md](sensors.md): the periscope as an observer and a target, hydrophone and sonar.

## Periscopes

Module `sensors::periscope` (`src/crates/opensh-sim/src/sensors/periscope.rs`), state in
`state.sensors.periscopes`. Data (`notes/content/rules/sensors.md`, "Periscope detection"):
every boat has an attack and an observation periscope (`Basic.cfg` equipment slots 0/1,
`.sns` `O02`/`O03` → `Periscope`); the keys raise or lower them while held or all the way
(`Rise_periscope` with the repeat flag, `Rise_whole_periscope`, ...: PgUp/PgDn and
Insert/Delete, Ctrl = whole; OpenSH: PgUp/PgDn, `game/controls.md`);
the manual: the attack head is small and hard to see, the observation head large, and a
raised periscope is the easier to see the higher it stands, so it is kept low and up no
longer than needed. The conning tower's `.sim` gives each periscope's travel and raise time
(`obj_Extensible` `max_height`, `ext_time`; `notes/formats/sim/objects.md`): stock every boat 5 m in
10 s; OAE 5 m in 10 s (IX observation 5.5 m); GWX VIIC attack 5 m in 16.7 s and observation
2.5 m in 8.3 s, IIA 5 / 16.7 and 3 / 8.3, IX 5 / 16.7 both. The masts move 1.3 times
faster than `ext_time` says (`RAISE_SPEED_FACTOR`; stock 5 m in 7.7 s, 0.65 m/s): observed by
the original stock game (`notes/observed/handling/periscope-raise.md`),
the stock attack head rose about 0.65 m/s, and no reading of the data gives that (the
conflict in `open-values.md`). No data file gives a periscope's
seen size or a detection probability: those numbers below are guesses (`open-values.md`).

| Step | Rule |
|------|------|
| State | Per boat and scope a `Mast { extension 0..1, ordered }`; boats spawn with both lowered. `Command::Periscope { scope, extension }` orders a share of the travel (a damaged scope, equipment health 0, stays down). Masts move over their `ext_time` / `RAISE_SPEED_FACTOR` (`MastSpec::full_time`, loaded per class by `periscope::load_masts` from the boat's assembled model, the last tower of its `.eqp`, into `SubmarineParams::masts`; a class without tower data, e.g. the synthetic test boats, uses the stock 5 m / 10 s). An order may stop a mast part way (`Command::Periscope` with the present share: the game's `periscope stop`, `Action::PeriscopeStop`). AI boats raise the attack periscope at periscope depth and lower it deeper. |
| Head | Height above the reference point = the model's housed head (the tube's top at rest, `MastSpec::housed_head`) + extension × `max_height`, the same head the renderer draws (`World::mast_head`); above the local water = that − depth + heave − wave surface. A class without a model: 1 m above the water fully raised at the ordered periscope depth (`PERISCOPE_EYE_HEIGHT`, *guess*) less (1 − extension) × travel. With the data a stock VIIC at 12 m on the gauge (reference 7.47 m deep under the keel datum) holds its raised head 5.26 + 5 − 7.47 ≈ 2.8 m above the water: the observed 2½-3 m ("Depth datum"). |
| Lowering | A raised periscope is lowered when its fully raised head would be more than 2 m under while the boat sinks faster than 0.15 m/s (`AUTO_LOWER_SINK_RATE`, *guess*: the boat dives; held at a depth the player can raise it with the head under water, which shows the water, observed), when it stops working, the boat dies, or above `Tuning::periscope_max_speed` (OAE 7.5 kn, GWX 7.0 kn; stock none). Above `Tuning::periscope_blur_speed` (OAE 5.0 kn, GWX 4.5 kn; stock none) `PeriscopeView::blurred` is set: the game says the view is blurred and blurs the scene (`opensh::periscope::scene_blur`, `Renderer::set_scene_blur`). Values: the packs' patch settings file (data; `Val19`, `Val18`), read in `opensh::profile::load_tuning`; profile stand-ins `[SENSORS] PeriscopeMaxSpeed` / `PeriscopeBlurSpeed` only when the file is missing. A raise these rules refuse (the mast down) or a raised scope they lower is reported once per order for the player's boat (`SimEventKind::PeriscopeStopped { scope, reason: StopReason::{TooFast { limit }, Diving, Damaged}, refused }`); the game logs it (`game/event-log.md`, "Event log"). The observed "can't raise the periscope on a XXI" (OAE) was this speed limit: the XXI goes 17 kn submerged and coasts down slowly (from flank, still 9-10 kn a minute after Ahead Slow), and the raise was refused without a word. Real data (`real_periscopes_rise_on_every_boat`, stock/OAE/GWX, all 53 submarine classes held stopped at their periscope depth): both scopes rise in their `ext_time`; classes without tower data (OAE/GWX Type XIV and XXIII, GWX's AI VIIC/41, foreign boats) use the fallback; raised attack head out of the water: XXI stock 1.23 m, OAE 2.61 m, GWX 0.61 m. |
| Own view | Through the higher raised working periscope with its head above the water (eye = head height, ≥ 0.1 m); blind while it is washed: a wave comes within `WASH_RUN_UP` 0.25 × `H_s` of the head (run-up on the tube and spray, *guess*), and for `WASH_CLEAR_TIME` 1 s after the water falls away (the lens clears in about 1 s, *observed* in the original stock game). The water is the drawn sea at midship (`physics::waves`, the detailed sampler at the displaced point); the dived hull does not heave, so only the waves move the water against the head. Stock VIIC, attack scope fully raised, the drawn sea (`real_sea_heavy_motion`): washed at 11 / 12 / 13 m on the gauge (head 3.8 / 2.8 / 1.8 m above calm water) 0 / 0 / 1.6 % of the time at 10 m/s, 2.9 / 13 / 43 % at 15 m/s; the head itself under the water 0 / 0.6 / 6 % at 15 m/s. `PlayerView::periscopes` (`PeriscopeView { extension, ordered, head_height, head_above_reference, sees, washed, working, blurred }`; `washed` drives the game's "periscope head under water" note). The station's picture agrees: its camera sits at `head_above_reference` (under the sea level when the head is under: the under-water look); black only while lowered or out of action (`game/periscope-and-tdc.md` Periscope and TDC). |
| Exposure | What the enemy's eyes see: each raised head above the water, an equivalent area of 6 m² (attack) or 12 m² (observation) per metre of head out of the water (head, standard and swirl, not their geometric size), plus the feather of a moving boat, 2.5 m² × speed² (m/s), × (1 − sea state / 6) (lost among the white caps) *(guesses, set by the observed rule of thumb below)*; top and visible height = the head. Merchants' lookouts see a periscope at half a warship's range (`MERCHANT_PERISCOPE_LOOKOUT` *(guess, same rule)*). It runs through the visual model above (area against `Enemy surface factor`, the speed weight, light, fog, waves and crest masking, horizon), so the data sets' factors apply: OAE's `Enemy surface factor` 100 m² (stock 400, GWX 350) doubles a periscope's range against stock. Detection accumulates over the exposure time (the detection time grows with range; progress fades while the scope is down). Radar: a periscope echo only while a head is above the water. |

Calibration: the observed rule of thumb (from play; a rule of thumb, not data):
by day in a calm sea an alert escort usually spots a periscope left up longer than a quick
look inside about 1000–1500 m, sooner when the boat makes more than 3–4 kn; looks of
10–20 s with the head barely clear at creeping speed usually pass unseen; night, heavy seas
and poor visibility shrink the distances a great deal; merchant lookouts are much less sharp
than escorts'. Numbers (`tests/it/periscope.rs`; stock factors, a stopped escort with a 20 m
mast, day, sea state 2, attack periscope fully raised): at 1200 m sighted after 43 s at
2 kn and 29 s at 5 kn; at 2000 m after 45 s at 5 kn, never at 2 kn; 15 s looks every 90 s at
2 kn: never; at night (daylight 0.1) or in sea state 6 not at 1200 m (at night seen at
400 m); a cargo ship not at 1200 m, at 500 m yes; head raised to 0.25 m: not at 1200 m; a
stopped periscope not at 2000 m. These use the synthetic boat (head 1 m out fully raised, 10 s
raise; 1200 m: 46.5 s at 2 kn, 32.8 s at 5 kn; 2000 m at 5 kn: 48.8 s; 20 s looks every 90 s
at 2 kn: never); a data boat's head stands higher (row "Head"). OAE's `Enemy surface factor` makes a periscope about
twice as visible as stock.

## Acoustic sensors

Module `sensors::acoustic` (`src/crates/opensh-sim/src/sensors/acoustic.rs` state and orders;
`acoustic/config.rs` sets and configuration, `acoustic/model.rs` pure model functions,
`acoustic/detection.rs` the tick: a per-unit precompute, then per listener a hydrophone
pass and a sonar pass), state in
`state.sensors.acoustic`. Sets: `AcousticSet` (range, target/sensor heights, bearing and
elevation windows, `Sensitivity`) from `AI_Sensors.dat` / `Sensors.dat`
(`notes/content/units/asw-library.md`); defaults: escorts (`UnitType` 0..4) the generic
`AI_Hydrophone` + `AI_Sonar`, submarines the boat hydrophone; `asw::equip` puts the dated
unit fits in. Constants: `AcousticConfig::load(vfs)` (`Sim.cfg` `[Hydrophone]`, `[Sonar]`,
`Sensors.cfg` families, `Contacts.cfg` classes; defaults = stock).

| Step | Rule |
|------|------|
| Noise | `radiated_noise` = max((speed / 15 kt)², 0.001); warships × min(1, speed / 15 kt)^1.45 (`WARSHIP_QUIET_EXPONENT`: turbines quiet when slow) *(guess, fitted to observed account below)*; × 0.5 submerged (electric) *(guess)*; × 2 above the cavitation speed 4 kt × √(1 + keel / 10 m) *(guess)*; × 0.25 rigged for silent running *(guess)*. `unit_noise` (what the enemy hears): a snorkelling boat counts as on diesels (not × 0.5), and running pumps add 0.1 *(guess; review item 2: slow and noisy)*. `PlayerView.noise` uses it. |
| Hydrophone | Range = set range × `range factor` × min(1, noise / sea noise)^(`noise factor` × family) × (1 − `speed` × min(own speed / 15 kt, 2)^1.5) × hydrophone health; sea noise = 1 + waves × family waves × max(0, sea state − 2)² (the listener's sea) *(form and exponents guesses, fitted to observed account below)*. Bearing and elevation windows of the set *(data)*: the escorts' sets cover 135° either side of the bow (OAE and GWX `AI_Hydrophone` 130°), so a boat trailing in the arc straight astern is not heard (`notes/content/units/asw-library.md`); AI sets hear only targets 10 m or more below the sea. Time as visual (`Detection time` 1 s, `Sensitivity` 0.03). The boat's hydrophone set carries `RPMDetLevel` (stock 0.25 *(data: `Sensors.dat`)*): a ship below that share of its full revolutions (speed / class top speed) is not heard at all (twoteam/behaviour_spec_two_team.md 3.2 (A); the share of revolutions read as speed over top speed is ours); the AI sets have none. The boat's set works only with the listener's keel 8 m or more below the sea (`sensor depth`, *data*), so a surfaced boat hears nothing. |
| Sonar | Only while pinging (`set_sonar_active`; escorts ping when they hunt, a convoy's screen once the convoy is alerted: `escorts.md`, "Screen alert"). Range = set range × (echo area / `surface` 200 m²)^(0.25 × `aspect`) (side area L × B, end area B²) × (1 − (own speed / 20 kt)⁴) × waves × sonar health, capped at the set range. Elevation window 90..100° → blind closer than ≈ 5.7 × depth difference *(data)*; time 20 s × (1 + r / (0.03 × range)). |
| Keeping | A held track stays `Decay` 150 s (`Sensors.cfg`) after the last detection; an interrupted track's progress fades over one detection time *(guess)*. Fixes: `hydrophone_fix`, `sonar_fix` (`Fix { position, velocity, at }`); hydrophone fixes are bearing-only for the AI (range drawn 0.6..1.4 ×, `asw`). |
| Disturbance | Each detonation deafens both sets within 400 m for `Tuning::disturbance_time` (stock 60 s *(guess; manual: explosions spoil the acoustics for a while)*; OAE: its tuning file's duration *(data)*). With `Tuning::hydrophone_deaf_on_snorkel` (OAE) a boat's hydrophone hears nothing while its diesels run on the snorkel. |
| Player reports | `SoundContact { observer, contact }` when the boat's hydrophone gains a hostile contact and when its description changes (≥ 120 s apart; the event log reports only the first, `game/event-log.md`): `SoundContactView { target, bearing (relative), class (Merchant/Warship by unit type), speed (Stationary/Slow/Medium/Fast/VeryFast by `Contacts.cfg` thresholds), closing (the range falls), aspect (Closing / MovingAway / Constant: the boat within 60° of the contact's bow or stern, `aspect_of`, twoteam/crew_reports_spec_two_team.md 5.4 (D/A)), range (Short ≤ 1 km / Medium ≤ 3 km / Long) }` — the manual's "Warship, moving fast, moving away, bearing 014, long range". |
| Pings | A pinging sonar pings once per the data's sonar `Detection time` (`Sim.cfg` `[Sonar]`: stock 20 s, OAE 12 s, GWX 10 s; *our reading*: the data's only timing for the active sonar, no set gives a sweep period), the first as it starts (`ping_due`; the last ping per unit is saved). Each ping of an enemy within 1.5 × the set's range of a player boat (each of several, multiplayer) is a `PingHeard { by, target }` (the ping sound). |
| Pinged | The report "Enemy is pinging us", with a heard ping: `Pinged { by, target }`, at most every 180 s *(from third-party gameplay video 1, ADR 0017, `notes/observed/reference/video1-message-log.md`: an old stock-game recording, about 15 years old, patch level unknown, so it ranks below our own and the observed observations; the report repeats about every 3 game minutes)*. |
| Player's hydrophone | Each acoustic update lists what the player's hydrophone hears this pass (`AcousticState::heard`, `HydrophoneSignal { target, bearing (true), range, reach }`; `margin` = 1 − range / reach): every unit the pass detects, before track keeping, so the same ranges, arcs, depths, snorkel deafness and disturbance apply. With several player boats `heard` is the first boat's and the others' are kept by boat (`AcousticState::heard_by(boat, first)`; saved only when there are any). The snapshot carries the viewer's (`PlayerView::hydrophone`) for the sound station's headphones (`game/sound.md`, "Hydrophone station"); the station itself changes nothing in the simulation. |
| Player sonar | `Command::SonarPing { bearing }` (one ping): `SonarEcho { bearing, range ± 10 % }` per target in the beam; every hostile hydrophone within 1.5 × range hears it at once. |
| Silent running | `Command::SilentRunning(bool)`: noise × 0.25; if faster than slow, the boat is put to `Slow` (`asw::expand_orders`). |

Hydrophone calibration: observed account (ranks above guesses, below the data
and observations): a merchant at 7–9 kn in calm water is heard out to about 8–12 km; a convoy
no further than its loudest ship; a destroyer at 17 kn or more at the set's full 20 km, at
5 kn on a search about 3 km; rough seas cut ranges further; own speed: no sudden deafness,
about 1/5 of the reach lost at 8 kn and 1/2 at 15 kn. With the stock constants (noise factor
× family 0.5, so range ∝ speed) the boat's 20 km set gives: merchant 7 / 8 / 9 kn 9.3 / 10.7 /
12.0 km; destroyer 17 kn 20 km, 5 kn 3.0 km; merchant 8 kn 10.7 km calm, 6.6 km at sea state
6, 5.0 km at 8; own speed 8 kn × 0.81, 15 kn × 0.50 (`tests/it/hydrophone.rs`). Each ship is
heard on its own noise (no summing), so a convoy is heard as far as its loudest ship. Before
this change the own-speed term was linear (8 kn × 0.73) and the waves term at most × 0.9.
The data's own values (`Sim.cfg` `[Hydrophone]`, `Sensors.cfg`) still set the factors; the
added exponents only shape them.

Tests: `tests/it/asw.rs` (2 kt boat heard at 400 m but not 900 m, 7 kt at 1500 m not 2500 m,
silent 2 kt only at 200 m; sonar gains a stopped boat at 1000 m in ≈ 190 s, not under the
beam at 200 m nor at 4500 m; player report of a merchant abeam); unit tests in the module.

To measure in the original: hydrophone ranges by speed and depth, the effect of silent
running, sonar gain time and blind range, how often "pinging us" repeats.
