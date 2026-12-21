# Physics: depth, planes and the hull's motion

- *Planes and the hull's motion* (`vertical::{bow_plane_share, stern_plane_share,
  ordered_pitch, plane_force, cross_flow, section_resistance, pitch_inertia}`,
  `vertical_step::{planes, motion}`): the **bow planes steer the depth**: full dive or rise at 4 m of depth
  error with no vertical speed, level when she sinks or rises at a sixteenth of the
  remaining error a second (`BOW_FULL_ERROR`, `BOW_LEVEL_TIME`), so she slows smoothly
  towards the depth with no fixed end distance. The **stern planes steer the hull's
  angle**: the ordered pitch is 14° bow down (or up) at 20 m or more of error, in
  proportion below, level on depth (`ORDERED_PITCH`, `ORDERED_PITCH_ERROR`); their order is
  `13⅓·sin(gap) − 100·q` (q the pitch rate in rad/s, + bow up), within full plane
  (`STERN_GAP_GAIN`, `STERN_RATE_GAIN`): full plane at about 4.3° of gap with the hull
  still, a pitch rate counting as about 7½ s of gap. Going astern the pairs swap tasks,
  the senses reversed. **Each pair pushes along its own normal** with the cross-flow at
  its place, `c = u·sin δ − v_n·cos δ` (`v_n` the hull's normal speed there, heave and
  pitching together), a force `c·(1 + |c|)·drag·m` (`drag` the `.sim`'s plane drag, stock
  0.025, `m` the `.sim`'s mass; 0.025 where the data gives none), the stern planes adding
  both screws' push (the step before's, newtons) × `prop_fact` × sin δ (stock VIIC 0.05;
  not cut out of the water), × the planes' health × the diving crew (≤ 1, *ours*: the crew
  model); the lift an eight-hundredth out of the water (`OUT_OF_WATER_SHARE`). **Each pair
  pushes at its place along the hull**: the own offset along the hull of the first model
  node the `.sim` names in `Front_diveplane`/`Rear_diveplane` `Objects` within the node it
  hangs under (the hull, in every set's boats), less the centre of gravity's place, which
  lies at `fr_ratio` of the hull part's own box from its aft end; at the centre of
  gravity's height, so the planes' height makes no moment (*guess* which box,
  and for a part nested under another node; `SubmarineParams::plane_places`,
  `data::plane_places`, test `plane_arms_from_the_centre_of_gravity`: stock VIIC 24.5 m forward and 28.9 m aft, IXC 28.2 / 28.9, XXI
  26.3 / 33.7, IIA 12.4 / 16.9 and IID 12.4 / 16.9 (from the origin 14.0 / 15.4: their hull
  boxes lie 1.2-1.5 m forward of it); with no node found, or no plane record, the pair pushes
  at the centre of gravity, no moment: in OAE and GWX the `.sim` of the VIIC/41, IIB, XIV,
  XXIII, Class600, the resupply boat and the S, T, Shch and Gato boats (and GWX's Undine)
  holds no submarine part at all, no plane, ballast or motor records, so their planes make no
  moment and take the fallback drag; GWX's VIIF names plane and rudder nodes its model does
  not have). Their part along her axis is their drag: it takes way off,
  `−f·sin δ` over her mass.
  **The hull** heaves and pitches as a body: its mass is the weight
  above (the `.sim`'s mass and all the water; no added mass; a full VIIC about 879 000 kg),
  its pitch inertia that mass × (length² + submerged draught²)/12 (nothing halved). Its
  normal speed and pitch rate change by the planes' forces, the sections' buoyancy at their
  places and heights against the weight at the centre of gravity, and each section's
  resistance along each axis from the flow along that axis alone: the
  up-and-down resistance `−c·m·share·v(1 + |v|)` at the section's own normal speed (`c` the
  `.sim`'s `UD` line blended from surfaced (0.1) to submerged (0.15) by the section's keel
  depth between the two draughts; 0.1 / 0.15 where the data gives none), and the
  resistance ahead (`step::surge`, "Diesels and motors") acting at the section's buoyancy
  point, so under water it pitches her bow up, the more the faster she goes (stock VIIC
  0.8 m above the centre of gravity: at 12½ kt about 2½° of the hull's righting, at 7 kt
  ¾°). No section's resistance more than stops its own motion within a step
  (`vertical::no_overshoot`). Submerged the buoyancy at half the submerged draught over the
  weight at `gc_height` rights her (stock VIIC 0.8 m). **No cap on the path angle, the
  pitch or the vertical speed**: 14° is the angle ordered, and the bow planes' moment at
  their place carries a crash dive past it: in a deep dive the bow planes stay at full dive
  most of the way and the stern planes reach full rise only about 4.3° past the wanted 14°,
  so she can settle up to about 18° (*guess* the degree or two against the target
  14°; stock VIIC from flank 16.1° at its steepest, settling at 14.2°; rises up to about
  14½°); the screws' hub stays at least 1.45 m under
  the calm surface in a crash dive from flank. After a depth order given submerged the planes stay
  where they are for 7.2 s (`orders::PLANES_DELAY`, "Order execution"; 5 s for an order
  to surface, `SURFACE_PLANES_DELAY`, whose blow waits 7.2 s, `BLOW_DELAY`; a newer depth
  order meanwhile keeps them at least 4 s more, `PLANES_REORDER_DELAY`); under water the
  vents and the dive tank answer the order at once; on the surface the vents and the
  planes act at once, with the tower still out after half the delay. The dead time
  of a dive lies in the bow planes' rigging, the slow flood near the surface
  and the rising resistance; those are built, and the submerged delay stays
  tuned to the maintain-depth runs (*tuning*).
