# Campaign: generated battles (multiplayer)

Module `generated` (`opensh-campaign`). The host of a multiplayer session may choose a
"Generated" battle instead of a mission file (`decisions/0025-multiplayer.md`). The module
turns the choices of the Mission Settings page into a complete mission text the sim's
loader reads, with one player seat per player.

## API

| Item | Meaning |
|------|---------|
| `generate(vfs, &BattleChoices, seats, boat_class) -> Result<GeneratedBattle, GeneratedError>` | Loads the campaign data and generates. |
| `generate_with(vfs, &Campaign, ...)` | The same with the campaign loaded by the caller. |
| `option_counts() -> OptionCounts` | How many values each choice has, for the menu. |
| `BattleChoices` | `year_month` (`YYYYMM`), `time_of_day`, `sea_state`, `precipitation`, `target_type`, `target_size`, `escort_size`, `escort_experience`, `air_cover`, `range` (list indexes from 0) and `seed`. |
| `GeneratedBattle` | `mis_text`, `title`, `date`, `time`, `convoy`, `target_units`, `escort_units`, `air_units`, `air_base` (name of the base the air cover comes from, if any), `seats`. |

The result is a pure function of the choices (seed included), the seat count, the boat
class and the data: every draw comes from one SplitMix64 stream (`opensh_core::rng`) in a
fixed order.

## The choices

The lists and their counts are the list boxes of the data's page "Page Net Mission
Settings" (`data/Menu/menu_1024_768.ini`); the words come from `data/Menu/en_menu.txt`
(ids 3200-3249: "The mission will be generated within 6 months starting with the date
below").

| Choice | Values (data) | What the generator makes of it |
|--------|---------------|--------------------------------|
| Starting year, month | 6 years from 1939, 12 months | A month of the six from the chosen one (seeded), a day 1-28. |
| Time of day | 4: 5am-9am, 9am-6pm, 6pm-10pm, 10pm-9am (the data's last label; the window wraps midnight) | A seeded hour inside the window, a seeded minute. |
| Sea | 3: calm, moderate, heavy | Wind speed 2 / 7 / 13 m/s (*our choice*, inside the data's 0..15); clouds at least the sea's level. |
| Precipitation | 3: none, rain, heavy rain | `Precip` 0 / 1 / 2; rain makes the sky overcast (`Clouds` 2). Fog 0; every weather variation off, so the host's choice holds. |
| Target type | 3: convoy, task force, random | Random is one of the two, by the seed. |
| Target size | 4 | Merchants 4 / 8 / 14 / 22 in a convoy, heavy ships 2 / 4 / 6 / 9 in a task force (*our choice*). |
| Escort size | 5, the first none | Escorts 0 / 2 / 4 / 7 / 10 (*our choice*). |
| Escort experience | 3: low, average, high | `CrewRating` 1 / 3 / 4 on the data's 0..4 scale, for escorts and aircraft (*our choice*; 3 is the loader's default). |
| Air cover | 2 | None, or a flight of 1 / 2 / 2 / 3 aircraft by the target size (*our choice*). |
| Range to the enemy | 3: close, medium, long | The seats' centre 8 / 15 / 25 km from the target's centre (*our choice*; the data's multiplayer missions start 10 to 16 km apart). |

## Place and units

* **Sides.** Read from `DefSide.cfg` at the battle's date; before the war every country is
  neutral there, so the sides are read at the first month start after the date on which a
  country is Allied (`compose::side_date`), and the seats' `Side` the same way.
* **Place.** From the campaign's random-group templates (`Campaign::random_groups`): the sea
  groups whose non-escort units are of the wanted kind (merchants, type 101..=104; heavy
  ships, type 6..=11, `notes/content/units/unit-folders.md`) of a country that is Allied at
  the date (`DefSide.cfg`), preferring those whose window holds the date. One is drawn;
  a leg of its route at least 40 km long is drawn (else the longest); the target starts in
  the first third of that leg heading for the leg's end and keeps the template's route
  after it. Without any template the generator uses two North Atlantic legs (*our
  choice*).
* **Target ships.** Each ship is a copy of an entry of the template's mix (type, country,
  crew rating, cargo keys; entries of `No` copies count that many times), its class drawn
  from the roster's classes of that country and type available at the date
  (`RosterClass::available`), else of any other Allied country; the name is a hull in
  service at the date, else `<display name>#<n>`. Layout: `spawn::formation` with the
  template's columns and spacing, the screen of escorts outside. The command unit carries
  the route, the others keep station. Escorts come from the template's escort entries,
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
* **Seats.** `[Unit 1]`..`[Unit n]`, `Commander=1`, the given class, `Side` from the roster
  (stock: 2), 2.5 km apart in a line abreast across the target's course, ahead of the
  target at the range, heading for it at 5 knots (the data's seats), depth `Height=-12`,
  one first waypoint 3 km towards the target.

## Tests

Unit tests (`generated::tests`, `generated::compose::tests`): option counts, range checks,
determinism, seats' layout, a synthetic campaign that parses and shows the seats, the
target group and the air group. Real-data test `real_generated_battles_load_with_seats_and_target`
(`tests/it/real_generated.rs`, `#[ignore]`): twelve choice combinations over 1, 4 and 8
seats on every configured set, parsed and built with the sim's loader (no missing class,
every unit spawned; a battle with an air base has exactly one, Allied, registered in
`air.bases`, its aircraft on its side and starting on the line to it). Of the 18 battles with
air cover per set (1, 4 and 8 seats), 12 (stock), 3 (OAE) and 3 (GWX) have a base in reach.
`real_generated_slow_air_cover_attacks_and_returns_to_its_base` runs one battle per set in the sim:
the aircraft search at the target, attack a surfaced seat (first attack after 2 to 7 minutes;
none against a seat at periscope depth) and fly home on fuel (1 to 11 hours later) and land at
the base, none lost.
