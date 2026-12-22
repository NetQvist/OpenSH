# Campaign: generated battles (multiplayer)

Module `generated` (`opensh-campaign`). The host of a multiplayer session may choose a
"Generated" battle instead of a mission file. The module
turns the choices of the Mission Settings page into a complete mission text the sim's
loader reads, with one player seat per player.

Two compositions build the battle (`Composition`):

* **The search** (the default): the target group is found in the campaign's layers within
  186 days of the chosen start, the battle's spot on its route over deep water, the seats a
  few kilometres ahead of it (`generated::search`, "The search" below).
* **The preset**, OpenSH's own extra `generated_mission_preset` (off in Faithful, on in
  OpenSH+; `../simulation/fidelity.md`): a template's leg drawn in the six months, the seats in
  a line abreast at the chosen range (`generated::preset`, "The preset" below); the
  pieces both use are in `generated::compose`.

The battle builder (`opensh::net_game::battle`) takes the composition from the session's game
rules (`Composition::of`), which the lobby agrees with every player, so all machines build the
same battle.

## API

| Item | Meaning |
|------|---------|
| `generate(vfs, &BattleChoices, seats, boat_class) -> Result<GeneratedBattle, GeneratedError>` | Loads the campaign data and generates by the search. |
| `generate_with(vfs, &Campaign, ...)` | The same with the campaign loaded by the caller. |
| `generate_by(vfs, &Campaign, Composition, ...)` | The same by the given composition. |
| `Composition` | `Search` (the default) or `Preset`; `Composition::of(&Fidelity)` is `Preset` when the extra `generated_mission_preset` is on. |
| `option_counts() -> OptionCounts` | How many values each choice has, for the menu. |
| `BattleChoices` | `year_month` (`YYYYMM`), `time_of_day`, `sea_state`, `precipitation`, `target_type`, `target_size`, `escort_size`, `escort_experience`, `air_cover`, `range` (list indexes from 0) and `seed`. |
| `GeneratedBattle` | `mis_text`, `title`, `date`, `time`, `convoy`, `target_units`, `escort_units`, `air_units`, `air_base` (name of the base the air cover comes from, if any), `seats`. |

The result is a pure function of the choices (seed included), the composition, the seat
count, the boat class and the data: every draw comes from one SplitMix64 stream
(`opensh_core::rng`) in a fixed order.

## The choices

The lists and their counts are the list boxes of the data's page "Page Net Mission
Settings" (`data/Menu/menu_1024_768.ini`); the words come from `data/Menu/en_menu.txt`
(ids 3200-3249: "The mission will be generated within 6 months starting with the date
below").

| Choice | Values (data) | The search | The preset |
|--------|---------------|------------|------------|
| Starting year, month | 6 years from 1939, 12 months | The search's first day: the 1st of the month. | A month of the six from the chosen one (seeded), a day 1-28. |
| Time of day | 4: 5am-9am, 9am-6pm, 6pm-10pm, 10pm-9am (the data's last label; the window wraps midnight) | A seeded local hour inside the window, a seeded minute (below). | The same. |
| Sea | 3: calm, moderate, heavy | Wind speed 2 / 7 / 13 m/s (*our choice*, inside the data's 0..15); clouds at least the sea's level. | The same. |
| Precipitation | 3: none, rain, heavy rain | `Precip` 0 / 1 / 2; rain makes the sky overcast (`Clouds` 2). Fog 0; every weather variation off, so the host's choice holds. | The same. |
| Target type | 3: convoy, task force, random | Random is one of the two, by the seed. | The same. |
| Target size | 4 | Merchants in the bands 4 / 8 / 14 / 22 in a convoy, heavy ships 2 / 4 / 6 / 9 in a task force (*guess*, `search::CONVOY_SHIPS`, `TASK_FORCE_SHIPS`). | 4 / 8 / 14 / 22 and 2 / 4 / 6 / 9 (*our choice*). |
| Escort size | 5, the first none | Escorts in the bands 0 / 2 / 4 / 7 / 10 (*guess*, `ESCORT_SHIPS`). | 0 / 2 / 4 / 7 / 10 (*our choice*). |
| Escort experience | 3: low, average, high | `CrewRating` 1 / 3 / 4 on the data's 0..4 scale, for escorts and aircraft (*guess*, `CREW_RATINGS`). | 1 / 3 / 4 (*our choice*; 3 is the loader's default). |
| Air cover | 2 | None, or a flight in the bands 1 / 2 / 2 / 3 aircraft by the target size (*guess*, `AIRCRAFT`); the search asks for a spot in an air base's reach. | None, or 1 / 2 / 2 / 3 aircraft (*our choice*). |
| Range to the enemy | 3: close, medium, long | The seats' third of the 2-6 km band: 2-3.3, 3.3-4.7, 4.7-6 km (*ours*). | The seats' centre 8 / 15 / 25 km from the target's centre (*our choice*; the data's multiplayer missions start 10 to 16 km apart). |

A band is a least and a most count, the count drawn inside it; every band is one count today
(*guess*, until the bands are measured).

## The search

* **Groups.** The sea groups of the campaign's random layer (`Campaign::random_groups`) and the
  groups of its scripted layer (`Campaign::scripted_groups`; not stand-alone units, not docked
  groups) whose route (start and waypoints) is at least 100 km long. A scripted group's route
  and service window are its command unit's; its escorts are its units of the types patrol
  craft to minesweeper (0-5), its formation 3 columns 500 m apart (*ours*: a scripted group
  has no `ColumnsNo` or `Spacing`).
* **The 186 days** (*reference*). From the 1st of the chosen month, each day of the 186
  whose noon lies in a group's service window (`GameEntryDate` to `GameExitDate`) offers that
  group if it is of the chosen kind: a non-escort unit of the kind's types (merchants, type
  101..=104; heavy ships, type 6..=11) of a country that is Allied at the day
  (`DefSide.cfg`). Before the war, when no country is Allied, the sides are read at the
  first month start on which one is (`compose::side_date`). When no group of the kind is in
  service in the 186 days, every group of the kind serves on each of them (*ours*).
* **The spot.** A day is drawn among those with a group, a group among that day's, and a
  spot along its route at least 100 km before the route's end (*reference*;
  `search::spot_allowed`). The group starts there, heading for the end of the leg the spot
  is on, and keeps the rest of its route.
* **Deep water.** No ground above −20 m in a 20 km square centred on the spot (*reference*;
  `floor::deep_around`), sampled every kilometre (*ours*: 21 × 21 samples) on the data's
  terrain (`data/Terrain`) by the rule the drawn terrain and the sim's sea floor use
  (`opensh_world::tiles::height_at`: the relief, and under the sea mask the floor with the
  fill where the data has no bathymetry). A set without terrain counts every place as deep.
* **Air cover.** With air cover chosen, the spot must lie in reach of an Allied air base
  (`compose::has_home`, the rule of "Air cover" below); with none chosen, any spot serves
  (A?: none chosen does not ask for a spot out of every base's reach).
* **Draws.** Up to 64 draws of a day, a group and a spot (*ours*). The first that passes is
  the battle; with air cover chosen and no spot in a base's reach, the first deep-water spot
  found serves and the flight is the roster's (below). With no deep-water spot at all (or no
  group of the kind in the layers) the battle takes the preset's North Atlantic legs on the
  1st of the chosen month.
* **Date and time.** The battle's date is the drawn day. The hour is drawn in the chosen
  window as the local time at the seats: a mission file's clock is the local clock of its
  first seat's nautical time zone, one hour per 15 degrees of longitude, rounded
  (`opensh_sim::mission::clock_zone_hours`; the HUD clock's rule, `../game/hud.md`), so at
  30 degrees west a 9am-6pm battle starts between 11:00 and 20:00 UTC.
* **Seats.** `[Unit 1]`..`[Unit n]`, each at a drawn distance in the range choice's third of
  2-6 km from the target's centre (*reference*: 2 to 6 km) on a drawn bearing within 45
  degrees of the group's course (*reference*), at least 500 m from the seats before it and
  from every ship of the target group (the near band lies among the formation's leading
  ships and its escort screen) when 32 draws allow (*ours*); heading for the target's centre at 5 knots (*data*: the multiplayer
  missions' seats), depth `Height=-12` (*data*), one first waypoint 3 km towards the target
  (*ours*). `Commander=1`, the given class, `Side` from the roster (stock: 2).

## The preset

The extra `generated_mission_preset` (`Composition::Preset`) builds the battle as follows; its
output for given choices, seat count, boat class and data does not change.

* **Date.** A month of the six from the chosen one (seeded), a day 1-28; the time as above.
* **Place.** From the campaign's random-group templates (`Campaign::random_groups`): the sea
  groups whose non-escort units are of the wanted kind of a country that is Allied at the
  date (`DefSide.cfg`), preferring those whose window holds the date. One is drawn;
  a leg of its route at least 40 km long is drawn (else the longest, `MIN_LEG_M`); the target
  starts in the first third of that leg heading for the leg's end and keeps the template's
  route after it. Without any template the generator uses two North Atlantic legs
  (`FALLBACK_LEGS`, *our choice*). No depth check.
* **Seats.** 2.5 km apart (`SEAT_SPACING_M`) in a line abreast across the target's course,
  ahead of the target at the range, heading for it at 5 knots, depth `Height=-12`, one first
  waypoint 3 km along the target's reversed course.

## Units (both compositions)

* **Sides.** Read from `DefSide.cfg` at the battle's date; before the war every country is
  neutral there, so the sides are read at the first month start after the date on which a
  country is Allied (`compose::side_date`, at most 96 months ahead), and the seats' `Side` the
  same way. Such a battle's units are written without a country (`Origin`): a unit
  with one takes its country's side of the day when the mission loads
  (`simulation/missions.md`, "Sides") and would be at peace.
* **Target ships.** Each ship is a copy of an entry of the group's mix (type, country,
  crew rating, cargo keys; entries of `No` copies count that many times), its class drawn
  from the roster's classes of that country and type available at the date
  (`RosterClass::available`: in service from its entry date to its exit date, both days
  included, escorts too), else of any other Allied country; the name is a hull in
  service at the date, else `<display name>#<n>`. Layout: `spawn::formation` with the
  group's columns and spacing, the screen of escorts outside. The command unit carries
  the route, the others keep station. Escorts come from the group's escort entries,
  else the types corvette to destroyer (*our choice*).
* **Air cover.** A flight of aircraft that leave the sea battle's air base and fly to the target.
  The base is the nearest Allied air base of the campaign layers alive on the date
  (`AirCover::load`, the units of `Type` 406 that the campaign's air patrols use, side from
  `DefSide.cfg`) whose squadron lists on the date (the base class's `[AirGroup N]`) hold an
  anti-submarine aircraft of a patrol, bomber or torpedo-bomber type (in that order) with a
  `MaxRadius` of at least twice the base's distance from the target (`BASE_REACH_SHARE`,
  *our choice*: the sim counts the way out against the fuel and sends the aircraft home with a
  reserve, so a base at the full radius would turn it back on arrival). The aircraft class is
  drawn among that type's squadrons; the flight is at most the squadron's size. The base is
  written as a `Type=406` unit after the seats (`[Unit n+1]`, no commander: the data's one
  multiplayer mission with an air base does the same) and the sim registers it as the
  aircraft's home (they fly home on fuel, stores or damage and land there). The aircraft start
  30 km from the target on the line to the base (`AIR_START_M`, *our choice*; at the base if
  it is nearer) at `PATROL_HEIGHT`, one waypoint at the target, then the sim's expanding-square
  search; wingmen 300 m abreast. The air group's `DeleteOnLastWaypoint` is false (ships'
  true): the aircraft stay on after the target. With no base in reach (a convoy far out in the
  Atlantic: the data's own stock missions have aircraft with no base, and only one mission of
  the data, a GWX multiplayer one, has an air base) the flight is of the first of those types
  the roster has for an Allied country, on a seeded bearing, and the sim gives it a home half
  its radius of action behind its start.

## Tests

Unit tests (`generated::tests`, `generated::compose::tests`, `generated::preset::tests`): option counts, range checks,
determinism of both compositions, the extra choosing the preset, the preset's output of 108
synthetic battles byte for byte (a checksum), the search's 186 days (a group in service from
day 100 found, one from day 200 not), the spot's 100 km before the route's end (120 km
allowed, 80 km not; a 90 km route no group), the shallow square centred (a shoal 9 km
north-west or south-east refuses the spot, 15 km north-west does not; the search keeps off a
shallow bank), the seats' bounds (2-6 km by the range's third, within 45 degrees, 500 m
apart and from a ship of the group, heading for the target), the local time window at 30 degrees west, the air cover's
reach in the search, scripted groups searched and offered beside the random ones
(`compose::scripted_convoys_are_offered_beside_the_random_ones`: over 64 seeds the search
finds both a random and a scripted group's area), an escort class eligible on the first and
the last day of its service (`compose::an_escort_class_in_service_on_the_battles_date_is_eligible_that_day`:
a class entering and one leaving service on the battle's date are picked, one gone the day
before and one entering the day after never), the air cover pieces and the preset's line of
seats. Real-data test `real_generated_battles_load_with_seats_and_target`
(`tests/it/real_generated.rs`, `#[ignore]`): twelve choice combinations over 1, 4 and 8
seats on every configured set by the search, and the same by the preset, parsed and built with
the sim's loader (no missing class, every unit spawned; a battle with an air base has exactly
one, Allied, registered in `air.bases`, its aircraft on its side and starting on the line to
it); the search's battles lie within the 186 days, the group with at least 100 km of route
ahead, the seats 2 to 6 km from the target within 45 degrees of its course.
`real_generated_slow_air_cover_attacks_and_returns_to_its_base` runs one battle per set in the
sim: the aircraft search at the target, attack a surfaced seat (none against a seat at
periscope depth) and fly home on fuel and land at the base.
