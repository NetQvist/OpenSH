# Repairs under shell fire (2026-12-12)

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

## Comparison with OpenSH (our note)
- OpenSH's pace (`documentation/simulation/damage.md`, "Damage control"; the owner, 2026-12-12):
  `base_time(d)` = 150 s × d (+ 30 s × the share beyond 70 %) for a full fresh compartment
  crew, stock, realistic repair off; ×2 with it on.
- Like with like: these runs had realistic repair **on** (29 %), the stock rosters' team is
  empty (as seen) and the rooms were fully manned. A repair within 8–11 s with it on is
  damage of about 2.7–3.5 % on the curve (300 s × d); the owner's "10 s at about 7 %"
  holds for realistic repair **off** (150 s × 0.067 = 10 s). The two agree if the shell
  hits that were repaired quickly did only light damage to those items; the damage size
  could not be read, so this neither confirms nor refutes the factor 2.
- The earlier mismatch (OpenSH's quick repairs of 17–55 s against about 10 s observed)
  came from the old model (one minute per `TimeRecovery` class for a whole repair with
  realistic repair on, so a class-1 item at 30 % took 18 s and a class-3 item 54 s); on the
  new curve the same items at 30 % take 90 s with realistic repair on, and only small damage
  goes as fast as observed.
- OpenSH's own run of this set-up (`opensh-sim/tests/it/real_shelling.rs`, stock, default
  realism, four seeds, after the change): the shells damage the bridge items (aerials,
  warning receiver: 60–200 hit points) and the guns, which are repaired 34–270 s after the
  report (one job at a time on the bridge, so a second item waits); none of the items seen
  repaired quickly here (torpedo room, hydrophone, radio, inside the hull) was damaged. So
  like with like cannot be compared on the same items yet: our shells hit other places, and
  hard (tens of per cent of a small item), while the observed quick repairs need light
  damage.
- Not explained: the electric engines, compressor, stern quarters and forward deck staying
  damaged for 5–9 minutes. On OpenSH's curve a single item or a compartment's
  structure is repaired within about 5½ min with realistic repair on (whole: 2 × 159 s),
  unless nobody works there (an unmanned compartment does not repair,
  the owner); whether the electric room and the stern quarters were manned on the surface
  was not seen. The hull's integrity is not repaired at sea (manual) and agrees.
- To observe: a repair of known damage (from a saved game) with the setting on and off; the
  same with the room short of men and with the team filled.
