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

The rules follow twoteam/ai_escorts_spec_two_team.md (cited by item and mark); where an
observation of the original exists it ranks above the specification.

| Step | Rule |
|------|------|
| Who hunts | Live AI ships of an escort type (`UnitType` 0–4 *(data)*; 1.1 (A): only escorts hunt; a class without a type, the test stand-ins, by its fit) with launchers or a sonar, not out of the fight (8.2, below). |
| Modes | `Patrol` (route or convoy station; sonar off; on a convoy screen sweeping only once the convoy is alerted, "Screen alert" below) → `Attack` (a contact held by any sensor, 3.4 (A)) or `Investigate` (run to a remembered datum at 15 kt, `SEARCH_SPEED`, 3.5 (A)) → `Search` (within 300 m of the datum, `SEARCH_START`: a slowly widening spiral, full rudder easing off evenly over 40 min, `SPIRAL_EASE`, the side drawn, 15 kt; 3.5 (A)). Sonar on in every mode but `Patrol`. |
| Triggers | No reaction delay (1.2 (A)): a fresh fix (≤ 5 s, `FRESH`) from any sensor (sonar, eyes, radar, hydrophone with its estimated range) starts an attack at once when the escort has charges, else a search of it; a contact that is only remembered (the fix older than `attack_fix_age` 120 s *(guess)*, after a run) becomes a search of its dead-reckoned datum (3.4 (A)); the search ends at once on a fresh contact (3.5 (A)). An alarm (below) or another unit's report starts a search of its datum. A boat heard only for a moment is attacked and then searched (test `a_brief_hydrophone_contact_is_investigated`). |
| Attack plan | 3.3, 3.4 (A), any year: a convoy escort that starts an attack brings the nearest free escorts of its convoy (on patrol, armed, no alarm waiting) so that 1 (one free, the finder included), 2 (two or three free) or 3 (four or more) attack (`attackers_for`); `EscortCalled { escort, by }`. Helpers share the caller's best fix (voice radio) and call nobody themselves. An escort alone plans for itself. |
| Torpedo alarm | `escort::alarms`, each tick after the weapons (6.1, 6.3, 2.11 (A)). A hit (`TorpedoHit`, a dud's strike `TorpedoDud` too, *our choice*) on a ship that does not hold her attacker gives a remembered contact `FIX_DISTANCE` 1.5–2.5 km from the victim (uniform), on a bearing drawn between "towards the shooter" and "away from the convoy" (twoteam/behaviour_spec_two_team.md 2.3 (A)); a torpedo a ship sees for the first time (`weapons::wake`, 6.2 (A)) while she holds no contacts gives one 1.5–2.5 km back along its track. It spreads one unit per detection round, `ALARM_STEP` 1 s, nearest first (2.11 (A): rounds about a second apart, 2.1), to the victim's convoy and to convoys whose leader is no merchant and lies within `SHARE_RANGE` 20 km (2.11 (A)); each group's nearest free escort searches the fix, unless one of the group already hunts that boat; escorts sailing alone within 20 km search it too. At night the hit ship fires a star shell over the fix if her guns carry one (6.1 (A)). A torpedo that runs out unseen alarms nobody. |
| Fixes | Best of sonar (exact), visual and radar (exact), hydrophone (bearing exact, range × 0.6..1.4, redrawn every 30 s); a partner's fix when better (voice radio). A remembered contact is dead-reckoned from the last fix along its course, its speed bleeding off 0.3 kt a second to a stop (`SPEED_BLEED`, 2.9 (A)). |
| Radar | Ships with a dated `.sns` `R` link (`Type271`, `Type286`, `TypeSG` ...: `AI_Sensors.dat` `Type` 1 `MaxRange`, `MinSurface` *(data)*) sweep once a second: a surfaced boat (echo length × 2.5 m) or a raised periscope head above the water (0.1 m²) within `air::radar_range` and the radar horizon 4120 m × (√aerial + √target), aerial 0.8 × mast *(guess)*; detection time 5 s × (1 + r / range), track dropped 30 s after the last echo *(guesses, as the aircraft's)*. |
| Lead point | 4.1 (A): the contact's dead-reckoned position plus its remembered course × depth × skill × speed / 3 (`LEAD_DIVISOR`): an elite crew leads a deep moving boat by tens of metres, a green one aims almost at it, a surfaced boat gets no lead. No random aim error. |
| Approach | 4.2 (A): with the chance of the group leader's skill − 0.1 (green 10 %, elite 90 %; an escort alone its own), drawn per run, the escort keeps the target 9–30° off the bow (drawn) on the side it is on while 500 m–3 km from the lead point; else straight at it. Speed 4.3 (A): full (the class telegraph's Ahead Full *(data)*) while the point is beyond 2 km (`FULL_SPEED_BEYOND`), the contact in sight or on radar, or over the boat; otherwise the boat's speed + 5 kt, at least 12 kt (`LISTEN_MARGIN`, `LISTEN_MIN`). An approach that has not come over the boat after 600 s runs out and comes in again *(guess)*. |
| One runs, the others wait | 4.4, 4.7 (A): the first escort with the lead point 50–500 m ahead within 600 m takes the lead (`EscortView::lead`); the others so placed stop while it holds it; it gives it up once it has passed the point by 50 m or is beyond 600 m. No creeping attack and no escort directing another. After passing the point the escort opens out to 800 m (`open_distance`, *ours*) and comes in again. |
| Run across | 4.5 (A): "over the boat" is the lead point within 200 m ahead or behind and to either side (`OVER_BOX`): the run starts (`attacks` + 1), the helm is held and the speed is full. Racks: while the point is within 100 m of the stern (`RACK_REACH`) and the escort makes more than 6 kt, one charge, the racks in turn, at random intervals averaging max(200 / (n × speed) − 0.5, 2) s, n 4 when the boat was detected within 60 s else 2 (15 kt: about 6 s fresh, 12 s old; each interval drawn 0.5–1.5 × the mean, *ours*). K-guns: while the point is within 50 m ahead or behind and 150 m to the side, at 0.04 per m/s of own speed a second (at most 2), thrown out to the point's side distance; a thrower then waits its data reload shared over the throwers *(ours)*. A boat in the escort's own sight shallower than 7 m (`NO_CHARGE_DEPTH`) is not depth-charged: the escort comes on at full speed (and rams, below). None in water shallower than 15 m (`SHALLOW_WATER`; also twoteam/behaviour_spec_two_team.md 2.4 (A)); none while ramming (*our choice*: a shallow charge would burst under the rammer's stern). `DepthChargesInWater { escort, count }` with the run's first charge, `count` the charges a run straight across would put in. |
| Depth | 4.6 (A): each charge is set to the contact's remembered depth (the boat's depth at the escort's last detection) ± `DEPTH_SPREAD` 25 m (uniform), then its own `depth_precision` *(data)* in `launch`, no shallower than 2 m; without one, the charge's default depth *(data: 25 m)*. (twoteam/behaviour_spec_two_team.md 2.4 (A) said the real depth; the newer specification's remembered depth is followed.) A yearly depth limit (4.6 (A?)) is not modelled. |
| Hedgehog | Fits with `Hhog` (`guns.sim` `wpn_Hedgehog` *(data)*: 10 salvos, `max_range` 172 m, ring `diameter` 61 m, reload 180 s; bomb `DC_X_H`: 7.3 m/s, contact only, range 30 m, impulse 1000). Fires when the lead point is within 30 m to the side and its distance ahead within 30 m of the throw distance (`HEDGEHOG_WINDOW`, 4.5 (A)), once per pass; the escort then holds its course and slows sharply (5 kt for 15 s, *guesses*). 24 bombs *(historical [HH])* land on the ring; `HedgehogFired { escort, position, count }`. Bombs sink and explode only on a hull (box length × beam, −8..+3 m about the boat's reference *(guess)*), else vanish below 400 m without a sound (manual: no blind zone from misses). |
| Give up | Search time = `Lost contact time` *(data: stock 15 min, OAE and GWX 30)* × the crew's persistence (0.25 + 2.35 × skill^4.2, `PERSISTENCE_SCALE`, `PERSISTENCE_EXPONENT`: green 0.25, 0.4: 0.31, 0.6: 0.53, veteran 1.17, elite 2.6), the same in every year; counted from the start of the spiral; an escort still running to its datum keeps going unless it has not reached it after 60 min + its search time (`INVESTIGATE_LIMIT`, *guess*). These are *guesses* fitted to the observer's rule of thumb (a stock destroyer with your datum usually hunts 10–30 min, elite crews in the big mods for hours), which ranks above 3.8 (A)'s numbers. An attack lasts at most one hour (`ATTACK_LIMIT`, 3.8 (A)). Also satisfied when its boat is gone (sunk). No leash: a convoy escort is not called back for its distance from its station. `EscortGaveUp { escort }`; the convoy (or the helmsman) brings it back at speed (`convoys.md`, Station keeping). Test `escorts_give_up_a_lost_hunt_by_data_date_and_crew` (from the boat's loss 2.5 km off to the give-up): stock veteran 23.0 min in every year, a green crew 9.1 min, an elite crew with the packs' 30 min 83.4 min. |
| Star shells | At night (daylight < 0.3 *(guess)*) a hunting escort fires illumination rounds while its guns carry `SS` rounds *(data)*, within the guns' reach (`Sim.cfg [AI Cannons] Max fire range` *(data)*): running to a datum, over the datum (3.5 (A)); searching, towards the contact 1–2.5 km out (`STAR_DISTANCE`, 3.7 (A)); the first at once, then at random times on average every 10 min (exponential, `STAR_INTERVAL`, 3.7 (A)); attacking, one a minute (the pace of the observed night engagement, two shells within about 70 s, `notes/observed/combat/night-escorts.md`, ranks above 3.7 (A)'s random pace; the interval itself *guess*). `StarShell { escort, position }`; `AswState::illumination` lights targets within 1500 m for 32 s *(observed: about half a minute)*, taking up to 70 % of the darkness away *(guesses)*; the visual sensors use it like a fire's glow. |
| Crew | `CrewRating` 0..4 → skill (r + 1) / 5 = 0.2 / 0.4 / 0.6 / 0.8 / 1 (observed: one rating, one skill for the guns and the escort crew): the lead point (4.1 (A)), the offset approach through the group leader (4.2 (A)), the search time (above). `asw::set_crew_rating` (the mission loader calls it). |
| Out of the fight | 8.2 (A): a ship whose hull integrity is down to 20 % (`DROP_OUT_DAMAGE` 0.8) or whose flooding reaches half its reserve buoyancy (`DROP_OUT_FLOODING`) stops and takes no further part: no hunting, no steering (`asw::dropped_out`; the convoy lets her straggle, the helmsman stops her). |
| Charges | `launch` sets the depth ± the charge's precision *(data: ± 5 m)*, min 2 m; `DepthChargeLaunched`. They sink at the fall speed *(data: 3 m/s)* and detonate at their depth, measured from the still sea level (y = 0), within one tick's sink (0.15 m; test `a_charge_goes_off_at_its_set_depth_after_sinking_there`: 10–150 m settings go off at exactly the setting after depth / 3 m/s) (or on the bottom later): `Explosion` (impulse *(data: 1000)*, `DepthChargeDetonated { position, strength, range }`), acoustic disturbance. Damage: see Damage, shock (`damage.md`); ships, the escort that dropped them included, take the charge's record taper, so an escort at attack speed clears her own pattern. |
| Ramming | A surfaced boat with a fresh fix within 4 km *(guess)*: the escort comes at it at its maximum speed in every mode but patrol, steering the turning-circle tangent onto the intercept point and opening out from a boat inside its circle (`ram::steer`, "Ramming") (`notes/manual/enemy-threats.md`: surfaced boats face ramming: escorts are the ones that really come at you). `state.ram.target(escort)` shows it. Merchants ram only a boat close off the bow ("Ramming"). |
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
| After a hedgehog salvo | 5 kt for 15 s *(guesses; 4.5 (A): "slows sharply")* |
| Ramming a surfaced boat | flank (`ram`) |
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
(`escort_attack_run_drops_a_pattern_over_the_boat`). A hit on a merchant 400 m from one
escort and 2 km from a second: the first heads for a fix 1.5–2.5 km from the wreck at once,
the second gets the same fix one second later
(`a_torpedo_hit_sends_the_escorts_to_a_rough_fix_one_at_a_time`). Real data
(`tests/it/real_asw.rs`, group `real_asw`): stock 2 charges / 4 launchers, OAE 8 / 27, GWX
3 / 21; all three load the slice escort scenario with an escort whose model is in the set
(stock and GWX `COFlower`, OAE `COFlowerV2`).

Ramming (`tests/it/asw.rs`): a stopped escort sights a stopped surfaced boat 2 km off and
rams it after 299 s at 16 kt closing: the boat breaks (integrity 0), the escort keeps 0.75.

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
1200 m, forward arc) at 210 m after 542 s.

**Escorts at night** (test `real_asw_night_surfaced_boat`, stock). Observed in the original stock game: a clear, calm, moonless night, two destroyers
2.5 and 5.5 km north of a surfaced Type VIIC steaming east at 6 kn with a convoy, the boat
coming north at one third (9–10 kn); the first star shell rose about 64 s after the start,
"We're under attack" came at 70–76 s, hits from about 80 s, a searchlight on the escort at
about 150 s, the boat was lost after 190–240 s (three tries); a boat that dived at the first
sighting was not attacked. OpenSH with the stock destroyer (`DDCClass`, its 1941 guns with
star shells; no radar on the date) and the same geometry, daylight 0: sighted after 44 s at
2289 m, star shell at 62 s, first round 59 s, first hit 87–160 s, the boat lost after 207 s
(three seeds; test bounds: seen ≤ 90 s, star shell and gunfire ≤ 120 s, a hit within 2 min of
the first round, lost ≤ 300 s). Before the fit the stock light term (`1 − 0.8 × (1 −
daylight)`, 0.2 at full dark) gave a sighting only after 348 s at 1342 m; the fit is
`sensors::SILHOUETTE_NIGHT_LIGHT` = 0.7 within `SILHOUETTE_NIGHT_RANGE` = 3 km (the floor
was first unlimited and let a dark tanker be seen from 13 km, as far as a burning one; the
range cap keeps a fire's light meaningful): a hull above the water (a ship, a surfaced boat) is
seen by at least that light, its silhouette against the night sky's horizon ("Sensors",
Range), while periscope heads keep the full darkness (the observed rule of thumb that night
shrinks periscope sightings a great deal stands; `tests/it/periscope.rs` unchanged). The sim now
computes its daylight from the mission's clock ("Daylight"); the observed night is about
0.14 there (starlight), below the silhouette floor, so the fit stands; overcast and moonlit
nights are open to observation. The night's effects (`rendering/gunfire.md`): a star shell rises as a small greenish-white dot, bursts into a large soft white disc with a halo that sinks slowly and lights the sea and hulls under it (`asw::FLARE_TIME`, 32 s, the observed burn of about half a minute); the escort's searchlight is a bright white disc with a halo at the lamp, its beam and the lit spot where it falls ("Searchlights"); the guns' flashes and splashes show at night as by day, and the boat's "under attack" and damage lines are said. Not modelled yet: the contact dialog coming back after it is answered.

**The academy's convoy course** (test group `real_academy`, stock). The observed report: surfaced at speed by day in plain view of two escorts 1–3 km off, the boat was
never attacked. The course's own pages expect the opposite ("The enemy will attack you";
escorts hunt a detected boat with hydrophones and depth charges). Causes: the convoy group's
command unit carries the 99-day "until spawned" delay with no event to spawn it, so the
mission script kept the whole convoy, escorts included, out of play ("Missions"); and a
contact heard only briefly was forgotten before the crew's reaction delay ran. Now
(seed 1, June 1939 at 19:35, daylight 0.93): both escorts (a Hunt-class destroyer with 40
charges, crew rating 1; an armed trawler without charges in the 1939 fit) are in play; a
boat surfaced at full speed is sighted at 50 s (990 m), hit by the destroyer's guns from 69 s,
hunted from 90 s, and the destroyer comes within 300 m at 643 s (it opens out from a boat
inside its turning circle first: about 2.5 km, "Ramming") and rams; a boat that dives to 60 m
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
(`escorts_give_up_a_lost_hunt_by_data_date_and_crew`); the generic sonar gains a boat 80 m
deep broadside at 1500 m in 270 s and holds it while it opens to 2100 m
(`active_sonar_holds_the_boat_inside_two_kilometres`); a raised attack scope at 5 kt 1200 m
off is sighted and hunted after 47 s, the same boat 100 m down is not seen, and at 7 kt the
screw cavitates at periscope depth (noise × 2 against 100 m)
(`periscope_depth_exposes_the_boat_and_fast_is_loud`); the hydrophone hears a 5 kt boat
as far at 100 m as at 20 m (1383 m), rigged silent at 2 kt only 277 m, and the sonar gains a
boat 100 m down at 1500 m (`depth_alone_does_not_hide_the_boat_slow_and_silent_does`). No
data value was changed: all four already held except the give-up times.

The real-data figures in "Screen alert", "Escorts at night" and "The academy's convoy
course" were measured with the earlier escort model (reaction delay, hold-off, fixed run
radius) and are to be taken again with this one.

To measure in the original: the search time by crew and set (3.8 (A) against the observed
rule of thumb), the illumination pace while searching and attacking (3.7 (A)), how many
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
