# Simulation: escorts, test numbers and measurements

The numbers the escort tests give, the playtests of the screen, the night and the academy's
convoy course, and what is still to be measured. The rules are in `hunt-and-plans.md`,
`attack-and-charges.md` and `contacts-and-crews.md`.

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
neither holds (*our choice*, `open-values.md`), so the escorts do not ping the boat at a mission's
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

**Escorts at night** (test `real_asw_night_surfaced_boat`, stock): a clear, calm, moonless night, two destroyers
2.5 and 5.5 km north of a surfaced Type VIIC steaming east at 6 kn with a convoy, the boat
coming north at one third (9–10 kn). OpenSH runs the enemy's detection rule ("Sensors", Detection rule): the night's light on the boat comes from the mission's light table ("Daylight", Light on a target: stock's clear night 0.073 looking towards the sun's bearing, 0.105 with the sun abeam, 0.136 with it behind the observer; the moon no light) and enters as the light modifier, so the destroyers first see the surfaced VIIC at about 1.4–1.7 km after 3–8 minutes or not at all (`real_asw_night_surfaced_boat`, three seeds each, measured with the earlier weight that gave 0.072–0.137: at 0.072 not in 10 min, 453 s at 1428 m, 418 s at 1374 m; at 0.137 297, 183 and 418 s at 1407, 1714 and 1374 m). Each escort draws its own chance and the first sighting counts: several escorts that each need a few minutes make a first sighting within a minute about one time in three; a shared contact does not speed the others' eyes. No wake, bow wave or minimum hull adds light or area to the boat. The stock escorts' hydrophone and sonar records (height band −300 to −10 m, heights above the sea, *data*) never hear or ping a surfaced boat; a sighting within a minute is left to several escorts drawing at once, to radar, which stock escorts link from mid-1941 (this January 1941 destroyer has none), or to extra light on the boat; the hull silhouette floor (`sensors::SILHOUETTE_NIGHT_LIGHT`, `SILHOUETTE_NIGHT_RANGE`) now serves only the shore defences (`land.rs`). Overcast and moonlit nights are open, to check in play. The night's effects (`rendering/gunfire.md`): a star shell rises as a small greenish-white dot, bursts into a large soft white disc with a halo that sinks slowly and lights the sea and hulls under it (`asw::FLARE_TIME`, 32 s); the escort's searchlight is a bright white disc with a halo at the lamp, its beam and the lit spot where it falls ("Searchlights"); the guns' flashes and splashes show at night as by day, and the boat's "under attack" and damage lines are said. Not modelled yet: the contact dialog coming back after it is answered.

**The academy's convoy course** (test group `real_academy`, stock). A playtest: surfaced at speed by day in plain view of two escorts 1–3 km off, the boat was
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

Checks in `tests/it/asw.rs`: give-up times above
(`escorts_give_up_a_lost_hunt_by_data_date_and_crew`); the generic sonar gains a boat 80 m
deep broadside at 1500 m in 48 s and, slipping and regaining her, holds her
33 % of the time while she opens to 2000 m, regained 7 times, last at 1852 m
(`active_sonar_holds_the_boat_inside_two_kilometres`); a raised attack scope at 5 kt 1200 m
off is sighted and hunted after 47 s, the same boat 100 m down is not seen, and at 7 kt the
screw cavitates at periscope depth (noise × 2 against 100 m)
(`periscope_depth_exposes_the_boat_and_fast_is_loud`); the hydrophone hears a 5 kt boat
as far at 100 m as at 20 m (1383 m), rigged silent at 2 kt only 277 m, and the sonar gains a
boat 100 m down at 1500 m (`depth_alone_does_not_hide_the_boat_slow_and_silent_does`). The
enemy's sonar keeps a contact 3 s after its last echo and can slip (`sensors.md`, "Detection
rule").

**A destroyer that knows where the boat is** (group `real_asw_kill`,
`tests/it/real_asw_kill.rs`): a dived VIIC lies still or runs straight ahead at 30–150 m, one
destroyer of the data, 2 km off, is told the datum and pings; day, calm, the realism
switches for vulnerability and repair time on, 90 simulated minutes. Under Hard escorts the
extra `realistic_damage_factors` is on too (the vulnerability switch multiplies the boat's
damage), and every case must end with the boat sunk by charges and the destroyer unhurt (the
figures below are Hard escorts'); faithful escorts run with no extra on, and
`real_asw_kill_faithful_running_ahead_rate` asks a kill rate of at least
`FAITHFUL_KILL_FLOOR` (5.5 %) over 32 seeds a speed with no destroyer hurt. Measured in stock
1942 against the DDCClass (K-guns only): 12 of 128 hunts kill the boat (9.4 %; 2 kn 4 of 32,
4 kn 1, 6 kn 2, top dived speed 5), none hurts the destroyer; in 19 hunts (15 %, most at 4 kn) her
sonar never finds the boat and she drops nothing (`../../open-values/weapons.md`). All 132 Hard cases of the matrix
(three sets, 1940, 1942, 1944, 0–6 kn) do, and no destroyer takes a hit from her own charges.
The median kill comes after 4.7 minutes in stock, 5.2 in GWX and 6.5 in OAE; the slowest
take 23 (stock), 11 (GWX) and 26 minutes (OAE), all the 1940 destroyers' with two
launchers against a boat running at 4-6 kn. 150 m before 1942 is skipped, below the year's deepest setting and spread.

The real-data figures in "Screen alert", "Escorts at night" and "The academy's convoy
course" were measured with the earlier escort model (reaction delay, hold-off, fixed run
radius) and are to be taken again with this one.

To measure: the search time by crew and set, whether and how often escorts sweep ahead of a convoy at night, the illumination pace while searching and attacking, how many
escorts of a group join an attack, the yearly depth limit of the charges, the drop rate and K-gun pattern of one run, the alarm's spread between
groups, whether and from which range escorts and merchants ram, and how crew
ratings show.
