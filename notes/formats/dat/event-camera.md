# `Library/EventCamera.dat`: the event camera's shots

Split by topic from the .dat note; status, provenance and counts: [overview.md](overview.md).
The scene container and node records are those of [records.md](records.md); the controller bodies
are in [../controllers/dat-motion.md](../controllers/dat-motion.md) (`BezierWP`, `FollowParent`)
and [../controllers/dat-weapons-sensors.md](../controllers/dat-weapons-sensors.md) (`EventProps`).

**Provenance.** Read by OpenSH's scene parser and controller decoder from `assets/stock`;
`assets/oae` and `assets/gwx` hold a byte-identical file (39 400 bytes). Which engine event
raises which shot is OpenSH's reading (the observer played the stock game's torpedo shots only,
`notes/observed/combat/torpedo-camera.md`).

## Layout (Confirmed)
- One root node `EventCamera_Waypoints` with 16 children, one per event, each at an arbitrary
  editor position (the offsets of the event nodes themselves are layout only and unused).
- An event node carries an `EventProps` controller and two children: `Camera_<abbr>` and
  `Target_<abbr>` (both at the origin; the camera node usually has a `FollowParent` controller),
  each holding the chain's waypoint nodes `Wp_<abbr>_C01..` and `Wp_<abbr>_T01..` (no mesh
  worth drawing; a marker mesh is shared).
- `EventProps`: `Event` (number), `Priority`, `IntrSamePrio`, `LifeTime` (s), `WpCameraStart` and
  `WpTargetStart` (names of the chains' first waypoints).
- `BezierWP` on a waypoint: `Link` (next waypoint, none at the end; a link back to the first
  closes a loop: only the torpedo run shot's camera loops), `Tangent` (3 floats), `Speed`
  (0..300), `Flags` 1, `WaitTime` 0.
- `FollowParent`: `Translation` and `Rotation` flags per axis, `Default` six floats (the first
  three the translation of an axis that is not followed).
- Waypoint positions are the nodes' translations summed up to the event node.

| Event | Node | Priority | Life (s) | Camera chain | Target chain |
|------:|------|---------:|---------:|--------------|--------------|
| 2 / 3 | `Torpedo_Launch_Left` / `_Right` | 125 | 10 | 2, speeds 3, 0 | 1 |
| 4 | `Torpedo_Cruise` | 126 | 60 | 4, looped, speeds 1, 1, 3, 1 | 1 |
| 5 | `Torpedo_Target_Left` | 130 | 20 | 5 | 1 |
| 6 / 7 / 8 / 9 | `Torpedo_Impact_FrontLeft` / `FrontRight` / `BackLeft` / `BackRight` | 131 | 30 | 2-4, speeds 100-300, last 0 | 1 |
| 10 | `Depth_Charge` | 150 | 20 | 2, speeds 6, 8 | 1 |
| 11 | `Ship_Sink` | 110 (same-priority cut) | 40 | 3, speeds 40, 15, 10 | 1 |
| 12 | `Plane_Fire_Bomb` | 127 | 14 | 2, speeds 10, 0 | 2 |
| 13 | `Plane_Cruise` | 120 | 300 | 2, speeds 10, 20 | 1 |
| 14 | `Plane_Damaged` | 128 (same-priority cut) | 60 | 2, speeds 20, 20 | 1 |
| 15 / 16 | `End_Mission_Underwater` / `_Surface` | 255 | 3600 | 2 | 1-2 |
| 17 | `Depth_Charges_Launch` | 145 | 25 | 2, speeds 1, 2 | 1 |

## Frame and units (Likely)
- Waypoints sit in the **subject's frame** with the model frame's axes (x starboard, y up, z ahead,
  `rendering.md`) in the original length unit (10 m). Evidence: the torpedo run shot's four
  camera points lie 0.7 unit from the torpedo's origin ahead, abeam and astern (7 m, the torpedo's
  half length) and the `Torpedo_Launch_*` camera, 3.9-4.8 units (39-48 m) ahead of the firing
  boat with its target 3.5 units ahead, falls a few metres beyond a bow tube's mouth, looking
  back, as the observed launch shot. The subject is the event's thing: the firing boat, the
  torpedo, the ship hit, the sinking ship, the aircraft, the depth charge, the escort, the
  player's boat (Likely for each; the node names say so).
- `Left`/`Right` and `Front`/`Back` name the side and half of the boat or ship (cameras at
  negative x for `Left`); the data mirrors the launch pair about x.
- `Speed` is read as m/s of the camera along the segment to the `Link`; 0 at the end holds; the
  run shot's loop at 1 m/s takes about 10 s from ahead of the torpedo to its side, as observed
  (2.25 s to about 9 s). Likely.
- `Tangent` values are as long as the chords (the aircraft shots' semicircle gives about twice the
  chord): read as the cubic Hermite derivative per segment in the same unit. Guess.
- `FollowParent` (Likely): translation flags say which axes of the camera node follow the
  subject's position (`1,0,1`: the height stays at the `Default` value above the sea), the
  rotation flag of the vertical axis whether the heading turns the frame (`0,1,0` and
  `0,0,0`: the aircraft, ship sinking and depth charge shots keep the world's axes); a node without the
  controller is carried along whole. Pitch and roll are not followed by OpenSH.

## OpenSH parser
`opensh_hud::event_cam::script::EventScript::parse` (scene parser plus `controllers::decode`), tests:
`event_cam/tests.rs` (`real_script_has_sixteen_shots`, ignored, real data).
