# Campaign: air patrols

## Air patrols

Module `air` (`AirCover`, `AirPatrols`). The campaign's aircraft come from its air bases through
the air sessions that `data/Cfg/AirStrike.cfg` describes; the
layers' own air groups (RND/SCR category 1, mods only) are streamed like sea groups.

| Part | Rule |
|------|------|
| Air bases | Every layer unit of `Type` 406 (`LargeAirBaseGB` ...; land layer), with its `CrewRating` as the base rating (Poor..Elite) and its entry/exit window (*data*). Side on the date from `DefSide.cfg`. |
| Squadrons | The base class's unit cfg `[AirGroup N]` lists (`StartDate`..`EndDate`, `Squadron<k>Class`, `Squadron<k>No`; *data*). The aircraft classes give the radius of action, the cruise speed and the cfg loadouts (`[Loadout N] Name`, `Type`; `AirCover::loadouts`). Every class a squadron names may fly a strike, fighters and bombers too. |
| Targets | The player's boat and every live ship and submarine within 10 km of her (`TARGET_RADIUS_M`, 3D), of either side, that stands alone or leads its group, with its side, kind and group size (`AirTarget`; *reference*). Not aircraft, torpedoes, land sites or props that are no contacts. The game builds the list each update (`opensh::campaign::world::air_targets`: a convoy's guide stands for it, its size the live members; a group whose guide is gone is led by its first live member, *ours*) and sets it in `AirPatrols::nearby`. |
| Sessions | Every `Logic Steps Between Air Sessions` (*data*: stock 10, OAE 100, GWX 20) × 91 s (`LOGIC_STEP_SECONDS`, *reference*; the file's header comment says 90 s, no key carries it) of running session clock: stock 15 min 10 s, OAE 151 min 40 s, GWX 30 min 20 s. The clock stands still in bad weather ("Weather"). A saved last session ahead of the clock (a save made under a shorter interval) restarts the count at the first update. One session is a pure function (`AirCover::air_session`) of the bases, the targets, the strike probabilities and the light, with seeded draws (*reference*, below). |
| Probability | `Default Air Strike Probability` (stock 10 %) plus increases on radio messages (`radio_message_sent`), on detection (`player_detected`) and for the player's side on contact reports (`contact_report_sent`), falling back by `Atenuation Factor` per session to the default (*data*). The game calls them (`WorldRun`): every message the player sends (status, weather and grid requests sent surfaced, contact reports), each contact report, and each time an enemy comes to hold the boat (`campaign/living-world.md`, "Radio and the air sessions"). A target of the player's side takes the probability against his side (the radio and detection raises), one of the other side his side's own (the contact-report raise), any other the default (`SessionInput::percent_against`; *reference*). The percentage enters the chance as it is written (10, not 0.1). |
| Weather | In every set the session clock stands still while the weather level at the boat (the mission's `Fog` item, 0..3, 3 the rain level; `AirPatrols::fog_level`, which the game sets before each update) is 2 or worse (`AIR_WEATHER_GATE`, `AirPatrols::weather_paused`; *reference*): the span since the last update does not count towards the next session when the level set before this update is 2 or worse, the increases do not fall back and a radio fix does not run down; when the weather clears the countdown goes on from where it stood, so the sessions come later by the time it stood still (`AirPatrols::paused_minutes`, saved with `last_update`; older saves load with no stop). The layers' own air groups still fly. The profile's `[CAMPAIGN WORLD] GroundingFogLevel` (`AirPatrols::grounding_fog_level`; GWX 2, stock and OAE empty) still keeps the sessions from launching from its level on; at 2 or more the stopped clock already covers it, so only a lower level changes anything. |
| Appearing | The strike is made at its session (`AirLaunch::at`). The aircraft leave no base: they appear 41 km from the target (where it stood at the session, `AirLaunch::target_at`; launches saved without it: from the search point) on the line towards their base (`ARRIVAL_DISTANCE_M`; at the base if the base is nearer), fly in at 80 % of their class's cruise speed (`ARRIVAL_SPEED_SHARE`; `AirLaunch::cruise_ms`) at 100 m (`ARRIVAL_HEIGHT_M`), attack and fly back out to that point, where they are removed: no take-off and no landing (*reference* throughout). They are to leave at 1,500 m (`LEAVE_HEIGHT_M`, *reference*); the sim's flight home uses it (`set_leave_height` on each launched plane). The base unit handed to the mission group stands at that point, so the sim's own flight home ends there (a carrier's aircraft keeps the carrier as its home). Launches waiting for their time (only with the take-off delay, "Options") are held in `AirPatrols::pending` and saved with the patrol. |
| Raid size | `air::large_target::raid_size` (*reference*): if a naval base (`Type` 407 of the land layer, `AirCover::naval_bases`) of the target's side lies within 50 km of the player's boat (`NAVAL_RAID_RADIUS_M`, `AirCover::naval_base_near`), 8–12 aircraft of the chosen type (`NAVAL_RAID_SIZE`; the squadron's size is no bound). Otherwise n = clamp(group / 2, 4, 12) in whole numbers (`RAID_GROUP_TERM`), most = floor(n × ceil(3 (r − d) / r + 1) × base rating modifier) (`Raid::most`), and the raid is max(1, floor(u × most)) for a draw u, at most the squadron's aircraft. At night the size is multiplied by `Night Modifier` and truncated again, never under one (*ours*: the floor of one). `AirLaunch::count`, saved (older saves one). The extra aircraft are the launch group's wingmen, 300 m abreast to starboard (`WINGMAN_SPACING_M`, *ours*), flying the leader's route. |
| Loadout | By the target's kind (`AirCover::loadout_for`; *reference*): a submarine the anti-submarine kind (`[Loadout N] Type` 5, `LOADOUT_ANTI_SUBMARINE`: every depth-charge loadout of the three sets and nothing else, *data*), a ship of `UnitType` 6..11 (light cruiser to battleship, `HEAVY_TARGET_TYPES`) the heavy kind (`Type` 3, the 500 kg loads, `LOADOUT_HEAVY`), anything else the general kind (`Type` 2, the lighter loads, `LOADOUT_GENERAL`; the two kinds' codes *ours*: our reading of the names); the class's first loadout of that kind, else its first general one, else none (the sim's own default, `simulation/aircraft.md`). `AirLaunch::loadout`, saved, handed to the mission group's `Loadout`. |
| Launch | `AirLaunch::to_mis_group()` gives a `MisGroup`: the aircraft at its appearing point ("Appearing") at 100 m heading for a search point drawn evenly in the 10 km around the target (*data*: the file's 10 km; one waypoint at 80 % cruise; then the sim's search, attack, and the flight home on fuel) and the base itself (`Type` 406: not spawned; the sim adds it to `air.bases` once, the aircraft's home), placed at the appearing point. Strikes at a target other than the boat carry its key in their names (`AirLaunch::target`). |

### One session

`AirCover::air_session(&SessionInput, draw)` (*reference* throughout; r = the aircraft's
radius of action, d = the 3D distance from the base to the target):

1. **Bases.** The land bases in place and the carriers at sea whose distance from the
   player's boat is under `Maximum Aircraft Range`. Each side's share is its count of these
   over all of them (`AirCover::side_shares`).
2. **Pairs.** Every base of a war side against every target of the other side; neutrals
   never take part, nobody strikes his own side.
3. **Squadrons.** Those of the base's list on the date whose aircraft reach the target
   (r ≥ d, d within `Maximum Aircraft Range`). At night only classes whose roster class's
   `AppearanceDate` year is not later than the session's (`AirCover::flies_at_night`; a class
   the roster lacks flies).
4. **Score** (`AirCover::pair_score`): sum A = Σ aircraft × base rating modifier ×
   (10 km / r)², sum B = Σ (1 + (r − d) / r) over those squadrons; chance = A × B × the strike
   probability × the side's share, × `Night Modifier` at night.
5. **Draw.** One uniform draw against the chance; on success a squadron drawn evenly among
   those that qualified, the raid size ("Raid size"), the loadout ("Loadout") and the search
   point.

Night is the light at the boat under 0.21 (`NIGHT_LIGHT`), the sky's own sunlight the
enemy's night rules read (`opensh_sim::sensors::daylight::night_light`; the game sets
`AirPatrols::light` before each update). It holds for the sessions of the last session
interval before the update; older sessions of a long jump in time, and every session
without it, are night with the sun more than 6° under the horizon at the boat (`is_night`,
*ours*). The draws are hashes of the patrol's seed, the session, the base and the target
(`Purpose::AirSession`), so a session's outcome does not depend on the order of the units
or of the calls. A worked case (unit test
`a_pair_scores_by_squadron_sizes_ranges_and_the_side_share_by_day_and_night`): 8 aircraft of
2000 km radius at a competent base (0.5), the boat 1000 km away, 10 %, one base in range:
A = 8 × 0.5 × (10 / 2000)² = 1e-4, B = 1.5, chance 1.5e-3 a session (stock: about 0.14 strikes a day);
at night half that.

### Options

`AirPatrols::options` (`AirSessionOptions`): OpenSH's opt-in switches beside the rules
above, all off by default; not saved; the embedding game sets them before each update from
the fidelity setting (`opensh::campaign::world::air_options`: `weather`, `takeoff_delay` and
`direction_finding` follow the extras `campaign_air_weather`, `campaign_air_takeoff_delay`
and `campaign_air_direction_finding`, on in OpenSH+, `simulation/fidelity.md`;
`report_strikes` has no switch and stays off):

| Option | Rule |
|--------|------|
| `weather` | The weather at the boat (`AirPatrols::weather`, `AirWeather`; the game sets it before each update from the weather where the boat is, `opensh::campaign::world::air_weather`; not saved) multiplies every chance (`AirWeather::factor`, *ours*: no set's data ties the sessions to wind, rain or cloud): the wind's term 1 up to 10 m/s and 0 from 18 m/s (`AIR_WIND`; the data's weather reaches 15 m/s, a third of the chance), the rain's 1 − 0.5 × intensity (`AIR_RAIN_LOSS`), the deck's 1 under broken cloud, 0.85 overcast, 0.5 under the low storm deck (`AIR_DECK`, linear between), all three multiplied. A full storm at the boat leaves about 9 % of the chance; the clock's stop from weather level 2 ("Weather") and the profile's fog level hold on top. Test `the_weather_term_is_an_option`. |
| `takeoff_delay` | The aircraft appear 15–45 minutes after their session (`TAKEOFF_DELAY_MIN`, drawn; *ours*, fitted to arrivals about 20–60 minutes after a trigger plus the flight time). Test `the_take_off_delay_is_an_option`. |
| `direction_finding` | A message the player sends (`radio_message_sent_at(&cover, side, at)`, from where the boat is) also fixes its source (`AirPatrols::radio_fix`, kept whatever the option): the sessions strike at the boat there instead of where she is for `ceil(radio increase / Atenuation Factor)` sessions (*data*: stock 30 / 10 and GWX 25 / 10 three sessions, 45 min / 90 min; OAE 20 / 10 two, 5 h), then at the boat again; the enemy detecting the boat ends the fix at once (*our reading*: the fix lasts as long as the raise the message brought). The search point lies in the 10 km around the fix, so a boat that has moved on is searched for where she was. Saved (`radio_fix`, `radio_fix_sessions`; older saves load without). Test `direction_finding_is_an_option`. |
| `report_strikes` | While a contact report's raise lasts, the ships it reported (`contact_report_sent(&cover, side, at, ships)`, `AirPatrols::friendly_target`, saved) are one more target of the other side, however far from the boat, the report's ship count its group size; their strikes carry the class's anti-ship loadout (`AirType::anti_ship_loadout`, the loadout with the most bombs; *our choice*). Test `strikes_at_reported_ships_far_from_the_boat_are_an_option`. |

### Reactive air cover

With OpenSH's own extra `reactive_air_cover` (off in Faithful, on in OpenSH+,
`simulation/fidelity.md`) a sighting of the boat makes her area draw more air sessions for
some days. The game sets `AirPatrols::reactive` (`SightingBoost`) before each update from the
fidelity setting and the tunables `air.sighting_boost` (1.5, *guess*) and
`air.sighting_decay_days` (3, *guess*; `opensh::campaign::world::air_sighting_boost`,
`simulation/tuning.md`); without the extra it is `None` and nothing below happens.

- **A sighting.** While an enemy has the boat detected (`opensh_sim::attention::player_detected`,
  the same detection that raises the strike probability), each update notes the time in her
  area (`AirPatrols::sighted`): the naval grid square of two digits (`SIGHTING_AREA_DIGITS`,
  0.9° of latitude, about 100 km, tall; *ours*). A later sighting there starts the rise
  again; rises never add up.
- **The rise.** A session with the boat in an area seen before multiplies its chance by
  `1 + (boost − 1) × (1 − age / decay)` (`SightingBoost::at`, `AirPatrols::sighting_factor`):
  1.5 at the sighting, 1.25 a day and a half on, 1 from three days on; 1 before the sighting
  and in every other area. It multiplies `SessionInput::scale` beside the weather term, so
  only the chance moves: the bases, their ranges, squadrons and raid sizes stay the data's,
  and no aircraft is added that the data lacks. With the same draws a larger chance only
  adds launches.
- **Saved.** `AirPatrols::sightings` (area → latest sighting) is saved with the air patrols
  when it holds any (a patrol without the extra saves as before); sightings whose rise has
  run out go at the next update.

Tests `a_sighting_boost_decays_over_its_days`,
`a_sighting_raises_the_chance_in_its_area_only_with_the_extra`,
`the_sessions_after_a_sighting_launch_more_and_the_rise_runs_out`; real-data
`real_world_reactive_air_cover` (Biscay, June 1943, every set: unsighted as without the
extra, at least as many launches after a sighting).

### Carriers

Carriers in the tactical bubble are air bases (*data*: the ships of `UnitType` 8, escort
carrier, and 9, carrier, whose cfg has `[AirGroup N]` lists, read from `data/Sea` into
`AirCover::carriers`; stock: the Bogue and Casablanca escort carriers and Illustrious; the
packs more, with a CAM ship each, below). `AirPatrols::update_with_carriers(&cover, t, boat,
player_side, &carriers)` takes the carriers afloat (`CarrierAtSea`: the sim's unit, class,
side, present place; crew rating the default medium, *our choice*) as more bases in every
session: the same score and launch from where she is now, keys from `CARRIER_KEY` up; they
count among the bases of the side shares. Their launches carry `AirLaunch::carrier`; `to_mis_group` then leaves
out the land base unit, and the game makes the carrier the aircraft's home
(`opensh_sim::air::AirState::set_carrier`: the base follows her while she is afloat and the
aircraft lands on her within the landing radius, `simulation/aircraft.md`). Test
`a_carrier_at_sea_launches_and_is_the_aircraft_home` (unit) and the sim's
`a_carriers_aircraft_follows_her_and_lands_on_her`.

**CAM ships.** A ship class whose every dated `[AirGroup N]` list holds one aircraft in all
(`AirCover::is_cam_ship`, `is_cam`, `CAM_AIRCRAFT`; *ours*: no carrier carries one) is a
catapult merchant, whatever its `UnitType` (the packs type theirs as escort carriers, 8, so
it launches at all), and joins `AirCover::carriers`: OAE and GWX have one such class each
(a flying boat and a fighter), stock none. It is scored and launches like a carrier; with
the profile's `[CAMPAIGN WORLD] CamOneFlight` (GWX; `WorldRules::cam_one_flight`,
`AirPatrols::cam_one_flight`, set when the patrol starts) only once per mission
(*reference*), otherwise (stock, OAE) it is a carrier like any other, launching and
recovering as long as she is afloat. Under the rule its first launch is one aircraft (`AirLaunch::count` 1)
with no carrier, so the aircraft does not land on her: as for a land base, its home is the
point it appeared at (her place at the launch), where its flight ends (*ours*). The ship is
then spent (`AirPatrols::cam_spent`, the simulation's unit numbers, saved with the air
state, *ours*; older saves load with none): her other launches of that session are dropped
and she is no base
in later sessions. A CAM ship streamed out of the bubble and back in is a new unit and may
launch again. Tests `air::cam_tests` (unit) and `real_set_rules_cam_ships` (data, `opensh`).

API for the game:
1. `AirCover::load(&vfs, &campaign)` once (bases, squadrons, types, loadouts, settings).
2. `AirPatrols::new(seed)`; every few game minutes set `nearby` (`air_targets`), `light`,
   `fog_level` (the weather level, which can stop the session clock), `weather` and
   `options`, then `update_with_carriers(&cover, t, boat_position,
   player_side, &carriers)` returns the `AirLaunch`es of the sessions since the last call
   (deterministic for the seed); `update_targets` takes an explicit target list instead.
3. For each launch `opensh_sim::mission::spawn_group(state, vfs, catalog,
   &launch.to_mis_group(), launch.at.date_code())`. The aircraft returns to its appearing
   point and is removed there by the sim; the game removes aircraft that fly beyond its
   streaming radius with `remove_units` like sea groups.
4. Call `radio_message_sent_at` (with the boat's position), `player_detected`,
   `contact_report_sent` on those events, and set `grounding_fog_level` from the profile
   once.

Unit tests: `opensh-campaign` `air::tests` (the worked pair scores by day and night, the
side shares, both sides near the boat, night classes, the draws of squadron, size, loadout
and search point, the naval-base rule, no targets, the weather stop of the clock and its
resumption, a save from a shorter session interval, the appearing point, speed and height, each option) and `air::large_target`
(the raid size by hand), and `opensh` `campaign::world`
(`air_targets_are_the_lone_units_and_group_leaders_near_the_boat`).

Data (`tests/it/real_campaign.rs`, `real_campaign_air_biscay_1943`, a boat at 46 N 8 W on
1943-06-01):

| | stock | OAE | GWX |
|-|-:|-:|-:|
| Air bases (alive on the date / Allied) | 31 (28 / 21) | 117 (83 / 57) | 190 (126 / 95) |
| Aircraft types named by squadrons | 12 | 28 | 59 |
| Sessions | every 15 min 10 s, 10 %, night × 0.5 | every 151 min 40 s, 30 %, night × 0.3 | every 30 min 20 s, 35 %, night × 0.2 |

The launches per day by place and year (`real_campaign_air_by_place_and_year`) and the
first strike flown in the sim are to be measured again with this rule.

History: from 13 April 1943 about 75 long-range radar aircraft
patrolled the bay (Operation Derange), and patrols went on June to September 1943; boats
crossed submerged by day and surfaced at night in some reports.
