# Campaign: careers, requests and outcomes at sea

## Requests and outcomes at sea (`career::requests`, `career::hq`)

One mechanism for all three sets; each set offers what its data carries
(`CareerSwitches::from_texts`, from the menu strings, *data*). The packs' patch settings file holds no
switch for these (only `Val1`..`Val24`), so the strings decide:
the grid-change answers 2920–2925 and the abandon lines 2905 / 4809 are in OAE and GWX, not
stock; the graded status answers 4835–4862 in the packs. The
interface sends `PatrolRequest`s to the simulation thread with the orders (`BoardReader::request` → `SimControl::Patrol`: the radio man's menu and the dock prompt, `game/hud.md`); after the tick they arrive for, the
game's `CareerRun::request` carries them out (`PatrolStreamer::after_tick`). The values are
*reference* unless marked (`open-values/career.md`).
The board (`PatrolBoard`, posted at least once per simulated second) holds the radio log as
a shared `Arc` slice, copied from the patrol's log only when a message arrived.
`CareerRun::request` returns whether a message went out by radio: a status or weather
report sent, or a grid request taken (any answer, the depth gauge at 10 m or less). Each
such message raises the enemy's air strike probability (`WorldRun::radio_sent`,
`campaign/living-world.md`); a request refused for depth, or one the set does not offer,
sends nothing.

- **The day on station** (shared): "Patrol grid X for 24 hours" counts the time inside the
  orders' square (`STATION_HOURS`: "about a day expected in it"); it is
  also what a grid request needs first.
- **A new patrol grid** (`GridChange`, `GridRules`, packs): taken with the depth gauge (the
  keel depth) at 10 m or less (`GRID_REQUEST_MAX_GAUGE_M`); deeper (or without a reading)
  nothing is asked and OpenSH answers "Surface first to send." (90207, *ours*). A request
  taken is acknowledged at once ("Wait...", 2925); its answer is decided then, in this
  order: the patrol's request spent already (2921); the first grid's day on station not
  done (2920); fuel at or below half (2924, `GRID_REQUEST_MIN_FUEL`). A request that passes
  the checks is spent for the patrol, then refused 1 in 4 (2922, `GRID_REFUSE_ONE_IN`), else
  granted (2923, `XXXX` filled). Every answer, refusals included, comes when the hour
  counter reaches the request's hour + 2 (`GridRules::answer_due`: the start of the second
  full hour, 61 to 120 minutes later), at the first check at or after it, so a long step at
  high compression or a month's end loses none. The new grid comes from the data profile's
  table (`[GRID CHANGE] Areas`, `GridAreas`; `game/data-profile.md`): the row of the
  current grid's letters (the longest matching key, else the `*` row), the pick starting at
  a random entry and stepping on past the current grid, so the entry after the current one
  is twice as likely as each other. No profile ships a table, so the new grid comes from
  the flotilla's pool for the date (`Flotilla::patrol_grid`, a later patrol number, not
  the current grid); no grid at all: refused (2922). A grant orders the patrol to the new
  grid (`requests::reset_objectives`): both objectives start again ("Reach grid Y", then
  "Patrol grid Y for 24 hours"), the map's goal moves, and headquarters orders the boat
  home only when the new grid is patrolled (the patrol report then counts the new grid's
  objectives). Saved as `career.grid_change` in the patrol save (spent, the answers to
  come, the granted grid); a loaded patrol gets the granted grid back as the save is read,
  before any check (`CareerRun::load_state`, `requests::restore_granted`), so the first
  check after the load already tests the granted square.
- **Abandon ship** (`Abandon`, `AbandonRules`, packs): the order is irreversible ("Abandon
  U-boat!", 2905). The charges are set at the next patrol report: the reports fall every
  120 minutes from the departure (`PATROL_REPORT_GAP_MIN`; the phase from the departure is
  *ours*), surfaced or not ("Prepare to abandon U-boat!", 4809; the packs' 566 "Scuttling
  charges set! 10 minutes ..."). 10 minutes later (`SCUTTLE_MIN`, counted in campaign
  minutes, so across midnight too) the boat is gone: of the living men (the dead are never
  counted again) round(living × u / 256) are lost, `u` uniform in 0..255
  (`CREW_SHARE_STEPS`, `requests::men_lost`), the rest saved; the lost are marked dead and
  booked in the career (`Career::crew_returned`). The hull is left at 2 hit points
  (`SCUTTLE_HIT_POINTS`, *reference*; `CareerRun::take_scuttled`, applied by the game to
  the boat after the check, a hull already worse kept as it is), and the patrol ends as
  boat lost.
  With a chance equal to the hull integrity when the charges were set (*ours*) a U-boat
  picks the men up: the career ends (`Rescued`, saved as `Ended=rescued`) and a new one
  starts from the loss date (the packs' rule): `CareerData::new_career_from`, the same
  captain, flotilla and realism, the flotilla's dated entry in effect (its boat and
  starting renown), the first patrol leaving the next day (*ours*), written as a new save
  beside the old one (it appears in the careers list); otherwise the enemy does and the
  career ends (`Captured`). Sunk by the enemy before the charges go off: the boat is lost
  as usual. Saved as `abandon.*`.
- **Surrender** is no request: it is how leaving a mission at sea through the pause menu
  ends while an enemy has the boat detected ("U-Boat surrenders.", 568; `game/patrols.md`,
  "Leaving a mission"). Leaving a career patrol at sea, abandoned or surrendered, records
  nothing in the career (the career save stays as last written); whether a surrender has
  a lasting career effect is open (`open-values.md`). The pause page's Exit
  Patrol on a patrol still going posts
  `PatrolRequest::LeaveAtSea` (`Shell::leave_patrol_at_sea`); submerged it is ignored and the
  game goes on. With a base in reach (`CareerRun::reach`) the patrol ends there as "Dock at",
  completed. Without, the patrol is booked in full (kills, tonnage and renown of ships and
  aircraft, crew experience, medal and rank tests) but not completed (no `CompletedPatrol`, no
  crew point for the patrol, no completed-patrol awards) and the boat returns home to the
  next orders; at 100 % realism (`realism_scale` 1) the career is then abandoned
  (`CareerEnd::Abandoned`, saved as `Ended=abandoned`). Saving and exiting is no leaving.
- **Ending at a port**: docked at a home base or a foreign port open on the date
  (`living-world.md`, "Resupply"; any friendly base), `EndAtPort`
  ends the patrol there as at home: the record names the port, the next orders follow the
  career's base rules (the flotilla's base for the date).
- **Headquarters' replies** (`hq::replies`): nothing is sent when a ship sinks. OpenSH's
  own extra `hq_sinking_replies` (off in Faithful, on in OpenSH+; `simulation/fidelity.md`)
  adds a line as each sinking is counted, in the packs: a new tonnage category of the patrol
  (20 000 … 100 000 t, 4838–4842), else a single sinking over 15 000 / 10 000 / 2 000 t
  (4843–4850, rolled), or "only sink hostile ships" (4835) for a neutral or own-side ship
  (the grades are the lines' own comments, *data*; when they come is ours). Stock has none
  of these lines.
- **Status report** (`StatusReport`, all sets; the radio man's "Send patrol report" and
  the radio page's "Send Status Report"): sent surfaced with the radio aerial up: the report
  itself, then "Report sent!" (4811). The report (`career::sea_log::status_report`) is the
  heading (4170), the date, the boat and her grid (4171), the torpedoes aboard, tubes, reserves
  and outside stores (4172), then, each only when there are any, the tankers (4173: classes of
  `UnitType` 101), the cargo ships (4174: the other merchants) and the warships sunk (4175) and
  the tonnage (4176); submarines sunk have no line. Submerged or with the aerial down:
  "Could not send report!" (4812: *ours*, as the grid request; `simulation/fittings.md`).
  These lines go to the radio page's sent list (`board::sent_line`), headquarters' answers to
  the received list. Headquarters answers
  it exactly once, late
  (`hq::StatusReplies`, `hq::status_reply_delay`): from 10 minutes after the report a check
  every 91 s of game time answers with 6 in 100, the first check at 60 minutes or later
  always (*reference*; the checks' phase against the report is ours): the first possible
  answer at about 10.6 minutes, half within about 27 minutes, about 1 in 8 at the hour. At
  most one report per two hours is answered; a report inside that time (or while an answer
  waits) gets none; the pending answer is saved with the patrol.
  - Stock (`hq::StockAnswer`, chosen as the report is sent, *reference*): "Return to base!"
    (4199) with no torpedo left aboard, whatever was sunk; else "Be more aggressive!" (4197)
    while the patrol has sunk no enemy tonnage, "Keep up the good work!" (4198) with tonnage.
  - The packs (`hq::status_answer_kind`, one seeded decision; the odds *reference*): 1 in
    16 "Error in transmission! Repeat last message!" (4836). In trouble (the hull integrity
    below `[HQ REPLIES] HullTrouble` or the fuel below `FuelTrouble`, both 0.5 / 0.25,
    *guess*: the tunables `hq.hull_trouble`, `hq.fuel_trouble`; a run's override wins over
    the profile) half the time the trouble line: the hull's (4834, which neither pack has:
    the fuel line stands in) before the fuel's ("Start return!", 4837). Then by the patrol's
    tonnage (enemy ships add, neutral and own-side ships take theirs off, *ours*; the
    tonnage class is 0 under 1 000 t, else 1 + whole 20 000 t steps, at most 6): with
    tonnage, from class 2 (20 000 t) the class line (4838 + class − 2: 45 000 t gives 4839,
    65 000 t 4840); else 1 in `AcknowledgementOneIn` a plain acknowledgement (4851–4858);
    else from 15 000 t 4843–4844, from 10 000 t 4845–4846, from 5 000 t 4847–4850, under
    2 000 t an acknowledgement, between 2 000 and 4 999 t 4847–4850 with `SmallBandShare`,
    else an acknowledgement (OAE 8 and 3/4, GWX 4 and 1/2: the profile's `[HQ REPLIES]`).
    Below zero: "Engage hostile shipping only" (4835). No tonnage: in trouble an
    acknowledgement, else "results must improve" (4859–4862) with 1 in 2^(class + 1),
    else an acknowledgement. Nothing is kept from one answer to the next: the tonnage is
    always the whole patrol's. A line the set lacks altogether falls back to stock's
    answer (*ours*).
- **Weather report** (`WeatherReport`, all sets; the radio man's "Send weather report"):
  sent surfaced as the status report (its line in the radio page's sent list); in the
  packs headquarters acknowledges it with
  "Short-signal received. Expect next status- and weather- news in 24h." (4853,
  `hq::weather_reply`, *ours*); nothing else follows (`simulation/sensors-light-weather.md` Weather).
- **Report contacts** (`NearestContact`, stock; the world's): the nearest contact report
  heard that still stands (the data's decay times of important and opportunity radio
  contacts, `Contacts.cfg`), from the boat: "Nearest radio contact at bearing BBB, range
  R.R Km!" (4809, bearing off the bow; the reported position, not moved on: *ours*), else "No
  radio messages received!" (4810). The reports heard are not saved: a loaded patrol has
  heard none.
