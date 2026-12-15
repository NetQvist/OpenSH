# `.dat` controller schemas: cameras and optics

Split by topic from the controller-classes note; status, provenance, file counts and open questions: [overview.md](overview.md).

#### `CameraEffects`

`DropsDuration`, `BlurDuration`, `Radius`.

20 bodies.

| Property | Type | Values |
|---|---|---|
| `DropsDuration` | f32 | 0..15 |
| `BlurDuration` | f32 | 0..15 |
| `Radius` | f32 | 0,0.03,0.1 |

#### `CameraParams`

Camera definition: `AngularAngle` (50.75..95), `ClipDistance`, `FarDistance` (20..22000), `FreeMode`, `Environment` (1..3), `Viewport` Left/Right/Top/Bottom (0..1 screen fractions).

85 bodies.

| Property | Type | Values |
|---|---|---|
| `AngularAngle` | f32 | 0..95 |
| `ClipDistance` | f32 | 0..5 |
| `FarDistance` | f32 | 0..22000 |
| `FreeMode` | bool | true 19 / 85 |
| `Environment` | i32 | 0..3 |
| `Viewport` | struct |  |
| `Viewport.Left` | f32 | 0..0.119792 |
| `Viewport.Right` | f32 | 0..1 |
| `Viewport.Top` | f32 | 0..1 |
| `Viewport.Bottom` | f32 | 0..0.390625 |

#### `CameraPositioner`

`VirtualCameras[]`: `Object` node link (56/56 resolve), `Translation`/`Rotation` three 0/1 flags, `Always`.

17 bodies.

| Property | Type | Values |
|---|---|---|
| `VirtualCameras` | array |  |
| `VirtualCameras[].Object` | id (8) | link; zero in 0 of 56 |
| `VirtualCameras[].Translation` | u8[3] | 000000, 000001, 010001, 010101 |
| `VirtualCameras[].Rotation` | u8[3] | 000000, 000100, 010101 |
| `VirtualCameras[].Always` | bool | true 46 / 56 |

#### `EyeBall`

`UpLimit`, `DownLimit`, `RightLeftLimit`, `TargetToTarget`.

78 bodies.

| Property | Type | Values |
|---|---|---|
| `UpLimit` | f32 | 0,7 |
| `DownLimit` | f32 | 0,7 |
| `RightLeftLimit` | f32 | 0,18 |
| `TargetToTarget` | f32 | 0,0.4 |

On the crew heads (read 2026-12-13 from the bytes of every `data/Crew/Head/*/*/*.dat`, stock /
OAE / GWX alike): 16 controllers, one on each eye node (`<OFF_Eye01_L>`, `<OFF_Eye01_R>`,
the same in the other heads), all with `UpLimit` 7, `DownLimit` 7, `RightLeftLimit` 18 and
`TargetToTarget` 0.4. Our reading (Likely): degrees the eye turns from straight ahead, and
the seconds it takes from one target to another. OpenSH: `opensh-assets::crew::eyes`.

#### `Optical`

`MinZoom`, `MaxZoom`, `ZoomLevels` (list of f32).

31 bodies.

| Property | Type | Values |
|---|---|---|
| `MinZoom` | f32 | 0,1 |
| `MaxZoom` | f32 | 0..12 |
| `ZoomLevels` | list<4B: f32> | 0..8 |

Values on the optic camera nodes of `data/Library/Cameras.dat` (decoded 2026-12-12 with
`controllers::decode`; `MinZoom` 1 and `MaxZoom` 10 everywhere except OAE UZO `MaxZoom` 12),
with the same node's `CameraParams.AngularAngle` (degrees):

| Node | Stock zoom / angle | OAE zoom / angle | GWX zoom / angle |
|---|---|---|---|
| `_Dummy_Cam_Periscope` (attack) | 1.5, 6 / 57.265 | 1.5, 6 / 60 | 1.5, 6 / 50.75 |
| `_Dummy_Cam_Obs_Periscope` | 1, 4 / 57.265 | 1.5, 6 / 60 | 1.5, 6 / 50.75 |
| `_Dummy_Cam_UZO` | 7 / 57.265 | 1, 6.6 / 60 | 7.1 / 50.75 |
| `_Dummy_Cam_Binocular` | 7 / 91.8 | 8 / 90 | 8 / 50.75 |
| deck gun, 37 mm, 20 mm sights | 1, 2, 4 (20 mm: 1, 2) / – | same | deck gun 1, 5 |
| `_Dummy_Cam_ObjectView` chain (camera 14) | none | 1, 2, 3, 4 (on `Dummy_Cam_ObjectView3`, `MaxZoom` 4) | same as OAE |

The stock periscope `CameraParams.Viewport` (Left 0.065, Right 0.642, Top 0.941, Bottom
0.173 of the screen) is square at 4:3, so `AngularAngle` most likely spans the optic's
viewport (Likely); the stock UZO viewport is wider than tall (the binocular frame). The
stock magnifications match the manual's reticle table (1×/1.5× and 4×/6× periscope, 7× UZO;
`notes/manual/torpedo-attacks.md`).

The surfaced station camera nodes (decoded 2026-12-12; the station's `.cam` `Camera` index
and the boat model's camera dummies pick them; values along the node's single-child chain
`CameraParams`, `Optical`, `RestrictedRotation` `Elevation`, `AxisRotation` axis 0):

| Node | Stock | OAE | GWX |
|---|---|---|---|
| `_Dummy_Cam_ConningDeck` (5) | look −30..90 | look ±90, `FreeMove` | look ±90 |
| `_Dummy_Cam_DeckGun` (7) | zoom 1, 2, 4; elevation −10..70 | zoom 1, 2, 4; ±90 | zoom 1, 5; ±90 |
| `_Dummy_Cam_DeckGunZoom` (17) | zoom 1, 2, 4; `MoveCannon` range 500..20000 step 10 | zoom 1, 2, 4 | zoom 1, 5; angle 95 with a viewport (left 0.12, right 0.57, top 0.94) |
| `_Dummy_Cam_AA20mmPortGun`/`StarbGun` (10, 11) | zoom 1, 2; elevation −10..60 | zoom 1, 2; ±90 | zoom 1, 2; ±90 |
| `_Dummy_Cam_AA37mmGun` (9) | zoom 1, 2, 4; elevation −10..70 | zoom 1, 2, 4; ±90 | zoom 1, 2, 4; ±90 |

`CameraParams.AngularAngle` on all of them: stock 75, OAE 69, GWX 72 (GWX's sight camera
95); `ClipDistance` 0.1.

On the type VIIC model the dummies are `Dummy_Turm7c_…_conning_deck…` (the bridge, looking
forward; the UZO straight ahead of it, 2026-12-15; the type II hulls carry a second
`Dummy_NSS_Uboat2…_conning_deck` on the deck under the tower's, 3.6 m lower, where the tower
is mounted), `DMY_88mm_UDeck_Gun_High_Camera` and `…_ZoomCamera` (forward), and
`DMY_20mmShield_Single_UFlak_High_Camera` (axis aft) under the tower's `cfg#A01…` node.
