# Sensors

## Sensors

Module `sensors` (`src/crates/opensh-sim/src/sensors.rs`). Visual (lookouts, bridge,
periscope) below; hydrophone and active sonar in `sensors::acoustic` (next table); the
boats' radar, radar warning receivers and sonar decoys in `sensors::radar`, `::warning`,
`::decoy` ("Radar, warning receivers and decoys"). Constants: `VisualConfig::load(vfs)` reads `data/Cfg/Sim.cfg`
`[Visual]`, `Sensors.cfg` `Visual ...`, `Contacts.cfg` and the sensor libraries'
`Periscope` (`Sensors.dat`) and `AI_Visual` (`AI_Sensors.dat`) sets (defaults = stock);
`asw::equip` (the mission loader) applies it with the acoustic constants. The data sets'
extra factors (moonlight, thermal layers, shallow water, the enemy's sensors by year) and
the `RealisticSensors` switch: `sensor-factors.md`. Props are never contacts: a class with
`ShipParams::contact` false (Sea units without a recognition-manual silhouette, such as
icebergs and buoys, and the packs' `UnitType` 203 wreck and sea life) shows nothing to
sight, hydrophone, sonar or radar (`sensors::is_contact`; `game/periscope-and-tdc.md`,
"Recognition manual"). Environment:
`SensorEnvironment { daylight 0..1, visibility m, sea_state 0..9 }` in
`state.sensors.environment` (default: day, 20 km, sea state 2); the daylight comes from the
mission's sky clock ("Daylight" below), the rest is set by the game. With a modelled sea the
sea state is read where each unit is (`weather::local_sea::unit_sea_state`: the WMO code of the
field's `H_s` × the hull's sea scale, reviewed each simulated second, "Weather", Sea), in place
of the environment's.

| Step | Rule |
|------|------|
| Observers | Live ships (eye at 0.6 × mast *(guess)*, ≥ 5 m; mast from the cfg *(data)*) and submarines: surfaced (depth ≤ 0.5 m) bridge eye 5 m *(guess; historical VIIC tower top 4.7 m above the waterline agrees: notes/history/uboat-performance.md)*; submerged only through a raised periscope whose head clears the water, eye = the head's height (1 m fully raised at periscope depth, "Periscopes"), range capped at the `Periscope` set's `MaxRange` *(data: `Sensors.dat`, stock and OAE 6000 m, GWX 5000 m)*; otherwise blind. Every other lookout is capped too: AI observers at their visual set's `MaxRange` (`AI_Visual` unless the class links its own) *(data: `AI_Sensors.dat`, stock 8000, OAE 9000, GWX 17000 m; twoteam/behaviour_spec_two_team.md 2.1 (A))*, the player's bridge watch (boat not looking through a periscope) at the `Visual` set's `MaxRange` *(data: `Sensors.dat`, stock 8000, OAE and GWX 16000 m; twoteam/behaviour_spec_two_team.md 3.1 (A))*; the cap ends the eye's band (`VisualConfig::eye_cap`); an enemy eye sees nothing nearer than its set's `MinRange` *(data)*. An enemy ship or boat sees with the visual record its `.sns` links on the date (`asw::data::EyeFit`; any AI sensor library, the packs' `WP_Visual` of 29 999 m too; twoteam/ai_escorts_spec_two_team.md 2.13 (A)): its band, `MinHeight` and `Sensitivity`; a class whose `.sns` links no visual record sees nothing; without a fit (no data) `AI_Visual`'s values. The player's `Visual` and `Periscope` records give the crew's base rate, `PreciseRange` (the range term's start) and `Surface` (the aspect term) ("Detection rule"). |
| Targets | Ships; submarines surfaced, or submerged by a tower breaking the waves or by their raised periscopes ("Periscopes"), whichever shows the larger area; torpedoes and wrecks below the surface are invisible. Silhouette: length × visible height (ships 0.4 × mast, boats 2.5 m *(guesses)*) side on, beam × height end on, blended by the `aspect` weight (0.9). AI observers (ships, aircraft, AI boats) do not see a target lower than the `AI_Visual` set's `MinHeight` *(data: `AI_Sensors.dat`, stock 0, OAE and GWX 0.1 m)*: a periscope head just breaking the surface. |
| Reach | An eye can see a target out to the end of its band (its set's `MaxRange`; the data's long contact range 20 000 m for an eye without a set) and the geometric horizon 3570 m × (√eye + √top); within that the detection rule ("Detection rule" below) decides how fast. Its terms read the visibility (the thicker at target and observer, "Weather", Position), the light where the target is ("Daylight", Light by place; a burning unit and a star shell overhead raise it; the tuning's night visibility scales the darkness) and the sea at the observer. Hulls have no night outline floor and the waves no crest masking: the rule's own terms are the whole effect. |
| Time | One draw per look against the rule's chance (`sensors::detect`; a held contact is kept, not drawn again). The enemy looks once per detection round (below); the player's watch every tick (rate × tick, the frame-time reading). `SensorState::time_to_detect` gives the mean time still needed (1 / rate) over sight, hydrophone and sonar (0 when held), and `attention::player_detection_time` the least over the live enemies against the player's boat (`PlayerView::detection_time`, the stealth meter, `ui/hud/model.md`). |
| Keeping | A held contact stays while the eye still sees it; when it is not seen (out of band, past the horizon, the rule's rate 0, or the observer blind) it is kept `Decay Time For Precise Sensor Contacts` (60 s) with its last position, then `ContactLost`; a dead observer loses its contacts at once. The player's watch regains a contact lost within `Visual decay time` (200 s) faster (`already tracking modifier`, fading out over that time, "Detection rule"). |
| Output | `contacts_of(observer)`: held contacts, true bearing and horizontal range (exact) to the last known position; `holds(observer, target)`. Deterministic: every draw comes from the seed, tick, observer, target and sensor (ADR 0016). |
| Pairs | An observer's pass visits only the targets within the widest range any target could have against it (the spatial broad phase, `performance.md` "Performance") and the targets whose track is not idle (held, in view, progress or an estimate left); an idle track out of reach would not change. Hydrophone and sonar likewise within the set's maximum range. With many observers the visual passes run on several threads, each on its own observers' rows. Same contacts, events and order as a pass over every pair. |
| Tracks held | Each observer's visual, hydrophone and sonar tracks are a sparse row (`broad::SparseRow`, `sensors::TrackTable`): only the targets it has seen or heard (a track not at its default), in target order; a target in reach that leaves the track at its default gets none. Memory follows the targets each observer meets, not the units a patrol ever streamed in (`performance.md`, "Long patrols"). The save writes each row's logical width and its tracks as before. A unit released for good (`SimState::release_units`) loses its own rows, hydrophone and sonar sets, radar, warning receiver and decoy type; every other row drops its idle tracks of released targets (`TrackTable::forget`; a track still held or fading waits for a later release), which no pass visits again and nothing reads (only held tracks are read). A listener out of play keeps no radar intercepts and no room for them. |

History (`notes/history/visibility.md`): convoys were usually first sighted at 10–15 nm
(18–28 km); no allowed source gives single-ship, night or periscope sighting ranges, so the
nominal range stays the data's long contact range.

Numbers (stock keys, the enemy's rule, a surfaced VIIC broadside, area term 0.9, clear
day, calm): the `AI_Visual` band 8000 m; the strength falls to the sensitivity 0.01 at the
band's end, so nothing is seen beyond about 7.5 km; at 2.3 km the rate is about 0.18/s
(about 5 s on average); the falloff halves near 800 m (√S of the band). By night the eyes
alone are slow; a boat heard first is seen ×200 as soon as the eyes' strength clears S
(2.6 (A)). The crew's watch sees a merchant anywhere in its band and horizon, at the set's
base rate ("Detection rule") times the terms.

To measure in the original: first-sighting range and delay of a merchant by day, dusk, night,
fog; periscope vs bridge; how long a contact stays on the map after it is out of sight;
detection of a surfaced boat by escorts. The rule's open readings (A?) are listed in
"Detection rule". Real-data check: `real_sensors_visual_config` (stock equals the
defaults; OAE/GWX values as in the notes).

## Detection rule

One model for every enemy sensor (eyes, hydrophone, sonar, radar of ships, AI boats) and
one for the player's crew (`sensors::detect`; twoteam/ai_escorts_spec_two_team.md 2.1,
2.3–2.6, 2.11 (A)). The spec wins over our earlier timings fitted to observation
(`notes/observed/combat/night-escorts.md` keeps the observed figures).

| Part | Rule |
|------|------|
| Enemy rounds | Each enemy unit looks in rounds: 0.7–1.3 s (uniform, drawn per round), 7–13 s while no hostile unit is within the widest reach of its sensors (eye cap, hydrophone, sonar, radar) (2.1 (A); `detect::Rounds`, saved). Contacts pass to other units once per round (the torpedo alarm, `escorts.md`). Between rounds the enemy's eyes only keep what they hold. |
| Enemy strength | Falloff 1 / (1 + (1/S − 1) × (d / R)²) over the band R (2.3 (A); `Sim.cfg` `Sensitivity` S, a set's own `Sensitivity` overrides it, 2.4 (A)), times the modifiers (2.4 (A); `Sim.cfg` factors of the sensor's section): fog only when the visibility v < R, × max(0, 1 − (d / v)(1 − (v / R)²)(1 − S)), d the plain distance from 0 m; light min(1, light / k); waves ÷ (1 + (w / k)²), w the wave figure: the sea's mean rise or fall (m; H_s / 4 × √(2/π) of the observer's sea state, *our reading* of the surface averaged, A?) ÷ `[Mech]` `Waves amplitude` (stock 0.5, `detect::wave_figure`); area min(5, √(area / `Enemy surface factor`)); enemy speed × (2 − 1 / (1 + (v / k)²)); own speed ÷ (1 + (v / k)²); noise min(1, noise / k), the noise the cube law of 2.10 ("Acoustic sensors", Noise); capped at 1. |
| Enemy chance | Below S nothing; above, rate = ((strength − S) / (1 − S)) / `Detection time` per second (2.5 (A)); chance per round 1 − e^(−rate × round). A target the sensor itself holds: rate × 200, at least 50 per second (`HELD_SPEEDUP`, `HELD_MIN_RATE`); one only another sensor of the ship holds (the eyes and the radar helped by hydrophone or sonar): rate × 200 with no floor (2.6 (A), `detect::Known`). The helped sensor still needs its own strength above S. The hydrophone and sonar are not yet helped by the eyes or by each other. |
| Crew chance | `Sensors.cfg` terms (2.5, the player's crew (A); `detect::crew_terms`): base rate from the set's record (`detect::crew_base_rate`): 1 / `SweepPeriod` without a `SweepArc`; with one, total sector width ÷ `SweepArc` × `ProbInsideArc` ÷ `SweepPeriod`, counting only inside the sweep's window (the beam runs once round the sectors per period, `detect::in_sweep_window`; the watch's sectors read as all round); no `Detection time` fallback. The acoustic sets do not turn a window yet: a sweeping set's base rate is its average, `ProbInsideArc` ÷ `SweepPeriod` (A?). Times, in order, each term whose key is not 0: fog 1 − (d − fog start) / (fog end − fog start) × k (the weather carries only the fog's end: start 0 m, A?); light ÷ k, uncapped, never negative; with `RealisticSensors` on also waves 1 − wave height × k ÷ target height (wave height the sea's mean rise or fall, at least 0.0001 m); range 1 − (d − `PreciseRange`) / (`MaxRange` − `PreciseRange`) × k beyond `PreciseRange`; aspect, only when half the seen area (width across × visible height) is under `Surface` × (d / `MaxRange`)²: 1 − k × needed ÷ seen; own speed and enemy speed 1 − k × knots ÷ (screws × top speed in m/s) (a ship's screws read as two, A?); noise (revolution share ÷ `RPMDetLevel` − 1) × k, a threshold (`sight::speed_share`, revolutions read as speed ÷ top speed); sensor height min(1, k × height ÷ wave height). A term at or below 0 ends the chance. Times the crew factor (`crew::efficiency`); chance per tick rate × tick against an even draw; no threshold. Held contacts (any of the crew's sets reported it within the family's `decay time`; whole seconds): `already tracking modifier` × (1 − t / decay) multiplies a sweeping set's rate, replaces a non-sweeping set's base rate (at least 1 per second) (`detect::crew_held`). |
| Round clock users | The enemy's torpedo sightings (`weapons::wake`: seen when the torpedo lay within the lookout's range at the latest round), gun target choice (`guns::firing`: an enemy picks a new target only at its rounds and keeps a live one between) and searchlight targeting (`searchlight`: ship lights re-pick at their owner's rounds) run on the same clock (2.1, 2.11 (A); `detect::Rounds::acts`). The aircraft's radar keeps its own timing. |

Parts of this topic: `sensors-light-weather.md` (Daylight, Visibility, Weather), `sensors-periscopes-acoustic.md` (Periscopes, Acoustic sensors), `sensors-radar.md` (Radar, warning receivers and decoys).
