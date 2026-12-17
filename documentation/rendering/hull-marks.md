# Rendering: hull damage marks

Shell, torpedo and bomb hits leave dark scorch and dirt splotches on a hull where they
struck, growing and darkening as the damage there grows, blast marks on the deck where
they burst on it and a hole torn through the plating at each hit; fires leave soot stains
above them that darken the longer they burn. They are drawn by the forward shader on the
hull's own surfaces, lit like the hull (matte soot over the paint), on ships and boats.

## The data

Every ship and boat `.val` has a `VisualDamage` controller on its hull mesh
(`notes/formats/val/visual-damage.md`, `VisualDamage`; stock 57 of 57 classes, OAE 205 of 206, GWX 191 of
192). Read by `opensh_fxdata::visual_damage` (`VisualDamage::from_val`, `read`):

| Key | Use |
|-----|-----|
| `MaskTextureName` | The splotch: its shape in the alpha, its colour in the RGB, from `data/Misc` (stock `Expl_mask01_a` black, 64²; the mod packs replace it with a 512² picture of a torn, blackened hole; OAE's `Expl_mask02_a` a charred hole, `EXPwood` for its boats). |
| `DirtTextureName` | The grain over the splotch, tiled: its colour multiplies the mask's, its alpha the coverage (stock `Damage_metal_a` black with a plate-and-pitting alpha, 64²; OAE's an opaque grey picture, GWX's plain white, both without alpha). |
| `DirtTileFactor` | Dirt tiles across a mark's width. |
| `DirtRotationAngle` | Turn of the dirt (degrees). |
| `MinDamage`, `MaxDamage` | Damage (%) at which a mark is at its least and its largest. |
| `MinDamageRange`, `MaxDamageRange` | The least and largest radius, in units of 10 m (`MARK_RANGE_UNIT`, *our reading*). |
| `MinDamageAlpha` | Opacity of the least mark; the largest is opaque. |

A mark at damage `d` %: `t = clamp((d − MinDamage) / (MaxDamage − MinDamage), 0, 1)`,
radius `lerp(MinDamageRange, MaxDamageRange, t) × 10 m`, opacity
`lerp(MinDamageAlpha, 1, t)`. Below `MinDamage` every hit still leaves the least mark
(*our choice*). The stock merchant's: 3 m at half opacity for a shell, 6.5 m at 0.75 for a
torpedo taking half the hull, 10 m opaque from 90 %. A class without a complete controller
gets no marks (no holes or stains either); a texture its set lacks (GWX names two `_small`
files it does not have) is a transparent layer, so those marks do not show.

No set's data has a hole, a deck mark or a soot stain of its own: no other controller or
key, and no hole, scorch or soot picture that a unit names besides the mask and dirt above
(searched: every `.val`, `.dat`, `.sim`, `.zon`, `.cfg` and `data/Misc` of the three sets;
OAE's `data/Misc` holds further mask pictures that nothing names, so they are not used). The
mod packs' masks are themselves pictures of torn holes. So the deck marks reuse the
data's mask and dirt; the holes' look and the stains' are our own (the stains streaked by
the data's dirt).

## Hits and damage (`opensh_present::hull_marks`)

`MarkTracker` notes every `ShellHit`, `TorpedoHit`, `HomingTorpedoHit`, `AirTorpedoHit`,
`LandShellHit` and `StoreHit` (a bomb) on a ship or boat, with what struck (`HitKind`:
shell, torpedo, or from above: a bomb or an aircraft's round): the event's mission-frame
point in the unit's model frame (its pose in the snapshot published with the events, set
back along its course by its speed to the event's tick). A shell shows on the side facing
the unit that fired it (the simulation's shell points lie anywhere across the hull, often
near the centre line); a torpedo on its point's side, or on the centre line within 0.1 m
(`CENTRE_LINE`: under the keel, a magnetic pistol's hit); a hit from above on the deck. A torpedo struck on a side below the waterline is laid at the waterline
above the hit (*our choice*: the blast vents there; a mark centred 5 m down would show only
its faint rim above the sea). Its damage is the hull integrity the unit lost in that tick's
`Damaged` event since the last snapshot (×100, shared among that tick's hits on it); a hit
without one takes none and leaves the least mark. At most 48 hits a unit (`MAX_HITS`);
further ones add their damage to the nearest on their side.

Each frame the hits become marks (`marks_of`), in drawing order (the later over the
earlier):

- **Scorches** (`spots`): every hit but those from above. In landing order a hit joins the
  first mark on its side whose reach (its radius at its damage so far, in the projection's
  plane) holds it, else it starts a mark. So shells landing beside a mark make it grow and
  darken; a torpedo far from it makes its own. The mask's turn is fixed per mark (from the
  unit and its first hit), so marks differ.
- **Deck marks** (`deck_spots`): every hit from above, at the deck's height, and every
  shell that struck at the deck's height or above (it bursts on the deck or a roof; its
  side scorch stays), gathered the same way in the deck's plane, sized by the same data.
  The deck's height is the hull box's freeboard (`sinking::hull_box`: a share of the
  length, *guess*; the shader looks at least 3 m up and down for the deck).
- **Stains**: one per fire's burn zone (at most 8, `MAX_STAINS`). Each snapshot adds the
  fire's intensity times the time since the last one to its stain's dose (seconds at full
  fire); a fire that is out leaves its stain as it is. Strength `1 − e^(−dose / 240 s)`
  (`STAIN_BUILD`, *our choice*: 63 % after four minutes of full fire), opacity 0.9 times
  that (`STAIN_DARKEST`); half-width twice the fire's half size, at least 4 m
  (`STAIN_WIDTH`); height its width times `1 + 2 × strength`, so it climbs as it darkens;
  centred on the fire, lifted to the deck as the fire itself is drawn (`sinking.md`).
- **Holes**: one at each hit on a side and each hit from above (in the deck), none for a
  torpedo under the keel. Size (the hole with its rim and soot) 0.25 of the least scorch's
  radius at its damage for a shell (`HOLE_SHELL`: on the stock merchant 0.75 m, an opening
  about 0.6 m across), 0.6 for a torpedo or a bomb (`HOLE_BLAST`: a torpedo taking half the
  stock merchant's hull tears one about 3 m across) (*our choice*). A hit inside an earlier
  hole's opening (0.42 of its radius, `HOLE_OPEN`) widens it instead (the areas add, at
  most a blast's at full damage); at most 24 holes a hull (`MAX_HOLES`, the first hits').

The hits and the stains are the record of the marks: saved in `[game marks]`
(`documentation/saves.md`; per hit `x y z side damage kind`, kind 0 shell, 1 torpedo, 2
from above, an older save's five numbers read as a shell; per unit `stain.<id>=zone x y z
size dose;…`), the marks follow from them again on load. The game's window updates the
tracker with each published batch (`sim_link`), the headless runs with each tick's events
(`Session`).

## Drawing (`opensh_render::hull_marks`, `forward.wgsl` `hull_marks`)

The game hands the renderer each marked hull part every frame
(`Renderer::set_hull_marks(Some(&HullMarksFrame { sets }))`): a `HullMarkSet` with the
part's pose (model → render), its model box (the model's bounds plus 1 m), the style
(`MarkStyle`: mask and dirt layers, dirt tiles and turn) and its `HullMark`s (centre, side,
radius, opacity, turn, `MarkKind`: scorch, hole, deck, stain). A broken ship is two sets, each half with its own pose and the box
cut at the break. The textures are set once per new name
(`Renderer::set_hull_mark_textures(masks, dirt)`): two texture arrays (at most 4 layers
each, resampled to one square edge, the largest's rounded up to a power of two, at most
512), with mips averaging colour in linear light and alpha on its own (the alpha is the
mark's strength). Bindings 11 to 13 of the frame group.

The renderer keeps the 8 sets nearest the camera (`MAX_MARK_SETS`) and 64 marks in all
(`MAX_MARKS`) in the frame uniforms (`HullMarkUniforms`: per set world → model rows, box,
first mark and count, style; per mark centre and radius, side, opacity, turn (a stain's
height), kind). In the forward shader a surface inside a set's box takes, per mark:

- a side scorch (struck on a side) on that side's surfaces only (model x of the mark's
  sign), projected across the hull: its square spans the hull's length and height around
  the hit (radius = half the square), so it lies on the plating however far inside the hull
  the hit point is; full on surfaces facing sideways, none on decks and roofs (weight
  `smoothstep(0.2, 0.7, |n.x|)`, *our choice*);
- a centre-line scorch projected from below (length and breadth) onto the surfaces facing
  down (under the keel; not the deck above it);
- a deck mark projected from above onto the surfaces facing up, fading out between half
  and all of its reach above or below its height (the reach its radius, at least 3 m);
- the mask sampled at the turned square and the dirt tiled and turned by the data: colour
  mask × dirt, coverage mask alpha × dirt alpha × the mark's opacity, faded over the
  square's outer 15 % (the mask's corners are not quite clear); the textures read with
  explicit gradients from the surface's screen derivatives (the loops are not in uniform
  control flow);
- a hole (`mark_hole`, laid as a side scorch, or from above in a deck): a near-black
  opening (nothing behind it is lit) with a torn outline (a few sines of the angle, phased
  by the mark's turn) about 0.42 of the radius out; round it a rim of plating pushed in,
  bare steel at the torn edge going to soot, of uneven width (torn petals), shaded by the
  sun on its slope (darker where the slope turns from the sun: the relief is in the
  colour, the surface's normal is not changed); then scorched paint thinning out to the
  radius, grained by the dirt's alpha. Edges soften with a pixel's size and the rim fades
  out when it is smaller than a pixel. Not see-through: an opening into a hull with no
  inside to show would need the interior drawn or the surface discarded, neither cheap nor
  robust;
- a stain: every surface, facing any way, in an upright column over the fire from 0.3 m
  below its centre to its height, widening upwards to 1.4 times its half-width: soot
  (brown-black), full in the inner half of the width, thinning to the edge, coming in over
  the first 0.4 m and thinning out over the column's upper half, streaked upwards (the
  data's dirt stretched five times upwards, and a slow wave across).

Marks are combined over one another. The result replaces that share of the paint's diffuse
colour by the mask's colour (stock: black), makes it fully rough and not metallic (soot is
matte), before the light maps, wetness and fire soot; so it is lit like the hull. Interior
frames have no marks.

Off path: no marks set (or none near) costs one loop test per fragment. Cost: per fragment
inside a marked box, one box test per set and per mark a few arithmetic tests; two texture
reads per scorch or deck mark that covers it, one per hole (and some arithmetic: an
`atan2`, a few sines) or stain; outside the boxes one transform per set. The marks share
the same 64 slots as before (a merchant shelled by a deck gun for ten minutes: 8 scorches,
8 stains, 24 holes, 40 in all).

Stateless: the same input gives the same frame. Camera state does not feed the marks: they
sit in the hull's model frame from the simulation's points.

## Tests

`hull_marks::tests` (renderer: nearest sets kept, marks capped, invalid ones dropped,
kinds packed, texture layers resampled),
`gpu_hull_marks::gpu_hull_marks_darken_the_struck_side_only` (a mark darkens its side where
it is, not the other side, nothing away from it, gone when cleared),
`gpu_hull_marks_holes_are_black_with_a_rim` (black opening, a darkened rim lighter than it,
nothing away from it), `gpu_hull_marks_stains_darken_above_the_fire` (soot above the fire,
none below it or beyond its width), `visual_damage::tests::marks_grow_with_the_damage`,
`real_hull_marks::*` (the stock merchant's controller and textures; every class of the
three sets), `opensh_present::hull_marks::tests` (hits placed in the model frame where they
struck and their damage, marks growing as hits land beside them, deck marks and holes from
bursts on the deck and bombs, holes capped and widened by hits into them, stains growing
with the fires' burning and kept when they are out, the save round trip with stains and an
older save's hits).

## Images

`tools/local/hullmarks/out/` (local): `probe.jpg`, `probe_near.jpg` (a plain box hull with
each kind: holes on the side and in the deck, a deck mark, a stain on the box above the
deck); `shelled_holes.jpg` (the stock merchant after ten minutes of the deck gun: torn holes
along the waterline where the shells struck), `out/burning_stain_1min_10min.jpg`.

`tools/local/scorch/` (local; `render.sh`, `sheet.py`): a stock merchant shelled by the deck
gun, an OAE merchant and a stock one torpedoed, before and after, with crops without and
with the marks, beside the observation's stills. On the stock merchants' dark rusty hulls
a shell's least mark (black at half opacity) is a faint smudge; OAE's hole picture shows
clearly.

## Not yet

Marks fading or washing off; stains leaning downwind (the column is upright); holes seen
through (see above); a hole's rim as a true normal (the relief is shaded in the colour:
the forward shader works out the lighting's normal before the marks). The fires' own soot
is a separate darkening round each fire (`sinking.md`).
