# Physics: depth datum and buoyancy

**Depth (submarines; `physics/vertical.rs`, `documentation/simulation/physics-review-submarine.md`
items 1, 2, 7, 8).** Keel depth (the depth gauge) = reference-point depth + `depths.surface`;
the reference point is at sea level when surfaced. Ordered depth is clamped to [`surface`,
`max`] *(data)*; an order at or above `surface` surfaces the boat. Forces are masses (+ = up):

*Depth datum* (`physics::Depths::{datum, keel_depth, reference_depth, surfaces}`, the one
conversion; physics, the gauge (`PlayerView::keel_depth`), orders, the periscope limit, the
seabed, collisions, damage and the radio rule use it). **The gauge reads the keel** (option B of three: A `SurfaceDepth` below the waterline, B the surfaced
draught, C a fitted offset). The reference point is the model origin, the waterline of the
surfaced boat (y = 0); the gauge's zero lies `Depths::keel` below
it: the `.sim`'s surfaced draught (the cfg's `Draft` where the `.sim` gives none), the same
datum the hull's buoyancy band starts from (one
datum: a boat at rest surfaced reads her surfaced draught). Stock: VIIC 4.8 m, IIA 3.8,
IID 3.9, IXC 4.7, XXI 6.3. **The model is placed by the datum** (*guess* which box;
`data::shift_model_points`,
`SubmarineParams::{model_shift, model_offset}`): the lowest point of its hull part (the
longest part; `data::model_keel`: VIIC 4.53, IIA 3.81, IID 3.78, IXC 4.95, XXI 5.67) at the
gauge's datum and its centre of gravity, at `fr_ratio` of the hull part's own box from the
box's aft end, on the reference point's line. So a surfaced stock VIIC at rest reads 4.8 m,
her model's lowest point is 4.8 m down and its own waterline (y = 0) 0.27 m under the sea
(IXC 0.25 m above, XXI 0.63 m under; the II boats' models also 1.5 m aft, their hull boxes
lying forward of the origin). The snapshot draws the model there (`UnitView::position`, the
model's origin), and the masts, tower top, snorkel head, screws, tube mouths and planes'
heights the simulation reads from the model are moved alike. The drawn model pitches and
rolls about the centre of gravity, which lies on the reference point's line below it by the
surfaced draught less `gc_height` (`snapshot::model_offset`). `SurfaceDepth` stays the
shallowest order (an order at or above it surfaces the boat).
Why B: the target figures (stock Type VIIC): surfaced she draws about 4½ m; at 12 m on the gauge
the surfaced waterline mark is about 7½ m under; the tower top, about 6 m above the
waterline, is about 1½ m under at periscope depth and breaks the surface at about 10½ m;
the attack head housed is about level with the bridge, 5 m above the waterline mark,
fully raised 2½-3 m clear of calm water. Placed by the datum the model's waterline mark lies
7.47 m under at 12 m on the gauge (target about 7½), the tower top (5.72 m above the model's
waterline) breaks the surface at 10.25 m on the gauge and is 1.75 m under at 12 m (target
about 10½ and 1½), and the raised attack head (5.26 m housed, 5 m travel) stands 2.8 m clear
(target 2½-3). The
calm-sea readings agree: surfaced at a
standstill and at flank the VIIC reads 5 (4.53), a IXC 5 (4.95) and a IIA 4 (3.81; its
`SurfaceDepth` 5.0 would read 5). The earlier "surfaced reads 6 m" is a boat
30-60 s after surfacing from periscope depth, in the seaway of that mission (4-7 m): 6 on
the gauge is 5.5-6.5 m, within the rounding of a boat back at her waterline (under 0.5 m
low from about 40 s); not squat or a bow wave (the
calm flank run reads 5), not gauge lag. Ours is back within 0.5 m of her trim by 40 s
after an ordinary surfacing ("Ballast"). The refit under B (only our tunings): the HP
blow now waits with the planes for the order's dead time (every depth order
starts with a delay; stopped at periscope depth the gauge does not move for about 10 s),
the flood-time law's slope 2.5 → 2.3 s per museum second (replaced by the ballast law the same day, "Per-boat handling"); the
reference crash dive is replayed after its surfacing, and the reference runs
hold (tests `real_handling_response_*`,
`observed_*` in `tests/it/physics.rs`). The packs' `SurfaceDepth` 8-10 m no longer lifts
their boats. *Open:* "a third raised leaves about 1 m out" does not follow from
the drawn head and the data's linear 5 m travel (stock VIIC −0.5 m at a third, 1 m out at
64 %); a swell of 1-2 m dipping the 2.8 m head "often" needs the boat's heave and pitch as
well as the crest.
- *Buoyancy* (`vertical::{hull_sections,
  sections_at, band_buoyancy}`): the hull is **six sections**, at 3/8 of the length forward,
  two at 1/8 forward, two at 1/8 aft and 3/8 aft; the forward three share the `.sim`'s
  `fr_ratio` (stock 0.5) a third each, the aft three the rest; they lie a quarter and three
  quarters of the way from the centre of gravity (at `fr_ratio` of the length from the aft
  end) to each end, the length being the hull part's own box in the model
  (`SubmarineParams::section_length`; stock VIIC 67.4 m, IID 40.9 m against the cfg's 43.9;
  the cfg's `Length` without a model), so for another `fr_ratio` the forward places scale by
  2(1 − fr) and the aft ones by 2·fr and the hull still floats level (every
  set's boats have ½). Each section's keel depth is the centre of gravity's depth (the gauge
  less `gc_height`, the `.sim`'s, else half the surfaced draught, `vertical::gc_height`; the
  hull's crush wear is judged at the same depth, `simulation/damage.md` "Crush depth") plus `gc_height`·cos θ less its place × sin θ; its buoyancy (in mass)
  is its share of the **band**: from nothing at no draught to the surfaced displacement at
  the surfaced draught, then on to the submerged displacement at the submerged draught
  (`.sim` `Surfaced`/`Submerged.displacement`, long tons; 1.14 × the surfaced where the data
  gives none), acting straight up at the middle of its immersed part (half its keel depth,
  at most half the submerged draught, above the keel). The **weight** acts at the centre of
  gravity: the `.sim`'s `mass` (long tons; 0 means the surfaced displacement) plus the water
  in the main ballast (its capacity the reserve), the dive tank (a tenth of it) and the
  crew's trim water (`vertical::moving_mass`; none unless the extra `crew_trim_compensation`); the flooded rooms' water and the trim tanks
  weigh at their own places (below). So she floats level at her surfaced draught, settles through
  the band as the main tanks flood and is neutral with them full once the whole keel is past
  the submerged draught (a VIIC's 1.6 m band; `vertical::float_depth`); a stern lifted
  shallower than the bow loses its share and rights her near the surface.
- *Weights at their places* (`vertical::{trim_tanks, trim_tank_moment, weight_moment}`,
  `Hurt::loads`): each room's flood water is a load point of the damage model (its mass at
  the middle of the room's span along the hull, on the centreline; `simulation/damage.md`,
  "Load points"). The vertical step adds its mass to her weight and her moving mass and its
  moment, the mass × g × its place forward × cos θ, bow down for a place forward, so a
  flooded bow room puts her down by the head and a flooded stern room by the stern
  (`a_flooded_bow_room_pitches_her_bow_down`). Two trim tanks weigh at their places too
  (*reference*): the fore tank holds 0.1 × `fr_ratio` × the reserve and lies 0.4 ×
  `fr_ratio` × the length forward of the centre of gravity, the aft tank 0.1 × (1 −
  `fr_ratio`) × the reserve, 0.4 × (1 − `fr_ratio`) × the length aft (`TRIM_TANK_SHARE`,
  `TRIM_TANK_ARM`); both stay half full (`TRIM_TANK_FILL`), half of each capacity coming off
  the dry mass, so they add no weight, only the moment of their places: none at a share of
  ½ (every set's boats), 0.02 × the reserve × the length × (2 `fr_ratio` − 1) bow heavy
  otherwise. The planes and the sections' righting meet these moments as any other.
