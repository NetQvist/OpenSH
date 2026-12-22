# Campaign: careers, getting home and renown

## Careers: getting home, renown and the patrol's end (`career`)

- **Getting home** (ending a patrol, being sent to another flotilla
  or base, the orders' grid and whether it was reached feed renown and promotions): ending is
  the player's choice: the end page opens only
  from the pause page's Exit Patrol, and only while the boat is surfaced. It offers "Dock at"
  a naval base of the player's side within 25 km (`world::END_REACH_M`; the home base too, at
  once, with no approach and no speed limit): the first of the world's list, not the nearest
  (`world::end_page_base`, `world::WorldOrder`: stand-alone units of every layer before the
  units in groups; then random, scripted, land layer; then record order), so in the packs a
  scripted U-tanker or supply ship of class `NavalBase` in reach is the base before a land
  base; else Return to base, or at 100 % realism Abandon Career ("Requests and outcomes at
  sea" below; `living-world.md`, "Resupply"). A U-tanker as that base (known by class and
  type) supplies the boat when the player picks Continue mission; "Dock at" never names one
  (it names the first other base in reach, if any). Lying in a port, the dock prompt's "Dock
  at" ends the patrol there; its Continue mission goes on with no refit (a refit at sea only with
  OpenSH's own extra `mid_patrol_refit`, off in Faithful).
  `PatrolTracker::arrival_ends` (off in the game) keeps the older rule: the tracker ends
  the patrol itself at the orders' base, surfaced within `BASE_RADIUS_M` of the departure
  point after being twice that far away;
  given the flotilla's bases
  (`PatrolTracker::with_bases`, the game does), a boat at sea when its flotilla moves gets
  the new base as its orders' base (`PatrolEvent::SentHome`, no message of ours: the
  campaign's radio messages announce new bases, e.g. Brest on 1940-08-28), and the old base
  still ends the patrol (`PatrolTracker::old_base`; no personal
  "flotilla moved" message, the player may return to the old or the new base); the boat
  and the flotilla stay, the next patrol leaves from the flotilla's base, and the patrol
  record names the base it came home to. Transfers to another flotilla: "Between patrols".
- **Logged tonnage** (`career::logged_tonnage`): a
  warship exactly its `Displacement`; a merchant (`UnitType` 100-104) the displacement in whole
  tons plus a share worked out from its mission name, the same name always the same tonnage:
  the range is 5 % of the displacement rounded down in whole tons (5 000 t: 0-249 t; under 20 t
  none), every character of the name counts by its code (digits, spaces, punctuation; case
  matters; 8-bit characters above 127 negative, *guess*), 71 % of the range (rounded down) is
  added and the share is the remainder after dividing by the range.
- **Renown accounting** (sunk tonnage, warship bonuses, orders
  carried out, losses with their deductions, from the data's rules):
  `RenownAccount::of(rules, kills, aircraft, objectives, lost)` gives the patrol's renown item by
  item: merchants and warships (count, tonnage, renown: the unit's
  `RenownAwarded` × the side's `[RENOWN]` factor `NEUTRAL`/`ALLIED`/`AXIS`; the data's
  warship bonus is the warships' larger `RenownAwarded`, no separate key), submarines and
  other kills (count and renown only), own-side ships
  sunk with their deduction (the `AXIS` multiple only: `WrongShipSunk` is read but has no
  effect), the orders carried out
  (`RenownReachGridObjCompleted`, `RenownPatrolGridObjCompleted`) and `CompletedPatrol`
  (only for a patrol that ended docked at a friendly base and sank at least one merchant,
  warship or aircraft; `finish_patrol_as` pays it only for a `completed` patrol). The aircraft the
  player shot down (`PatrolTracker::add_aircraft`, `AircraftKill`) pay like a ship, their
  class's `RenownAwarded` × the side's factor, scaled by the realism, in the account's
  `aircraft` line (`RenownAccount::with_aircraft`, the values *data*;
  stock 20 for fighters to 100 for large bombers); they add no tonnage, are not listed among
  the ships and count for crew experience and the completed-patrol bonus.
  `RenownAccount::positive` is the sum of the positive items (aircraft included). The data
  has no deduction for crew lost or damage. `TransferFlotilla` is the days a transfer adds to
  the calendar ("Office"). `FirstRankRenown`/`SecondRankRenown` are read into `CareerRules`
  (zeros kept) but unused, `MedalSettings` stays unused (meaning unknown). Every rules key is read from the set's `Basic.cfg`, a key
  it lacks from the base layer's copy (`Vfs::read_hidden_base`), only then from the stock
  constants; a value of 0 (OAE's `FirstRankRenown`, `NbMonthsInFlotilla`) is a value.
- **Ships sunk and tonnage** (`Kill::counted`): only merchants and warships count as ships
  sunk and in the logged tonnage (`PatrolRecord::counted`, `PatrolRecord::merchants`,
  `PatrolRecord::warships`, `Career::totals`). A submarine sunk, or any other kill, pays its
  renown but is no ship sunk, adds no tonnage (so nothing to the crew's experience and
  tonnage medals or the U-boat badge's big patrol) and alone earns no `CompletedPatrol`.
  A shared kill is credited by the rule of `flotilla-and-grids.md` ("Kills").
- **Warship classes** (`PatrolRecord::warship_types`, `WARSHIP_TYPE_ROWS`): the patrol
  history's 14 "Warship Types Sunk" rows (menu string 141) count the warships sunk by their
  class's `UnitType` (*data*: the unit cfg's `[Unit] UnitType`, kept with each kill as it is
  booked, `Kill::unit_type`), in the template's order (battleship 11, battlecruiser 10,
  fleet carrier 9, escort carrier 8, heavy cruiser 7, light cruiser 6, auxiliary cruiser 13,
  destroyer 4, destroyer escort 3, frigate 2, minelayer 12, minesweeper 5, corvette 1, patrol
  craft 0; *ours*: matched by the rows' names against the roster's `[ClassNames] Type<n>`). An imported kill has
  no class and counts in no row; the report text has no length limit.
- **Realism scales renown**: every line of the
  account (kills, orders, `CompletedPatrol`, deductions) is paid at
  `0.25 + 0.75 × realism %` of its value (`CareerRules::realism_scale`, `RenownAccount::scaled`):
  a quarter at 0 %, all at 100 %, about 0.47 at "normal" (29 %). The percentage is the sum of
  the `GameplaySettings.cfg` `[RealismPercentage]` weights (`CareerRules::realism_weights`,
  read by `CareerData::load` through the layers) of the career's realism switches; the straight
  line between the three points is *ours*.
- `CareerData::finish_patrol` runs at the end of a patrol. Renown is the account's total
  (above, scaled by the realism). The captain's rank follows the renown he has earned,
  tested at the career's start and after each patrol's renown is added
  (`CareerRules::rank_after` on `Career::rank_renown`): the renown earned
  (`Career::renown_earned`, never lowered by spending), or the balance while that is higher,
  which it is only while the starting renown (the flotilla's `PlayerStartRenown`, plus the
  academy bonus) is unspent (*ours*: a captain who starts above `RankLevel1` starts promoted,
  one who never spends is promoted as by his balance). The bands come from `Basic.cfg`
  `[PLAYER_RENOWN] RankLevel1..3` (*data*; stock 5000 / 15000 / 25000, OAE 3999 / 9999 /
  17999, GWX 1499 / 7999 / 14999): above `RankLevel1` up to `RankLevel2` the first promotion,
  above `RankLevel2` up to `RankLevel3` the second, above `RankLevel3` the top rank
  (`TOP_RANK`, 3), all lower bounds strict (`CareerRules::rank_band`). The rank is the higher
  of the current rank and the band reached: it never falls (spending renown in the dockyard
  keeps it), and a patrol that carries the renown across several bands promotes straight to
  the highest one, with one rank entry in the log. A set without `RankLevel3` gives no top
  rank by renown (a warning when the rules are read); the top rank then comes only from a
  saved or imported record. The top rank reached by renown is the saved one in every way:
  the transfer's waiting period is skipped (`awards-and-office.md`). The crew's promotions
  and medals follow the patrol's renown and tonnage
  ("Between patrols"). `Career::renown_earned` sums the positive items of the patrols and
  scores the captain's decorations. The
  next date is the return day plus the stay (`dockyard.md`, "Time in base": the larger of
  `NbDaysInBase` and the hull and equipment repairs), at a random hour and
  minute (below). The boat stays the captain's (`dockyard.md`, "The captain's boat"); the torpedo
  load is the year's default load. The next orders are set; a flotilla disbanded by then sends
  him to another one (`awards-and-office.md`). The career ends when the boat is lost, when a single patrol
  scores below `EndCampaign` (the patrol's own renown, not the balance), when the next patrol would leave on the war's last day, 8 May 1945 (`WAR_END`), or later (`CareerEnd::WarOver`, no orders; a patrol leaving on 7 May still goes; test `the_war_ends_careers_from_its_last_day`), or at sea by capture after abandoning ship in the packs
  (below; `CareerEnd::Captured`, saved as `Ended=captured`).
