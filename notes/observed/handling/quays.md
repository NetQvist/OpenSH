# Quays: OpenSH's boat passing through a quay wall

| | |
|-|-|
| **Status** | Confirmed (a screenshot of OpenSH); a report of OpenSH's behaviour, not of the original's |
| **Provenance** | the observer, 2026-12-18 (OpenSH, a harbour scene); the screenshot was not kept in the repository. |

The observer, 2026-12-18: "collision detection in harbours is clearly not working". The
screenshot shows a surfaced Type VIIC in a harbour with the after third of her hull (the
stern planes and screws) driven straight through a quay wall: the hull passes into the
wooden-piled quay and under the paved pier, with no stop, no damage and no grinding.

Cause (OpenSH): the harbours' quays and piers were drawn only. The simulation's hulls met
other hulls, the sea floor of the world relief (1 km grid, deep water in the harbour
basins) and nets, but no harbour piece: the placed library pieces of `Terrain/Locations`
never reached the simulation, and the pieces have no collision data of their own (the
harbour kit library file has no `.zon` in any set).

Since then (2026-12-18) the quays, piers and pens stop a hull at their faces by the
specification's rule for land (twoteam/behaviour_spec_two_team.md 6.18 (A));
`documentation/simulation/collisions.md`, "Quays and piers". Headless stills of the same
situation before and after (the VIIC backed at half astern into a Kiel quay, stock and
GWX): `tools/local/game/look/piercollide/` (local only).
