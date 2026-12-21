# Campaign: careers, the dockyard

## Between patrols (`refit`, `barracks`, `awards`, `office`)

The order of work for the career: getting home, renown accounting,
then the office; crew fatigue resets in port, the wounded return or are replaced,
qualifications are earned in port; boats are offered by date and flotilla, a new boat
restarts the fits; fits are bought for renown with the data's date windows. Rules marked
*ours* are guesses (`open-values.md`, "Career between patrols").

- **Time in base** (the
  packs change `NbDaysInBase` for their shorter stays): the stay after a patrol is the
  larger of `[TIME] NbDaysInBase` (stock 28, OAE 21, GWX 20) and the repairs
  (`CareerRules::stay_days`, *reference*): the hull's 100 less the whole percent of
  integrity left (`CareerRules::repair_days`: 79.6 % left gives 21 days) plus the yard days
  of every piece of equipment still damaged at the patrol's end
  (`CareerData::equipment_yard_days`; the patrol's end hands the career the damaged items,
  `PatrolTracker::damaged`). Each damaged item costs its refit section's `DaysSpent` (*data*;
  `CareerData::slot_yard_days`, which section an item belongs to is *ours*): the deck gun
  `[M01]`, the `n`-th flak gun the `n`-th flak position the tower carries, the sensors, the
  decoy launcher and the snorkel the system section of their fit slot (`[EQUIP0]`..
  `[EQUIP6]`), the batteries `[EQUIP1]`, the diesels `[EQUIP0]`; items with no refit table
  (periscopes, pumps, rudders, ...) cost none. Every damaged item counts, manned or not
  (*ours*). With 28 base days a patrol back with 15 % of the hull lost stays 28 days, one
  with 40 % lost 40. The stay is set as the planned departure (`Career::planned`); every
  purchase then adds its days in the yard after it (`Career::refit_days`,
  `refit::departure_after_refits`, `Catalogue::days_for`): systems their category's
  `DaysSpent` (1 to 3 in stock, up to 7 in OAE), guns their position's (2), a conning tower
  `[Z01] DaysSpent` (21), torpedoes none, a new boat its type's `DaysSpentInBase` (28 in all
  sets; *ours*: the data names no key for it).
- **The war's end** (`Career::refit_passes_war_end`, `refit::Refusal::WarOver`): a purchase
  whose days would move the departure to 8 May 1945 or later is refused with the data's
  "The war ended!" (menu string 1949; `CareerRules` `WAR_END`); a torpedo, with no yard
  days, still can be bought. A stay that by itself reaches that day ends the career as war
  over ("Getting home and renown").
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
  stocked from their `[AMMO_TYPE]`s, at a resupply at sea again (`restock_player`). A fit
  without guns keeps the class's. The tower's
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
  (`[TORPEDO_TYPE<i>]` `Year`/`Month`, `Renown`; named by the first line of their weapons card,
  menu string `TORPEDO_CARD_STRING` 622 + type; how many are on sale: "Torpedo supply"), systems (`[EQUIP0..6]`, `[SPECIAL0..1]`:
  `NameIdx`, `Year`/`Month`, the boats `Sub<k><j>`/`Vers<k><j>`, `Renown`, `Name`,
  `SpeedBoost`, `Energy`, `DaysSpent`) and emblems (below). `CareerData::offers(career)` lists everything with
  its price now, whether it is fitted and why it is refused (`refit::Refusal`: not yet,
  does not fit, already fitted 1780, downgrade 1967, not enough renown 48, no room, out of
  stock, not a boat of the flotilla, no right to the emblem yet, the war ends first 1949). The page draws the fitted tower and guns over the boat from the
  tower's `conning_barracks_<tower>.cfg` (`ui/screens/career.md`, "Career pages"). `CareerData::buy(career, item)` changes the fit, the load or the
  boat, takes the renown, adds the item's days in the yard to the stay (the departure
  moves by them, "Time in base") and writes the captain's log. A new boat takes its year's standard fit and its
  default load (a new boat restarts the fits). A conning tower
  resets the guns to its defaults. A torpedo type replaces one torpedo of the most numerous
  other free type (*ours*). Boats are offered only of the types the flotilla sails by the date
  (*ours*: its dated entries) and the captain's own type.
- **The captain's boat** changes only when he buys another. When his flotilla goes over to
  another type he keeps his boat with all he fitted (`CareerData::finish_patrol_as` leaves boat,
  name, fit and crew; the yard only fills slots that are empty from the year's standard fit,
  *ours*, and loads the year's default torpedoes); her patrol grids come from her own type's row
  of the flotilla's pool, the nearest row below when it has none, and the flotilla's newer types
  are on offer to him. A bought boat has a name of her own (`Career::hull`): one of the boats of
  her class in service on the day she is handed over (`data/Roster/German/Submarine`, each
  boat's `Name`, `DOC`, `DOD`, *data*; the class of a `VIIC/41` is the VIIC's,
  `career::class_of`), drawn with the career's seed, never the last boat's; the old name stays
  when the class has none then (*reference*). The crew goes with the captain (of another type of boat:
  everybody in the bow quarters, new recruits); how he mans her: `barracks.md`, "Recruits" and
  "Leaving base". Tests `the_boat_changes_only_when_he_buys_one`,
  `a_bought_boat_has_her_own_name_and_can_be_manned`.
- **Guns by the boat's type** (`Catalogue::gun_suits`): a gun that the standard fits
  (`[SUBMARINE_AMMO<n>]`, every year row) give to other boat types only is neither listed nor
  sold (*reference*; whose gun it is, *data*). In all three sets the 8.8 cm deck gun is so the
  Type VII's, the 10.5 cm the Type IX's, the turret the Type XXI's, and she gets no other light
  flak. A gun no standard fit names goes on every boat with the position. A gun already mounted
  (a tower's default) stays and is listed. Test `guns_are_offered_to_the_boats_whose_they_are`.
- **Torpedo supply** (`refit::TorpedoStock`, saved as `Career::stock`): how many torpedoes of
  each type the flotilla has for sale. The supply row of the year block (`Flotilla.cfg`
  `T<t>_<f><d>0..1`, the least and the most; `Flotilla::block_at`) gives each type a count drawn
  evenly with the career's seed, both ends included (*ours*). It is drawn once for a stay in
  base, the flotilla and the month (`CareerData::restock`, *reference*): opening the page again
  changes nothing; a transfer, or days in the yard that move the departure into another month,
  draw it anew. A purchase takes one, the torpedo it replaces goes back. A type is on sale
  from its regular `Year`/`Month`; the `Prototype` dates sell nothing (*reference*). Types
  without a supply row or with a count of 0 are not listed unless aboard. The list shows the count after the
  name (`DockRow::count`), the sheet how many are loaded; a type aboard can be bought again.
  The default load of a stay or a new boat is always complete and takes nothing from the stock.
  Tests `the_stock_limits_the_torpedoes_bought`, `the_torpedoes_on_sale_are_drawn_once_for_a_stay`.
- **Yard days across a month** (`CareerData::buy`, `follow_date`): when a purchase moves the
  departure into another month, or the new boat is of another type, the orders are made anew for the
  new date: the base the flotilla has then, a grid of that month's pool for the boat's type. A
  flotilla disbanded by then sends the captain to another one as after a patrol
  (`awards-and-office.md`, string 57). Within the month grid and base stay as he read them.
  Tests `yard_days_across_a_base_move_give_the_new_months_orders`,
  `yard_days_past_the_flotillas_end_transfer_the_captain`.
- **Emblems** (`emblems`, `Item::Emblem`; `[SPECIAL2]`): the
  `Specials` tab's category `[SPECIAL2]` (menu string 1302, "Side Emblem", GWX "Conning
  Tower Emblem") lists the own flotilla's badge (`Flotilla.cfg` `Emblem<F>`, when the file
  exists: OAE lacks two) and then the personal emblems (every `.tga` directly in
  `data/Emblems/SubEmblems`, named by the file). By the career's earned renown (`Career::renown_earned`,
  the running total of the positive items, never lowered by spending;
; `emblems::may_carry`): below `[RENOWN]
  FirstRankRenown` the tab offers none (`Refusal::NoEmblemRight`), from it the badge of the flotilla the
  boat now serves in, from `SecondRankRenown` also the personal pictures; the other
  flotillas' badges are never offered. No year is read from the pictures; the year rule belongs to dated
  `[SPECIAL2]` entries, which no set has and which are not built. Price
  `[SPECIAL2] Renown0`, days `DaysSpent` (0 in every set). The choice is the fit's
  `BoatFit::emblem` (saved as `[fit] Emblem=<path>`) and stays with a new boat (*ours*). It
  is drawn on the tower's emblem slot in the world (the player's boat, `world::fitted`), in
  the museum (the first flotilla's badge, *ours*) and over the dockyard's tower picture
  (`rendering/moving-parts.md`, `ui/screens/README.md`).
