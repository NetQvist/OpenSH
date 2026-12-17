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
| Observers | Live ships (eye at 0.6 × mast *(guess)*, ≥ 5 m; mast from the cfg *(data)*) and submarines: surfaced (depth ≤ 0.5 m) bridge eye 5 m *(guess; historical VIIC tower top 4.7 m above the waterline agrees: notes/history/uboat-performance.md)*; submerged only through a raised periscope whose head clears the water, eye = the head's height (1 m fully raised at periscope depth, "Periscopes"), range capped at the `Periscope` set's `MaxRange` *(data: `Sensors.dat`, stock and OAE 6000 m, GWX 5000 m)*; otherwise blind. Every other lookout is capped too: AI observers at the `AI_Visual` set's `MaxRange` *(data: `AI_Sensors.dat`, stock 8000, OAE 9000, GWX 17000 m; twoteam/behaviour_spec_two_team.md 2.1 (A))*, the player's bridge watch (boat not looking through a periscope) at the `Visual` set's `MaxRange` *(data: `Sensors.dat`, stock 8000, OAE and GWX 16000 m; twoteam/behaviour_spec_two_team.md 3.1 (A))*; the caps only cut the range, the fitted terms below are unchanged (`VisualConfig::eye_cap`). The set's `PreciseRange` ("firm inside") and sweep keys are not used: the timer has no firm/unsure split. |
| Targets | Ships; submarines surfaced, or submerged by a tower breaking the waves or by their raised periscopes ("Periscopes"), whichever shows the larger area; torpedoes and wrecks below the surface are invisible. Silhouette: length × visible height (ships 0.4 × mast, boats 2.5 m *(guesses)*) side on, beam × height end on, blended by the `aspect` weight (0.9). AI observers (ships, aircraft, AI boats) do not see a target lower than the `AI_Visual` set's `MinHeight` *(data: `AI_Sensors.dat`, stock 0, OAE and GWX 0.1 m)*: a periscope head just breaking the surface. |
| Range | the fog term reads the visibility at the target and at the observer, the thicker ("Weather", Position); nominal 20 000 m (`Contacts.cfg` long range; no visual range in the data *(guess)*) × `range factor` 0.5 × √(area / `Enemy surface factor` 400 m²) (0.02..3) × (1 + `enemy speed` 0.2 × speed / 15 kt, ≤ 2) × (eye / 5 m)^(0.5 × `sensor height factor`) × fog (k = fog × family fog: blend to min(range, visibility)) × light (1 − k × (1 − daylight), k = 0.8; the daylight where the target is, "Daylight", Light by place; a ship or a surfaced boat is seen as by daylight 0.7, `SILHOUETTE_NIGHT_LIGHT`, but only out to 3 km, `SILHOUETTE_NIGHT_RANGE` (its outline against the night horizon), both fitted to the night escort observation, "Escorts at night"; beyond, the night's own light, raised by fires and star shells; against the twilight glow over the sun or in the moon's glitter path it is seen by that background's light, to the horizon, "Daylight", Backlight) × waves (`waves_term`: 1 − k × 0.5 × sea state / 9, k = 0.8; the observer's sea); capped by the geometric horizon 3570 m × (√eye + √top). |
| Time | t = `Detection time` 0.5 s × (1 + range / (`Sensitivity` 0.01 × effective range)) (`Sim.cfg`: at sensitivity × range the time doubles; linear reading *(guess)*). Progress builds at 1/t per second while in range and fades out of range (a full progress in 60 s, `PROGRESS_FADE` *(guess)*: a periscope raised again soon is seen sooner); at 1 → `ContactGained`. While progress builds, a track keeps the seconds still needed at its present rate (not saved); `SensorState::time_to_detect` gives the least over sight, hydrophone and sonar (0 when held), and `attention::player_detection_time` the least over the live enemies against the player's boat (`PlayerView::detection_time`, the stealth meter, `ui/hud/model.md`). |
| Keeping | A held contact stays while in range (re-evaluated every 5 ticks, "Performance"); out of range (or the observer blind) it is kept `Decay Time For Precise Sensor Contacts` (60 s) with its last position, then `ContactLost`; a dead observer loses its contacts at once. Within `Visual decay time` (200 s) after a loss, detection runs `already tracking modifier` (600) times faster. |
| Output | `contacts_of(observer)`: held contacts, true bearing and horizontal range (exact) to the last known position; `holds(observer, target)`. Deterministic, no randomness. |
| Pairs | An observer's pass visits only the targets within the widest range any target could have against it (the spatial broad phase, `performance.md` "Performance") and the targets whose track is not idle (held, in view, progress or an estimate left); an idle track out of reach would not change. Hydrophone and sonar likewise within the set's maximum range. With many observers the visual passes run on several threads, each on its own observers' rows. Same contacts, events and order as a pass over every pair. |
| Tracks held | Each observer's visual, hydrophone and sonar tracks are a sparse row (`broad::SparseRow`, `sensors::TrackTable`): only the targets it has seen or heard (a track not at its default), in target order; a target in reach that leaves the track at its default gets none. Memory follows the targets each observer meets, not the units a patrol ever streamed in (`performance.md`, "Long patrols"). The save writes each row's logical width and its tracks as before. A unit released for good (`SimState::release_units`) loses its own rows, hydrophone and sonar sets, radar, warning receiver and decoy type; every other row drops its idle tracks of released targets (`TrackTable::forget`; a track still held or fading waits for a later release), which no pass visits again and nothing reads (only held tracks are read). A listener out of play keeps no radar intercepts and no room for them. |

History (`notes/history/visibility.md`): convoys were usually first sighted at 10–15 nm
(18–28 km); no allowed source gives single-ship, night or periscope sighting ranges, so the
nominal range stays the data's long contact range.

Numbers (stock values, small merchant 78 m stopped, broadside): effective range from a
surfaced boat's bridge 11.3 km by clear day (12.7 km at 9 kt), from the periscope 7.6 km
(capped at the data's 6 km);
detection at 4 km after 18 s. Clear moonless night (daylight 0.14 from the sky clock):
0.31 × the day range, 3.5 km; at full darkness (daylight 0) 2.3 km by the light, raised to
the 3 km hull outline (`SILHOUETTE_NIGHT_RANGE`); fog bounds it as by day. A surfaced boat
seen from that merchant: 7.3 km by day, 3 km (the outline) by a clear night.

To measure in the original: first-sighting range and delay of a merchant by day, dusk, night,
fog; periscope vs bridge; how long a contact stays on the map after it is out of sight;
detection of a surfaced boat by escorts. Open: whether the data's detection is
probabilistic per check (`already tracking modifier` reads as a probability multiplier);
the real visual range per sensor (`.sns` links `AI_Visual`/`Periscope`); moonlight and
the eye-height factor's form; the mods' crew-efficiency sensor weights (our crew factor
scales the visual range: `Lookouts`, see "Crew"). Combined weights are clamped to
0..1, so the mods' light factors (5.0) make full darkness (daylight 0) blind; the sky clock
gives a clear moonless night 0.14 and an overcast one 0.04 (below), so periscopes stay
faintly visible at night. Real-data check:
`real_sensors_visual_config` (stock equals the defaults; OAE/GWX values as in the notes).

Parts of this topic: `sensors-light-weather.md` (Daylight, Visibility, Weather), `sensors-periscopes-acoustic.md` (Periscopes, Acoustic sensors), `sensors-radar.md` (Radar, warning receivers and decoys).
