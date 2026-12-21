# Campaign: careers, flotilla and grids

## Careers (`career`, `flotilla`, `grid`, `radio`, `save`)

- `flotilla::FlotillaTable` reads `data/Cfg/Flotilla.cfg`: bases with their months,
  dated entries (start boat, renown, monthly grid pools, torpedo supply: `dockyard.md`,
  "Torpedo supply").
- **A new career's boat** is its dated entry's (`TypeSub<f><d>`, `VersionSub<f><d>`;
  `CareerData::new_career`), named by `Basic.cfg` `[SUBMARINE<n>] Name<v>`; nothing carries
  over from careers made before (GWX, *data*: 1945 entries give a VIIC, VIIC/41 or IXD2, 1939
  and 1940 ones a IIA, IID, VIIB or IXB; test `real_career_new_career_boat_by_entry`).
- **Flotilla periods ending early:** a flotilla is active in a month one of its bases
  covers (`office::active`). When a flotilla file's last period ends before the campaign
  date no flotilla is: the transfer page lists the current flotilla alone
  (`CareerData::transfer_targets` is empty), a request is refused (92), a disbanded
  flotilla has nowhere to send the captain and the career stays where it is; its orders take
  the nearest base (`Flotilla::base_at`) and the last entry's pools.
- **Naval Academy bonus** (*guess*; the
  profile must graduate): a new career of a profile with a stored result of at least one
  exam, whatever its grade (Not satisfactory included; training runs store nothing;
  `Certificate::sat_an_exam`, the certificate kept per profile in the settings file), starts
  once with `[PLAYER_RENOWN] AcademyBonus` (1000 in all three sets) on top of the flotilla
  entry's renown, one course or five alike (`opensh_ui::screens::academy::career_bonus`, added
  when NEW CAREER's Start makes the office). It is spendable balance only: it buys equipment
  and counts for the rank test at the career's start, but not for `renown_earned` (the
  decorations' score). Exam scoring: `game/front-end.md`, "Naval academy".
  `Flotilla::patrol_grid(t, patrol, seed, family)` draws every patrol's grid, with a seed, evenly among the
  placeable grids of the row of the boat's type family (0 Type II, 1 VII, 2 IX, 3 XXI: the index of
  `[SUBMARINE<n>]`) in the pool of the year block (the year counted from the flotilla's first year,
  `Flotilla::block_at`) and month: the five grids of the flotilla, month, year block and row
  (two new 1939 careers of the 1st Flotilla's Type IIA got AN47 and AN16: the row's first and last value);
  the nearest row below stands in when the row has no grid that can be placed. A new
  career from the menus takes the grid the orders page showed (the menus draw it,
  `CareerStart::draw_grid`). When the flotilla's pool has no grid that can be placed,
  `FlotillaTable::replacement_grid` gives one (the packs' rule: a missing grid is
  replaced by a random one by year and flotilla; *ours*, from the data: the pools of the
  flotillas of the same theatre of operations, `TO<n>`, in 1945 of the first flotilla's
  theatre, the North Atlantic; else any flotilla's; all three sets).
- `career::load_berths` reads the naval bases (`Type` 407) of the land layer
  `Campaign_LND.mis`; `CareerData::berth(base_name)` is the German one of the base's name.
  A career patrol starts there, in harbour, stopped, with the unit's heading (the
  first patrol starts at a quay in Wilhelmshaven); without one, at the base's departure
  point. The departure point stays where the patrol leaves and ends: the end of patrol is
  measured from it (stock Wilhelmshaven: the naval base lies about 8.6 km from it).
- `grid::GridSquare` turns a naval grid name (`AN47`, `CA5432`, and the mods' named seas)
  into a latitude/longitude box (`parse`), and a position into the square that holds it
  (`at`, `name_at`, 0..4 digits). No data file gives the squares' positions. The rows
  (`grid::BANDS`) are measured from the stock printed campaign map. AN is irregular
  (`grid::IRREGULAR`): its lines and labels follow the in-game navigation map
  (blocks not in reading order, 1.8125° cells in the north, 1.5° in the south, tenth
  places such as `AN09`); `cells_in` and `squares_in` list the cells and labels of a view
  for the map. A square is 8.1° of latitude tall. Its width is 8.1°, 10.8°, 13.5° or about 20.2°,
  growing to the north. The digits split a regular square 3×3 in reading order
  (`grid::part_cell`). Known gaps: the strip south of 52.8° N outside AN lies in no square.
  Rows north of 69° and the Black Sea squares are ours. About 2–4 %
  of the pool squares are coastal squares less than half at sea (test
  `real_campaign_grid_pool_sea`).
- `radio::RadioSchedule` holds the headquarters messages
  (`data/Campaigns/Campaign/messages_<lang>.txt`) by date, with a probability roll and
  repeats. Messages are received only while the boat can listen (surfaced or within 1 m of
  periscope depth) with her radio aerial up (`simulation/fittings.md`); every message held
  meanwhile is received together the moment she can, never one per step.
- `career::CareerRules` reads `Basic.cfg`: `[RENOWN]`, `[PLAYER_RENOWN]`, `[TIME]
  NbDaysInBase` (the stay in base, `base_days`), `[SUBMARINE<n>]` (with `DaysSpentInBase`,
  `new_boat_days`) and `[SUBMARINE_AMMO<n>]` (the torpedo load by year),
  and `[SUBMARINE_AMMOLIMITS1..4]` (`MaxAmmoPerSlot` for 105, 88, 37, 20 mm, layered over the base
  set's file; `max_ammo_per_slot(calibre)`, `shell_slots_for`). Read, not yet applied: default
  loads are not clamped.
- `career::PatrolTracker` runs the objectives: "Reach grid X", then "Patrol grid X for 24
  hours" (time inside the square), then the return to base. A new grid granted at sea
  starts both again for that grid (`requests-at-sea.md`, "A new patrol grid"). It also
  records the kills.
- **Kills** (`CareerRun::count_kills`, every check): a ship or boat that died is the
  player's kill only when the player's torpedo, shell (deck or anti-aircraft gun) or hull
  hit it before (`CareerRun::note_hits` reads every tick's events into
  `opensh_sim::credit::PlayerCredit`; saved with the run, `credit_hit`/`credit_weapon`).
  A ship sinking later from the player's damage (fire, flooding) counts; groundings, mines,
  collisions among other ships and other boats' torpedoes do not, own-side ships included.
  Shared kills: any hit of the player's credits the whole sinking *(ours: the data has no
  rule; `simulation/mission-script.md`, Credit)*. An own-side ship the player hit keeps the data's
  deduction (Renown accounting). The patrol report, the patrol log and the headquarters'
  replies list only these kills.
  It stays separate from the single missions' script (`simulation/mission-script.md`):
  its goals are grid squares and campaign time, not a mission file's zones and triggers, and
  the campaign has no mission script.
- Departure time: a patrol leaves at a seeded random hour:minute of the day, night
  included (`departure_minute(seed, patrol number)`, deterministic with the career seed); no
  fixed time and no other rule (03:00 departures in the
  dark are common). The first patrol's date is the entry month's first day.
