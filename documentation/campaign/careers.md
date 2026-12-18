# Campaign: careers

## Careers (`career`, `flotilla`, `grid`, `radio`, `save`)

- `flotilla::FlotillaTable` reads `data/Cfg/Flotilla.cfg`: bases with their months,
  dated entries (start boat, renown, monthly grid pools, torpedo supply).
- **Naval Academy bonus** (twoteam/behaviour_spec_two_team.md 4.17 (A?; the manual says the
  profile must graduate)): a new career of a profile with a stored result of at least one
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
  (twoteam/behaviour_spec_two_team.md 4.13 (A); two new 1939 careers of the 1st Flotilla's Type IIA got AN47, in screenshots of the
  original, and AN16, observed in the original stock game: the row's first and last value; `notes/observed/career/career.md`);
  the nearest row below stands in when the row has no grid that can be placed. A new
  career from the menus takes the grid the orders page showed (the menus draw it,
  `CareerStart::draw_grid`). When the flotilla's pool has no grid that can be placed,
  `FlotillaTable::replacement_grid` gives one (the packs' rule: a missing grid is
  replaced by a random one by year and flotilla; *ours*, from the data: the pools of the
  flotillas of the same theatre of operations, `TO<n>`, in 1945 of the first flotilla's
  theatre, the North Atlantic; else any flotilla's; all three sets).
- `career::load_berths` reads the naval bases (`Type` 407) of the land layer
  `Campaign_LND.mis`; `CareerData::berth(base_name)` is the German one of the base's name.
  A career patrol starts there, in harbour, stopped, with the unit's heading (observed in the original stock game (`notes/observed/career/career.md`: the
  first patrol starts at a quay in Wilhelmshaven); without one, at the base's departure
  point. The departure point stays where the patrol leaves and ends: the end of patrol is
  measured from it (stock Wilhelmshaven: the naval base lies about 8.6 km from it).
- `grid::GridSquare` turns a naval grid name (`AN47`, `CA5432`, and the mods' named seas)
  into a latitude/longitude box (`parse`), and a position into the square that holds it
  (`at`, `name_at`, 0..4 digits). No data file gives the squares' positions. The rows
  (`grid::BANDS`) are measured from the stock printed campaign map. AN is irregular
  (`grid::IRREGULAR`): its lines and labels were observed in the original stock game (`notes/observed/ui/navigation-map.md`) on the in-game navigation map
  (blocks not in reading order, 1.8125° cells in the north, 1.5° in the south, tenth
  places such as `AN09`); `cells_in` and `squares_in` list the cells and labels of a view
  for the map. `notes/content/world/naval-grid.md` has the measurement and the confidence of each
  row. A square is 8.1° of latitude tall. Its width is 8.1°, 10.8°, 13.5° or about 20.2°,
  growing to the north. The digits split a regular square 3×3 in reading order
  (`grid::part_cell`). Known gaps: the strip south of 52.8° N outside AN lies in no square.
  Rows north of 69° and the Black Sea squares are ours. About 2–4 %
  of the pool squares are coastal squares less than half at sea (test
  `real_campaign_grid_pool_sea`).
- `radio::RadioSchedule` holds the headquarters messages
  (`data/Campaigns/Campaign/messages_<lang>.txt`) by date, with a probability roll and
  repeats. Messages are received only while the boat can listen (surfaced or within 1 m of
  periscope depth) with her radio aerial up (`simulation/fittings.md`).
- `career::CareerRules` reads `Basic.cfg`: `[RENOWN]`, `[PLAYER_RENOWN]`, `[TIME]
  NbDaysInBase` (the stay in base, `base_days`), `[SUBMARINE<n>]` (with `DaysSpentInBase`,
  `new_boat_days`) and `[SUBMARINE_AMMO<n>]` (the torpedo load by year),
  and `[SUBMARINE_AMMOLIMITS1..4]` (`MaxAmmoPerSlot` for 105, 88, 37, 20 mm, layered over the base
  set's file; `max_ammo_per_slot(calibre)`, `shell_slots_for`). Read, not yet applied: default
  loads are not clamped (`notes/content/rules/boats.md`).
- `career::PatrolTracker` runs the objectives: "Reach grid X", then "Patrol grid X for 24
  hours" (time inside the square), then the return to base. It also records the kills.
- **Kills** (`CareerRun::count_kills`, every check): a ship or boat that died is the
  player's kill only when the player's torpedo, shell (deck or anti-aircraft gun) or hull
  hit it before (`CareerRun::note_hits` reads every tick's events into
  `opensh_sim::credit::PlayerCredit`; saved with the run, `credit_hit`/`credit_weapon`).
  A ship sinking later from the player's damage (fire, flooding) counts; groundings, mines,
  collisions among other ships and other boats' torpedoes do not, own-side ships included.
  Shared kills: any hit of the player's credits the whole sinking *(ours: the data has no
  rule; `simulation/missions.md`, Credit)*. An own-side ship the player hit keeps the data's
  deduction (Renown accounting). The patrol report, the patrol log and the headquarters'
  replies list only these kills.
  It stays separate from the single missions' script (`simulation/missions.md`, "Mission script"):
  its goals are grid squares and campaign time, not a mission file's zones and triggers, and
  the campaign has no mission script.
- Departure time: a patrol leaves at a seeded random hour:minute of the day, night
  included (`departure_minute(seed, patrol number)`, deterministic with the career seed); no
  fixed time and no other rule (observed; 03:00 departures in the
  dark are common). The first patrol's date is the entry month's first day.
- **Getting home** (ending a patrol, being sent to another flotilla
  or base, the orders' grid and whether it was reached feed renown and promotions): ending is
  the player's choice (twoteam/behaviour_spec_two_team.md 4.4 (A)): the end page opens only
  from the pause page's Exit Patrol, and only while the boat is surfaced. It offers "Dock at"
  a naval base of the player's side within 25 km (`world::END_REACH_M`; the home base too, at
  once, with no approach and no speed limit): the first of the world's list, not the nearest
  (`world::end_page_base`, `world::WorldOrder`: stand-alone units of every layer before the
  units in groups; then random, scripted, land layer; then record order), so in the packs a
  scripted U-tanker or supply ship of class `NavalBase` in reach is named before a land base;
  else Return to base, or at 100 % realism Abandon Career ("Requests and outcomes at sea"
  below; `living-world.md`, "Resupply").
  `PatrolTracker::arrival_ends` (off in the game) keeps the older rule: the tracker ends
  the patrol itself at the orders' base, surfaced within `BASE_RADIUS_M` of the departure
  point after being twice that far away (*observed*, kept recorded in `notes/observed/`);
  given the flotilla's bases
  (`PatrolTracker::with_bases`, the game does), a boat at sea when its flotilla moves gets
  the new base as its orders' base (`PatrolEvent::SentHome`, no message of ours: the
  campaign's radio messages announce new bases, e.g. Brest on 1940-08-28), and the old base
  still ends the patrol (`PatrolTracker::old_base`; *observed*: no personal
  "flotilla moved" message, the player may return to the old or the new base); the boat
  and the flotilla stay, the next patrol leaves from the flotilla's base, and the patrol
  record names the base it came home to. Transfers to another flotilla: "Between patrols".
- **Logged tonnage** (`career::logged_tonnage`, twoteam/behaviour_spec_two_team.md 4.8 (A)): a
  warship exactly its `Displacement`; a merchant (`UnitType` 100-104) the displacement in whole
  tons plus a share worked out from its mission name, the same name always the same tonnage:
  the range is 5 % of the displacement rounded down in whole tons (5 000 t: 0-249 t; under 20 t
  none), every character of the name counts by its code (digits, spaces, punctuation; case
  matters; 8-bit characters above 127 negative, A?), 71 % of the range (rounded down) is
  added and the share is the remainder after dividing by the range.
- **Renown accounting** (sunk tonnage, warship bonuses, orders
  carried out, losses with their deductions, from the data's rules):
  `RenownAccount::of(rules, kills, aircraft, objectives, lost)` gives the patrol's renown item by
  item: merchants, warships and submarines, other kills (count, tonnage, renown: the unit's
  `RenownAwarded` × the side's `[RENOWN]` factor `NEUTRAL`/`ALLIED`/`AXIS`; the data's
  warship bonus is the warships' larger `RenownAwarded`, no separate key), own-side ships
  sunk with their deduction (the `AXIS` multiple only: `WrongShipSunk` is read but has no
  effect, twoteam/behaviour_spec_two_team.md 4.2 (D/A)), the orders carried out
  (`RenownReachGridObjCompleted`, `RenownPatrolGridObjCompleted`) and `CompletedPatrol`
  (only for a patrol that ended docked at a friendly base and sank at least one ship or
  aircraft, 4.3 (D/A); `finish_patrol_as` pays it only for a `completed` patrol). The aircraft the
  player shot down (`PatrolTracker::add_aircraft`, `AircraftKill`) pay like a ship, their
  class's `RenownAwarded` × the side's factor, scaled by the realism, in the account's
  `aircraft` line (`RenownAccount::with_aircraft`, 4.22 (A for the rule, D for the values);
  stock 20 for fighters to 100 for large bombers); they add no tonnage, are not listed among
  the ships and count for crew experience and the completed-patrol bonus.
  `RenownAccount::positive` is the sum of the positive items (aircraft included). The data
  has no deduction for crew lost or damage. `TransferFlotilla` is the days a transfer adds to
  the calendar ("Office"). `FirstRankRenown`/`SecondRankRenown` are read into `CareerRules`
  (zeros kept) but unused, `MedalSettings` stays unused (meaning unknown,
  `notes/content/rules/career.md`). Every rules key is read from the set's `Basic.cfg`, a key
  it lacks from the base layer's copy (`Vfs::read_hidden_base`), only then from the stock
  constants; a value of 0 (OAE's `FirstRankRenown`, `NbMonthsInFlotilla`) is a value.
- **Realism scales renown** (twoteam/behaviour_spec_two_team.md 4.1 (A)): every line of the
  account (kills, orders, `CompletedPatrol`, deductions) is paid at
  `0.25 + 0.75 × realism %` of its value (`CareerRules::realism_scale`, `RenownAccount::scaled`):
  a quarter at 0 %, all at 100 %, about 0.47 at "normal" (29 %). The percentage is the sum of
  the `GameplaySettings.cfg` `[RealismPercentage]` weights (`CareerRules::realism_weights`,
  read by `CareerData::load` through the layers) of the career's realism switches; the straight
  line between the spec's three points is *ours*.
- `CareerData::finish_patrol` runs at the end of a patrol. Renown is the account's total
  (above, scaled by the realism); the captain's rank follows the current renown balance,
  tested at the career's start and after each patrol's renown is added
  (`CareerRules::rank_after`, 4.5 (A)): two promotions only: a balance above `RankLevel1`
  up to `RankLevel2` gives the first, above `RankLevel2` up to `RankLevel3` the second
  (both lower bounds strict); nothing above `RankLevel3` (no third promotion; a jump from
  below `RankLevel2` past `RankLevel3` in one patrol promotes nobody) and nothing below
  `RankLevel1`; but a captain with the second promotion whose balance lies in the first band
  (he spent renown) is set back to the first (A?: whether the pages show it; the log notes
  promotions only). `TOP_RANK` (3) is the rank above them, which renown never gives and a
  test never takes. The crew's promotions and medals follow the patrol's renown and tonnage
  ("Between patrols"). `Career::renown_earned` sums the positive items of the patrols and
  scores the captain's decorations (4.10 (A)). The
  next date is the return day plus the stay (below, "Time in base"), at a random hour and
  minute (below). The boat follows the
  flotilla's dated entry when that boat is newer; the torpedo load is the year's default
  load. The next orders are set. The career ends when the boat is lost, when a single patrol
  scores below `EndCampaign` (the patrol's own renown, not the balance, 4.2 (D/A)), after 8 May 1945, or at sea by capture after abandoning ship in the packs
  (below; `CareerEnd::Captured`, saved as `Ended=captured`).

### Requests and outcomes at sea (`career::requests`, `career::hq`)

One mechanism for all three sets; each set offers what its data carries
(`CareerSwitches::from_texts`, from the menu strings, *data*). The packs' patch settings file holds no
switch for these (`notes/formats/patch-settings.md`: only `Val1`..`Val24`), so the strings decide:
the grid-change answers 2920–2925 and the abandon lines 2905 / 4809 are in OAE and GWX, not
stock; the tonnage replies 4838.. in the packs. The
interface sends `PatrolRequest`s to the simulation thread with the orders (`BoardReader::request` → `SimControl::Patrol`: the radio man's menu and the dock prompt, `game/hud.md`); after the tick they arrive for, the
game's `CareerRun::request` carries them out (`PatrolStreamer::after_tick`). Rules from the register's OAE description
(ADR 0020, `notes/content/mods/oae-behaviour.md`, S); shares *guesses* (`open-values.md`).
The board (`PatrolBoard`, posted at least once per simulated second) holds the radio log as
a shared `Arc` slice, copied from the patrol's log only when a message arrived.

- **The day on station** (shared): "Patrol grid X for 24 hours" counts the time inside the
  orders' square (`STATION_HOURS`, observed: "about a day expected in it"); it is
  also what a grid request needs first.
- **A new patrol grid** (`GridChange`, packs): asked surfaced (else "We must surface to
  transmit.", ours), once a patrol (2921), after the first grid's day on station (2920),
  with more than half the fuel (2924); acknowledged (2925); about two hours later
  (`GridRules::answer_min` 120) refused with 50 % (2922) or granted: "New patrol grid XXXX
  assigned." (2923, `XXXX` filled), the grid drawn from the flotilla's pool for the date
  (`Flotilla::patrol_grid`, a later patrol number, not the current grid). The new grid is an
  objective "Patrol new grid Y" and the map's goal; reaching it counts as patrolling it
  (S), and headquarters orders the boat home (the packs' 4837, else ours). Saved as
  `career.grid_change` in the patrol save.
- **Abandon ship** (`Abandon`, packs): the order is irreversible ("Abandon U-boat!", 2905);
  at the next surfaced check the charges are set ("Prepare to abandon U-boat!", 4809; the
  packs' 566 "Scuttling charges set! 10 minutes ..."), 10 minutes later the boat is gone:
  up to half the men are lost (rolled; marked dead for `Career::crew_returned`), and with a
  chance equal to the hull integrity when the charges were set (the GWX manual: the chance
  "depends directly" on it; the straight proportion and the up-to-half losses are *ours*) a U-boat picks up the rest: the patrol ends (hull 0,
  not lost), the career ends (`Rescued`, saved as `Ended=rescued`) and a new one starts
  from the loss date (the packs' rule, S): `CareerData::new_career_from`, the same
  captain, flotilla and realism, the flotilla's dated entry in effect (its boat and
  starting renown), the first patrol leaving the next day (*ours*), written as a new save
  beside the old one (it appears in the careers list); otherwise the enemy does and the
  career ends (`Captured`). Sunk by the enemy before the charges go off: the boat is lost
  as usual. Saved as `abandon.*`.
- **Surrender** is no request: it is how leaving a mission at sea through the pause menu
  ends while an enemy has the boat detected ("U-Boat surrenders.", 568; `game/patrols.md`,
  "Leaving a mission"). Leaving a career patrol at sea, abandoned or surrendered, records
  nothing in the career (the career save stays as last written); whether a surrender has
  a lasting career effect in the original is open (`open-values.md`). The pause page's Exit
  Patrol on a patrol still going (twoteam/behaviour_spec_two_team.md 4.4 (A)) posts
  `PatrolRequest::LeaveAtSea` (`Shell::leave_patrol_at_sea`); submerged it is ignored and the
  game goes on. With a base in reach (`CareerRun::reach`) the patrol ends there as "Dock at",
  completed. Without, the patrol is booked in full (kills, tonnage and renown of ships and
  aircraft, crew experience, medal and rank tests) but not completed (no `CompletedPatrol`, no
  crew point for the patrol, no completed-patrol awards) and the boat returns home to the
  next orders; at 100 % realism (`realism_scale` 1) the career is then abandoned
  (`CareerEnd::Abandoned`, saved as `Ended=abandoned`). Saving and exiting is no leaving.
- **Ending at a port**: docked at a home base or a foreign port open on the date
  (`living-world.md`, "Resupply"; *observed*: any friendly base), `EndAtPort`
  ends the patrol there as at home: the record names the port, the next orders follow the
  career's base rules (the flotilla's base for the date).
- **Headquarters' replies** (`hq::replies`, packs): as a sinking is counted, a line for a
  new tonnage category of the patrol (20 000 … 100 000 t, 4838–4842), else for a single
  sinking over 15 000 / 10 000 / 2 000 t (4843–4850, rolled), or "only sink hostile ships"
  (4835) for a neutral or own-side ship (the grades are the lines' own comments, *data*;
  when they come is ours). Stock has none of these lines.
- **Status report** (`StatusReport`, all sets; the radio man's "Send patrol report" and
  the radio page's "Send Status Report"): sent surfaced with the radio aerial up ("Report
  sent!", 4811; submerged or the aerial down "Could not send report!", 4812: *ours*, as the
  grid request; `simulation/fittings.md`). In every set headquarters answers
  10 to 60 minutes later (`hq::StatusReplies`, twoteam/behaviour_spec_two_team.md 4.15 (A)):
  "Be more aggressive!" (4197) while the patrol has sunk no enemy tonnage, "Keep up the good
  work!" (4198) with tonnage (the packs word both lines their own way, *data*); at most one
  reply per two hours, a report inside that time (or while one waits) gets none; the pending
  reply is saved with the patrol. In the packs headquarters also
  answers at once (*ours*) by the tonnage of the whole patrol so far (S, the register's OAE
  description; `hq::status_reply`): the line of its tonnage category (4838–4842), below
  20 000 t a rolled acknowledgement (4851–4858, *ours*).
- **Weather report** (`WeatherReport`, all sets; the radio man's "Send weather report"):
  sent surfaced as the status report; in the packs headquarters acknowledges it with
  "Short-signal received. Expect next status- and weather- news in 24h." (4853,
  `hq::weather_reply`, *ours*); nothing else follows (`simulation/sensors-light-weather.md` Weather).
- **Report contacts** (`NearestContact`, stock; the world's): the nearest contact report
  heard that still stands (the data's decay times of important and opportunity radio
  contacts, `Contacts.cfg`), from the boat: "Nearest radio contact at bearing BBB, range
  R.R Km!" (4809, true bearing; the reported position, not moved on: *ours*), else "No
  radio messages received!" (4810). The reports heard are not saved: a loaded patrol has
  heard none.

### Between patrols (`refit`, `barracks`, `awards`, `office`)

The order of work for the career: getting home, renown accounting,
then the office; crew fatigue resets in port, the wounded return or are replaced,
qualifications are earned in port; boats are offered by date and flotilla, a new boat
restarts the fits; fits are bought for renown with the data's date windows. Rules marked
*ours* are guesses (`open-values.md`, "Career between patrols").

- **Time in base** (the data's readme at the root of the stock and OAE sets, §3.4.4; the
  packs change `NbDaysInBase` for their shorter stays): the stay after a patrol is
  `[TIME] NbDaysInBase` (stock 28, OAE 21, GWX 20) plus one day per whole percent of hull
  integrity lost on the patrol (`CareerRules::repair_days`, rounded), set as the planned
  departure (`Career::planned`); every purchase then adds its days in the yard on top
  (`Career::refit_days`, `refit::departure_after_refits`): systems their category's
  `DaysSpent` (1 to 3), guns their position's (2), a conning tower `[Z01] DaysSpent` (21),
  torpedoes none, a new boat its type's `DaysSpentInBase` (28 in all sets; *ours*: the data
  names no key for it, the readme says "up to 2 months"). Whether the extras add to the
  base stay, as here, or only lengthen it past it is open (`open-values.md`).
- **Boat fit** (`opensh_sim::fit::BoatFit`, re-exported as `refit::BoatFit`): the one
  description of the player's boat that the career buys and the simulation reads: the
  conning tower (`[CONING_TYPE]` index), the gun on each position (`M01`, `A01`, `A02`,
  `S01..S03`: `[AMMO_TYPE]` index) and the system string id in each `Basic.cfg` slot
  (`fit::Slot`: `SuperCharger`, `Snorkel`, `Batteries`, `AftBatteries`, `Hydrophone`,
  `Sonar`, `Radar`, `RadarWarningReceiver`, `Decoy_Launcher`, `SonarCoatings`,
  `RadarCoatings`). `BoatFit::year_default(basic, boat, year)` is the boat's standard fit of
  a year (`[SUBMARINE_AMMO<n>]` keys `Z01_<y>0`, `M01_<y>0`, `<Slot>_<y>0`). The sensors'
  equipment table (`opensh_sim::sensors::library::EquipmentTable`, the radar model's) reads
  the same string ids: its `Category::slot()` names the fit slot, and the game turns the
  fit's radar, warning-receiver and decoy ids into an `ElectronicsFit` with
  `EquipmentTable::item(category, id).name_for(boat)` and applies it with
  `library::fit_unit` (`opensh/src/campaign/outfit.rs`). One API: purchases change
  `Career::fit`, the patrol puts it on `SimState::fit` and the sensors.
- **Fitted guns** (`opensh_sim::guns::fitted`): at a career patrol the fit's guns replace
  the class's (`fit_player`, after `guns::equip`): each position's `[AMMO_TYPE]` index is
  looked up in the position's `Basic.cfg` section (`[M01]`, `[A01]`.., `Idx<k>` →
  `Dummy<k>`; a position without a section uses the first of its kind), and the mount
  name is the gun library's node (the `.eqp` links use the same names); deck mounts first,
  stocked from their `[AMMO_TYPE]`s. A fit without guns keeps the class's. The tower's
  choice reaches the guns through the positions it resets. On the 3D boat the fitted
  tower's model and the fitted guns replace the class's dated ones
  (`documentation/rendering/moving-parts.md`, "Fitted conning tower").
- **Speed and energy** (`opensh_sim::fit::Boost`, `SimState::boost`, player only): the
  supercharger slot's `SpeedBoost` multiplies the diesels' top speed (not on the snorkel),
  the battery slots' `Energy` (fore and aft averaged) divides the battery drain
  (`outfit::boost`, from the dockyard catalogue; *ours*, `open-values.md`).
- **Dockyard** (`refit::Catalogue`, from `Basic.cfg`): boats (`[SUBMARINE<n>]` dates,
  `[SUBMARINE_AMMO<n>] Renown<y>` prices), towers (`[CONING_TYPE<i>]` dates, boats, gun
  positions and default guns, `Renown`), the mount choices of each gun position (`[M01]`,
  `[A01]`.., `[S01]`..; `DaysSpent`), guns (`[AMMO_TYPE<i>]`), torpedo types
  (`[TORPEDO_TYPE<i>]`, prototype dates; named by the first line of their weapons card,
  menu string `TORPEDO_CARD_STRING` 622 + type), systems (`[EQUIP0..6]`, `[SPECIAL0..1]`:
  `NameIdx`, `Year`/`Month`, the boats `Sub<k><j>`/`Vers<k><j>`, `Renown`, `Name`,
  `SpeedBoost`, `Energy`, `DaysSpent`) and emblems (below). `CareerData::offers(career)` lists everything with
  its price now, whether it is fitted and why it is refused (`refit::Refusal`: not yet,
  does not fit, already fitted 1780, downgrade 1967, not enough renown 48, no room, not a
  boat of the flotilla, no right to the emblem yet). The page draws the fitted tower and guns over the boat from the
  tower's `conning_barracks_<tower>.cfg` (`ui/screens.md`, "Career pages"). `CareerData::buy(career, item)` changes the fit, the load or the
  boat, takes the renown, adds the item's days in the yard to the stay (the departure
  moves by them, "Time in base") and writes the captain's log. A new boat takes its year's standard fit, its
  default load and a full crew (a new boat restarts the fits). A conning tower
  resets the guns to its defaults. A torpedo type replaces one torpedo of the most numerous
  other type (*ours*). Boats are offered only of the types the flotilla sails by the date
  (*ours*: its dated entries).
- **Emblems** (`emblems`, `Item::Emblem`; `notes/content/rules/boats.md` `[SPECIAL2]`): the
  `Specials` tab's category `[SPECIAL2]` (menu string 1302, "Side Emblem", GWX "Conning
  Tower Emblem") lists the own flotilla's badge (`Flotilla.cfg` `Emblem<F>`, when the file
  exists: OAE lacks two) and then the personal emblems (every `.tga` directly in
  `data/Emblems/SubEmblems`, named by the file). By the career's earned renown (`Career::renown_earned`,
  the running total of the positive items, never lowered by spending;
  twoteam/behaviour_spec_two_team.md 4.21 (D/A); `emblems::may_carry`): below `[RENOWN]
  FirstRankRenown` the tab offers none (`Refusal::NoEmblemRight`), from it the badge of the flotilla the
  boat now serves in, from `SecondRankRenown` also the personal pictures; the other
  flotillas' badges are never offered. No year is read from the pictures; the year rule belongs to dated
  `[SPECIAL2]` entries, which no set has and which are not built. Price
  `[SPECIAL2] Renown0`, days `DaysSpent` (0 in every set). The choice is the fit's
  `BoatFit::emblem` (saved as `[fit] Emblem=<path>`) and stays with a new boat (*ours*). It
  is drawn on the tower's emblem slot in the world (the player's boat, `world::fitted`), in
  the museum (the first flotilla's badge, *ours*) and over the dockyard's tower picture
  (`rendering/moving-parts.md`, `ui/screens.md`).
- **Barracks** (`barracks`; the page in `ui/screens.md`, "Career pages"): the career's men (`Crewman`: name from the data's rosters
  `crew_config_<type>_<tier>.cfg`, grade, experience, patrols, qualifications 0..8, medals,
  compartment, wounded), the recruits and the pending promotions and medals (`Tokens`).
  The start crew (`Barracks::new_crew`) is the boat type's roster of the career's start tier
  (`start_tier_of`: 1939-1940 tier 1, 1941-1942 tier 2, from 1943 tier 3; the Type XXI 1943 and
  before tier 1, 1944 tier 2, 1945 tier 3; twoteam/crew_spec_two_team.md 1.4 (A); observed: 1939
  tier 1, 1943 tier 3), the men aboard in roster order up to the group maxima, each in
  his roster entry's start compartment (`RosterEntry::start_compartment`: the tier-1 rosters'
  electric-room men in the bow torpedo room; a stern-torpedo man of a boat without that room in
  the quarters of his roster slot, else not aboard; observed on four barracks pages) and the gun
  crews in the bow quarters (in port, observed; also at sea, `simulation/crew.md`). A IIA of 1939 so starts with 4 officers, 6 petty
  officers and 13 sailors, its bow torpedo room manned. The recruits (`refresh_recruits`): 3 per
  group (observed) from the boat type's tier-2 roster, one in 12 from the tier-3 roster
  (`RECRUIT_TIER3_ONE_IN`, the observed share), chosen with the career's seed, each at the rank
  his roster experience reaches (`Rosters::grade_for`: the IX tier-2 officers, filed as grade 8
  with experience 400, are lieutenants jr., as observed on the 1943 IXC) and named from the
  rosters' first names and surnames recombined, not borne by another man (observed names mix the
  rosters'; the draw *ours*); officers so lieutenants jr. (400) and now and then a lieutenant sr.
  (500), holding exactly the qualifications their rank gives (2 and 3; never radioman), as
  observed (training can add up to three in all); petty officers and sailors the same tiers (*ours*, their recruits not observed). Group sizes are `[SUBMARINE<n>]
  NrMin/Max Off/PO/Seamen`; ranks and experience `[CREW_0..8]`; promotions
  `[PROMOTIONS] RenownStep0..3`; crew medals `[MEDALS_CREW]` and the wound badge (`Medal::Wound`,
  string 338: only for a man wounded on the last patrol, else refused with the data's 1760;
  one earned per man so wounded, *ours*). `Career::enlist`
  (price = the man's experience, *ours*), `dismiss`, `assign` (the compartment a man starts the next patrol in: the roster entry's
  compartment for the simulation's crew), `qualify` (once per patrol; seamen none, a petty
  officer one only while his list is empty, an officer up to three in all whatever his rank
  (an officer holding three is refused before anything else is asked, round 7), each added
  at the end of the list, no repeats, never radioman: `Crewman::max_qualifications`, twoteam/
  crew_spec_two_team.md 3.2 (A); the recruits' own counts by rank, 2 and 3, observed, are
  `rank_qualifications`; refusals with the data's strings 1772..1776), `promote` (changes only
  the rank: the qualification list is kept as it was, never replaced or cut), `award` (the
  Iron Cross 2nd, 1st, German Cross and Knight's Cross are a ladder, each needing the one
  below; the clasp, the badge and the wound badge once each in any order; the wound badge by
  the last patrol's wounds; the Oak Leaves grades never awarded: twoteam/crew_spec_two_team.md
  5.3 (A)). A man's figure shows one qualification badge
  (`Qualification::badge`: his compartment's when he holds it, else his first; *ours*, fitted
  to the observed pages).
  After a patrol (`crew_after_patrol`): every man aboard gains experience (one point
  for a patrol ended at "Dock at" (a patrol left at sea pays no point; its ships, aircraft and
  tonnage count), one per ship sunk, the aircraft shot down divided by three and one per
  10 000 t, each rounded down to whole points, tonnage counted only above 10 000 t (one or two
  aircraft give nothing, exactly 10 000 t nothing; `PatrolTally`, `patrol_experience`;
  twoteam/behaviour_spec_two_team.md 4.9 (A)); the same whole number to every man
  and a patrol, the patrol earns promotions and medals (`Tokens`: the badge by the patrol's
  renown over `RenownStep`, each other medal by the patrol's tonnage over its threshold, rounded
  down, several of one medal in a patrol being normal, at most one per man aboard *ours*), the men who came
  back wounded are marked (`Crewman::wounded_at`, the file's "Was wounded on last patrol"
  1766) and earn a wound badge each, the wounded come back from hospital (`crew_returned`, from the simulation's crew health), the dead
  are struck off and replaced from the recruits. In port every man is rested
  (`opensh/src/campaign/outfit.rs` `career_crew`).
- **Awards** (`awards`): the captain's decorations by `[PLAYER_RENOWN] MedalScore0..6`
  (`Career::decorate`, logged), the three further awards of the patrols' counts (`Career::further_awards`,
  twoteam/behaviour_spec_two_team.md 4.10 (A): U-boat badge 1988 after 3 completed patrols and one patrol (completed or not; a lost boat's tonnage counts too) of
  10 000 t; front clasp 1989 and German Cross 1990 after 2 / 4 completed patrols with the hull whole and, apart,
  with no man killed; a patrol is completed (`PatrolRecord::completed`) when it ended normally with the boat afloat and a friendly base within about 25 km (the dock page), whatever its tonnage, hull or losses and whichever order brought the boat home (a radio message neither ends a patrol nor sets the mark, twoteam 4.10 (A)), never when the boat was lost or the career ended (the award test also runs at the lost patrol's end); `PatrolRecord::deaths`, decoration indices 7 to 9, pictures `M1` to `M3`), and the aces list (`Aces`, `data/Cfg/UboatAces.cfg`:
  `standings(date, captain, tonnage)` lists the 15 boats with the most tonnage to the date, then
  the captain's own line last, with 0 when he has no tonnage (`ACES_SHOWN`; the 15 are the data's aces
  only, the entries dated before the date; twoteam/behaviour_spec_two_team.md 4.16 (A))).
- **Office** (`office`): transfers (twoteam/behaviour_spec_two_team.md 4.11 (A), the same
  rule in every set, no random refusal; no renown test and no boat-type test).
  `transfer_targets` lists the other flotillas active four weeks ahead
  (`TRANSFER_LIST_AHEAD_DAYS`). `check_transfer` refuses, in this order: the war's end
  (the date 21 days ahead after 9 May 1945, so from 19 April 1945 on: "The war ended!"
  1949); a flotilla not on the list (it has no row on the page, so the page never asks; a
  request for one is answered "Request denied" 92, ours); then a captain with
  `TOP_RANK` or the Knight's Cross with Oak Leaves and Swords (`MedalScore` decoration 4 to 6,
  `awards::SWORDS`; the badge, clasp and cross are no Swords) is allowed whatever his waiting period (`Career::may_always_transfer`); else
  no finished patrol anywhere in the career ("You must complete a patrol" 1776; the career's
  whole list counts), then the waiting period not served ("Request denied" 92; `served`: at
  least one patrol in the present flotilla, in every set, and `[TIME] NbPatrolsInFlotilla`
  patrols there or `NbMonthsInFlotilla` months of `DAYS_PER_SERVICE_MONTH` = 31 days from
  the day the first of them set out, whichever comes first; stock 3 and 6, the packs 1 and 0,
  so even the packs need one patrol in the new flotilla after a transfer). 48 and 721 are
  not transfer answers (48 is the dockyard's; 721 is used nowhere). A flotilla without the
  captain's boat type is on the list and is refused only by the waiting rules. The desk answers "Request approved" (93).
  `service` counts the patrols started since `Career::flotilla_since` (saved as
  `FlotillaSince`) and the days since then, so both restart whenever the captain joins a
  flotilla. `request_transfer` moves the calendar (the next departure with it) on by
  `[TIME] TransferFlotilla` days (stock 1, OAE 5, GWX 1), then `move_to` (the new
  flotilla's base for the date and its next orders with a newly drawn grid); a disbanded
  flotilla moves the career at once to the first active one, whatever its service and
  without the days (`disbanded_to`, string 57).
- **Captain's log** (`Career::log`): dated `LogEvent`s (started, patrol ended, rank,
  decorated, bought, enlisted, dismissed, qualified, promoted, medal, lost, crew earned,
  transferred, new boat), shown on the career history page in the data's words
  (`opensh/src/campaign/desk.rs` `log_line`: menu strings with their arguments, the
  date as `September 1, 1939` with the month strings 691..702; which string for which
  entry is *ours*, `open-values.md`).

### Career save file (`save`, format 1)

The file format, the base version and the profile check are in `saves.md` (text saves of
earlier builds are refused). It is a JSON file named `<captain>-<yyyymmdd>.career` and kept
in the careers folder next to the settings file. Beside the header members, `career` holds
the `Career` as it derives its save (`career/state.rs`): `captain`, `flotilla`,
`flotilla_string`, `started`, `date` (times as ISO `YYYY-MM-DDTHH:MM` strings), `boat`
(type, version), `boat_name`, `hull` (the boat's name, `U-2`), `renown`, `renown_earned`,
`rank`, `crew` (officers, petty, seamen), `torpedoes` (type, count), `supply` (type, from,
to), `realism`, `seed`, `ended` (`null`, `war_over`, `dismissed`, `boat_lost`), the stay
in base (`refit_days`, `arrived`, `flotilla_since`, `planned`), `orders` (the next patrol:
`number`, `start`, `grid`, `base_string`, `base_name`, `departure` (mission metres),
`heading`, `boat`, `boat_name`, `station_hours`), `patrols` (each patrol done: `number`,
`start`, `end`, `grid`, `base`, `boat`, `objectives`, `renown`, `hull` (0..1), `deaths`,
`completed`, `kills` with `time`, `class`, `name`, `kind`, `side`, `tonnage`,
`renown_awarded`), `fit` (tower, gun positions, slots, emblem picture), `barracks` (`men`,
`recruits`, each with name, grade, experience, patrols, qualifications, medals,
compartment, wounds and bonuses; `tokens`, `tier`, `next_id`), `decorations` and `log`.
A newer format, a damaged or cut-off file and a save of other data are refused. A save
without fit, crew or recruits
(older development files) gets the year's standard fit, a crew and recruits on load
(`CareerData::complete`). A save
resumes at the start of the next patrol; a career patrol in progress is kept in a patrol save
(`saves.md`, "Patrol saves"). A career of the original game is imported into such a save
(`career-import.md`).
