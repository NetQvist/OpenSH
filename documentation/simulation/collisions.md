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
  along the heading changes the speed; a submarine keeps the part across her heading as her
  sideways speed (the physics' sway, 6.18 (A): the sideways part is kept; `PhysicsState::
  add_sway`) and the vertical part as heave, so a boat struck beam-on is pushed aside and the
  water's resistance stops her; a ship has no sway or heave state, so hers is lost (not built
  for ships). The closing speed is the hulls' velocities at the contact point (way, turn,
  and a submarine's sway and heave; `point_velocity`), and the push is sized by how each hull
  can answer there (`response`: a ship along her heading and by turning, a submarine also
  sideways and up), so after the bounce the contact point parts at `e` × its closing speed
  and the pair does not close again on the next tick unless something drives it on.
- *Damage* (twoteam/behaviour_spec_two_team.md 6.18 (A), round 9): every tick the pair touches
  and closes is a new bounce and a new blow with its own figure ("More than one touch"; a
  destroyer driving on through a boat strikes again each time she closes after a rebound,
  each blow smaller); a tick in which they touch but already part gives none. The
  `Collision` event comes once per contact (`state.collisions` keeps the pairs in contact).
  - *The figure*: the energy of motion the pair loses in the bounce and the slide (joules:
    both hulls' way, turning, sway and heave before the push less after it, `kinetic`) ×
    the set's `Collision Factor` (`Zones.cfg` `[Global
    Params]`; no set has the line, so 10, `COLLISION_FACTOR`, read by
    `hull::collision_factor`) ÷ each hull's own mass in kilograms (the data's long tons ×
    1016, a dived boat's submerged mass, plus the water in her hull,
    `DamageState::flood_mass`): J/kg × 10. Both share one energy, the lighter takes the larger
    figure, with no bow-on discount and no energy floor. Through both centres of mass it is
    5 × (1 − e²) × closing speed² × the other's mass ÷ both masses.
  - *Which pairs are damaged* ("Which pairs are damaged", A; A? at a mission's start): both
    hulls or neither, decided by the older hull's figure alone: the hull that joined the
    world later counts first, the older second (ids are never reused, so the lower id is the
    older; units placed at a mission's start are taken in spawn order, A?). When the older
    hull's figure exceeds 0.1 (`DAMAGE_FLOOR`) both take their own figures, the newer even
    below 0.1; otherwise neither.
  - *The hull* (`damage::hull_collision_hit`, "The armour against a collision's blow", A):
    the figure is taken straight off the hull's `.zon` `Hit_Points` ("The figure's unit",
    A): OpenSH's hull hit points are those × 4 (`damage::HULL_POINT_HIT_POINTS`; a ship's
    size-rule hull about the same: stock `DDJClass` 1066 against her `.zon` 250), so a
    figure costs 4 charge units each (`CHARGE_PER_FIGURE`). The blow has no armour
    piercing: the hull's own bar `ArmorLevel` × 4 applies in full; a figure below it leaves
    the hit points untouched, one at or above it is taken whole (a hole there when the
    contact lies within 1 m of the sea, no critical roll).
  - *A ship's zones*: the figure lands like a small blast at the contact point (radii
    settled: whole within 1 m, `COLLISION_BLAST_INNER`, a sixteenth at 5 m,
    `COLLISION_BLAST_OUTER`, nothing past it): the figure × the 6.5 fall-off
    (`damage::blast_fall`) by the distance to the nearest point of each zone's box, against
    the zone's own bar (`fire::zone_bar`: its zone type's `Armor Level` × 4; none for an
    armour of 0 or less, so rooms, magazines and bunkers with -1 meet no bar; the boxes' own
    armour is not read). Her burn zones take the blow as it stands, a part of their
    `HitPoints` with no `Multiplier` (`fire::collision_hit`; "The figure's unit": no further
    scale): their effects and fires follow their damage (6.6 (A)) and a
    cargo box brought to whole explodes (6.8 (A): any cause), so a ram can set off the
    rammer's magazine when its box lies near her stem ("The rammer's magazines": a stock
    `[AmmoBunker]`, 50 hit points, goes whole from a figure of 97 within about 1.5 m; A? per
    class). Her keel boxes take the same blow, also without `Multiplier`
    (`damage::keel_collision`, `KeelState::load_with`; a keel loaded past its hit points
    breaks as under a contact hit, "Keel" in `damage-ships.md`). A fire or blast on the
    rammer thus comes from a zone of hers that a blow reached: in stock a `DDJClass` ramming
    beam-on at 25 kt first loses her hull (figure 266, her whole 250 × 4 ÷ 4) and then,
    lying against the boat, takes small blows (figures 0.1–0.6) on her side about 35 m from
    midships, where her `FireMedium` spot (20 hit points, no bar) lies at the contact and
    starts a fire by 6.6; no magazine is reached.
  - *A boat's rooms* take it the same way: each compartment by the distance to the nearest
    point of its own box (`compartment_distances`: the boat's compartment spans with the hull
    box's beam and height), against its whole `HitPoints` (stock 200; rooms have `Armor
    Level` -1, no bar), holed as much when the contact lies below the sea, with the gear in
    the room. The zones outside the pressure hull (tower, casing, flak) and the gear on them
    take it by the distance from the contact to their own struck box, against their own bars.
    A boat without compartment spans takes the hull's charge at the contact point only. A
    boat in a collision with a ship takes her figure × `Tuning::boat_collision_factor`
    (*data*: the packs' patch settings file `Val17`, OAE 16, GWX 8; stock 1;
    `opensh::profile` reads it, with the profile key `[REPAIR] BoatCollisionFactor` as the
    stand-in when the file is missing) on her hull and rooms; the ship's damage is unchanged.

  *A destroyer ramming a Type XXI* (an observation of OpenSH's rammer bursting into fire:
  `notes/observed/combat/ramming.md`; `real_collision_destroyer_rams_a_type_xxi`, both
  `DDJClass` and `DDTribal` in all three sets, surfaced and at periscope depth, beam-on and
  30° glancing, 15–30 kt). The worked example of 6.18 (A; values as read by OpenSH): stock
  `DDJClass` (2 367 t, `.zon` hull armour 30, 250 hit points) against the surfaced XXI
  (1 647 t, 28 / 450) beam-on at 15 kt: figures 97 / 140. The destroyer's 97 is under her
  bar of 120, so her hull is untouched; the boat's 140 clears her bar of 112 and costs 140
  of her 450 (0.69 left); the boat's room at the contact takes up to 140 of its 200 (0.7,
  holed as much below the waterline); the destroyer's stem zones up to 97 against their own
  bars (the stock `DDJClass`'s magazines lie more than 8 m from her stem). Later touches of
  the same ram add smaller blows: the destroyer, still driving at her ordered speed, shoves
  the boat ahead, the water's sideways resistance slows the boat, and the bow closes on her
  again at a fraction of a metre a second, each touch a new blow of a figure or less (below
  the boat's bar in stock; the packs' boat factor lets a few count). Beam-on, surfaced, first
  blow, boat / ship integrity left (figures): stock `DDJClass` 15 kt 0.69 / 1 (140 / under
  her bar), 20 kt 0.45 / 0.35 (249 / 173), 25 kt 0.14 / 0 (389 / her whole hull); stock
  `DDTribal` 0.72 / 1, 0.50 / 0.14, 0.22 / 0; OAE `DDJClass` 0.80 / 0.46, 0.64 / 0.04,
  0.44 / 0; GWX `DDJClass` 0.77 / 1, 0.59 / 0.36, 0.36 / 0. The test checks that both
  figures share one energy (their ratio the inverse of the masses, where neither hull was
  used up), the worked example's figure and bar, and that a blast on the rammer has a cargo
  zone brought to whole behind it.
- *Event*: `SimEventKind::Collision { a, b, speed }` (closing speed, m/s) once per contact;
  `Damaged` for each unit damaged; attention `Collision { other }` for the player.
- *Sea floor*: see "Sea floor" (`seabed`); quays and piers: "Quays and piers" below.

Real-data tests (`tests/it/real_collision.rs`, ignored; all three sets):
- `real_collision_hull_boxes`: hulls from the boxes for stock 54 of the 56 ship and boat
  classes with boxes (3705 boxes), OAE 202 of 206, GWX 184 of 194; the boxes' span is a
  median 0.98 of the cfg length; the VIIC's carry her bow and stern torpedo rooms' zones.
- `real_collision_bow_and_stern_rams_strike_different_zones`: a destroyer (`DDFletcher`)
  rams the stopped surfaced VIIC beam-on at 10 kt (5.1 m/s closing) 22 m forward of her
  midships, then 22 m aft: the bow ram strikes the bow torpedo room and items in it, the
  stern ram the after rooms (stern room and its neighbours); the figure stays under the
  VIIC's hull bar (stock, the bow ram in the packs), so integrity left 1 / 1 stock, 1 / 0.91
  OAE, 1 / 0.92 GWX.
- `real_collision_glancing_blow_against_beam_on`: the destroyer at 12 kt beam-on (6.2 m/s
  closing) costs the boat 0.46 of her integrity in stock, 0.23 in the packs; 12° off her
  course (1.3 m/s closing) the figure stays under the boat's hull bar: nothing.
- `real_collision_dived_boat_struck_by_a_keel`: a C2 (`KLS`) at 9 kt over the VIIC at
  periscope depth meets her tower side-on and pushes her aside (the push along the
  contact's normal, its sideways part kept) or, keel over deck, down; it strikes the rooms
  under the tower (integrity after 60 s: stock about 1, OAE and GWX 0.84); with the keel at
  30 m no contact.
- `real_collision_destroyer_rams_a_type_xxi`: above.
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

Tests (`tests/it/collision.rs`, hulls without boxes or armour data): head-on 8 + 8 kt (two
14 000 t cargo ships, 8.2 m/s closing): both stop and back off slightly, integrity 0.70
each (the later touches add their blows), both afloat; glancing (parallel, 0.13 m/s
closing): integrity 0.996; a cargo ship ramming a surfaced boat beam-on costs her 0.08 at
4 kt; at 12 kt the first blow (figure 179) costs her about 0.7 and the ship, driving on at
her ordered speed, shoves her ahead: the boat's sideways resistance slows her and the bow
closes on her again each tick at about 0.5 m/s, a blow of a figure or so each time, which
this boat without armour data cannot turn aside, so she is lost (the ship 0.13); a cargo
ship crossing over a boat at 30 m keel: no contact; at periscope depth (keel 12 m): hit,
integrity 0.40; a 2 kt
ram costs the boat 0.020 at the factor 1 and 0.158 at 8. Unit test
`fire::ignite::tests::a_collision_lands_as_a_small_blast_against_the_zones_bars` (the zones'
own bars, none for -1, land's piercing).

## Quays and piers

Module `collision::statics` (`src/crates/opensh-sim/src/collision/statics.rs`), run at the
end of the collision step: the hulls against the harbours' fixed structures (quays,
piers, moles, breakwaters, pens, piles).
- *Source*: `collision::statics::set_source(state, Some(Arc<dyn StaticSource>))`;
  `StaticSource::walls_near(x, z, radius, out)` gives the walls near a mission-frame point:
  upright faces, each a horizontal segment, the side it looks to (its normal: the water's
  side) and a vertical span from sea level. No source (the default) = no walls. Tests use
  `WallList`; the game fills it from the harbours' placed pieces as they are drawn
  (`game/sea-floor-and-hazards.md`, "Quays and piers"). A source must be deterministic,
  give exactly the walls whose `Wall::distance` is within the radius, and list them in an
  order of the walls' own (a narrower answer is a subsequence of a wider one).
- *Asking*: a hull's walls are asked with `statics::WALL_SLACK` (25 m) to spare and kept
  (collision's scratch, per hull in play, dropped when she leaves play); each tick her walls
  are the kept ones within her reach, until her reach round her origin no longer lies
  inside the kept radius (less 1 mm for the rounding), when she asks again. A hull lying
  still (origin, reach and bound the same to the bit) keeps last tick's lists. Only the
  walls that reach her bound widened by 1 mm (`wall_depth` with that margin) are tested
  against her boxes: every box lies within the bound. Both give the walls and contacts the
  plain per-tick question gives (unit tests `kept_answers_give_the_walls_the_source_gives`,
  `walls_off_the_bound_change_no_contact`).
- *Detection*: every live ship and submarine in play (`detail`) tests its hull's boxes
  ("Collisions", *Hulls*; the cfg box without them) against the walls within its bound's
  reach. A wall crosses a box when its segment passes through the box's rectangle and the
  vertical spans overlap; the box then lies behind the face by its deepest corner. A box's
  contact is the shallowest face it lies behind (the least move out, as the separating
  axes give it), the hull's the deepest box's; the contact point is the middle of that
  box's corners behind the face, brought onto it, at the middle of the spans' overlap (two
  corners equally deep, a square blow, turn nothing). The struck zones are the boxes
  behind any face.
- *Response* (twoteam/behaviour_spec_two_team.md 6.18 (A), round 9, "The sea bed, land and
  harbour works"): harbour works are solid, as land. The hull is set back out along the
  face's normal by the deepest overlap (the structure does not move), and her velocity along
  the normal is turned back with a fixed restitution of 0.4 (`statics::WALL_RESTITUTION`,
  not her `Rebound`). Friction along the face as between hulls (`FRICTION_SHARE` 0.4 of the
  bounce, `FRICTION_STOP` a tenth of what stops the slide). Both at the contact point: her
  turn rate changes by the push's moment over her inertia, so a blow at an angle turns her
  (backing into a quay at a few degrees off square, the engines held astern swing her along
  it); a submarine keeps the sideways part as her sway, a ship loses it. The shape is the
  hull's boxes against the pieces' drawn faces (the item's is the hull's `.zon` spheres
  against each piece's collision spheres or model surface, A? drawn or stored mesh).
- *Damage*: every tick she closes on a face is a new blow (as between hulls); her figure is
  the energy of motion she loses per kg × the set's `Collision Factor` (10), her way,
  turning, sway and heave before the push less after it (the push sized by how she can
  answer at the contact point, as between hulls), so a square blow at `v` through her centre
  is `5·v²·(1 − 0.4²)` (VIIC: 4.4 at 2 kt, 17.8 at 4 kt); her rooms are reached only within
  5 m of the contact. Above `DAMAGE_FLOOR` (0.1) it lands through
  `damage::hull_collision_hit` as between hulls (4 charge units per figure, the small blast
  on a ship's zones and a boat's rooms), with an armour piercing of her hull's `ArmorLevel` +
  1 drawn between 0.8 and 1.2 times that (`Penetration Threshold` 0.2): the hull's bar is
  mostly gone, but a low draw keeps up to (0.2 × `ArmorLevel` − 0.8) × 4 (stock VIIC, 25: up
  to 16.8), which a light bump does not clear; zones meet the same piercing against their
  own armour. `SeabedContact { unit, speed, damaged }` (the closing speed) reports it once
  per contact as a ground contact (the crew's lines and the hull's creak as for the sea
  floor), `Damaged` follows each blow. The churned-up sediment shown above about 10 kJ is not
  drawn yet.
- *No exemption*: a hull overlapping a wall when first tested (a ship moored alongside, a
  boat starting in her pen) is set back out of it at once, with no blow unless she moves
  into it (6.18 (A), round 9; A? whether any placement overlaps).
- *Held fast*: a ship (never a boat) that keeps taking blows from the walls, with no pause
  longer than three ticks (`GRIND_PAUSE`), for more than 30 s (`GRIND_HOLD`) is held where
  she is for good (speed and turn rate 0 every tick, `WallContacts::held`, saved). Whether
  one wholly under water at that moment is counted destroyed is left to her flooding (not
  built), and what follows for one held above water was not traced (A?).
- Two hulls out of play never meet a wall (as they never meet each other).

Tests: `tests/it/collision.rs` `a_boat_driven_into_a_quay_stops_at_its_face` (the boat
without `.zon` data against a straight quay, stern first and bow first at 2 and 4 kt, the
engines held on it for 90 s): first contact at the speed driven (1.00 / 2.00 / 1.03 /
2.04 m/s), never more than 0.1 m behind the face, resting against it at the end;
integrity lost 0.019 / 0.078 / 0.021 / 0.081. Unit test `a_box_behind_a_face_has_its_depth`.
Real data (`opensh` `tests/it/real_quays.rs`, ignored): Kiel, the data's VIIC stern and bow
first into a quay face at 2 and 4 kt: stock 3755 walls within 8 km, first contacts 0.96 /
1.92 / 1.01 / 1.98 m/s (figures 3.9 / 15.5 / 4.3 / 16.5), no box of her hull behind the face
(0.00 m), integrity lost 0.015 / 0.062 / 0.020 / 0.076; stern first no room is struck (her
after room's box ends 5.8–6.6 m from the stern tip in the three sets, beyond the blow's
5 m), bow first the bow room (7 of 8); OAE (a 300 m face) 0.008 / 0.032 / 0.010 / 0.038,
GWX 0.009 / 0.036 / 0.010 / 0.034 (the boat's larger hit points).
