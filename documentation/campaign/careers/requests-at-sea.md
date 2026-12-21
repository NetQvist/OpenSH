# Campaign: careers, requests and outcomes at sea

## Requests and outcomes at sea (`career::requests`, `career::hq`)

One mechanism for all three sets; each set offers what its data carries
(`CareerSwitches::from_texts`, from the menu strings, *data*). The packs' patch settings file holds no
switch for these (only `Val1`..`Val24`), so the strings decide:
the grid-change answers 2920–2925 and the abandon lines 2905 / 4809 are in OAE and GWX, not
stock; the graded status answers 4835–4862 in the packs. The
interface sends `PatrolRequest`s to the simulation thread with the orders (`BoardReader::request` → `SimControl::Patrol`: the radio man's menu and the dock prompt, `game/hud.md`); after the tick they arrive for, the
game's `CareerRun::request` carries them out (`PatrolStreamer::after_tick`). The shares are *guesses* (`open-values.md`).
The board (`PatrolBoard`, posted at least once per simulated second) holds the radio log as
a shared `Arc` slice, copied from the patrol's log only when a message arrived.

- **The day on station** (shared): "Patrol grid X for 24 hours" counts the time inside the
  orders' square (`STATION_HOURS`: "about a day expected in it"); it is
  also what a grid request needs first.
- **A new patrol grid** (`GridChange`, packs): asked surfaced (else "We must surface to
  transmit.", ours), once a patrol (2921), after the first grid's day on station (2920),
  with more than half the fuel (2924); acknowledged (2925); about two hours later
  (`GridRules::answer_min` 120) refused with 50 % (2922) or granted: "New patrol grid XXXX
  assigned." (2923, `XXXX` filled), the grid drawn from the flotilla's pool for the date
  (`Flotilla::patrol_grid`, a later patrol number, not the current grid). The new grid is an
  objective "Patrol new grid Y" and the map's goal; reaching it counts as patrolling it
  and headquarters orders the boat home (the packs' 4837, else ours). Saved as
  `career.grid_change` in the patrol save.
- **Abandon ship** (`Abandon`, packs): the order is irreversible ("Abandon U-boat!", 2905);
  at the next surfaced check the charges are set ("Prepare to abandon U-boat!", 4809; the
  packs' 566 "Scuttling charges set! 10 minutes ..."), 10 minutes later the boat is gone:
  up to half the men are lost (rolled; marked dead for `Career::crew_returned`), and with a
  chance equal to the hull integrity when the charges were set (the straight proportion and
  the up-to-half losses are *ours*) a U-boat picks up the rest: the patrol ends (hull 0,
  not lost), the career ends (`Rescued`, saved as `Ended=rescued`) and a new one starts
  from the loss date (the packs' rule): `CareerData::new_career_from`, the same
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
  the radio page's "Send Status Report"): sent surfaced with the radio aerial up ("Report
  sent!", 4811; submerged or the aerial down "Could not send report!", 4812: *ours*, as the
  grid request; `simulation/fittings.md`). Headquarters answers it exactly once, late
  (`hq::StatusReplies`, `hq::status_reply_delay`): from 10 minutes after the report a check
  every 91 s of game time answers with 6 in 100, the first check at 60 minutes or later
  always (*reference*; the checks' phase against the report is ours): the first possible
  answer at about 10.6 minutes, half within about 27 minutes, about 1 in 8 at the hour. At
  most one report per two hours is answered; a report inside that time (or while an answer
  waits) gets none; the pending answer is saved with the patrol. The line is chosen when the
  answer comes:
  - Stock: "Be more aggressive!" (4197) while the patrol has sunk no enemy tonnage, "Keep
    up the good work!" (4198) with tonnage.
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
  sent surfaced as the status report; in the packs headquarters acknowledges it with
  "Short-signal received. Expect next status- and weather- news in 24h." (4853,
  `hq::weather_reply`, *ours*); nothing else follows (`simulation/sensors-light-weather.md` Weather).
- **Report contacts** (`NearestContact`, stock; the world's): the nearest contact report
  heard that still stands (the data's decay times of important and opportunity radio
  contacts, `Contacts.cfg`), from the boat: "Nearest radio contact at bearing BBB, range
  R.R Km!" (4809, true bearing; the reported position, not moved on: *ours*), else "No
  radio messages received!" (4810). The reports heard are not saved: a loaded patrol has
  heard none.
