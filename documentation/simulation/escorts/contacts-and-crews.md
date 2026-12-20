# Simulation: escorts, contacts, crews and outputs

How an escort keeps and regains a contact (fixes, radar, regaining), its star shells and crew,
how neutrals and damaged ships behave, the outputs, the slice scenario and the other ASW aids.
The hunt and its plans are in `hunt-and-plans.md`, the attack run in `attack-and-charges.md`.

| Step | Rule |
|------|------|
| Fixes | Best of sonar (exact), visual and radar (exact, with the boat's course and speed), hydrophone (bearing exact, range × 0.6..1.4, redrawn every 30 s; no motion); a partner's fix when better, and a listener's for the attackers of its group (voice radio; `hunt-and-plans.md`, "Group roles"). A remembered contact is dead-reckoned from the last fix along its course, its speed bleeding off 0.3 kt a second to a stop (`SPEED_BLEED`), so the datum stops close to where she was lost; it is forgotten after the data's lost-contact time. Faithful: that is all; nothing works out a course from bearings, and called helpers attack the group's remembered contact. Hard (*ours*, `Tactics::track_reckon`, `Tactics::bearing_tracks`): a contact hunted (any mode but patrol) runs straight on for 900 s first (`TRACK_RECKON`); hydrophone bearings keep and correct the track and two of them 60 s apart work out a course and speed (`hunt-and-plans.md`, Triggers; `attack-and-charges.md`, Approach). |
| Radar | Ships with a dated `.sns` `R` link (`Type271`, `Type286`, `TypeSG` ...: `AI_Sensors.dat` `Type` 1 `MaxRange`, `MinSurface` *(data)*) sweep at the ship's detection rounds: a surfaced boat or a dived one's raised masts by the eyes' seen area ("Sensors", Targets: hull side, end and deck by the angle off her bow, the tower stacked on her main box's top, the masts, each inside the set's own band from its `MinHeight` *(data)*; bow-on her breadth only), its area beyond the set's `MinSurface`, within the set's `MaxRange` (no radar horizon; the aerial 0.8 × mast *(guess)* serves only the weather's clutter), by the enemy's detection rule ("Sensors", Detection rule; `Sim.cfg` `[Radar]` keys, the weather clutter's range factor on the strength); a track is dropped 3 s after the last echo, sooner once another sensor of the ship has the boat in a later round (the contact's grace; "Sensors", Keeping). |
| Star shells | At night (`escort::is_night`, as the plans) a hunting escort (a sweeping one fires only the sweep's round) fires illumination rounds while its guns carry `SS` rounds *(data)*, within the guns' reach (`Sim.cfg [AI Cannons] Max fire range` *(data)*): running to a datum, over the datum; searching or attacking, towards the contact 1–2.5 km out (`STAR_DISTANCE`); the first at once, then at random times on average every 10 min (exponential, `STAR_INTERVAL`) in every hunting mode; extra rounds come only from the torpedo alarm (over the fix), the search (over the datum) and the night sweep (one at the end of its run). Under Hard escorts an attacking escort fires one a minute instead (`STAR_INTERVAL_ENGAGED`, tunable `asw.attack_star_interval`, *guess*). No escort fires a new round while one burns, or one was fired this tick, within 1 km of its aim point (`STAR_HOLD_BACK`, `escort::flare_holds_back`, *reference*; every rule that fires one): the round is not spent and the hunting clock is drawn anew. `StarShell { escort, position }`; `AswState::illumination` lights targets within 1500 m of where the shell burns (250–350 m above its point, drawn evenly per round, `FLARE_HEIGHT`) for 32 s, adding 0.7 × d ÷ (d + 20 m) to the light on each, each burning shell its own (*guesses* for the values; weighted ½, "Daylight", Light on a target). |
| Crew | `CrewRating` 0..4 → skill (r + 1) / 5 = 0.2 / 0.4 / 0.6 / 0.8 / 1 (one rating, one skill for the guns and the escort crew): the lead point, the offset approach through the group leader; no hunt's length. `asw::set_crew_rating` (the mission loader calls it). |
| Regaining | `escort::regain_factor`: a hunting escort finds its lost boat faster near where it reckons the boat is: while none of its sensors holds her (the 3 s grace included), every sensor's plain rate × q + 10 (1 − q) ÷ T, q = (distance ÷ 150 m)², T = time since the last detection ÷ 200 s held between 1 and 10 (`REGAIN_RADIUS`, `REGAIN_SPEEDUP`, `REGAIN_FULL`, `REGAIN_TIME_CAP`): ×10 on the spot, ×7.75 at 75 m, ×1 at 150 m for the first 200 s; on the spot ×5 at 400 s, ×2 at 1000 s, ×1 from 2000 s. The distance is three-dimensional from the dead-reckoned spot at the remembered depth (level when no depth is remembered, *ours*). An alarm's datum counts for any hostile boat. |
| Neutrals | `asw::neutral`: a unit that hits a neutral (a torpedo or dud, a shell, an aircraft's torpedo) is hostile to every neutral for 24 hours of game time (`OFFENDER_TIME`), the clock starting again whenever any unit holds it (`asw::hostile_units`): neutral guns fire on it and neutral escorts hunt it; neutrals stay at peace with each other. A neutral merchant fires at once on an offender it holds, attacked itself or not (`guns::targeting`); a hit's only effect is to start or restart the clock. |
| Out of the fight | A ship first damaged (any water in her hull; our ships have no rudder, propeller or engine zones yet) leaves her hunt, once (`EscortGaveUp`). A ship drops out for good (stops, no hunting, no steering; `asw::dropped_out`; the convoy lets her straggle, the helmsman stops her) when the `Flotability` of her typed damage boxes standing in water adds up to 80 (`DROP_OUT_FLOTATION`: the boxes of the class's `.zon` whose zone type (`data/Zones.cfg`) has a non-zero `Flotability`, each box holding any water counting once with its type's value, so same-type boxes count again; our flooding compartments are lengthwise splits without a type, so a box holds water when the compartment its centre lies in does, `asw::float_boxes`, `flotation_sum`; a ship whose boxes total under 80 never drops out by flooding; a class without typed boxes falls back to water in 80 % of her compartments, `DROP_OUT_FLOODED`, *ours*) or, once she counts as damaged (hull integrity below whole or water in her hull), when her upright axis lies more than 60° off the vertical by her flooded hull's heel, trim or both (`DROP_OUT_HEEL`, `asw::tilt`: cos θ = cos list × cos trim; the hull's own attitude, not its boxes). Gun and rudder damage never put her out. |

Outputs: `asw.escort(id)` → `EscortView { mode, target, datum, depth, attacks,
hedgehog_salvos, laying, partner, lead, velocity, fix_at, committed, aim, radar, skill,
listener }`, `asw.ammo(id)`, `asw.views()`
(charges for rendering with `contact` for hedgehog bombs, also `Snapshot::depth_charges`),
`asw.flares()` and `asw.illumination(position, tick)` (star shells for rendering and the
sensors), `asw.doctrine()`.

`slice_escort_scenario(vfs, seed)` = the slice scenario plus a corvette (`COFlower`, stock
fit on 1941-06-01: `Type123P`, `Type128A`, 2 K-guns, 2 racks) 1500 m ahead of the merchant
on its course and speed. `mission::slice_scenario` is unchanged. The class comes from
`asw::slice_escort_class`: `COFlower`; else a corvette (`UnitType` 1) whose class id starts
with it (OAE: `COFlowerV2`, 1 rack and 1 K-gun); else the data's first corvette by class id;
the stand-in (no model in a data set without the stock corvette's folder, drawn as the
missing-model box) only when the data has no corvette.

**Other ASW aids.** Thermal layers come from each set's data: OAE's global tuning file
describes them and the sensor factors apply them to every listener; stock and GWX have none,
so no layer hides the boat there (`sensor-factors.md`, "Thermal layers"). An escort
carrier's aircraft fly to the datum of an escort hunting near her, and an aircraft holding
the boat calls the escorts within 30 km (`aircraft.md`, "Escorts"). Radio direction
finding is the campaign's: every message the player sends raises the enemy's air strike
probability (*data*, `AirStrike.cfg`), and his sessions send their aircraft to where it was
sent while that raise lasts (`campaign/air-patrols.md`, "Direction
finding"). Ships have no direction finder of their own: every unit's sensor file has a
`RadioDF` slot (`[Sensor 5]`, node `D01`) and it is empty (`LinkName=NULL`) in every set
(stock 36, OAE 64, GWX 79 files), and no sensor library holds a set of that kind (the
`SensorType`s are 0-4, no direction finder); `Sensors.cfg`'s `Radio DF` factors have no
set to act on. So an escort never runs down the bearing of the boat's transmission.
