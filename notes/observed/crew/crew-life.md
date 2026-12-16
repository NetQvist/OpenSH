# The crew aboard (the observer's account)

| | |
|-|-|
| **Status** | Confirmed as the observer's description of the original; details (timings, which man does what) not observed |
| **Provenance** | The observer's account of the original game, 2026-12-13 (relayed by the coordinator). No screenshots. |

## What the observer describes

- **Reactions and faces:** the men look up, brace and flinch under depth charges, shake with
  the hull and turn to the captain; their faces show fatigue and morale.
- **Lip-sync:** the officers speak their reports with their mouths moving in time. Almost every
  report has a spoken line.
- **Moving single men:** on the crew page any sailor is dragged between compartments, the
  watches and the repair team.
- **The dead:** they stay marked in their place until cleared; their places are filled again
  in port.
- **Interiors:** the original has only three walk-around rooms: the control room, the conning
  tower attack station and the radio and sound room. Everything else (torpedo rooms, engines,
  quarters) is a 2D page.

## Our reading (our note)

- "Turn to the captain" fits the stations' state graphs' `Camera on` / `off` branches (with
  `EyeballSetTarget CrtCamera`): a man turns to the player's eye when it is on him
  (`documentation/rendering/animation-crew.md`, "Crew figures").
- "Faces show fatigue and morale": the graphs set the expression only for the boat's
  situation; the morale and fatigue on the face are ours (`documentation/open-values.md`).
- "Filled again in port": the career's barracks replaces the dead after a patrol
  (`documentation/campaign/README.md`).
- The 2D pages for the other compartments are the crew page's boxes (engines, quarters,
  torpedo rooms) and the weapons page (`Page torpedo`) for the torpedo rooms' loads.

## Follow-up answers (the observer, 2026-12-13)
- A station with too few men is in the "None" state and does not work: the deck gun needs
  at least two men (an estimate from play), more men load faster; the flak mounts the same.
- Burying the dead: at sea, surfaced only, after the crew page's confirmation "Bury dead
  crew?"; submerged the page refuses. Unburied dead keep their places until port.
- The damage-control team has a leader and 10 places (the observed Type VIIC page).
Details: `crew-screen.md`, "The observer's answers".
