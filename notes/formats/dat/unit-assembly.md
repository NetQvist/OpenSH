# `.dat` unit assembly: hull halves, waterline, paint, mounts, periscopes, planes, tube doors, funnels, radar aerials, fittings, pennants

Split by topic from the .dat note; status, provenance, file counts and open questions: [overview.md](overview.md).

### Assembling a unit (Likely)
- Skip the **mesh** of nodes with byte 25 = 0 (shadow volumes `SHD_…`, reflection proxies
  `reflect_…`, and hidden runtime alternatives) but **not their subtree** (see "Hidden hull
  halves" below). `cfg#…`, `DMY…`, `@…`, `aud_…` nodes have no mesh (mount
  points, effect and sound anchors), with one exception: some GWX hulls give the deck-gun
  slot `cfg#M01_…` a mesh that is not drawn (the type VIIC's, among others). A `cfg#` node
  is a mount point whether or not it carries a mesh (OpenSH reader, 2026-12-12: without
  this, 11 of the 45 deck guns the GWX `.eqp` files put on the playable boats from 1939 to
  1945 attached, and the type VIIC of June 1941 had no deck gun). Interior `Pick_…` quads are click areas, not visible
  geometry. Nodes driven by `SearchLightEffect`/`ParticleGenerator` controllers are effects,
  not solid geometry.
- Equipment from `.eqp` ([../eqp.md](../eqp.md)) is mounted on the node named `cfg#<NodeName>_…`:
  a `data/objects/<name>` link mounts all roots of that `.dat`; any other link names a root
  node in a `Library/*.dat`, whose subtree is mounted. The mounted root's own transform is
  **replaced** by the mount node's world transform (library roots carry layout positions:
  e.g. the gun library places each gun side by side; a conning-tower root's offset equals its
  mount point's). Mounted objects may contain further `cfg#` mount points (tower AA guns).
- The mod packs' ship models repeat one mount name across a group of nodes (a battleship has
  four nodes `cfg#M01_…` for its main turrets, eight `cfg#A01_…`, …) with a single `.eqp` entry
  for the group; the entry fills every one of them. Stock numbers its mounts one per entry
  (`M01`…`M04`). OpenSH mounts the entry on every still-unused mount point of the name.

#### Hidden hull halves carry the superstructure (Likely, 2026-12-12)
Ship models have a root mesh named like the unit (the whole hull) with two children
`<unit>_F` and `<unit>_B` (fore and aft hull halves) whose byte 25 is 0, and **every**
funnel, mast, derrick, boat, pipe and most `cfg#` mount points hang below those halves with
byte 25 = 1. Counted over all `.dat` (mesh nodes with byte 25 = 0 that have visible,
non-`SHD_`/`reflect_` mesh descendants): stock 67 (32 `_B`, 32 `_F`, harbour pens, net),
OAE 244 (112 + 112, plus 14 periscope `…_High` nodes of conning towers), GWX 171 (82 + 82,
plus aircraft engine parts and a gun's `rot` node). The halves are most likely the pieces
shown when a ship breaks in two; the intact ship shows the root hull and everything under
the halves. So byte 25 hides only the node's own mesh. Hiding the subtree (our earlier
reading) drew stock merchants and warships as bare hulls (e.g. a stock cargo ship 14 parts
→ 48 parts with funnel, derricks, boats and masts).

Section spans (Likely, 2026-12-12): the two halves' meshes meet near midships (the stock
C2 cargo ship: fore half z −70..3 m, aft half 1..70 m, so the break lies at about z 2 m).
OpenSH takes each half's z span from its mesh bounds and the break at their meeting
(`damage::keel::KeelData::sections`). The `.zon` keel boxes (`Zones.cfg` `Category=Keel`)
hang on the root hull node and, in many models, on the halves as well (the C2: three keel
boxes, z −41..48 m); a box's position comes from the node tree like a mesh's. Per merchant
class (`real_breakup_merchant_sections`): stock 12 of 23 have both halves and 13 keel
boxes; OAE 71 of 124 and 103; GWX 37 of 86 and 65. The models' `.zon` also name a
`SinkingEffects` controller (no properties here). What breaks a ship and how its sections
move is not in the data.

#### The waterline (Likely, 2026-12-13)
A unit's model origin is its reference point, at the waterline when the unit floats; the
hull carries a wake node (a child of the file's root named `…ShipWake…`, the wake emitter)
on that waterline. Measured on the assembled models of every `data/Sea` and
`data/Submarine` unit with a `.cfg` (stock, OAE, GWX; 495 models): the wake node sits within
0.1 m above the origin or below it (to −2 m) on all but six hulls, whose whole model stands
raised with it: the type II A/B (wake 8.15 m, root node 7.32 m up) and D (8.12 m, root
8.12 m) in all sets, the XXI (1.74 m stock, 2.40 m OAE/GWX; root the same or 0.5 m lower)
and an OAE/GWX ocean-liner hull (7.16 m) used by three units. As stored the II's keel is
4.3 m *above* the water; lowered by its wake node's height it reaches 3.8 m (the A, B and
D alike), the XXI 5.7 m (stock) / 6.2 m (OAE, GWX) against its `.cfg` `Draft=6.3`, the
liner 7.5 m against its `Draft` 7.5 (GWX) / 8.5 m (OAE). So OpenSH lowers a model by its
hull's wake-node height when that is above the origin (`opensh-assets::unit::waterline_lift`;
small ones: 0.08 m on the XIV, 0.1–0.26 m on three ships). Models whose wake sits below the
origin are left as stored (the IX's at −0.5 m: lifting it would raise a hull that already
sits right). Ships with a `Draft` whose model reaches more than 3 m or a factor 2 off it, as
stored and not lowered: the Illustrious (11.7–12.7 m vs 8.3 m), the GWX NHSL (12.6 vs 7.5),
the GWX boom-barrier parts (23–27 m vs 12) and the OAE/GWX HBW (no geometry). Test:
`opensh-assets/tests/it/real_waterline.rs`.

#### Paint-scheme textures (Likely, 2026-12-12)
Materials named `cfg#TXR_<name>` without a texture of their own are slots filled from the
unit folder: `<dat file stem>_T01.tga`, `_T02`, … (stock: 28 such materials in 14 files,
24 resolve; 22 materials have 3 files, 2 have 2). The stem is that of the `.dat`, not the
`<name>` in the material (the slice merchant `NKLS_.dat` has `cfg#TXR_NKLs_` and files
`NKLs__T01..T03.tga`; a fishing boat `NF_boat.dat` has `cfg#TXR_NF` and `NF_boat_T01..04`).
The numbered files are most likely alternative paint schemes; which one a ship gets is
Unknown (OpenSH: `UnitOptions::texture_variant`, default 1). The unresolved ones are mostly
mod files whose material names another unit's slot or already carries a texture (OAE 102 of
186, GWX 30 of 73 resolve by this rule). Without this the slice merchant rendered white.
Some mod slots carry a texture record whose file name is **empty** (texture flags set, name
blank: the OAE Flower, River and Black Swan escorts' hull slots `cfg#TXR_<stock folder
name>`): they name no file and are filled by the same rule from the `.dat`'s own stem
(`NCO_FlowerV2_T01.tga` and so on; Likely, 2026-12-13). Read as "names a texture" they
resolved nothing and the hulls drew mid-grey.

#### Face material indices out of range (2026-12-13)
A face's material byte indexes its node's material list, but in mod models it is often past
the end: OAE 745 nodes with one material (483 413 of their 838 295 faces), 52 with two,
3 with three, 1 with 14, 10 with none; GWX 287 / 66 / 10 with one / two / three, 10 with
none; stock 1 node with one material (320 of 2374 faces) — every `.dat` of each set
scanned. Whole hulls are among them (OAE: a trawler, a merchant, a cargo ship and others,
material byte 1 on a node with one material). **One material** (Likely): the out-of-range
faces take it, whatever the wrap rule would be (wrapping and clamping agree). **Several**:
indices run up to 14 on a node with two materials (an OAE coaster), up to 158 on a land
model; the data does not say how they map, and OpenSH takes the listed material at the
index modulo the list's length (*reference*), the same rule as for one material. **None**:
the faces have no material and are drawn in the neutral grey (two GWX hulls among them).
Real-data count `real_assets_face_material_wrap_counts` (every `.dat` of each set; nodes,
faces past the list): several materials stock 0, OAE 56 (93 201), GWX 76 (65 699); one
stock 1 (320), OAE 745 (483 413), GWX 287 (211 578); none OAE 10 (733), GWX 10 (2331).
Crew figures (255 on all faces of a two-material node) are assembled separately
(`opensh_assets::crew`, `documentation/rendering/animation.md`). OpenSH:
`opensh_assets::model`, `ModelBuilder::mesh_for`, `subtree::wrap_slots`.

#### Material slots of mounted equipment (Likely, 2026-12-12)
Library equipment (`platforme.dat` platforms, `guns.dat` guns) uses materials named
`normal`, `complete`, `2 sided`, `shadow` with **no texture**; the unit's own `.dat` has
materials of the same names (or, in paint-scheme units, `cfg#TXR_…`) with its textures.
Their stored diffuse grey follows one convention in both: 255 = normal, 245 = complete,
235 = two-sided, 225 = shadow (seen in the stock merchants and destroyer checked and in the
platform library). Reading: equipment takes the host unit's material of the same slot, so
it wears the ship's texture atlas. Rendered that way, the platforms and 4.7-inch guns of the
stock ships check show plausible painted detail instead of blank white (OpenSH: match by
name, else by diffuse grey). Stock units after this: 9 of 356 used materials untextured.
A slot material that finds no host (stock: one, a `Shadow` slot on the battleship's radar)
and a named texture that is absent from the data (OAE 1, GWX 7 unit materials; stock none)
have no colour of their own: OpenSH draws them mid-grey, not in the grey code
(`real_units_materials_resolve`, 2026-12-12).

#### Gun mounts (2026-12-12)
A mounted library gun carries a `wpn_Cannon` controller on its root node, in the library
file's same-stem `.sim` or, for a library `.dat` without one, in the `.dat` itself (a GWX
deck-gun library). One OAE gun library's `.dat` name differs from its `.sim`'s and `.zon`'s
only by a space (D); OpenSH pairs them by name without spaces (`Vfs::companion`). Its embedded `obj_Turret` ([../sim/objects.md](../sim/objects.md)) names two nodes of the gun's
subtree: `Train`, the node that trains (`<DMY_88mm_UDeck_Gun_High_Rotation>` on the stock
8.8 cm, `DMY_20mmSingle_UFlak_High_Rotation` on the 2 cm; empty on the ships' library guns,
read as the whole mount training: Likely), and `Barrel`, the node that elevates
(`<88mm_UDeck_Gun_High_Body>`, `<20mmTwin_UFlak_High_Body>Single `; on ships' guns a
`…_barrel` or `…_cradle` node). Names match exactly in the data, trailing spaces included.
The station camera dummies (`DMY_…_Camera`, `…_ZoomCamera`; GWX's deck gun plain
`DMY_Camera`/`DMY_ZoomCamera`) hang under the `Barrel` node, so they train and elevate
with the gun. Axes (Likely, checked on the models): the barrel points along the elevating
node's −z, the training turns about the training node's up axis and the elevation about
the elevating node's x axis. Every turret of the eight playable boats at 13 dates 1939–1945
(stock 222, OAE 243, GWX 237 turret placements) has its barrel's geometry centred on −z of
that node (`real_units_slow_playable_guns_by_date`). The 2 cm guns on the type VIIC's tower
platform rest facing aft (their slot is turned half round).
The controller's `Fire.barrel` names a mesh node under the `Barrel` node (stock
`88mm_UDeck_Gun_High_Barrel`, `20mmSingle_UFlak_High_Barrel `, ships' `…_barrel`), and
`Fire.Muzzles[].position` one entry per barrel: zero for single barrels, `±0.1` / `0.3`
across for the 2 cm twins, four corners `0 / −0.52` by `0 / −0.22` for the quadruple
(read as metres across in that node's frame, Likely from the barrel spacing). The barrel
node's origin is not the muzzle: on the stock 8.8 cm it sits at the trunnions, the barrel's
geometry reaching 2.75 m forward of it along −z; on the 2 cm it is the barrel's middle
(OpenSH takes the geometry's tip, `documentation/rendering/moving-parts.md`, "Gun mounts").
Bytes-only read of the stock boat-gun library and the VIIC and three ship models, 2026-12-13.
Sweep of every unit and fitted tower of the three sets (`real_muzzles_…`, 2026-12-13): stock
869, OAE 1643, GWX 2026 gun placements; the four-gun 14-inch turrets give offsets up to
`4.2` across (`−3.6 … 3.6` on the KGV variant), the widest of the sets; a few mod entries
hold tens of metres (not read). Several ships' mounts sit on a slot pitched a few degrees
(the deck's sheer; a 3-inch on a destroyer escort about 5°), so the training axis is
tilted. Some mods name a `Barrel` node the gun lacks (a renamed cradle, e.g. a British
eight-barrel 2-pounder), put the gun's controller on the ship's mount point with no
geometry under it at load (GWX cruiser), or model a ship's mounts turned over or skewed (a
GWX Soviet cruiser); aircraft guns are mostly bare dummies. Some `.eqp` entries name a
mount point the model lacks (stock armed merchant cruiser `M02`…`M07` against
`cfg#M01_…02`…`07`; a carrier's `M01`…`M08` with no `M` points; one escort `A10`), so the
simulation has more mounts than the model shows guns.

#### Periscope masts (Confirmed travel and time, Likely geometry, 2026-12-12)
Each boat tower (`Objects/Turm…` models, the XXI's own hull model) has two periscope tube
nodes, `…_periscop F_High` / `…_periscop B_High` (XXI `…_PERISCOP_F` / `_B`), children of
the tower's inner node, with the mount point `cfg#O03_…` under `F` and `cfg#O02_…` under `B`
(the `.sns` periscope sensors), a camera dummy `Dummy_…periscop_F/B…` at the head, a
`…_ShipWake` (stock) or `…_Spray` (OAE/GWX) anchor and shadow/reflection helpers. Read as
`B` (aft) = attack, `F` (forward) = observation (the equipment order: slot 0 attack, `O02`
first; Likely). The node axes are upright (up = model +y on every boat). The tower's
own `.sim` (same stem as the tower `.dat`; the conning tower file) puts an `obj_Extensible`
controller on each tube: `type` 0 on `B` (attack), 1 on `F` (observation), `max_height` the
travel (m) and `ext_time` the time for it (s) (per set and boat: [../sim/README.md](../sim/README.md),
`obj_Extensible`); radar and aerial masts carry `type` 3 with height 0. No animation track
targets the tubes. At rest the tube is housed: its top lies at the top of the tower's
standard (stock VIIC 5.26 m with the inner tower mesh's top 5.26 m; IXC 4.77 / 4.81; II
12.93 / 12.84, the whole II model spanning y 4.3..13.0 m; XXI 7.30 / 7.63), the tube reaching 7.5–8.8 m down into the tower and hull.
OAE and GWX towers hide the tube node's own mesh (byte 25 = 0) and draw the tube as
`rotation dial` → `model` below it, and hang a pennant line (`…_tros` / `<pen_tros>` with
`cfg#F03…F14` flag points) under the attack tube. Counted over the playable German boats at
two dates (`real_masts`, 120 masts): every boat has both, except the OAE/GWX VIIF (`B`
only, modelled raised: its head 4.6 m above the rest of the tower) and the GWX VIIC/41 tower
(`F` only); the XIV and XXIII models have none.

#### Control surfaces (Likely, 2026-12-13)
The unit's `.sim` names the nodes of its rudders and diving planes ([../sim/README.md](../sim/README.md),
`unit_Ship.Rudders.Objects`, `Front_diveplane.Objects`, `Rear_diveplane.Objects`; the
`<marker>` entry is a placeholder). Inspected every `data/Submarine` and `data/Sea` unit
model of the three sets (`opensh-assets` real-data group `real_surfaces`; stock 8 boats /
56 ships, OAE 22 / 200, GWX 23 / 186):
- **Names.** Rudders `…_rudder_L` / `_R` (twin: VII, IX, mod XIV, VIIC/41, VIIF), `…_RUDER`
  (II, XXI, XXIII), `…_ruder` (mod midget boats), `…_Rudderr`; bow planes `…_plane_F`,
  `…_PLANE F`, `…_PLANE_F`, `…_FW_L PLANE` / `…_FW_R PLANE` (XXI: one node per side),
  `…_FPlane_axis` holding `…_Fplane_L`, `…_bowplanes`; stern planes `…_plane_B`,
  `…_PLANE B`, `…_BK PLANES`. Shadow volumes `SHD_…` with the same words are separate
  hidden nodes. Every stock boat's `.sim` lists all three kinds; the mods' AI-only boats
  (XIV, IXB/4, VIIC/41, IIB, VIIF in part, Gato, S, T, Shchuka, 600 class) list only their
  rudders although their models have plane nodes, and one mod boat lists none.
- **One node for both sides.** The stock and mod VII, IX and II bow and stern planes are a
  single node spanning both sides; only the XXI's bow planes are split (L/R).
- **Hinges.** The node's axes are the model's (the II's rudder node is turned 180° about Z,
  the XXI's bow-plane nodes about 80° about Y) and its origin lies on the surface: 15–40 %
  of the chord aft of the leading edge on the stock boats (VIIC rudders 29 %, bow planes
  30 %, stern planes 37 %), 50 % on the II's rudder (a balanced rudder), 0–4 % on some mod
  boats. Read as the hinge (Likely: a pivot at the leading part, as the propellers' hubs).
  Some mod ships put the origin far aft of the geometry or nowhere near the hull; the XXI's
  whole model lies 1.7 m to port of x = 0 and its rudder node origin on x = 0.
- **Folded bow planes (XXI; Likely, 2026-12-14).** The XXI's bow-plane nodes (`…_FW_L
  PLANE`, `…_FW_R PLANE`, the same in all three sets) are the only surface nodes of any
  boat or ship of the three sets turned about the vertical (`real_surfaces` sweep): 80°
  about +Y (port) and −Y (starboard), with the origin on the deck's edge near the stem
  (stock y 2.2 m, OAE/GWX 0.65 m, 26.3 m / 25.1 m forward of the model origin). In
  their own axes each plane is a flat plate across the hull (span 2.5 m outboard of the
  origin, 0.8 m inboard; chord 0.24 m ahead of it to 0.9 m aft; 0.2 m thick), so the
  turn lays it flat along the casing, tip aft: the folded pose. No controller, track,
  state graph or `.sim`/`.val`/`.zon` entry of any set moves these nodes or names a fold;
  the `.sim` lists them in `Front_diveplane.Objects` as any bow plane. Read as: the model
  holds them folded, undoing the node's turn rigs them out (Likely).
- **Counts.** Rudders found on every submarine but two mod midget boats (their rudder
  nodes have no geometry); planes on every stock boat type in every set; none on five mod
  boats (two midgets, two small coastal boats, one with a rudder node only). Ships: 49/56
  stock, 185/200 OAE, 170/186 GWX with a rudder.

OpenSH (`opensh_assets::surfaces`): the `.sim` lists first, the node names for a kind the
`.sim` lists none of; the hinge is vertical (rudder) or transverse (planes) through the node
origin when it lies within the surface's forward half, else a quarter chord aft of the
leading edge (*our choice*). A diving plane whose node is turned at least 10° about the
vertical (only the XXI's bow planes) is a folding plane (`PlaneFold`): the hinge is taken
from the rigged-out pose.

#### Torpedo-tube doors (Confirmed nodes and tracks, 2026-12-13)
Each boat's unit `.sim` lists its tubes in `wpn_SubTorpedoSys.Tubes[]` ([../sim/weapons.md](../sim/weapons.md)):
`ext_door` the node of the outer **shutter** (the flush plate in the hull's skin) and `door`
the node of the tube's round **cap** behind it. Names: `…_Door01_<tube>_anim` (shutter) /
`…_Door02_<tube>_anim` (cap) on the VII and IX, `…_EDoor…` / `…_IDoor…` and `…_DoorD…` /
`…_DoorD_B…` on others; `<tube>` reads `F`/`B` (bow/stern), `L`/`R`, `U`/`D`. `SHD_…`
nodes with the same words are their hidden shadow copies. The VIIC's bow shutters lie just
aft of the stem's forward edge, below the waterline, two a side (the `…F…` nodes near the
stem, "Frame and units" in [rendering.md](rendering.md)).
- **Motion.** No AnimationObject drives them: free-standing keyframe tracks do ([../anm.md](../anm.md),
  "Tracks on nodes"), a transform track (kind 4) whose target is the door node with its
  rotation and position key tracks. Every tube's clip lasts 5.0 s. The shutter turns over
  0–3.0 s: about the node's vertical axis by 16–20° on the bow tubes (the plate swinging
  in at its after edge about a hinge at its forward edge, opening a dark recess in the hull
  side), about its transverse axis on the stern tubes (VIIC 109°, IX 100°); the IX's
  shutters also slide 0.55 m. The cap holds still until 2.667 s and turns by 5.0 s: bow
  caps 90–96° about the vertical axis (IX lower caps 75°), stern caps 89–105° about the
  transverse axis. Some tracks start from a rotated rest pose (the II's by 180°, the IXD2's
  caps), so the motion is the track's pose relative to its first key. The stock VIIC bow
  shutter's middle moves 0.41 m inward and 0.02 m forward; its cap's middle 0.30 m inward
  and 0.32 m forward.
- **Shading.** The VIIC's shutter is a six-vertex panel with the hull's own material; its
  stored normals differ from the hull skin's normals at the same points by up to about 10°
  (the skin curves, the panel is near flat), so lit on its own it reads as a separate plate.
- **Counts** (`opensh-assets` real-data test `real_doors`): every boat with a
  `wpn_SubTorpedoSys` has both nodes and both tracks for every listed tube, stock 8 boats,
  OAE 11, GWX 11 (XXI 6 bow tubes; II A/B/D 3; VIIB, VIIC, VIIF 4 + 1; IXB, IXB/4, IXC,
  IXD2 4 + 2). The GWX VIIF's `.sim` names its doors with another type's prefix: its
  model's nodes match from the word `door` on.
- **VIIF and XXI.** The OAE and GWX VIIF (a mod boat no `[SUBMARINE_AMMOn]` lists) name
  five tubes in the `.sim`; the fifth door lies aft (z about +30), so the model carries four
  bow tubes and one stern tube (both packs name the VIIA's doors, the same nodes in both).
  The stock XXI's model is built off its centre line: the whole hull spans x −6.0 to +2.6
  (−5.1 to +1.7 amidships), so its six bow doors at x −1.3 and −2.1 lie symmetric about
  the hull's own middle (about x −1.7); the door reading is right. The OAE and GWX XXI's
  model is centred (doors at ±0.47). (Leftovers round, from the model's vertices.)

OpenSH (`opensh_assets::doors`): `tube_doors` pairs the `.sim`'s names with the model's
nodes (exact, else from `door` on; with no `.sim` list each cap is paired with the nearest
shutter within 6 m by name), the tube's mouth is the cap's geometry centre and stern
tubes lie aft of the model's middle. The doors are numbered by side as the simulation's
tubes are: the bow doors first, then the stern doors, each side in the `.sim` order; a fit
with no `[SUBMARINE_AMMOn]` (every tube a bow tube) takes its stern tubes from the model
(`SubmarineFit::split_by_model`).

#### Funnels
`obj_Funnel` controllers in the unit's `.sim` target the funnel node of the `.dat`; their
`smoke` link names a particle effect root (`#funnel_smoke` in stock) in a `Library/` file;
see [../sim/objects.md](../sim/objects.md), `obj_Funnel`.

Engine assembly (`opensh-assets`, 2026-12-11): the stock Type VIIC with its 1941 `.eqp`
(tower, 88 mm deck gun, 20 mm flak from `Library/`) assembles to 45 parts, 67.4 m long; all
64 stock ship/submarine units assemble with every texture resolved. Some `SHD_` shadow meshes
carry the visible flag (about 20 in stock), so the name prefix (`SHD_`, `reflect_`, `Pick_`)
must also exclude them. Equipment on the `SNK` mount point is the VII's and IX's snorkel
(its later dated entry; an `obj_Snorkel` lying along the casing) or, before it, the cover of
the casing where it would lie (the `…_SNK_mask` entries); both are part of the intact boat.

#### Radar aerials (Likely, read from the data 2026-12-13)
Tower sets (`Library/Sensors.dat`, the set's root node mounted on a tower's `cfg#R0n_`):
- Stock: every radar set's `SensorData` sits on the set's root with `Revolving=false`
  (FuMO 30/61/64 scan 0–360°, GEMA 340–20°); nothing in the data turns.
- OAE and GWX: FuMO 30, 61 and 64 carry their `SensorData` on a child node `<fmo_ant>`
  with `Revolving=true` (sweep period OAE 25 / 20 / 15 s, GWX 15 s); the `.sim` puts a
  `Dial` (`Type` 55, `Display` 1, a slide: `DispVal` [0, 0.1], `RealVal` [1, 0]) on
  `<fmo_ant>` and a `StateMachineCtl` graph (`Library/FMO_30.dat`) on the set roots. No
  rotation track or turning controller: the aerial node is the revolving sensor itself.
  Read as: `<fmo_ant>` turns about its own up axis with the set's beam (OpenSH's reading;
  the node's origin as the axis is not confirmed).

Ships: no ship `.sim` has a turning controller (the classes are `obj_Turret`, `obj_Funnel`,
`unit_Ship`, `cmdr_AIShip`, `obj_Hydro`…). A few pack ships carry keyframe tracks (track
controllers on the node, no animation object) that turn the radar node a full 360° in
place: OAE `NAGC_C2Appalachian` (`AGC1_Antena`), `NCA_Tuscaloosa`
(`NCA_Northampton_radar`), `T3C` (`T3C_Radar_SK`); GWX `NCA_Tuscaloosa`
(`NCA_Tusc_F_Radar`, 6 s, 7 keys, its last key 6° short of the full turn),
`NCVE_Attacker`, `NCVE_Bogue`, `NCVE_Casablanca` (`RadarSK…`, 12 s, 7 keys). The other ship
tracks move their node (depth-charge drops, barrels). Stock ships have none;
`AI_Sensors.dat` has no meshes.

#### Fittings (Confirmed nodes, graphs and clips, read from the data 2026-12-14)
The packs' radio aerial, flag, crew on deck, interior hatches and OAE's pennant line move by
state graphs (`StateMachineClass` records in `data/Library` `.dat`/`.sim`; a model node names
its graph in a `StateMachineCtl.GraphName`) that play clips of `data/Animations` on order
events (OpenSH reader `inspect scene --keys`, real-data group `real_fittings`). Stock has no
fitting graph or clip (its towers' aerial meshes are static).
- **Graph shape** (all of them): `Start` → `Idle`; `Idle`'s `Order <command>` branch → an
  up state whose branch plays the up clip → a held state (looping a clip, or none); its
  `Order` branches → a down state playing the down clip → `Idle`. Every graph starts in
  `Idle`, the model's rest pose being the lowered one.
- **Aerial** (`DF_ANT`, on a tower node holding `<ant_df>`; the XXI's on its hull file):
  raised by `Radio_operator` (OAE also `Send_contact_report`, `Send_patrol_report`,
  `Report_weather`), lowered by `Crash_dive`, `Periscope_depth`, `Snorkel_depth`, `Dive`,
  `Set_depth` and `Radio_operator_end`. Clips `DFA_All.anm`: OAE `DFA_Up` 7.0 s (up 1 m),
  `DFA_Rot` 60 s loop (turning ±90°), `DFA_Dn` 6.2 s; GWX up 2 s, a 16 s hold, down 2 s.
  GWX's 1944 VIIC, IXB, IXC and IXD2 towers have the node without a mesh.
- **Flag** (`SubFLG`, on the library flag `GE_subFLG` that the `.eqp`'s `F01` mounts):
  raised by OAE `Weapons_officer`, GWX `Watch_officer`; lowered on the depth orders and the
  end order. `FLG_GE.anm`: `FLG_Up` holds 2 s (GWX 5.5 s), then the flag jumps up 5.79 m
  out of the tower; `FLG_Dn` back at once; `FLG_Play` has no node tracks (the flag mesh
  waves by a `MeshAnimation` vertex morph; its `AnimatedTexture`, 2 × 2 tiles, sits over a
  single flag picture: [../controllers/dat-rendering.md](../controllers/dat-rendering.md); `FLG_Play`'s morph
  track names the flag node: [../anm.md](../anm.md), "Mesh morphs in `.dat` files").
- **Crew on deck**: OAE `UCS_COD` (node `<a_cod>` with `Deckstau`, `Crew_Bug`, `Crew_Mitte`,
  `Crew_Heck` in the boat file) raised by `Navigation_officer` (`UCS_CRW_Up`, at once),
  lowered on collisions, hits, depth orders, manning the guns, silent running, flank and
  full speed and the end order (`UCS_CRW_Dn`, 4 s); the figures are the boat file's
  placements (record type 11) of the crew library's `COD_OF_01..03`, `COD_CR_01..06` (and
  ropes), each with its own waving graph `CoD_…` (its clips morph the figure's `Body02`
  and move the head: [../anm.md](../anm.md), "Mesh morphs in `.dat` files"); their materials name `_B` bump maps as
  `selfillu` maps (as the crew folders' do). GWX `CREW_TYPE2`, `2D`, `7`, `7C`, `9`, `9D` on
  `DMY_Crew` (XXI `DMY_Crew_on_deck`) over static `<Crew_On_Deck_TypeN>` meshes: up on
  `Maneuver_officer` (`CREW_TYPE2D` `Navigation_officer`), down on the depth orders and the
  end order, `CREW_UP_n` / `CREW_DOWN_n` jumps of about 2 m.
- **Hatches** (`DD_Hatch`): only in the rooms (OAE and GWX VII and IX command rooms: two
  `hatch_handle_ROT`, `hatch CR_RR_ROT`); open on the order (OAE `Maneuver_officer`, GWX
  `Weapons_officer`), shut only on its end order, never on diving. `DD_Interior.anm`
  `Hatch_Open` 2.5 s (the door turns 90° about X between 0.75 and 1.25 s), `Hatch_Close`
  1.5 s. No exterior hatch moves in any set.
- **Other triggers** (the graphs' event branches, `GraphTriggers`): OAE's aerial also on
  `Send_contact_report`, `Send_patrol_report`, `Report_weather`; OAE's deck crew down also
  on `OnCollision`, `OnHitGreaterThan` (no argument), `UboatState TakingDamage`,
  `Man_the_deck_gun`, `Man_the_flak_gun`, `Man_the_deck_and_flak_guns`,
  `Rig_for_silent_running`, `Ahead_flank`, `Ahead_full`; the deck figures (`CoD_OF_1..3`,
  `CoD_CR_1..6`, all alike) wave on `Ahead_slow` / `Ahead_one_third` until `OnCollision`,
  `OnHitGreaterThan`, `TakingDamage` (a bare condition), the depth orders, the three gun
  orders, `Rig_for_silent_running`, `Ahead_standard`, `Ahead_flank`, `Ahead_full` or
  `Maneuver_officer_end`; GWX's flag also up on `UboatState InHarbor` / `InHarborNeutral`;
  GWX's other fitting graphs only their own orders and the depth orders. OAE's deck-crew
  graph's up and down states also play `PlayMsg` chat lines (the navigator's weather
  lines).
- **Lowered pose** (Confirmed keys, OpenSH reader 2026-12-19, real-data group
  `real_fittings`): a fitting's clips key the node's local translation in one frame, the
  down clip starting where the up clip ends (OAE `UCS_CRW_Up` −3 → 0 m and `UCS_CRW_Dn`
  0 → −3 m on `a_cod`; `DFA_Up` 0 → 1 m, `DFA_Dn` 1 → 0 m; GWX `CREW_UP_7` y 0.5 → 2.5 m,
  `CREW_DOWN_7` 2.5 → 0.5 m; OAE `FLG_Up` 0 → 5.79 m, `FLG_Dn` 5.79 → 0 m; GWX `FLG_Up`
  0 → −5.79 m over 5.5 s then 5.79 m, `FLG_Dn` 5.79 → −5.79 m). With the up clip's start as
  the stored pose, the down clip ends at the stored pose for the aerial, both packs' crew on
  deck and OAE's flag; GWX's flag ends 5.79 m under it; OAE's pennant line 3–4 m under it;
  the rooms' hatches at it. That stored, lowered pose lies inside the boat: OAE VIIC deck
  figures y −1.4..+0.4 m and ropes (`Tau-B`, `Tau-H`) about −1.3..−1.9 m under a casing at
  about +1.6 m (up: +3 m, on the deck); the flag and staff about −1.1..+0.3 m inside the
  tower (up +5.6 m, above the tower top); GWX VIIC crew meshes −0.6..+1.3 m (up +2 m).
  The only hide-like controller on these parts is `VisibleUnderWater` `Under=false` (OAE
  crew library `DMY_COD_01` and `Tau-B`; `SubsFlag.dat` `<subs_flag>`, `Stick_m` in both
  packs; each GWX crew mesh); no `HideObj`, no node with the visible byte off, no scale
  track.
- **Officer keys**: the graphs' orders confirm the profiles' readings of the officer keys
  (OAE Maneuver = hatches, Navigation = crew, Weapons = flag, Radio = aerial; GWX Maneuver =
  crew, Weapons = hatches, Watch = flag, Radio = aerial).

#### Pennants (Confirmed models and points, read from the data 2026-12-14)
OAE only. Its flag library (`SubsFlag.dat`) holds 61 pennant meshes (0.46 × 0.24 m, one
`Pennants.tga` atlas, each with a `MeshAnimation`) named `cargo_<t>`, `tanker_<t>`,
`troop_<t>`, `war_<t>` (tonnages 950–44 000), `cargo_Ship`, `war_Ship`, `tanker_Ship` and
`war_Plane`. Its boats' `.eqp` list twelve empty entries `F02`..`F13` (comments "Pennant
1".."Pennant 12"); the towers carry twelve points `cfg#F03_…`..`cfg#F14_…` (single
underscore; the flags' are `cfg#F01__…`, `cfg#F02__…`) under the pennant line
`…_tros` / `<pen_tros>`, a child of the attack periscope tube. None on the XXI and the first
VIIB tower. The line's graphs `TROS` (II), `TRS_V` (VII, IX), `TRS_S`: up on
`AAGuns_Update_target` (the flak's target key, Shift+K), down on the depth orders and
`DGuns_Update_target`; `trs_Up` holds 12 s, then the line jumps 7.9 m up and turns 100°
about X (`trs_v_Up` / `trs_s_Up` 90°, 8.2 / 7.3 m, unused by the graphs), so it hangs from
the raised periscope's head (Likely: with the periscope housed it lies inside the tower); `trs_Dn` back at once. How a kill's pennant is picked
and how many it flies: Unknown.

## Emblem slots
Read from the bytes of every conning tower model of the three sets (the material records and
the faces using them; `opensh-inspect` mesh CSV with its `material` column), 2026-12-15:
every tower carries a material named `cfg#E01` with no texture record, diffuse grey 149 and
no flags. Its faces are small quads on the tower's sides (stock `Turm7c_1`: two quads, one
each side, UVs spanning 0..1). The packs add a textured `cfg#E02` (`emblems_front_<tower>.tga`
on a front quad; GWX's picture is 256² fully transparent white) and `*_emblem` meshes. Stock's
Type XXI has its tower in the hull model and no `cfg#E` material; OAE's XXI has `cfg#E01`.
Reading (Likely): `cfg#E01` is where the player's emblem goes, like the other `cfg#<slot>`
equipment slots; nothing in the data names the picture it takes (`notes/content/units/library.md`,
"Emblems").
