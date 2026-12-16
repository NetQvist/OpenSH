# `.dat` controller schemas: water surface, underwater and floating

Split by topic from the controller-classes note; status, provenance, file counts and open questions: [overview.md](overview.md).

#### `Caustics`

`ScaleX`, `ScaleY`, `OffsetY`, `ScaleZ`, `FPS` (5..16): underwater light pattern.

`FPS` is 16 on almost all bodies (stock 209 of 211); `data/Misc/caustics.tga` is a 1 × 4 sheet of
alike frames, so `FPS` reads as the flip-book's frame rate (Likely; survey in
[dat-rendering.md](dat-rendering.md), "Texture animation in the data").

Placements (the data, 2026-12-15, OpenSH survey `real_texanim_survey`; `ScaleX ScaleY
ScaleZ` / `OffsetY`): every body sits on a node with a mesh (stock 211 of 211; OAE and GWX
all but 3). Hull and superstructure meshes `0 −0.3…−1 1` / `0.4…0.6` (stock: `0 −1 1` /
0.4 on 94, `0 −0.8 1` / 0.43 on 52, `0 −0.5 1` / 0.5 on 33), the separate conning-tower models
`0 1 1` / 0.4, torpedoes and bombs `0 −7 3` / 0.8, the anti-submarine net `0.5 −0.2 1` /
−0.4 at `FPS` 5, the naval mine (and the packs' barrage balloon) `1 −0.9 1` / 1.5 at 12.
Each frame of the picture is a light network at its top fading to an even grey (about 100
of 255) at its bottom, mean 128. *Our reading* (not checked against the original): the
picture is laid along the node's axes, `ScaleY` and `OffsetY` placing the band down the
height (negative: the network at the top, the waterline side) and `ScaleX` / `ScaleZ`
running it across (`documentation/rendering/under-water.md`, "Caustics").

1425 bodies.

| Property | Type | Values |
|---|---|---|
| `ScaleX` | f32 | 0,0.5,1 |
| `ScaleY` | f32 | -7..1 |
| `OffsetY` | f32 | -0.4..1.5 |
| `ScaleZ` | f32 | 0..3 |
| `FPS` | f32 | 0..16 |

#### `FloatingObject`

No properties.

57 bodies.

| Property | Type | Values |
|---|---|---|


#### `UnderWaterFloatingObject`

No properties.

3 bodies.

| Property | Type | Values |
|---|---|---|


#### `VisibleUnderWater`

`Under` bool (897 of 3964 true).

3964 bodies.

| Property | Type | Values |
|---|---|---|
| `Under` | bool | true 897 / 3964 |

#### `WaterInteraction`

`StopAllParticles`, `CreateObject` (effect node link; 3572 of 4161 resolve), `WorldLink`, `Depth`, `DeleteMe`.

4161 bodies.

| Property | Type | Values |
|---|---|---|
| `StopAllParticles` | bool | true 3587 / 4161 |
| `CreateObject` | id (8) | link (effect node; 3572 of 4161 resolve) |
| `WorldLink` | bool | true 557 / 4161 |
| `Depth` | f32 | -10.09..0.15 |
| `DeleteMe` | bool | true 576 / 4161 |

#### `WaterReflection`

`ClipHeight`, `Reflection`, `Refraction` (u8 0/1/2: 7891/124/1), `FrustumTest`, `MinVisDim`, `MaxVisDim`, optional `MaxVisDistance`. Most frequent class (8016 bodies).

8016 bodies.

| Property | Type | Values |
|---|---|---|
| `ClipHeight` | f32 | -1046478848..16777216 |
| `Reflection` | bool | true 3839 / 8016 |
| `Refraction` | u8 | values 0,1,2 |
| `FrustumTest` | bool | true 7011 / 8016 |
| `MinVisDim` | f32 | 0..3 *(7950/8016)* |
| `MaxVisDim` | f32 | 0..14 *(7950/8016)* |
| `MaxVisDistance` | f32 | 0..1500 *(3170/8016)* |

#### `WaterSurfaceTransition`

`Diving`, `UsePreciseWaterHeight`, `Depth` (mods).

62 bodies.

| Property | Type | Values |
|---|---|---|
| `Diving` | bool | true 14 / 62 |
| `UsePreciseWaterHeight` | bool | true 51 / 62 |
| `Depth` | i32 (always 0) | 0 |

### Stream sets (the packs' boats)

Read from the bytes with the scene reader (`opensh-inspect scene --full --values`) and the
library index; confidence in brackets.

- **Where.** Every boat model `.dat` of OAE and of GWX (8 each) has a node named
  `<class>StreamSet` (e.g. `U7bStreamSet`) whose children are named for their place
  (`Water_ParticlesNN`, `_LUp`/`_RUp`, `_LStern`/`_RStern`, `Bow_Wave_left/right`,
  `Water_Floating_*`, `Gun_water_splash*`, …). Each child is placed and turned in the model
  and carries one `WaterInteraction` whose `CreateObject` links a node of the library file
  of the boats' streams (`data/Library/`, present in both packs, same size, a few bytes
  apart). Stock's boats carry no `WaterInteraction` and no such library. *(certain)*
- **Counts.** The OAE Type VIIC: about 260 `WaterInteraction` bodies, 242 children read
  with a started generator, 17 distinct generators, no link unresolved, 4 linking a node
  without a started generator. GWX's VIIC: 239 / 16, 49 links to ids its library does not
  hold (the `Over_Water_Hole_*` children: read as switched off), plus a coning splash
  generator. *(certain: counts as read)*
- **The library's generators** (23 nodes in the file): side drains (left and right, two
  each), side sprays, casing streams (left and right, two each), the tower's drains, the
  deck drains, the bow splashes, the gun's splashes, floating water at the bow and
  amidships, and a stern depth splash. Each node holds a `WaterSurfaceTransition`, a
  `FastParticleGenerator`, `VisibleUnderWater` (`Under` false) and, on some, a speed window
  (`FastGenSpeedControl` / `GenSpeedControl`, × 10 m/s) or height window
  (`FastGenHeightControl` / `GenHeightControl`, × 10 m). *(certain)*
- **Values.** Drains and streams: `LifeTime` 2.5–3.5 s (the tower's 10 s), the rate
  falling over the generator's life from 2 to 0 (`OverLife`), 5–25 particles a second,
  particle life 0.5 × `LifeScale` 1.5–2, sideways direction (−1, 0, 0) on the left, speed
  0.1 (× 10 m/s), weight 0.5 × `WeightScale` 2.5, `LocalMovement` true; bitmaps of the
  splash, drain and spray textures. The bow splashes: going under, the calm level, speed
  window 0.2–0.4. The floating water: going under, the waves' surface, `WorldLink` true,
  with a `FloatingObject`. *(certain: values as read)*
- **`WaterSurfaceTransition`.** `Diving` false (all with `UsePreciseWaterHeight` true):
  the generator starts as its node comes out of the water; true: as it goes under. Our
  reading: `UsePreciseWaterHeight` true measures against the waves' surface, false
  against the calm sea level. *(likely: names and observation agree,
  `notes/observed/presentation/exterior-rendering.md`, "Water streaming from the
  casing")*
- **`WaterInteraction.Depth`.** In the 10 m unit (−0.02 to 0.0 on the casing nodes): the
  level the node crosses. `WorldLink` false on the drains (the particles move with the
  hull). `StopAllParticles`, `DeleteMe`: not used by us. *(likely)*
- **One start, one run.** A generator runs once per start over its `LifeTime` and its rate
  curve; a newer start cuts the older run short. *(guess, consistent with the curves
  falling to nothing and the observation)*
- **The packs' tower drains.** OAE's conning-tower models (several `Turm*` files under
  `data/Objects/`, mounted on the boat by its equipment) carry nodes of their own with a
  `WaterInteraction` each (`Depth` 0, `WorldLink` false): two link the boats' streams
  library's deck drains (a generator with a `WaterSurfaceTransition`), two (`WPS`, `WPS1`)
  link a separate library of two stream generators, left and right. That library's
  generators have no `WaterSurfaceTransition`: a `FastParticleGenerator` (`LifeTime` 4,
  `EmissionArea` 0.0258, `UseShipWakeColor` false, no wind), a height window
  (`FastGenHeightControl` 0–24) and, on one, a speed window (`FastGenSpeedControl` 0–1,
  with `MinParameters` scaling velocity 1.5, weight 10, size 0.5), `VisibleUnderWater`
  (`Under` false), the drainage and a grey spray material. What starts them without a
  transition is open (the `WaterInteraction` crossing alone, either way, is the likely
  reading). Not drawn yet: the stream sets are read from the boat's own model, not from
  the mounted tower's. *(certain: contents; open: trigger)*
- **Textures.** The boats' streams library embeds its textures: a streaked fall
  (`waterspray`, vertical streaks: the casing streams' main bitmap), a drain texture of
  four curved streams in a 2 × 2 layout, a splash, fine drops, a spurt, a circle splash, a
  conning wave and a deck wave. Nothing in the generators picks one quarter of the drain
  texture; drawn whole. *(certain: contents; open: whether the original draws a quarter)*
- **The casing generators' values** (OAE VIIC, as read): the slot rows' generators
  (27 / 22 / 24 / 25 nodes, y 0.8–1.35 m) have a splash (size 1 m), the drain texture
  (2 m) and the streaked fall (2 m, 25 a second, speed 1.5 m/s outward); sizes grow over
  each particle's life from a quarter or a third, opacity rises in the first fifth and
  fades out, all colours white; rates fall from twice the rate to none over the run.
- **Comments.** The library files of both packs carry their authors' free-text notes
  listing what the effects are for (sprays through the hull holes round the tanks, water
  through the deck, bow waves, stern and bow water dust); used for behaviour only (ADR
  0020, 0024), not copied.
- **Other drain effects.** The names also appear in the packs' gun, effect-base and
  particle libraries; not examined. Whether the bow splashes (going under, at speed) and
  the floating water explain the stem plume and the stern's low white water of the
  earlier references: the bow splashes are placed at the stem and start only as the stem
  goes under at 2–4 m/s (a plunge, not a steady plume), the floating water only as nodes
  go under; neither is continuous in a calm sea. *(likely: they add to, not explain, the
  steady plume)*
