# Collisions

## Collisions

Module `collision` (`src/crates/opensh-sim/src/collision.rs`), run after physics.
- *Shapes*: every live ship and submarine is an oriented box, length × beam at its heading
  *(data: cfg Length/Width)*. Vertically a ship runs from its keel (`−draught`) to 0.8 ×
  draught above the waterline *(guess)*; a submarine from its keel to its tower top above
  the surfaced waterline, from the boat's model (`SubmarineParams::tower_height`: the
  highest point of the tower carrying the periscopes, masts left out; stock VIIC 5.72 m
  *(data)*; a class without a model 4.7 m *(historical, VIIC)*). So a deep boat passes
  under a keel and a boat at periscope depth (stock VIIC tower top 1.75 m down) is hit by a
  ship of more than 1.75 m draught. The data's `.zon` damage boxes are not used yet: they sit in the model's node
  space (`notes/formats/zon.md`), so they need the `.dat` node transforms first (not cheap;
  left for when the scene graph is available to the simulation).
- *Detection*: broad phase: the pairs of centres within twice the largest half-diagonal
  (`broad::SweepIndex::pairs`, in the order of a loop over every pair), then the pair's own
  horizontal distance (sum of its half-diagonals); separating axes on the two rectangles
  plus the vertical overlap.
- *Response*: the bodies are pushed apart along the axis of least overlap, by inverse mass
  (a vertical contact moves only the submarine: ships never heave). The closing velocity
  along that axis exchanges an inelastic impulse (restitution 0.1, *guess*), applied to each
  body's speed along its heading (no sway state: the lateral part is lost).
- *Damage*, once per contact (`state.collisions` keeps the pairs in contact; the push runs
  every tick): impact energy `½·μ·v_n²` (μ reduced mass) at the contact point, as a
  non-explosive contact hit of charge `E / 10 kJ` through the damage model (hit points,
  breach and flooding of the compartments at that point, no critical roll). A bow takes 10 %
  of it (crumple zone), a side all of it *(guess)*. Calibration *(guess vs history)*: a
  14 000 t merchant ramming a surfaced VIIC beam-on at 12 kt (6.2 m/s closing, 14 MJ)
  breaks it; at 4 kt the boat loses 21 % integrity. Impacts below 50 kJ only push.
  A boat in a collision with a ship takes its hull damage × `Tuning::boat_collision_factor`
  (*data*: the packs' patch settings file `Val17`, OAE 16, GWX 8; stock 1; `opensh::profile` reads
  it, with the profile key `[REPAIR] BoatCollisionFactor` as the stand-in when the file is
  missing); the ship's damage is unchanged. Test
  `the_collision_factor_scales_the_boats_damage_only` (2 kt ram: the boat loses 0.038 at
  factor 1, 0.307 at 8).
- *Event*: `SimEventKind::Collision { a, b, speed }` (closing speed, m/s) once per contact;
  `Damaged` for each unit damaged; attention `Collision { other }` for the player.
- *Sea floor*: see "Sea floor" (`seabed`).

Tests (`tests/collision.rs`): head-on 8 + 8 kt (two 14 000 t cargo ships, 8.2 m/s
closing): both stop and back off slightly, integrity 0.32 each, both afloat; glancing
(parallel, 0.13 m/s closing): integrity 0.998; a cargo ship crossing over a boat at 30 m
keel: no contact; at periscope depth (keel 12 m): hit and broken.
