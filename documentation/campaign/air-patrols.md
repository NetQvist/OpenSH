# Campaign: air patrols

## Air patrols

Module `air` (`AirCover`, `AirPatrols`). The campaign's aircraft come from its air bases through
the air sessions that `data/Cfg/AirStrike.cfg` describes (`notes/content/rules/sim.md`); the
layers' own air groups (RND/SCR category 1, mods only) are streamed like sea groups.

| Part | Rule |
|------|------|
| Air bases | Every layer unit of `Type` 406 (`LargeAirBaseGB` ...; land layer), with its `CrewRating` as the base rating (Poor..Elite) and its entry/exit window (*data*). Side on the date from `DefSide.cfg`. |
| Squadrons | The base class's unit cfg `[AirGroup N]` lists (`StartDate`..`EndDate`, `Squadron<k>Class`, `Squadron<k>No`; *data*). The aircraft classes give the radius of action and the anti-submarine loadout (`opensh_sim::air`). |
| Sessions | Every `Logic Steps Between Air Sessions` × 90 s (stock 15 min, OAE 150 min, GWX 30 min; *data*). Each live enemy base rolls once: chance = coverage × strike probability × night × base rating × close-to-base (*data*: the file's algorithm). Coverage = (1 − distance / radius of its best anti-submarine type that reaches the boat)² (`COVERAGE_POWER`), close-to-base = 1 − distance / `Maximum Aircraft Range` (*ours*: the formulas are not in the data; the square fitted to *observed* estimates from play, below). Night = the sun more than 6° under the horizon at the boat (OpenSH choice). |
| Probability | `Default Air Strike Probability` (stock 10 %) plus increases on radio messages (`radio_message_sent`), on detection (`player_detected`) and for the friendly side on contact reports (`contact_report_sent`), falling back by `Atenuation Factor` per session (*data*). The game calls them (`WorldRun`): every message the player sends (status, weather and grid requests sent surfaced, contact reports), each contact report, and each time an enemy comes to hold the boat (`campaign/living-world.md`, "Radio and the air sessions"). |
| Direction finding | A message the player sends (`radio_message_sent_at(&cover, side, at)`, from where the boat is) also fixes its source: the enemy's sessions search there instead of at the boat (`AirPatrols::radio_fix`) for `ceil(radio increase / Atenuation Factor)` sessions (*data*: stock 30 / 10 and GWX 25 / 10 three sessions, 45 min / 90 min; OAE 20 / 10 two, 5 h), then at the boat again; the enemy detecting the boat ends the fix at once (*our reading*: the fix lasts as long as the raise the message brought). The stock readme (§5.6, shipped with the stock and OAE data): the Allies' long-range direction finding sends air patrols to "the suspected area of the message source". The search point lies in the 10 km area around the fix as around the boat (*data*), so a boat that has moved on is searched for where it was. Saved (`radio_fix`, `radio_fix_sessions`; older saves load without). |
| Fog | GWX only (the profile's `[CAMPAIGN WORLD] GroundingFogLevel=2`, `AirPatrols::grounding_fog_level`): from medium fog at the boat the sessions launch nothing; the layers' own air groups still fly (mod-pack documentation, `gwx/kc-manual`: "aircraft do not fly from airbases in medium fog"). Stock and OAE: no fog term (the file has none; *observed*: in fog aircraft fly but often do not find the boat, which is the sim's sighting). The game sets `AirPatrols::fog_level` before each update. |
| Appearing | The aircraft leaves no base: it appears 15–45 minutes after the session (`TAKEOFF_DELAY_MIN`, rolled; *ours*, the session timing is the data's, the delay fitted to an *observed* estimate) about 41 km out from the target on the line towards its base (`ARRIVAL_DISTANCE_M`, twoteam/behaviour_spec_two_team.md 4.7 (A); nearer the target if the base is nearer), flies in at 80 % of its class's cruise speed (`ARRIVAL_SPEED_SHARE`, 4.7 (A); `AirLaunch::cruise_ms`), attacks and flies back out to that point, where it is removed: no take-off and no landing. The base unit handed to the mission group stands at that point, so the sim's own flight home ends there (a carrier's aircraft keeps the carrier as its home). Launches waiting for their time are held in `AirPatrols::pending` and saved with the patrol. |
| Friendly aircraft | A contact report (`contact_report_sent(&cover, side, at)`) raises the friendly side's probability and, while that increase lasts, runs the friendly bases' sessions at the reported ships (a contact report brings friendly aircraft). Those launches carry the class's anti-ship loadout (`AirType::anti_ship_loadout`, the loadout with the most bombs; `AirLaunch::loadout`, saved, handed to the mission group's `Loadout`; *our choice*), and the simulation's aircraft attack the ships they find there (`simulation/aircraft.md`, Targets). Launches at the boat carry none: the class's anti-submarine loadout. |
| Raid size | `air::large_target::raid_size` (twoteam/behaviour_spec_two_team.md 4.7 (A)): a target within 50 km (`NAVAL_RAID_RADIUS_M`) of a naval base (`Type` 407 of the land layer, `AirCover::naval_bases`) of a side other than the aircraft's draws 8–12 aircraft (`NAVAL_RAID_SIZE`; the squadron's size is no bound). Elsewhere 1 up to the squadron's size of the chosen type (`AirLaunch::count`, saved; older saves one), growing with the target group (its size class under the data's contact sizes, `Contacts.cfg` `Single` / `Small` / `Medium` / `Large Contact Min Size`, 0..3 of 3) and how close the base is (1 − distance / radius of action), each half of the share of the squadron the draw may reach (*guess*: the specification gives no formula). The extra aircraft are the launch group's wingmen, 300 m abreast to starboard (`WINGMAN_SPACING_M`, *ours*), flying the leader's route. |
| Launch | One aircraft of a type that reaches the boat, chosen by squadron size, with a search point inside the 10 km detection area around the boat (*data*: the file's 10 km). `AirLaunch::to_mis_group()` gives a `MisGroup`: the aircraft at its appearing point ("Appearing") at 300 m heading for the search point (one waypoint at 80 % cruise; then the sim's expanding-square search, attack, and the flight home on fuel) and the base itself (`Type` 406: not spawned; the sim adds it to `air.bases` once, the aircraft's home), placed at the appearing point. |

The weather term below is *ours*; the specification says aircraft fly in any weather (4.7 (A?)): to be observed before it goes.

The weather at the boat (`AirPatrols::weather`, `AirWeather`; the game sets it before each
update from the weather where the boat is, `opensh::campaign::world::air_weather`; not saved)
lowers every base's chance, the friendly sessions' included (`AirWeather::factor`, *ours*:
no set's data ties the sessions to wind, rain or cloud; `open-values.md`): the wind's term 1
up to 10 m/s and 0 from 18 m/s (`AIR_WIND`; the data's weather reaches 15 m/s, a third of
the chance), the rain's 1 − 0.5 × intensity (`AIR_RAIN_LOSS`), the deck's 1 under broken
cloud, 0.85 overcast, 0.5 under the low storm deck (`AIR_DECK`, linear between), all three
multiplied. A full storm at the boat (15 m/s, heavy rain, storm deck) leaves about 9 % of
the chance; GWX's fog rule above stays on top. Test
`wind_rain_and_a_low_deck_keep_aircraft_down`.

### Carriers

Carriers in the tactical bubble are air bases (*data*: the ships of `UnitType` 8, escort
carrier, and 9, carrier, whose cfg has `[AirGroup N]` lists, read from `data/Sea` into
`AirCover::carriers`; stock: the Bogue and Casablanca escort carriers and Illustrious; the
packs more, with GWX's CAM ship). `AirPatrols::update_with_carriers(&cover, t, boat,
player_side, &carriers)` takes the carriers afloat (`CarrierAtSea`: the sim's unit, class,
side, present place; crew rating the default medium, *our choice*) as more bases in every
session: the same chance formula and launch from where she is now, keys from
`CARRIER_KEY` up. Their launches carry `AirLaunch::carrier`; `to_mis_group` then leaves
out the land base unit, and the game makes the carrier the aircraft's home
(`opensh_sim::air::AirState::set_carrier`: the base follows her while she is afloat and the
aircraft lands on her within the landing radius, `simulation/aircraft.md`). Test
`a_carrier_at_sea_launches_and_is_the_aircraft_home` (unit) and the sim's
`a_carriers_aircraft_follows_her_and_lands_on_her`.

API for the game:
1. `AirCover::load(&vfs, &campaign)` once (bases, squadrons, types, settings).
2. `AirPatrols::new(seed)`; every few game minutes `update(&cover, t, boat_position,
   player_side)` returns the `AirLaunch`es of the sessions since the last call (deterministic
   for the seed).
3. For each launch `opensh_sim::mission::spawn_group(state, vfs, catalog,
   &launch.to_mis_group(), launch.at.date_code())`. The aircraft returns to its appearing point and is removed there by the sim; the game removes aircraft that fly beyond its
   streaming radius with `remove_units` like sea groups.
4. Call `radio_message_sent_at` (with the boat's position), `player_detected`,
   `contact_report_sent` on those events, set
   `grounding_fog_level` from the profile once, and `fog_level`
   (`opensh::campaign::world::fog_level`) and `weather` (`air_weather`) before each update.

Numbers (`tests/it/real_campaign.rs`, `real_campaign_air_biscay_1943`, a boat at 46 N 8 W, 24 h, seed 1):

| | stock | OAE | GWX |
|-|-:|-:|-:|
| Air bases (alive on the date / Allied) | 31 (28 / 21) | 117 (83 / 57) | 190 (126 / 95) |
| Aircraft types named by squadrons | 12 | 28 | 59 |
| Sessions | every 15 min, 10 %, night × 0.5 | every 150 min, 30 %, night × 0.3 | every 30 min, 35 %, night × 0.2 |
| Allied bases with an anti-submarine type that reaches the boat | 7 (851..1544 km; Sunderland, Liberator, Wellington, Catalina) | 3 (1243..1569 km; 2 Catalinas, 2 Wellingtons each) | several (the first launch came from 595 km) |
| Patrols launched in 24 h | 2 (1 at night; Sunderland) | 0 | 3 (0 at night; Liberator, Catalina) |
| The same day in medium fog / radioing hourly and detected at the start | 2 (no fog term) / 10 | 0 / 0 | 0 / 14 |
| A message sent here, the boat 60 km north: sessions searching where it was sent (a sure chance, every launch checked) | 3 (21 of 62 launches) | 2 (4 of 13) | 3 (6 of 24) |
| The layers' own air groups within 500 km in the day | 0 | 34 | 18 |
| First patrol flown in the sim | Sunderland, 851 km out: over the boat after 3.0 h, attacks, the boat survives; lands at its base after 6.1 h | - | Liberator, 1217 km out: over the boat after 3.2 h, attacks, the boat survives; lands after 6.5 h |

By place and year (`real_campaign_air_by_place_and_year`: mean patrols launched per day over
five seeds, no radio, no detection; the estimates from play are stock's:
the Bay of Biscay 0–2 a day in 1939–41 and about 3–6 in 1943, the mid-Atlantic almost none
in 1940–42, the Channel, the approaches to Britain and Gibraltar busy from the start):

| 1939-10 / 1941-06 / 1943-06 | stock | OAE | GWX |
|-|-|-|-|
| Biscay (46 N 8 W) | 0.0 / 2.2 / 5.0 | 0.0 / 0.2 / 0.0 | 0.0 / 0.0 / 4.6 |
| Mid-Atlantic (50 N 30 W) | 0.0 / 0.0 / 0.2 | 0 / 0 / 0 | 0.0 / 0.0 / 2.8 |
| Channel (50 N 1.5 W) | 2.0 / 5.6 / 15.4 | 0.2 / 1.8 / 1.2 | 2.6 / 2.4 / 20.4 |
| North-western approaches (56.5 N 9 W) | 1.4 / 3.6 / 8.8 | 0.4 / 3.4 / 1.4 | 2.4 / 1.2 / 25.0 |
| Gibraltar (36 N 7 W) | 4.4 / 0.8 / 4.6 | 1.0 / 1.0 / 2.2 | 4.0 / 15.8 / 33.2 |

History (`notes/history/aircraft.md`): from 13 April 1943 about 75 long-range radar aircraft
patrolled the bay (Operation Derange), and patrols went on June to September 1943; boats
crossed submerged by day and surfaced at night in some reports
(`uboat-crew-and-patrols.md`). Stock has no air base nearer than 851 km (the coastal bases in Cornwall
are about 550 km away), and OAE's bases near the bay hold only two
aircraft each and its 150 min sessions with the 1500 km close-to-base term give nearly
nothing: in OAE the bay's air cover comes from its layers' own air groups.
