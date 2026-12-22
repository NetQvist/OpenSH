# Campaign: careers, awards, the office and the captain's log

## Between patrols: awards, office and log (`awards`, `office`)

- **Awards** (`awards`): the captain's decorations by `[PLAYER_RENOWN] MedalScore0..6`
  (`Career::decorate`, logged) on the renown earned (`Career::renown_earned`: each patrol's
  positive items counted once, never a sum of running totals; the same rule in every set:
  stock's top decoration at 30 000, OAE's at 150 000, GWX's at 80 000, so it takes a long
  career in the packs; real-data test `real_career_medals_on_earned_renown`), the three further awards of the patrols' counts (`Career::further_awards`,
: U-boat badge 1988 after 3 completed patrols and one patrol (completed or not; a lost boat's tonnage counts too) of
  10 000 t logged (merchants and warships; a submarine's tonnage is not logged); front clasp 1989 and German Cross 1990 after 2 / 4 completed patrols with the hull whole and, apart,
  with no man killed; a patrol is completed (`PatrolRecord::completed`) when it ended normally with the boat afloat and a friendly base within about 25 km (the dock page), whatever its tonnage, hull or losses and whichever order brought the boat home (a radio message neither ends a patrol nor sets the mark), never when the boat was lost or the career ended (the award test also runs at the lost patrol's end); `PatrolRecord::deaths`, decoration indices 7 to 9, pictures `M1` to `M3`), and the aces list (`Aces`, `data/Cfg/UboatAces.cfg`:
  `standings(date, captain, tonnage)` lists the 15 boats with the most tonnage to the date, then
  the captain's own line last, with 0 when he has no tonnage (`ACES_SHOWN`; the 15 are the data's aces
  only, the entries dated before the date)).
- **Office** (`office`): transfers (the same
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
  flotilla moves the career at once to the first active one that sails the captain's type of
  boat, else the first active one, whatever its service and without the days (`disbanded_to`,
  string 57), at the patrol's end and when days in the yard pass its end (`dockyard.md`, "Yard
  days across a month").
- **Captain's log** (`Career::log`): dated `LogEvent`s (started, patrol ended, rank,
  decorated, bought, enlisted, dismissed, qualified, promoted, medal, lost, crew earned,
  transferred, new boat (only in older saves; a boat bought is a purchase)), shown on the career history page in the data's words
  (`opensh/src/campaign/desk.rs` `log_line`: menu strings with their arguments, the
  date as `September 1, 1939` with the month strings 691..702; which string for which
  entry is *ours*, `open-values.md`).

## Captain's log at sea

The captain's log page (K, the command room's desk; `ui/hud/pages.md`) starts with the
mission's own entry and fills as things happen (`opensh_campaign::career::sea_log`; the words
are the data's strings, a set without a line gets no entry):

| Entry | When | Strings |
|-------|------|---------|
| Patrol started | a career patrol leaves | 4150: number, boat, flotilla, date and time, port; 4155: the grid ordered |
| Mission started | any other mission starts | 4151: boat, date and time, place |
| Ship sunk | a ship or boat the player sank | 4180: place, class, tons; the date and time above it |
| Aircraft shot down | an aircraft the player shot down | 4181: place, class; the date and time above it |
| The captain's own words | the page's editor closed with OK | the date and time above them |
| Patrol's results | the patrol ends with the boat afloat | 4160: men wounded and dead (4161, 4162; `0` without), ships and boats sunk, aircraft, tonnage |

A place is its grid square ("Grid" 4272 and the square's name, `GridSquare::name_at`), off the
grid latitude and longitude. A class has the display name of the text language
(`data/{Sea,Submarine,Air}/<Language>Names.cfg`, `opensh_ui::recognition::ClassNames`; English
where the language lacks it, the class id where none names it).

A career patrol keeps its entries on its board (`PatrolBoard::sea_log`, saved with the
patrol); the window's page shows them as they come (`BoardReader::sync`) and hands the
captain's words back (`BoardReader::note`). When the patrol ends they go into the career's log
(`LogEvent::AtSea`), so the career history keeps them, one line an entry. Without a career the
window writes them itself (`opensh/src/window/sea_log.rs`), the kills from the mission's
debriefing. A save brings the page back as it was.
