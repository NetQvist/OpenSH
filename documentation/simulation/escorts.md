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

| Step | Rule |
|------|------|
| Modes | `Patrol` (route or convoy station; sonar off; on a convoy screen sweeping only once the convoy is alerted, "Screen alert" below) → `Investigate` (run to a datum farther than 2 km at the sprint speed, then at the listening speed; within 800 m hold off 1000 ± 300 m bow on for 300 s, then close it; sonar on) → `Search` (alone: star legs through the datum to a circle of 800 m + 1 m/s, 135° apart; with a partner: a box round the datum, the partner on the opposite corner; listening speed) → `Attack`; `Direct` (holding the contact at 1000 m for a partner's creeping attack, listening speed). Speeds: "Hunting speeds" below. Every step a *guess* unless marked. |
| Triggers | A fresh fix (≤ 5 s), acted on after the crew's reaction delay: visual, radar or sonar → Attack (if armed and the fix is then ≤ 120 s old), hydrophone (or an older fix) → Investigate; a contact once noticed is acted on even if it fades during the delay (a boat heard for a few seconds as she slips past is investigated at her last datum; it used to be forgotten, test `a_brief_hydrophone_contact_is_investigated`); a torpedo attack on a ship of its side within 5 km of her (`alarm_range`, *guess*) → Investigate at the escort commander's rough fix, not at the wreck: "Torpedo alarm" below; a partner's call → Investigate at its datum. |
| Torpedo alarm | `escort::alarms`, each tick after the weapons (twoteam/behaviour_spec_two_team.md 2.3 (A)). A hit (`TorpedoHit`, a dud's strike `TorpedoDud` too, *our choice*) gives a fix `FIX_DISTANCE` 1.5–2.5 km from the victim (uniform), on a bearing drawn uniformly between "towards the shooter" (the firing boat's position) and "away from the convoy" (from the middle of the victim's convoy's other ships; without a convoy, towards the shooter; without a shooter, back along the torpedo's track). A miss: a running torpedo whose closest approach to a ship of the shooter's enemy falls within `MISS_NOTICE` 300 m *(guess)* in this tick gives that ship a fix 1.5–2.5 km back along the torpedo's track from where it passed. The side's escorts within `alarm_range` of the attacked ship get the fix one at a time, nearest first, `ALARM_STEP` 20 s apart *(guess; the specification gives the order, not the step)*; an escort already hunting keeps its hunt. A torpedo that runs out or fires early away from every ship alarms nobody. |
| Fixes | Best of sonar (exact), visual and radar (exact), hydrophone (bearing exact, range × 0.6..1.4, redrawn every 30 s); a partner's fix when better (voice radio). |
| Radar | Ships with a dated `.sns` `R` link (`Type271`, `Type286`, `TypeSG` ...: `AI_Sensors.dat` `Type` 1 `MaxRange`, `MinSurface` *(data)*) sweep once a second: a surfaced boat (echo length × 2.5 m) or a raised periscope head above the water (0.1 m²) within `air::radar_range` and the radar horizon 4120 m × (√aerial + √target), aerial 0.8 × mast *(guess)*; detection time 5 s × (1 + r / range), track dropped 30 s after the last echo *(guesses, as the aircraft's)*. |
| Depth | Each charge is set at its release to the hunted boat's real depth ± `DEPTH_SPREAD` 25 m (uniform), then its own `depth_precision` *(data)* in `launch`, no shallower than 2 m (twoteam/behaviour_spec_two_team.md 2.4 (A)); without a hunted boat the charge's default depth *(data: 25 m)*. The crew's skill does not touch the depth. |
| Attack | Approach at the sprint speed while the datum is farther than 2 km, then at 15 kt *(historical)* (≤ 0.8 × max) to the expected position: the lead point (boat's velocity × time to go) plus the crew's aim error. No fixed patterns (twoteam/behaviour_spec_two_team.md 2.4 (A)): once the escort is within `OVER_RADIUS` 100 m *(guess)* of it, it holds its course across and rolls one charge off the stern every `drop_interval` 3 s ("every few seconds") while it stays within that radius, the racks in turn, twice that interval when its fix is older than `FRESH_CONTACT` 30 s *(guess)* ("about half as often against an old one"); each thrower fires once per run when the expected position comes abeam, at its middle throw range (stock 75 m), port and starboard in turn. No charge leaves in water shallower than `SHALLOW_WATER` 15 m (`seabed::depth_at`; 2.4 (A)). `DepthChargesInWater { escort, count }` when the run starts, `count` the charges a run straight across would roll. Then open out to 800 m and re-attack if the fix is ≤ 120 s old, else search from the dead-reckoned datum. An approach without a release for 600 s runs out and comes in again (no escort circles a datum). Out of charges → search. |
| Creeping attack | Doctrine from June 1943, with a partner: the escort holding its own sonar fix becomes `Direct` (holds 1000 m off, slow, pinging); the partner attacks with its sonar off at 5 kt *(historical: [SON] about 5 kt)* on the director's fix, its charges rolled 25 m apart along the track *(guess)*. When the partner is done the director attacks itself. |
| Hedgehog | Fits with `Hhog` (`guns.sim` `wpn_Hedgehog` *(data)*: 10 salvos, `max_range` 172 m, ring `diameter` 61 m, reload 180 s; bomb `DC_X_H`: 7.3 m/s, contact only, range 30 m, impulse 1000). Used instead of a pattern when loaded and the sonar fix is ≤ 20 s old *(guess)*: approach at ≤ 10 kt *(guess)*, fire when the lead point is at the throw range within 20° of the bow; 24 bombs *(historical [HH])* land on the ring; `HedgehogFired { escort, position, count }`. Bombs sink and explode only on a hull (box length × beam, −8..+3 m about the boat's reference *(guess)*), else vanish below 400 m without a sound (manual: no blind zone from misses). |
| Coordination | From 1941 *(doctrine)* an escort that starts a hunt calls the nearest free escort of its side within 12 km *(guess)*: `EscortCalled { escort, by }`; in a convoy only while hunters ≤ the doctrine's share of its escorts (⅓, from 1943 ½; at least 1). Partners share their best fix. |
| Give up | After `Lost contact time` *(data: stock 15 min, OAE and GWX 30)* × doctrine persistence (1 / 1.2 / 1.3) × crew (0.25 + 1.75 × skill^4.2, `PERSISTENCE_EXPONENT`: green 0.25, 0.4: 0.29, 0.6: 0.46, veteran 0.94, elite 2; fitted for the even skill steps so the stock veteran's give-up times hold) without a fix, counted from the start of the search *(guesses fitted to the observed rule of thumb: in stock a destroyer with your datum usually hunts 10–30 min, then gives up and rejoins; elite crews in the big mods can keep at it for hours; was 1 / 2 / 4 × (0.5 + 0.5 × skill), a stock veteran searched 51 min in 1943)*. Test `escorts_give_up_a_lost_hunt_by_data_date_and_crew` (time from losing the boat to the give-up, the attack on the last datum included): stock veteran 26.0 / 28.8 / 30.2 min in 1940 / 1941 / 1943 (on the old scale 25.6 / 28.9 / 30.5; the even steps with the old exponent gave 28.6 / 31.9 / 33.6), a green crew 16.5 min (1941; was 17.8), an elite crew with the packs' 30 min in 1943 89.9 min (was 90). The clock runs in `Search` only: an escort still running to or holding off a datum keeps going (it used to give up on the way: the academy's destroyer, crew rating 1, after 4.5 min, 2.8 km short of a datum 4 km off), unless it has not reached it after 60 min + its search time (`INVESTIGATE_LIMIT`, *guess*). Also satisfied when its boat is gone (sunk). No leash: a convoy escort is not called back for its distance from its station (escorts "would hunt until satisfied and then return to the convoy"; it used to give up 6 / 12 / 25 km from its station by date). `EscortGaveUp { escort }`; the convoy (or the helmsman) brings it back at speed (`convoys.md`, Station keeping). |
| Star shells | At night (daylight < 0.3 *(guess)*) a hunting escort fires one star shell about every ten minutes (600 s, twoteam/behaviour_spec_two_team.md 2.3 (A), in any year; one a minute while engaged, in attack runs or guiding a partner, *guess* from the observed night engagement) over its datum, the first one as it sets out (so over the fix after a hit) within the guns' reach (`Sim.cfg [AI Cannons] Max fire range` *(data)*, read at load: stock 6000 m, OAE 20 000 m, GWX 31 000 m) while its guns carry `SS` rounds *(data)*; there are no outward shells and no date window (the earlier Raspberry rule is gone). `StarShell { escort, position }`; `AswState::illumination` lights targets within 1500 m for 32 s *(observed: about half a minute, `notes/observed/combat/night-escorts.md`)*, taking up to 70 % of the darkness away *(guesses)*; the visual sensors use it like a fire's glow. |
| Crew | `CrewRating` 0..4 → skill (r + 1) / 5 = 0.2 / 0.4 / 0.6 / 0.8 / 1 (observed: one rating, one skill for the guns and the escort crew): reaction delay 60 s × (1 − skill) (veteran 12 s), aim error 20 m + 150 m × (1 − skill) (veteran 50 m; skill moves where charges drop, not their depth: twoteam/behaviour_spec_two_team.md 2.4 (A)), search time × (0.25 + 1.75 × skill^4.2) *(guesses)*. `asw::set_crew_rating` (the mission loader calls it). |
| Charges | `launch` sets the depth ± the charge's precision *(data: ± 5 m)*, min 2 m; `DepthChargeLaunched`. They sink at the fall speed *(data: 3 m/s)* and detonate at their depth, measured from the still sea level (y = 0), within one tick's sink (0.15 m; test `a_charge_goes_off_at_its_set_depth_after_sinking_there`: 10–150 m settings go off at exactly the setting after depth / 3 m/s) (or on the bottom later): `Explosion` (impulse *(data: 1000)*, `DepthChargeDetonated { position, strength, range }`), acoustic disturbance. Damage: see Damage, shock (`damage.md`); ships, the escort that dropped them included, take the charge's record taper, so an escort at attack speed clears her own pattern. |
| Ramming | A surfaced boat with a fresh fix within 4 km *(guess)*: the escort comes at it at its maximum speed in every mode but patrol, steering the turning-circle tangent onto the intercept point and opening out from a boat inside its circle (`ram::steer`, "Ramming"; it used to aim one closing time ahead and could circle a boat close abeam) (`notes/manual/enemy-threats.md`: surfaced boats face ramming: escorts are the ones that really come at you). `state.ram.target(escort)` shows it. Merchants ram only a boat close off the bow ("Ramming"). |
| Randomness | Depth settings, precision, the torpedo alarm's fix and hydrophone range draws from `SimState::seed` (`rng::unit_random`). |

Doctrine (`asw::Doctrine::for_date`, from `AswState::date` = the `equip` date; history in
`notes/history/convoy-escort-practice.md`, `asw.md`):

| | to 1940 | 1941 | 1942 | from Jan 1943 | from Jun 1943 |
|-|-|-|-|-|-|
| Call a partner | no | yes | yes | yes | yes |
| Creeping attack | no | no | no | no | yes |
| Search persistence | 1 | 1.2 | 1.2 | 1.3 | 1.3 |

The dates follow the history notes (escort groups 1940-41 [EG], support groups and long
hunts from 1943 [BOA], Walker's group [FJW]), their values are *guesses*. The equipment
(sets, radar, hedgehog) is dated by the data's fits.

**Hunting speeds** (`steer` in `escort/think.rs`, `AswConfig`; *observed*:
destroyers did not speed up to hunt, `notes/observed/combat/escort-speeds.md`). A
hunting escort takes its own speeds, never the convoy's (`convoy::drive` leaves an escort
the AI controls alone):

| Phase | Speed |
|-------|-------|
| Running to a datum farther than `run_distance` (2 km, *guess*): `Investigate`, an `Attack` approach | sprint: the ship's telegraph Ahead Full × flank *(data: the class's telegraph, stock 0.94)*, the sonar deaf at that speed *(data: `Sim.cfg [Sonar] Speed factor`)* |
| Near the datum (`Investigate` inside 2 km, hold-off, `Search`, `Direct`) | listening speed: the fastest at which the hydrophone and the sonar keep 0.9 of their reach under the data's own-speed terms (`asw::listening_speed`, `listening_reach` *guess*): stock 5.1 kn, OAE and GWX 6.8 kn (the hydrophone limits it); 0.6 of it holding off at 1000 m |
| Attack run inside 2 km | 15 kt *(historical)*, at most 0.8 × flank; hedgehog ≤ 10 kt |
| Creeping attack (partner, sonar off) | 5 kt *(historical, [SON])* (`creep_speed`) |
| Ramming a surfaced boat | flank (`ram`) |
| Back from the hunt | 95 % of flank until within 1 km of its station (`convoys.md`) |

Measured (`real_academy_hunt_*`, stock academy convoy course, the Hunt-class destroyer,
29 kn rated, crew rating 1; a merchant reported torpedoed 4 km off, the boat dived there
silent; and a surfaced boat sighted 4 km off that dives as the destroyer turns on it):

| | Before | Now |
|-|-|-|
| Ordered running to the datum | 10 kn | 27.3 kn (Ahead Full) |
| Speed 60 s after the alarm | 8.2 kn | 26.9 kn (0.9 of rated at 47 s, up to 0.66 m/s²) |
| Ordered near the datum, searching | 5–10 kn | 5.1 kn (listening) |
| Attack approach from 4 km | 15 kn all the way | 27.3 kn to 2 km, then 15 kn |
| End of the hunt | gave up after 4.5 min, 2.8 km short of the datum | reached the datum after 16 min (the hold-off sweep included), searched it 4.3 min (this crew's search time), gave up |
| Back to the station | 9–12 kn ordered (2.4 km behind: 23 min, a datum 1.5 km off) | 27.5 kn ordered, 8 min |

The ship physics turns the order into speed by the class's own power and mass (`physics.md`;
the destroyer from 5 to 27 kn in about 70 s); nothing capped the hunters: the slow hunt came
from the escort AI's own orders (10 kt runs, 5–10 kt elsewhere) and its give-up on the way.

Outputs: `asw.escort(id)` → `EscortView { mode, target, datum, depth, attacks,
hedgehog_salvos, laying, partner, creeping, radar, skill }`, `asw.ammo(id)`, `asw.views()`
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
away: first charge after 465 s, 13 charges in the run (racks every 3 s while within 100 m
of the expected position, two throwers abeam), their centre 72 m from the boat, depth
settings 36–80 m on a boat at 60 m (`escort_attack_run_drops_a_pattern_over_the_boat`). A hit
on a merchant 400 m from one escort and 2 km from a second: the first heads for a fix 2431 m
from the wreck at once, the second gets the same fix 20 s later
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

To measure in the original: escort reaction to a hydrophone contact, attack speed, the
radius over the expected position and the drop rate (the specification gives the rule, 2.4
(A)), the alarm's step from escort to escort and how close a miss must pass (2.3 (A)), how
long escorts search,
whether and from which range escorts and merchants ram; whether escorts work in pairs,
fire star shells or hedgehogs, and how crew ratings show.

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
