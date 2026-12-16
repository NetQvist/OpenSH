# Repairs under shell fire (2026-12-12)

| | |
|-|-|
| **Status** | Confirmed for what the screen showed; times Likely (screenshot spacing) |
| **Provenance** | observed by an agent playing the original stock game (2026-12-12); stock data, set-up below. |

Observed by an agent playing the original stock game (2026-12-12): stock data, a Type VIIC
surfaced and stopped in calm sea, heading north, an armed merchant stopped broadside 900 m
ahead shelling it; "Maintain current orders" answered in the contact dialog; 1024×768; time
compression ×1 for every timed part (the game clock checked against real time); a
screenshot every 4–5 s with the damage page (F7) open. Realism first the default 29 %
(the Normal preset: "Realistic repair time" ticked), then 21 % with only that tick removed.
Interpretations are marked "(our note)".

## Damage page
- F7 opens "CREW/DAMAGE MANAGEMENT": the damage-control team box top left (one crew icon,
  ten empty slots, an "assigned to" line, a small boat outline in compartments), "HULL
  INTEGRITY" top right, the compartment boxes under the cutaway. Damage shows yellow; a
  repaired item loses its yellow.
- Dragging a crewman into the team's empty slots, or clicking the small outline, changed
  nothing visible: the team could not be filled or moved, so its effect was not seen.

### The damage page's detail (the observer, 2026-12-15)
Status: Likely (the observer's account).
- The team box shows the men only: no progress bar, no clock. Selecting a compartment fills
  the description area below with three columns headed "Comp. and Subsystems", "Status" and
  "hh/mm": the compartment and each damaged part, its state and the time left to repair it
  in hours and minutes. A "Flooding Recovery" line with a pump-out time appears while the
  room takes water. "Critical" and "Destroyed" print in red, the rest in the normal colour.
  The time shows only when there is a crew to do the work.
- No change to a part's picture on hover known (a highlight or a colour by damage).
- Picking a compartment (the observer, 2026-12-15, second answer): a click on its picture on
  the boat drawing, its repair icon or its tick box; hovering does nothing. The detail stays
  and updates live; a second click on the same repair icon clears it. Submerged, picking the
  bridge, deck gun or flak by its repair icon gives "Cannot repair this compartment while
  submerged!" (text 109).
- Per-compartment clocks exist: each damaged room inside the hull (radio room to stern
  torpedo room; not bridge, deck gun or flak) has a small repair clock with its icon, and a
  flooding clock with its icon while water comes in, just above and below the room's
  picture, placed by `data/Menu/cfg/game/damage_<n>.cfg` (stock `damage_0.cfg`, radio room:
  `[CLK_DAM0] Pos=507,498,20,12`, `[ICON_DAM0] Pos=508,517,20,32`, `[CLK_FL0]
  Pos=508,552,20,12`, `[ICON_FL0] Pos=507,573,20,32`). The flood clock counts down to the
  room being full, not dry. "No clock" meant the damage-team box only.
- The Flooding Recovery time follows the men in the room, not the pumps: about the water in
  the room over the rate its crew works it; a better-manned room clears faster; "Realistic
  repair time" slows it to about half. Printed as minutes and seconds followed by " sec".
  It ticks down steadily once the leak stops; depth does not change the rate, but water
  still coming in is not allowed for, so while a deep leak runs the time creeps up.
- The "Realistic repair time" realism option lengthens repairs. The packs' own repair
  option multiplies the shown time by about 60 (minutes in stock become hours).

## Getting damage
Observed by an agent playing the original stock game (2026-12-12), same set-up (confidence:
Confirmed for what the screen showed; the times are game-clock minutes after the merchant
opened fire at 12:00):
- The merchant opens fire at once ("SO: Enemy ship engaging us, sir!", "WE: We're under
  attack, sir!"). In one run no damage in the first 2–3 minutes; in the four runs the first
  damage came at 12:03–12:06, then in bursts every minute or two.
- Reports seen: Watch Tower, Hull, Forward Deck, Bow Quarters, Bow Torpedo, Stern Quarters,
  Electric Engines, Port Electric Engine, Compressor, Fuel Tank, Hydrophone, Radio, Radio
  Room, Command Room damaged; "CE: We're taking damage, sir!"; "CE: We have flooding, sir!"
  (twice at 12:06, the boat stopped on the surface at 5 m).
- Hull integrity: 93 % at 12:04, 83 % at 12:06 with the flooding, still 83 % at 12:09; in
  another run 90 % at 12:13. The boat was never lost and stayed level.

## Repair times
A time is from the shot where the damage line first shows to the shot where the
"repaired" line first shows, so it is an upper bound.

| Realism | Item | At most |
|---|---|---|
| 29 % (realistic repair on) | bow torpedo room | 10.6 s |
| 29 % | hydrophone | 8.2 s |
| 29 % | radio | 8.3 s |
| 29 % | radio room, command room | a few seconds |
| 21 % (off) | bow torpedo room | not timed (its damage line was missed) |

- No crew was seen walking to the place.
- Not repaired within 5–9 minutes, in both settings: the hull (integrity 90 %, 83 %), the
  forward deck, the electric engines (room and port engine), the compressor, the stern
  quarters. A fuel tank reported "intact" at once.
- Once, at ×8 compression (not timed): the watch tower damaged and repaired within the same
  game minute or the next.
- The damage came at random and could not be repeated, so the two settings were not
  compared on the same damage.
- Log wording (confidence: Confirmed for the text, the screenshots): a room's repair reads
  with the room's name ("CE: Diesel Engines repaired, sir!", "Radio Room repaired", "Bow
  Torpedo repaired"); an engine back in service "CE: Port Diesel Engine ready, sir!" and
  "CE: Stb Diesel Engine ready, sir!" (same or next game minute as the room's line, no
  damage line for the diesels seen in that run); "Fuel Tank damaged" followed at once by
  "Fuel Tank intact, sir!"; the hydrophone and the radio "repaired" (observed by an agent
  playing the original stock game, 2026-12-12; the sinking runs' screenshots,
  `notes/observed/combat/sinking.md`).
  Which items say "ready", "intact" or "repaired" matches the word in the data's voice
  line names for those items (`…_ready`, `…_intact`, `…_repaired`) (our note).

## Who was where (the damage page, surfaced VIIC)
Observed by an agent playing the original stock game (2026-12-12), on the damage page at the
start and during the runs (confidence: Confirmed): nobody in the electric engine room, the
stern quarters, the flak or on the deck casing; the stern torpedo room, diesel room,
command room, sonar/radio, bow quarters and bow torpedo room manned; the bridge 1 + 4; the
damage-control team one man with ten empty slots. The leader seats of the working rooms
were empty.

## Comparison with OpenSH (our note)
- OpenSH's pace (`documentation/simulation/damage-control.md`, "Damage control"; the observer, 2026-12-12):
  `base_time(d)` = 150 s × d (+ 30 s × the share beyond 70 %) for a full fresh compartment
  crew, stock, realistic repair off; ×2 with it on.
- Like with like: these runs had realistic repair **on** (29 %), the stock rosters' team is
  empty (as seen) and the rooms were fully manned. A repair within 8–11 s with it on is
  damage of about 2.7–3.5 % on the curve (300 s × d); the observer's "10 s at about 7 %"
  holds for realistic repair **off** (150 s × 0.067 = 10 s). The two agree if the shell
  hits that were repaired quickly did only light damage to those items; the damage size
  could not be read, so this neither confirms nor refutes the factor 2.
- The earlier mismatch (OpenSH's quick repairs of 17–55 s against about 10 s observed)
  came from the old model (one minute per `TimeRecovery` class for a whole repair with
  realistic repair on, so a class-1 item at 30 % took 18 s and a class-3 item 54 s); on the
  new curve the same items at 30 % take 90 s with realistic repair on, and only small damage
  goes as fast as observed.
- OpenSH's own run of this set-up (`opensh-sim/tests/it/real_shelling.rs`, stock, default
  realism, four seeds, with the AI guns' ranging and casing hits no longer reaching the
  tower's gear): first damage 73–232 s (observed 3–6 min); hull 1.00 at 2 min, 0.90–1.00 at
  5 min, 0.82–1.00 at 10 min (observed 83–93 %); the items damaged are mostly inside the
  hull (fuel tank, batteries, diesels, pumps, tubes, radio, radar, hydrophone) plus the
  compartments themselves, now reported as rooms; the tower's gear (periscopes, aerials,
  flak) only from tower hits, which the original reported as "Watch Tower" alone. Before
  these changes the same run had the first damage at 31–64 s and the hull 0.88–0.96 at
  10 min, with about four in ten reports from the bridge's gear and the guns.
- Explained by manning: the items that stayed damaged for 5–9 minutes (electric engines,
  the port electric engine, compressor, stern quarters, forward deck) are exactly those in
  places nobody was in on the surface (electric room, stern quarters, deck casing; see
  "Who was where"), while the items repaired within about 10 s sat in manned rooms (bow
  torpedo room, hydrophone and radio in the sonar/radio room, command room). This agrees
  with OpenSH's rule that an unmanned compartment repairs nothing (`opensh-sim/src/damage/
  repair.rs`, the observer) and with no team being sent. The hull's integrity is not repaired
  at sea (manual) and agrees.
- OpenSH's own run of the manning pattern (2026-12-15, `opensh-sim` test
  `real_damage_control_long_lasting_damage_where_nobody_works`, the slice's VIIC surfaced
  with each set's data crew, realistic repair on): light damage in the manned rooms is
  repaired in 8–9 s, the electric room, compressor, motors, stern quarters and deck casing
  stay damaged. Two differences found on the way: the bridge officer's share in the deck
  stations repaired the empty deck casing slowly (now only a living man at the place
  repairs), and OpenSH started a mission with the gun crews at the deck gun and the flak,
  where these runs showed the casing and the flak empty (now they start in the bow
  quarters, `notes/content/rules/crew.md`). The "Forward Deck" and "Watch Tower" reports
  now have structure behind them: the `DeckGun` and `TowerWatch` zones
  (`notes/content/rules/damage-zones.md`); in the same test the tower's zone at 3 % is
  repaired by the watch within 11 s and the forward deck's at 10 % stays damaged.
- To observe: a repair of known damage (from a saved game) with the setting on and off; the
  same with the room short of men and with the team filled; whether two items of one room
  (hydrophone and radio) are repaired together or one after the other.
