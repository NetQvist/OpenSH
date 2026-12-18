# Escorts and depth charges

## Escorts and depth charges

Module `asw` (`src/crates/opensh-sim/src/asw/`; the escorts' decisions in `escort/think.rs`
(per escort: situation, fix, mode changes, steering), approaches in `escort/approach.rs`; data `notes/content/units/asw-library.md`, history
`notes/history/asw.md`). `AswState` (in `state.asw`) holds each escort's launchers and
mind, and the charges in the water. `AswLibrary::load(vfs)` reads every library charge and
launcher; `asw::equip(vfs, state, date)` gives each spawned escort its dated `.sns`/`.eqp`
fit (the mission loader should call it); without data `AswFit::default_for` gives escort
types the generic sets, 2 racks and 2 K-guns *(guess)*. `AswConfig::load(vfs)`: `Sim.cfg`
`[AI detection]` lost contact time (15 min) *(data)*; the rest below.

The rules follow twoteam/ai_escorts_spec_two_team.md (cited by item and mark); for behaviour
the specification ranks above observation (`instructions/sources.md`), an observation that
disagrees staying recorded in `notes/observed/`.

| Step | Rule |
|------|------|
| Who hunts | Live AI ships of an escort type (`UnitType` 0–4 *(data)*; 1.1 (A): only escorts hunt, and only submarines; the kinds of unit in `ai.md`, "Kinds of unit"; a class without a type, the test stand-ins, by its fit) with launchers or a sonar, not out of the fight (8.2, below). |
| Modes | `Patrol` (route or convoy station; sonar off; on a convoy screen sweeping only once the convoy is alerted, "Screen alert" below) → `Attack` (a firm or heard contact, 3.4 (A)), `Investigate` (run to a remembered datum at 15 kt, `SEARCH_SPEED`, 3.5 (A)) → `Search` (within 300 m of the datum, `SEARCH_START`: a slowly widening spiral, full rudder easing off evenly over 40 min, `SPIRAL_EASE`, the side drawn, 15 kt; 3.5 (A)), or `Sweep` (the night sweep, "Night sweep" below). Sonar on in every mode but `Patrol`; the boat hears it ping only while the sonar has her or gives her a strength above S (`sensors-periscopes-acoustic.md`, "Pings"), so an escort keeping a surfaced boat by eye or radar hunts her with its guns and no ping is heard. |
| Triggers | No reaction delay (1.2 (A)): a fresh fix (≤ 5 s, `FRESH`) from any sensor (sonar, eyes, radar, hydrophone with its estimated range) has the group's leader plan at once ("Plans" below), with or without charges left (no ammunition check, 3.3 (A)); a group already attacking that boat (or sweeping for it, the contact not firm) only keeps its hunt (3.2 (A)). Grades (2.8 (A)): firm while the escort's own eyes or sonar hold the boat (`escort::firm`), heard on radar or hydrophone alone, remembered with no sensor. A search ends at once on a firm or heard contact, a sweep on a firm one, an attack being planned instead (3.5, 3.6 (A)). An alarm, a shared detection (below) or another unit's report starts a search of its datum. An attack whose contact is lost keeps it, the lead point dead-reckoned (2.9 (A)), until the contact is forgotten or the hour is up (3.8 (A)): a boat heard only for a moment is attacked and the attack stays at its last datum (test `a_brief_hydrophone_contact_is_investigated`). Main target (3.2 (A)): among the hostile submarines the escort's own sensors hold, the one the fewest other escorts already hunt, then the nearest; the present target is kept unless another is 100 m nearer (`TARGET_NEARER`); the kinds' preference table (`ai::kinds::target_preference`) ties, as only submarines are hunted. |
| Plans | 3.4 (A), any year (`escort/plan.rs`): the leader weighs the plans that apply, each its weight × an even draw, the highest winning. Attack (weight 1, `PLAN_WEIGHT`) for a firm or heard contact; search (weight 1) for a remembered one (an alarm, a shared detection), the group's nearest free escort alone; the night sweep (weight 1.5, `SWEEP_WEIGHT`) at night (daylight < 0.21, `NIGHT`, the level 6.2 (A) names for the searchlights) for a contact that is not firm, within 5 km of the leader (`SWEEP_LEADER_RANGE`) and more than 2 km ahead of the group's centre (`SWEEP_AHEAD`, the members' mean position along the convoy's course), when one of the convoy's free escorts is within 50 m of its station (`ON_STATION`, 7.3 (A)) in the front part of the formation (*our reading*, A?: its station ahead of the centre). Against one other plan the sweep wins two times in three. |
| Attack plan | 3.3, 3.4 (A), any year: a convoy escort whose contact brings the attack plan brings the nearest free escorts of its convoy (on patrol, no alarm waiting; charges are not counted, 3.3 (A)) so that 1 (one free, the finder included), 2 (two or three free) or 3 (four or more) attack (`attackers_for`); `EscortCalled { escort, by }`. Helpers share the caller's best fix (voice radio) and call nobody themselves. An escort alone plans for itself. |
| Night sweep | 3.6 (A) (`SweepPlan`): each chosen escort runs at up to 30 kt (`SWEEP_SPEED`, or its top speed) to a point abreast of the contact less 1 km (`SWEEP_SHORT`) on its own line across the convoy's course; there it fires an illumination round 1 km further out to its own station's side (`SWEEP_FLARE_OUT`; "about 1 km out from the convoy", *our reading*, A?), if its guns carry one; then steers 500 m further out (`SWEEP_OUT`) at 9 kt (`SWEEP_OUT_SPEED`) and rejoins (the convoy brings it back). A point counts as reached within 150 m (`SWEEP_REACHED`, *ours*). It ends early when the contact becomes firm (an attack is planned) or the day breaks; a sweep not done after 20 min ends (*ours*). A sweep from an alarm or a shared contact starts at once, not at the leader's next round (*ours*). |
| Shared detections | 2.11, 3.2 (A), `escort::alarms` (`escort/share.rs`): a live AI ship, boat or aircraft whose own sensors newly hold a hostile boat (a fix within `FRESH`, none held at the last tick) offers it to its group's leader at once and passes it on like the torpedo alarm below, the boat's position as the fix: a merchant that sights the boat has its convoy's leader plan (the nearest free escort searches its fix, or at night the sweep), and other groups' leaders within 20 km plan when the contact reaches them. An escort that finds the boat itself plans its own attack (above) and only passes it on. Merchants and aircraft pass and receive like any unit. |
| Torpedo alarm | `escort::alarms`, each tick after the weapons (6.1, 6.3, 2.11 (A); twoteam/behaviour_spec_two_team.md 2.3 (A)). A hit (`TorpedoHit`, a dud's strike `TorpedoDud` too, *our choice*) on a ship that does not hold her attacker gives a remembered contact `FIX_DISTANCE` 1.5–2.5 km from the victim (uniform), on a bearing drawn between "towards the shooter" and "away from the convoy"; a torpedo a ship sees for the first time (`weapons::wake`, 6.2 (A)) while she holds no contacts gives one 1.5–2.5 km back along its track (a torpedo not seen gives none, hit or miss). The victim offers it to her group's leader at once: the group's nearest free escort searches the fix in the same tick, or at night the sweep ("Plans") (a lone escort hit searches it herself; a lone merchant has no one to send). It then spreads (`spread`): at each holder's detection round ("Sensors", Detection rule; 2.1 (A): 0.7–1.3 s, 7–13 s while no hostile is within its sensors' reach) each holder passes it to one unit of its side that holds no contacts, the first suitable one in unit order (not the nearest), of any kind: a unit of its own convoy at any distance, else another group's leader (a unit alone leads itself) within `SHARE_RANGE` 20 km of the holder that is no merchant; such a leader plans a search at once, its group's nearest free escort running to the fix. So the alarm reaches about twice as many units each round. A group already hunting that boat only keeps its hunt. At night the hit ship fires a star shell over the fix if her guns carry one (6.1 (A)). A torpedo that runs out unseen alarms nobody. |
| Fixes | Best of sonar (exact), visual and radar (exact), hydrophone (bearing exact, range × 0.6..1.4, redrawn every 30 s); a partner's fix when better (voice radio). A remembered contact is dead-reckoned from the last fix along its course, its speed bleeding off 0.3 kt a second to a stop (`SPEED_BLEED`, 2.9 (A)). |
| Radar | Ships with a dated `.sns` `R` link (`Type271`, `Type286`, `TypeSG` ...: `AI_Sensors.dat` `Type` 1 `MaxRange`, `MinSurface` *(data)*) sweep at the ship's detection rounds: a surfaced boat or a dived one's raised masts by the eyes' seen area ("Sensors", Targets; 2.14, answers_round7_weapons_detect r5detect AI 2.14 (A): hull side, end and deck by the angle off her bow, the tower stacked from her draught line, the masts, each inside the set's own band from its `MinHeight` *(data)*; bow-on her breadth only), its area beyond the set's `MinSurface`, within the set's `MaxRange` (no radar horizon, 2.2 (A); the aerial 0.8 × mast *(guess)* serves only the weather's clutter), by the enemy's detection rule ("Sensors", Detection rule; `Sim.cfg` `[Radar]` keys, the weather clutter's range factor on the strength); a track is dropped `Decay Time For Precise Sensor Contacts` (60 s) after the last echo. |
| Lead point | 4.1 (A): the contact's dead-reckoned position plus its remembered course × depth × skill × speed / 3 (`LEAD_DIVISOR`): an elite crew leads a deep moving boat by tens of metres, a green one aims almost at it, a surfaced boat gets no lead. No random aim error. |
| Approach | 4.2 (A): with the chance of the group leader's skill − 0.1 (green 10 %, elite 90 %; an escort alone its own), drawn per run, the escort keeps the target 9–30° off the bow (drawn) on the side it is on while 500 m–3 km from the lead point; else straight at it. Speed 4.3 (A): full (the class telegraph's Ahead Full *(data)*) while the point is beyond 2 km (`FULL_SPEED_BEYOND`), the contact in sight or on radar, or over the boat; otherwise the boat's speed + 5 kt, at least 12 kt (`LISTEN_MARGIN`, `LISTEN_MIN`). An approach that has not come over the boat after 600 s runs out and comes in again *(guess)*. |
| One runs, the others wait | 4.4, 4.7 (A): the first escort with the lead point 50–500 m ahead within 600 m takes the lead (`EscortView::lead`); the others so placed stop while it holds it; it gives it up once it has passed the point by 50 m or is beyond 600 m. No creeping attack and no escort directing another. After passing the point the escort opens out to 800 m (`open_distance`, *ours*) and comes in again. |
| Run across | 4.5 (A): "over the boat" is the lead point within 200 m ahead or behind and to either side (`OVER_BOX`): the run starts (`attacks` + 1), the helm is held and the speed is full. Racks: while the point lies within 100 m ahead or behind her stern measured along her length (`RACK_REACH`) and within 200 m to the side (`OVER_BOX`), a fixed 200 m stretch of the run centred where her stern passes it, not a span of time (4.5 (A), "The size of one pass"), and the escort makes more than 6 kt, every rack with charges rolls them on its own random clock, at intervals averaging max(200 / (n × speed) − 0.5, 2) s, n 4 when a sensor of this ship itself detected the boat within 60 s else 2 (a partner's fix does not count; 15 kt: about 6 s fresh, 12 s old; two racks drop about twice as many; a Poisson clock, one tick's chance of the tick over the mean, the first charge included: nothing drops at the window's start). A pass therefore holds about 200 ÷ (200 ÷ n − half the speed in m/s) charges a rack on average (`rack_pass_mean`: about 4.5 fresh and 2.1 old at 12 m/s, slightly more the faster she runs), spread as random arrivals are (for a mean of 4.5, 4 or fewer about half the time, 6 or more about three times in ten). K-guns: while the point is within 50 m ahead or behind and 150 m to the side, every loaded thrower fires on its own random clock at 0.04 per m/s of own speed a second (at most 2), thrown out to the point's side distance, then reloads by its own data `reload_time`. A boat in the escort's own sight shallower than 7 m (`NO_CHARGE_DEPTH`) is not depth-charged: the escort keeps steering through the lead point at full speed, its guns firing; there is no ramming run and no stop (4.5, 7.5 (A)). None in water shallower than 15 m (`SHALLOW_WATER`; also twoteam/behaviour_spec_two_team.md 2.4 (A)). `DepthChargesInWater { escort, count }` with the run's first charge, `count` the charges a run straight across puts in on average (each rack's `rack_pass_mean`, rounded, plus the loaded K-guns; at least those already dropped). Not modelled: a far-side K-gun throwing away from the boat (4.5 (A?)). |
| Depth | 4.6 (A), twoteam/behaviour_spec_two_team.md 2.4 (A): each charge is set to the contact's depth (the boat's real depth at the last detection by any sensor of the escort or its partner, else the remembered one) ± `DEPTH_SPREAD` 25 m (uniform), kept between 20 m and the ship's limit (`DEPTH_SETTING`, `escort::depth_setting`): 100 m for a ship set up in play while the running date lies in 1941 or earlier, 500 m (`DEEP_SETTING`) for one set up in 1942 or later, fixed for her life, only the year counting (`escort::charge_depth_limit`, from the running date at her `spawned` tick; 4.6 (A), settled; no data key), then its own `depth_precision` *(data)* in `launch`, no shallower than 2 m; without a depth, the charge's default depth *(data: 25 m)* ± 25 m, kept so. A charge that sinks below 300 m is gone without exploding (`LOST_DEPTH`; 2.4, 2.17 (A)), so from 1942 the charges reach a boat to about 300 m. |
| Hedgehog | Fits with `Hhog` (`guns.sim` `wpn_Hedgehog` *(data)*: 10 salvos, `max_range` 172 m, ring `diameter` 61 m, reload 180 s; bomb `DC_X_H`: 7.3 m/s, contact only, range 30 m, impulse 1000). Fires when the lead point is within 30 m to the side and its distance ahead within 30 m of the throw distance (`HEDGEHOG_WINDOW`, 4.5 (A)), once per pass; while the salvo is out (a bomb of it still in the water) the escort holds its course and asks for 0.5 m/s less its present speed as a speed astern, `0.5 − speed` (`HEDGEHOG_BRAKE`; 4.5 (A); the order's sign *our reading*, A?), braking as hard as its engines reverse (`physics`), close to a stop by the salvo's end. 24 bombs *(historical [HH])* land on the ring; `HedgehogFired { escort, position, count }`. Bombs sink and explode only on a hull or the sea bed (below, "Charges"), else vanish below 300 m without a sound (`LOST_DEPTH`, 2.4 (A); manual: no blind zone from misses). |
| Give up | 3.8, 2.9 (A), the same in every year and for every crew: an attack lasts at most one hour (`ATTACK_LIMIT`), a search 20 minutes from its plan, the run to the datum included (`SEARCH_LIMIT`; *our reading*, A?), a sweep until done or daybreak; every hunt ends sooner once its contact goes `Lost contact time` without a detection *(data: stock 15 min, OAE and GWX 30)*. Crew skill changes none of these (it changes the aim, the offset approach and the guns). Also satisfied when its boat is gone (sunk). No leash: a convoy escort is not called back for its distance from its station. `EscortGaveUp { escort }`; the convoy (or the helmsman) brings it back at speed (`convoys.md`, Station keeping). Test `escorts_give_up_a_lost_hunt_by_data_date_and_crew` (from the boat's loss 2.5 km off to the give-up): the attack on the lost boat ends at the lost-contact time, 15.1 min in stock for every date and crew, 30.1 min with the packs' value (before: 23.0 min veteran, 9.1 min green, 83.4 min elite with the packs, by the crews' fitted persistence). The observer's rule of thumb (a stock destroyer hunts 10–30 min, elite crews in the big mods for hours) stays recorded in `notes/observed/combat/escort-speeds.md`. |
| Star shells | At night (daylight < 0.21, `NIGHT`, as the plans) a hunting escort (a sweeping one fires only the sweep's round) fires illumination rounds while its guns carry `SS` rounds *(data)*, within the guns' reach (`Sim.cfg [AI Cannons] Max fire range` *(data)*): running to a datum, over the datum (3.5 (A)); searching, towards the contact 1–2.5 km out (`STAR_DISTANCE`, 3.7 (A)); the first at once, then at random times on average every 10 min (exponential, `STAR_INTERVAL`, 3.7 (A)); attacking, one a minute (the pace of the observed night engagement, two shells within about 70 s, `notes/observed/combat/night-escorts.md`, ranks above 3.7 (A)'s random pace; the interval itself *guess*). `StarShell { escort, position }`; `AswState::illumination` lights targets within 1500 m of where the shell burns (300 m above its point, `FLARE_HEIGHT`) for 32 s *(observed: about half a minute)*, adding 0.7 × d ÷ (d + 20 m) to the light on each, each burning shell its own (*guesses* for the values; the rule twoteam/ai_escorts_spec_two_team.md 2.4 (A), answers_round7_weapons_detect r5detect AI 2.4 (A); weighted ½, "Daylight", Light on a target). |
| Crew | `CrewRating` 0..4 → skill (r + 1) / 5 = 0.2 / 0.4 / 0.6 / 0.8 / 1 (observed: one rating, one skill for the guns and the escort crew): the lead point (4.1 (A)), the offset approach through the group leader (4.2 (A)); no hunt's length (3.8 (A)). `asw::set_crew_rating` (the mission loader calls it). |
| Regaining | 2.6 (A), `escort::regain_factor`: a hunting escort finds its lost boat faster near where it reckons the boat is: every sensor's rate on a boat it does not hold × 1 + 9 × (1 − distance / 150 m) × the time's weight, 1 for 3 minutes after the loss falling evenly to 0 at 30 minutes (`REGAIN_RADIUS`, `REGAIN_SPEEDUP`, `REGAIN_FULL`, `REGAIN_FADE`; the straight lines *our reading*, A?). An alarm's datum counts for any hostile boat. |
| Neutrals | 1.3 (A), `asw::neutral`: a unit that hits a neutral (a torpedo or dud, a shell, an aircraft's torpedo) is hostile to every neutral for 24 hours of game time (`OFFENDER_TIME`), the clock starting again whenever any unit holds it (`asw::hostile_units`): neutral guns fire on it and neutral escorts hunt it; neutrals stay at peace with each other. A neutral merchant's guns still hold fire until it is itself attacked (`ai::alarm`). |
| Out of the fight | 8.2 (A): a ship first damaged (any water in her hull; our ships have no rudder, propeller or engine zones yet) leaves her hunt, once (`EscortGaveUp`). A ship drops out for good (stops, no hunting, no steering; `asw::dropped_out`; the convoy lets her straggle, the helmsman stops her) when the `Flotability` of her typed damage boxes standing in water adds up to 80 (`DROP_OUT_FLOTATION`; 8.2 (A): the boxes of the class's `.zon` whose zone type (`data/Zones.cfg`) has a non-zero `Flotability`, each box holding any water counting once with its type's value, so same-type boxes count again; our flooding compartments are lengthwise splits without a type, so a box holds water when the compartment its centre lies in does, `asw::float_boxes`, `flotation_sum`; a ship whose boxes total under 80 never drops out by flooding; a class without typed boxes falls back to water in 80 % of her compartments, `DROP_OUT_FLOODED`, *ours*) or, once she counts as damaged (hull integrity below whole or water in her hull), when her upright axis lies more than 60° off the vertical by her flooded hull's heel, trim or both (`DROP_OUT_HEEL`, `asw::tilt`: cos θ = cos list × cos trim; the hull's own attitude, not its boxes; twoteam/answers_round4_detect.md AI 8.2 (A)). Gun and rudder damage never put her out. |
| Charges | `launch` sets the depth ± the charge's precision *(data: ± 5 m)*, min 2 m; `DepthChargeLaunched`. They sink at the fall speed *(data: 3 m/s)* and detonate at their depth, measured from the still sea level (y = 0), within one tick's sink (0.15 m; test `a_charge_goes_off_at_its_set_depth_after_sinking_there`: 10–150 m settings go off at exactly the setting after depth / 3 m/s), at once on striking any hull but their own ship's (a boat: box length × beam, −8..+3 m about her reference *(guess)*; a ship: her hull box) or the sea bed on the way down, and never below 300 m (`LOST_DEPTH`) (twoteam/behaviour_spec_two_team.md 2.17 (A)): `Explosion` (impulse *(data: 1000)*, `DepthChargeDetonated { position, strength, range }`), acoustic disturbance. Damage: see Damage, shock (`damage.md`); ships, the escort that dropped them included, take a charge as any hull against their hull's armour bar (6.5 (A), round 7), so an escort is spared her own pattern by the depth it goes off at. |
| Ramming | None (7.5 (A)): an escort makes no ramming run. A ship whose `.sim` hull mass (`obj_Hydro.mass`, else the surfaced displacement; not the cfg `Displacement`) is above 800 long tons does not steer clear of a hostile submarine (`avoid::RAM_MASS`), so it may run over a boat in its path, which the run across makes likely for a boat near the surface; lighter ships avoid it like any hull. The collision and its damage are `collision`'s. No ship turns in to ram: merchants make no runs, and a heavy one merely does not swerve (`ai.md`, "Ramming"). |
| Randomness | Depth settings, precision, the alarm's fix, the offset approach, the drop intervals, star-shell times and hydrophone range draws from `SimState::seed` (`rng::unit_random`). |

Doctrine (`asw::Doctrine::for_date`): the same in every year (3.8, 4.4 (A): no dated
creeping attack, partner calls or persistence); only the screen's sweep rule is kept
(`screen_pings`, "Screen alert"). The equipment (sets, radar, hedgehog) is dated by the
data's fits.

**Hunting speeds** (`escort/think.rs`, `escort/approach.rs`; 3.5, 4.3 (A)). A hunting
escort takes its own speeds, never the convoy's (`convoy::drive` leaves an escort the AI
controls alone):

| Phase | Speed |
|-------|-------|
| Running to a datum, searching it (`Investigate`, `Search`) | 15 kt (`SEARCH_SPEED`, 3.5 (A)), at most the ship's maximum |
| Attack, lead point beyond 2 km, contact in sight or on radar, over the boat | full: the ship's telegraph Ahead Full × flank *(data: the class's telegraph, stock 0.94)* |
| Attack on hydrophone or sonar inside 2 km | the boat's remembered speed + 5 kt, at least 12 kt |
| Waiting while another escort holds the lead | stopped |
| While a hedgehog salvo is out | 0.5 m/s less its present speed, astern (`HEDGEHOG_BRAKE`; 4.5 (A)) |
| Night sweep | up to 30 kt to the point abreast the contact, then 9 kt out to its side (3.6 (A)) |
| Back from the hunt | 95 % of flank until within 1 km of its station (`convoys.md`) |

The ship physics turns the order into speed by the class's own power and mass
(`physics.md`). The real-data hunt measurements (`real_academy_hunt_*`) were taken with the
earlier model (sprint and listening speeds, hold-off, reaction delay) and are to be taken
again.

Outputs: `asw.escort(id)` → `EscortView { mode, target, datum, depth, attacks,
hedgehog_salvos, laying, partner, lead, radar, skill }`, `asw.ammo(id)`, `asw.views()`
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

Numbers (`tests/it/asw.rs`): a stopped escort with a boat creeping at 5 kt, 60 m deep, 1000 m
away: first charge after 309 s, 7 charges in the run, their centre 43 m from the boat
(`escort_attack_run_drops_a_pattern_over_the_boat`). A hit on a lone merchant 400 m from one
lone escort and 2 km from a second: the contact spreads, the first escort taking it after one
round (1 s) and the second after two, both heading for one fix 1.5–2.5 km from the wreck
(`a_torpedo_hit_spreads_to_the_escorts_one_round_at_a_time`). Real data
(`tests/it/real_asw.rs`, group `real_asw`): stock 2 charges / 4 launchers, OAE 8 / 27, GWX
3 / 21; all three load the slice escort scenario with an escort whose model is in the set
(stock and GWX `COFlower`, OAE `COFlowerV2`).

No ramming run (`tests/it/asw.rs`, `an_escort_makes_no_ramming_run_and_spares_a_surfaced_boat_its_charges`): a stopped escort that sights a stopped surfaced boat 2 km off attacks, comes over it and drops no charge.

**Screen alert** (`convoy::drive::alerted`; test group `real_academy`, stock). A convoy's
screen pings only once the convoy is alerted: one of its escorts hunts (Investigate or
beyond), or a torpedo hit one of its ships within the data's lost-contact time (`Sim.cfg`
`[AI detection]`, stock 15 min); then every screening escort sweeps, and it stops again when
neither holds (*our choice*, `open-values.md`). Observed
(`notes/observed/combat/escort-alert.md`): in the original the escorts do not ping the boat at a mission's
start; they ping once something has alerted them. Now (`real_academy_escorts_do_not_ping_at_the_start`):
on the mission's own start (3 kn towards the convoy's track) no ping and no sensor holds the
boat for 2 minutes (it is then about 700 m off the destroyer; the hydrophone hears it at
about 550 m, after 150 s, and the destroyer investigates, pinging); stopped at the start, the
screen passes about 600 m off and nothing hears, sees or pings it for 10 minutes. A boat
closing the destroyer at standard speed (`real_academy_pinging_escort_finds_a_closing_boat`)
is heard at 1090 m after 36 s, pinged from 72 s and gained by the sonar (the stock 1939 set,
1200 m, forward arc) at 210 m after 542 s. (The pinging times here were measured while every
switched-on sonar was heard pinging; the boat now hears a ping only while the sonar has her or
gives her a strength above S, "Pings" in `sensors-periscopes-acoustic.md`: to be measured
again.)

**Escorts at night** (test `real_asw_night_surfaced_boat`, stock). Observed in the original stock game: a clear, calm, moonless night, two destroyers
2.5 and 5.5 km north of a surfaced Type VIIC steaming east at 6 kn with a convoy, the boat
coming north at one third (9–10 kn); the first star shell rose about 64 s after the start,
"We're under attack" came at 70–76 s, hits from about 80 s, a searchlight on the escort at
about 150 s, the boat was lost after 190–240 s (three tries); a boat that dived at the first
sighting was not attacked. OpenSH runs the enemy's detection rule of the specification ("Sensors", Detection rule; twoteam/ai_escorts_spec_two_team.md 2.3–2.5 (A)), which wins over this observation: the night's light on the boat comes from the mission's light table ("Daylight", Light on a target: stock's clear night 0.073 looking towards the sun's bearing, 0.105 with the sun abeam, 0.136 with it behind the observer; the moon no light) and enters as the light modifier, so the destroyers first see the surfaced VIIC at about 1.4–1.7 km after 3–8 minutes or not at all (`real_asw_night_surfaced_boat`, three seeds each, measured with the earlier weight that gave 0.072–0.137: at 0.072 not in 10 min, 453 s at 1428 m, 418 s at 1374 m; at 0.137 297, 183 and 418 s at 1407, 1714 and 1374 m), where the original's destroyers saw it at about 2.3 km within a minute. Each escort draws its own chance and the first sighting counts: several escorts that each need a few minutes make a first sighting within a minute about one time in three (answers_round5_detect AI 2.6 (A?)); a shared contact does not speed the others' eyes. No wake, bow wave or minimum hull adds light or area to the boat. The stock escorts' hydrophone and sonar records (height band −300 to −10 m, heights above the sea, *data*) never hear or ping a surfaced boat (2.2, 2.6 (A)); the analysis team leaves the observed minute to several escorts drawing at once, to radar, which stock escorts link from mid-1941 (this January 1941 destroyer has none), or to extra light on the boat (2.6 (A?)); the hull silhouette floor fitted to this night (`sensors::SILHOUETTE_NIGHT_LIGHT`, `SILHOUETTE_NIGHT_RANGE`) now serves only the shore defences (`land.rs`). Overcast and moonlit nights are open to observation. The night's effects (`rendering/gunfire.md`): a star shell rises as a small greenish-white dot, bursts into a large soft white disc with a halo that sinks slowly and lights the sea and hulls under it (`asw::FLARE_TIME`, 32 s, the observed burn of about half a minute); the escort's searchlight is a bright white disc with a halo at the lamp, its beam and the lit spot where it falls ("Searchlights"); the guns' flashes and splashes show at night as by day, and the boat's "under attack" and damage lines are said. Not modelled yet: the contact dialog coming back after it is answered.

**The academy's convoy course** (test group `real_academy`, stock). The observed report: surfaced at speed by day in plain view of two escorts 1–3 km off, the boat was
never attacked. The course's own pages expect the opposite ("The enemy will attack you";
escorts hunt a detected boat with hydrophones and depth charges). Causes: the convoy group's
command unit carries the 99-day "until spawned" delay with no event to spawn it, so the
mission script kept the whole convoy, escorts included, out of play ("Missions"); and a
contact heard only briefly was forgotten before the crew's reaction delay ran. Now
(seed 1, June 1939 at 19:35, daylight 0.93): both escorts (a Hunt-class destroyer with 40
charges, crew rating 1; an armed trawler without charges in the 1939 fit) are in play; a
boat surfaced at full speed is sighted at 50 s (990 m), hit by the destroyer's guns from 69 s,
hunted from 90 s, and the destroyer comes within 300 m at 643 s and rams (measured with an
earlier ramming run that no longer exists); a boat that dives to 60 m
silent at slow after the sighting is still hunted, with the sonar, 5 minutes later; a boat
that stays at 30 m at slow is depth-charged 111 s after diving (measured with the earlier fixed patterns). The trawler shells a
surfaced boat but, without charges, keeps its station. A sweep over the academy courses and
the English single missions (each boat surfaced and stopped 1500 m abeam of the nearest
hostile escort, day, calm) finds every mission with hostile escorts engaging within 30 s;
the other academy courses and the harbour raid have no hostile escorts at the start.

Checks against the observed rule of thumb (observed in play: a stock
destroyer with your datum hunts 10–30 min, then gives up; elite crews in the big mods for
hours; active sonar reliably holds the boat inside about 1500–2000 m; at periscope depth the
boat is exposed to lookouts and noisier moving fast; going deep to 100 m does not hide it in
stock, slow and silent does far more), `tests/it/asw.rs`: give-up times above
(`escorts_give_up_a_lost_hunt_by_data_date_and_crew`; the specification's 3.8 (A) is used
over the rule of thumb's search times); the generic sonar gains a boat 80 m
deep broadside at 1500 m in 48 s and, slipping and regaining her (2.6, 2.8 (A)), holds her
33 % of the time while she opens to 2000 m, regained 7 times, last at 1852 m
(`active_sonar_holds_the_boat_inside_two_kilometres`; the specification is used over the
rule of thumb's steady hold); a raised attack scope at 5 kt 1200 m
off is sighted and hunted after 47 s, the same boat 100 m down is not seen, and at 7 kt the
screw cavitates at periscope depth (noise × 2 against 100 m)
(`periscope_depth_exposes_the_boat_and_fast_is_loud`); the hydrophone hears a 5 kt boat
as far at 100 m as at 20 m (1383 m), rigged silent at 2 kt only 277 m, and the sonar gains a
boat 100 m down at 1500 m (`depth_alone_does_not_hide_the_boat_slow_and_silent_does`). The
enemy's sonar keeps a contact 3 s after its last echo and can slip (`sensors.md`, "Detection
rule").

The real-data figures in "Screen alert", "Escorts at night" and "The academy's convoy
course" were measured with the earlier escort model (reaction delay, hold-off, fixed run
radius) and are to be taken again with this one.

To measure in the original: the search time by crew and set (3.8 (A) against the observed
rule of thumb), whether and how often escorts sweep ahead of a convoy at night (3.6 (A)), the illumination pace while searching and attacking (3.7 (A)), how many
escorts of a group join an attack (3.4 (A)), the yearly depth limit of the charges (4.6
(A?)), the drop rate and K-gun pattern of one run (4.5 (A)), the alarm's spread between
groups (2.11 (A)), whether and from which range escorts and merchants ram, and how crew
ratings show.

**Other ASW aids.** Thermal layers come from each set's data: OAE's global tuning file
describes them and the sensor factors apply them to every listener; stock and GWX have none,
so no layer hides the boat there (`sensor-factors.md`, "Thermal layers"). An escort
carrier's aircraft fly to the datum of an escort hunting near her, and an aircraft holding
the boat calls the escorts within 30 km (`aircraft.md`, "Escorts"). Radio direction
finding is the campaign's: every message the player sends raises the enemy's air strike
probability (*data*, `AirStrike.cfg`), and his sessions send their aircraft to where it was
sent while that raise lasts (the stock readme, §5.6; `campaign/air-patrols.md`, "Direction
finding"). Ships have no direction finder of their own: every unit's sensor file has a
`RadioDF` slot (`[Sensor 5]`, node `D01`) and it is empty (`LinkName=NULL`) in every set
(stock 36, OAE 64, GWX 79 files), and no sensor library holds a set of that kind (the
`SensorType`s are 0-4, no direction finder); `Sensors.cfg`'s `Radio DF` factors have no
set to act on. So an escort never runs down the bearing of the boat's transmission.
