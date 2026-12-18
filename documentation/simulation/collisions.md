# Collisions

## Collisions

Module `collision` (`src/crates/opensh-sim/src/collision.rs`), run after physics.
- *Hulls* (`collision::hull`): a ship or submarine class's hull is the set of its model's
  `.zon` damage boxes *(data)*: every `…ZonesCtrl` box, placed in model space through the
  `.dat`'s node chain as the fire zones and the keel place them
  (`fire::data::placed_boxes`), each with its zone id (`Zones.cfg` `[Zones List]`). Left
  out *(ours)*: boxes thinner than 5 cm, boxes reaching beyond 1.5 half beams or 1.2 half
  lengths of the cfg hull (a few models carry one far off the hull), and a whole set of
  boxes that does not reach a quarter of the cfg draught under the waterline (the Type II
  boats' boxes all lie 4–5 m above it in every set; three pack liners' boxes start at the waterline). Such a class,
  and a class without a `.zon`, keeps one box: length × beam at its heading *(data: cfg
  Length/Width)*, vertically from the keel (`−draught`) to 0.8 × draught above the
  waterline *(guess)*, a submarine from its keel to its tower top
  (`SubmarineParams::tower_height`, stock VIIC 5.72 m *(data)*, 4.7 m without a model
  *(historical)*). Every box stands upright at the unit's heading (pitch and roll left
  out). Loaded per model at mission load and for units added later (`hull::equip`,
  `equip_units`; a restore equips again, nothing is saved). The stock VIIC's boxes reach
  from 3.9 m under to 3.3 m over the surfaced waterline, so at periscope depth (keel 12 m)
  her highest box is 2.9 m down: a ship of more than 2.9 m draught strikes her there, a
  deep boat passes under every keel.
- *Detection*: broad phase: the pairs of centres within twice the largest half-diagonal of
  the hulls' bounds that have a hull in play (`detail`; two hulls out of play pass through
  each other), in the order of a loop over every pair: each hull in play looks up the others
  in an index of every hull (`broad::SweepIndex::query`), or, with at most 8 hulls in play
  (`FEW_IN_PLAY`, *our choice*), tests directly the hulls out of play close enough to touch
  one (a hull's bound lies within its class's extent of its origin; only those get a
  shape); then the pair's horizontal distance, then separating axes on the two bounds (the bound of
  each hull's boxes) plus the vertical overlap. Only such a close pair tests boxes: each
  hull's boxes that reach the other's bound, against each other (separating axes on the
  two rectangles and the vertical overlap). Two ships out of play never collide
  (`detail-levels.md`, "Detail levels"); a pair with at least one unit in full detail does.
- *Contact*: the deepest pair of touching boxes (the one needing the largest move to part)
  gives the normal, the depth and the contact point (halfway between the two boxes'
  nearest points, at the middle of their vertical overlap); the struck zones of each hull
  are its boxes touching any box of the other.
- *Response* (twoteam/behaviour_spec_two_team.md 6.18 (A)): the bodies are pushed apart along
  that pair's axis of least overlap, by inverse mass (a vertical contact moves only the
  submarine: ships never heave). The closing velocity along that axis exchanges a bounce with
  restitution `e`, the lower of the two hulls' `ColisionableObject` `Rebound` *(data: 0.45 on
  nearly every hull of every set that has one; read as the restitution, Likely by its name)*,
  0.1 for a hull without one *(guess)*; a second push along the hulls' slide opposes it, at
  most 0.4 times the bounce and at most a tenth of what would stop the slide at once
  (`FRICTION_SHARE`, `FRICTION_STOP`). Both act at the contact point: each hull's turn rate
  changes by the push's moment over its own inertia (a box of its length and beam about the
  vertical, *ours*), so a glancing blow drags and turns both hulls. The part of each push
  along the heading changes the speed; there is no sway state, so the sideways part is lost
  (the item keeps it: not built).
- *Damage*, once per contact (`state.collisions` keeps the pairs in contact; the push runs
  every tick): the energy of motion the pair loses in the bounce and the slide (relative
  motion, reduced mass) × the set's `Collision Factor` (`Zones.cfg` `[Global Params]`; no set
  has the line, so 10, `COLLISION_FACTOR`, read by `hull::collision_factor`) ÷ each hull's own
  mass is that hull's figure (J/kg): both share one energy, the lighter takes the larger
  damage, with no reduced mass, no bow-on discount and no energy floor (6.18 (A)). A hull is
  damaged only when its figure exceeds 0.1 (`DAMAGE_FLOOR`; A? the unit). Its charge is 8 ×
  the figure (`CHARGE_PER_FIGURE`, *ours*, calibrated by damage as the item asks: an 800 t
  boat takes the charge of the earlier `E / 10 kJ`, so a 14 000 t merchant ramming a
  surfaced VIIC beam-on at 12 kt still breaks her, while the merchant now takes about a
  seventeenth of the boat's), a non-explosive charge at the contact point
  (`damage::hull_collision_hit`): the hull's hit points and a hole there, no critical roll.
  The struck zones share the hull's charge, one equal share per zone id
  *(ours)*: a ship's keel zones (`Category=Keel`) load her keel with their shares (a ram
  amidships can break her back, "Keel" in `damage.md`), and each struck zone's share
  reaches the burn zones at its box (`fire::hit`: a ram can start a fire); a boat's
  compartment zones (`Zones.cfg` ids 24–42, `BOAT_COMPARTMENTS`) take their shares on the
  compartment's structure, equipment zones (an item's zone id: bow planes, tubes,
  periscopes, screws…) on those items, any other box on the compartment under it. A
  hull without boxes takes the charge at the contact point only. A boat in a collision with
  a ship takes its hull damage × `Tuning::boat_collision_factor` (*data*: the packs' patch
  settings file `Val17`, OAE 16, GWX 8; stock 1; `opensh::profile` reads it, with the
  profile key `[REPAIR] BoatCollisionFactor` as the stand-in when the file is missing);
  the ship's damage is unchanged. Not built: the item's "small blast" radii (A?: about 1 m and
  5 m) and the rule that the first hull of a pair is damaged only when the second's figure
  also exceeds 0.1 (A?, which hull is first not settled).
- *Event*: `SimEventKind::Collision { a, b, speed }` (closing speed, m/s) once per contact;
  `Damaged` for each unit damaged; attention `Collision { other }` for the player.
- *Sea floor*: see "Sea floor" (`seabed`); quays and piers: "Quays and piers" below.

Real-data tests (`tests/it/real_collision.rs`, ignored; all three sets):
- `real_collision_hull_boxes`: hulls from the boxes for stock 53 of the 56 ship and boat
  classes with boxes (3670 boxes), OAE 201 of 206, GWX 184 of 194; the boxes' span is a
  median 0.98 of the cfg length; the VIIC's carry her bow and stern torpedo rooms' zones.
- `real_collision_bow_and_stern_rams_strike_different_zones`: a destroyer (`DDFletcher`)
  rams the stopped surfaced VIIC beam-on at 10 kt (5.1 m/s closing) 22 m forward of her
  midships, then 22 m aft: the bow ram strikes the bow torpedo room and an item in it, the
  stern ram the stern room (OAE the electric motor room next to it); integrity left 0.29
  / 0.39 stock, 0.46 / 0.46 the packs.
- `real_collision_glancing_blow_against_beam_on`: the destroyer at 12 kt beam-on (6.2 m/s
  closing) costs the boat 0.87–0.92 of her integrity; 12° off her course (1.4 m/s
  closing) 0.11–0.29.
- `real_collision_dived_boat_struck_by_a_keel`: a C2 (`KLS`) at 9 kt over the VIIC at
  periscope depth strikes her tower and the compartments under it and drives her down
  (integrity 0 in every set: lost); with the keel at 30 m no contact.
- `real_collision_save_round_trip_and_determinism`: saved while the hulls touch, restored
  and run on 20 s equal to the unsaved run; the same ram twice is the same.

Cost (`stress_sim_tick_41_units`, the stock/OAE/GWX convoy mission, release, interleaved
runs under the bench lock, machine shared): the collision step 2.7–4.6 µs a tick with the
cfg boxes, 3.3–4.8 µs with the data's hulls (the same within the noise; boxes are tested
only for pairs whose bounds touch); the whole tick and the contacts gained and lost
unchanged.

No collision or ram between hulls has been observed in the original (`OpenSHData` has
only the boat running aground, "Sea floor"). The observer saw OpenSH's surfaced VIIC pass
stern first through a quay wall with no stop and no damage before the harbours' quays
had any collision (`notes/observed/handling/quays.md`); "Quays and piers" below.

Tests (`tests/it/collision.rs`, hulls without boxes): head-on 8 + 8 kt (two 14 000 t cargo ships, 8.2 m/s
closing): both stop and back off slightly, integrity 0.32 each, both afloat; glancing
(parallel, 0.13 m/s closing): integrity 0.998; a cargo ship crossing over a boat at 30 m
keel: no contact; at periscope depth (keel 12 m): hit and broken.

## Quays and piers

Module `collision::statics` (`src/crates/opensh-sim/src/collision/statics.rs`), run at the
end of the collision step: the hulls against the harbours' fixed structures (quays,
piers, moles, breakwaters, pens, piles).
- *Source*: `collision::statics::set_source(state, Some(Arc<dyn StaticSource>))`;
  `StaticSource::walls_near(x, z, radius, out)` gives the walls near a mission-frame point:
  upright faces, each a horizontal segment, the side it looks to (its normal: the water's
  side) and a vertical span from sea level. No source (the default) = no walls. Tests use
  `WallList`; the game fills it from the harbours' placed pieces as they are drawn
  (`game/sea-floor-and-hazards.md`, "Quays and piers"). A source must be deterministic.
- *Detection*: every live ship and submarine in play (`detail`) tests its hull's boxes
  ("Collisions", *Hulls*; the cfg box without them) against the walls within its bound's
  reach. A wall crosses a box when its segment passes through the box's rectangle and the
  vertical spans overlap; the box then lies behind the face by its deepest corner. A box's
  contact is the shallowest face it lies behind (the least move out, as the separating
  axes give it), the hull's the deepest box's; the contact point is the middle of that
  box's corners behind the face, brought onto it, at the middle of the spans' overlap (two
  corners equally deep, a square blow, turn nothing). The struck zones are the boxes
  behind any face.
- *Response* (twoteam/behaviour_spec_two_team.md 6.18 (A), the sea bed and land): the hull
  is pushed out along the face's normal (the structure does not move), and her velocity
  along the normal is turned back with restitution `e` = her own `Rebound` *(data, 0.45;
  `RESTITUTION` 0.1 without one)*: harbour pieces have no `.zon` and no `Rebound`
  (`Harbor_kit.dat` has no `.zon` in any set). Friction along the face as between hulls
  (`FRICTION_SHARE` 0.4 of the bounce, `FRICTION_STOP` a tenth of what stops the slide).
  Both at the contact point: her turn rate changes by the push's moment over her inertia,
  so a blow at an angle turns her (backing into a quay at a few degrees off square, the
  engines held astern swing her along it). No sway state: the sideways part is lost.
- *Damage*, once per contact (a contact ends `seabed::CLEAR_MARGIN`, 0.5 m, clear of every
  wall; `WallContacts`, saved with `collisions`): her figure is the energy of motion she
  loses per kg × the set's `Collision Factor` (10): `½·(v_n² + v_t²) − ½·(e²·v_n² + v_t'²)`,
  so a square blow at `v` is `5·v²·(1 − e²)` (VIIC: 3.7 at 2 kt, 15.7 at 4 kt). Above
  `DAMAGE_FLOOR` (0.1) she takes `SEABED_CHARGE_PER_FIGURE` (5, the sea bed's calibration:
  6.18 gives land and the sea bed one rule) × the figure through
  `damage::hull_collision_hit`, shared by the struck zones: a stern-first blow lands on the
  stern torpedo room and the rudder and screws there, a bow-first one on the bow room.
  `SeabedContact { unit, speed, damaged }` (the closing speed) reports it (land: the crew's
  lines and the hull's creak as for the sea floor), `Damaged` follows.
- *Exempt*: a unit touching a wall when first tested (a ship moored alongside, a boat
  starting in her pen, one coming into play there: tested last tick is saved) is exempt
  until it has once been clear by `CLEAR_MARGIN`.
- Two hulls out of play never meet a wall (as they never meet each other).

Tests: `tests/it/collision.rs` `a_boat_driven_into_a_quay_stops_at_its_face` (the boat
without `.zon` data against a straight quay, stern first and bow first at 2 and 4 kt, the
engines held on it for 90 s): first contact at the speed driven (1.00 / 2.00 / 1.03 /
2.04 m/s), never more than 0.1 m behind the face, resting against it at the end;
integrity lost 0.024 / 0.098 / 0.026 / 0.102. Unit test `a_box_behind_a_face_has_its_depth`.
Real data (`opensh` `tests/it/real_quays.rs`, ignored): Kiel, the data's VIIC stern and bow
first into a 600 m quay face at 2 and 4 kt: stock 3778 walls within 8 km (built in
0.25 s), first contacts 0.96 / 1.98 / 1.01 / 2.28 m/s, no box of her hull behind the face
(0.00 m), integrity lost 0.021 / 0.095 / 0.024 / 0.126, the stern torpedo room (0 of 8)
struck stern first, the bow room (7) bow first; GWX 10249 walls (1.1–1.7 s), the same
contacts, integrity lost 0.011 / 0.046 / 0.012 / 0.063 (the boat's larger hit points).
