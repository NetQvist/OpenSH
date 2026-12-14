# `.sim` schemas: units (`unit_*`: aircraft, coastal defence, ships, submarines)

Split by topic from the .sim note; status, provenance, file counts and open questions: [overview.md](overview.md).

#### `unit_Airplane`

Embedded `unit_Ship` plus `Wings` (`drag`, `Left`, `Right`, `Back` node-name lists). `max_speed` equals cfg `MaxSpeed` in 61 of 112.

112 bodies.

| Property | Type | Values |
|---|---|---|
| `unit_Ship` | struct |  |
| `unit_Ship.obj_Hydro` | struct |  |
| `unit_Ship.obj_Hydro.Debug` | struct |  |
| `unit_Ship.obj_Hydro.Debug.params` | bool | true 0 / 112 |
| `unit_Ship.obj_Hydro.Debug.GC` | bool | true 0 / 112 |
| `unit_Ship.obj_Hydro.Debug.SD` | bool | true 0 / 112 |
| `unit_Ship.obj_Hydro.mass` | f32 | 0..17 |
| `unit_Ship.obj_Hydro.gc_height` | i32 (always 0) | 0 |
| `unit_Ship.obj_Hydro.fr_ratio` | f32 | 0..0.75 |
| `unit_Ship.obj_Hydro.put_on_water` | bool | true 0 / 112 |
| `unit_Ship.obj_Hydro.Surfaced` | struct |  |
| `unit_Ship.obj_Hydro.Surfaced.displacement` | f32 | 0..4 |
| `unit_Ship.obj_Hydro.Surfaced.draught` | f32 | 0,25 |
| `unit_Ship.obj_Hydro.Surfaced.drag` | struct |  |
| `unit_Ship.obj_Hydro.Surfaced.drag.LR` | f32 | 0,0.1 |
| `unit_Ship.obj_Hydro.Surfaced.drag.UD` | f32 | 0,0.1 |
| `unit_Ship.obj_Hydro.Submerged` | struct |  |
| `unit_Ship.obj_Hydro.Submerged.displacement` | f32 | 0..8 |
| `unit_Ship.obj_Hydro.Submerged.draught` | i32 (always 0) | 0 |
| `unit_Ship.obj_Hydro.Submerged.drag` | struct |  |
| `unit_Ship.obj_Hydro.Submerged.drag.LR` | f32 | 0,0.1 |
| `unit_Ship.obj_Hydro.Submerged.drag.UD` | f32 | 0,0.1 |
| `unit_Ship.Propulsion` | struct |  |
| `unit_Ship.Propulsion.Propellers` | list of strings | e.g. `ATB_Avenger_helix`, `Catalina_engine_partL`, `Catalina_engine_partR` |
| `unit_Ship.Propulsion.max_speed` | f32 | 0..380 |
| `unit_Ship.Propulsion.max_force` | f32 | 0..6 |
| `unit_Ship.Propulsion.eng_power` | f32 | 0..10000 |
| `unit_Ship.Propulsion.eng_rpm` | f32 | 0..2500 |
| `unit_Ship.Rudders` | struct |  |
| `unit_Ship.Rudders.Objects` | list of strings | e.g. `<marker>`, `Catalina_rudder`, `ATBS_Swordfish_rudder` |
| `unit_Ship.Rudders.drag` | f32 | 0..0.1 |
| `unit_Ship.Rudders.prop_fact` | i32 (always 0) | 0 |
| `Wings` | struct |  |
| `Wings.drag` | f32 | 0..3 |
| `Wings.Left` | list of strings | e.g. `<marker>`, `ATB_Avenger_LeftWing`, `Catalina_left_wing` |
| `Wings.Right` | list of strings | e.g. `<marker>`, `ATB_Avenger_RightWing`, `Catalina_right_wing` |
| `Wings.Back` | list of strings | e.g. `<marker>`, `Catalina_small_wing`, `ATBS_Swordfish_rudder` |

#### `unit_CostalDefense`

No properties; shore-defence marker.

26 bodies.

| Property | Type | Values |
|---|---|---|


#### `unit_Ship`

Ship physics: `obj_Hydro` (see there), `Propulsion` (`Propellers` = node-name list, `max_speed`, `max_force`, `eng_power`, `eng_rpm`), `Rudders` (`Objects` node-name list, `drag`, `prop_fact`). Cross-check with the paired unit `.cfg` (all sets, 457 bodies): `Propulsion.max_speed` equals `[Unit] MaxSpeed` (knots) in 355; `Surfaced.draught` equals `Draft` in 168 (many mod bodies hold 0); `Surfaced.displacement` equals `Displacement` in 46.

Units (Likely, stock, 2026-12-11): `obj_Hydro.mass` is in tonnes on ships (it equals the displacement, e.g. 42343 for the largest battleship; submarines hold 0 and put the tonnage in `Surfaced`/`Submerged.displacement`, 761/865 for the VIIC, the manual's figures); `eng_power` is horsepower (Likely from the name `eng_power`: VIIC 3200 diesel / 750 electric, destroyers 19000-72100; plausibility check only: consistent with historical shaft-horsepower magnitudes); `max_speed` is knots. The mods retune `Propulsion.max_speed` without touching the cfg (VIIC: cfg 17.0 in all sets, `.sim` 17.0 / 17.7 / 18.2 in stock / OAE / GWX). `obj_Hydro.gc_height` reads as metres of the centre of gravity above the keel (Likely, stock 2026-12-12): all eight stock submarines hold half their surfaced draught (VIIC 2.4 at 4.8 m), merchants about their draught (2.5 at 2.4 m, 8.2 at 8.2 m, 6.5 at 7.8 m), large warships 0.9-1.6 times it (a carrier 13 at 8.3 m); some small civilian craft hold 0. Read by `opensh-sim::data` (`documentation/simulation/unit-data.md`, "Unit data"; used for roll in "Sea").

457 bodies.

| Property | Type | Values |
|---|---|---|
| `obj_Hydro` | struct |  |
| `obj_Hydro.Debug` | struct |  |
| `obj_Hydro.Debug.params` | bool | true 0 / 457 |
| `obj_Hydro.Debug.GC` | bool | true 0 / 457 |
| `obj_Hydro.Debug.SD` | bool | true 0 / 457 |
| `obj_Hydro.mass` | f32 | 0..3.6e+06 |
| `obj_Hydro.gc_height` | f32 | -2.5..13 |
| `obj_Hydro.fr_ratio` | f32 | 0..0.5 |
| `obj_Hydro.put_on_water` | bool | true 436 / 457 |
| `obj_Hydro.Surfaced` | struct |  |
| `obj_Hydro.Surfaced.displacement` | f32 | 0..81961 |
| `obj_Hydro.Surfaced.draught` | f32 | 0..13.59 |
| `obj_Hydro.Surfaced.drag` | struct |  |
| `obj_Hydro.Surfaced.drag.LR` | f32 | 0..20 |
| `obj_Hydro.Surfaced.drag.UD` | f32 | 0..1 |
| `obj_Hydro.Surfaced.drag.FR` | i32 (always 0) | 0 *(1/457)* |
| `obj_Hydro.Submerged` | struct |  |
| `obj_Hydro.Submerged.displacement` | f32 | 0..15650 |
| `obj_Hydro.Submerged.draught` | f32 | -12..33 |
| `obj_Hydro.Submerged.drag` | struct |  |
| `obj_Hydro.Submerged.drag.LR` | f32 | 0..0.8 |
| `obj_Hydro.Submerged.drag.UD` | f32 | 0..1 |
| `obj_Hydro.Submerged.drag.FR` | i32 (always 0) | 0 *(1/457)* |
| `Propulsion` | struct |  |
| `Propulsion.Propellers` | list of strings | e.g. `NATF_propeller01`, `NF_Boat_2_propeller`, `NKSQ_propeller` |
| `Propulsion.max_speed` | f32 | 0..43.8 |
| `Propulsion.max_force` | i32 (always 0) | 0 |
| `Propulsion.eng_power` | f32 | 0..320000 |
| `Propulsion.eng_rpm` | f32 | 0..1600 |
| `Rudders` | struct |  *(451/457)* |
| `Rudders.Objects` | list of strings | e.g. `<marker>`, `BUOYGD_Ruder01`, `BUOYGD_Ruder02` |
| `Rudders.drag` | f32 | 0..0.9 |
| `Rudders.prop_fact` | f32 | -10..0.05 |

#### `unit_Submarine`

Embedded `unit_Ship` plus `Front_diveplane`, `Rear_diveplane`, `E_propulsion` (electric: `max_speed`, `eng_power`, `eng_rpm`), `Ranges` (`Surfaced`/`Submerged` `miles` and `knots`: endurance) and `Ballast.ManBT_flood_speed`.

26 bodies.

| Property | Type | Values |
|---|---|---|
| `unit_Ship` | struct |  |
| `unit_Ship.obj_Hydro` | struct |  |
| `unit_Ship.obj_Hydro.Debug` | struct |  |
| `unit_Ship.obj_Hydro.Debug.params` | bool | true 0 / 26 |
| `unit_Ship.obj_Hydro.Debug.GC` | bool | true 0 / 26 |
| `unit_Ship.obj_Hydro.Debug.SD` | bool | true 0 / 26 |
| `unit_Ship.obj_Hydro.mass` | f32 | 0..1616 |
| `unit_Ship.obj_Hydro.gc_height` | f32 | 0..2.8 |
| `unit_Ship.obj_Hydro.fr_ratio` | f32 | 0,0.5 |
| `unit_Ship.obj_Hydro.put_on_water` | bool | true 26 / 26 |
| `unit_Ship.obj_Hydro.Surfaced` | struct |  |
| `unit_Ship.obj_Hydro.Surfaced.displacement` | f32 | 0..1621 |
| `unit_Ship.obj_Hydro.Surfaced.draught` | f32 | 0..12 |
| `unit_Ship.obj_Hydro.Surfaced.drag` | struct |  |
| `unit_Ship.obj_Hydro.Surfaced.drag.LR` | f32 | 0..0.97 |
| `unit_Ship.obj_Hydro.Surfaced.drag.UD` | f32 | 0..0.6 |
| `unit_Ship.obj_Hydro.Submerged` | struct |  |
| `unit_Ship.obj_Hydro.Submerged.displacement` | f32 | 0..1819 |
| `unit_Ship.obj_Hydro.Submerged.draught` | f32 | 0..13 |
| `unit_Ship.obj_Hydro.Submerged.drag` | struct |  |
| `unit_Ship.obj_Hydro.Submerged.drag.LR` | f32 | 0..0.5 |
| `unit_Ship.obj_Hydro.Submerged.drag.UD` | f32 | 0..0.15 |
| `unit_Ship.Propulsion` | struct |  |
| `unit_Ship.Propulsion.Propellers` | list of strings | e.g. `NSS_Uboat21_PROPELLER L`, `NSS_Uboat21_PROPELLER R`, `NSS_Uboat2A_PROPELLER L` |
| `unit_Ship.Propulsion.max_speed` | f32 | 0..21 |
| `unit_Ship.Propulsion.max_force` | i32 (always 0) | 0 |
| `unit_Ship.Propulsion.eng_power` | f32 | 0..4475 |
| `unit_Ship.Propulsion.eng_rpm` | f32 | 0..550 |
| `unit_Ship.Rudders` | struct |  |
| `unit_Ship.Rudders.Objects` | list of strings | e.g. `<marker>`, `NSS_Uboat21_RUDER`, `NSS_Uboat2A_RUDER` |
| `unit_Ship.Rudders.drag` | f32 | 0..0.05 |
| `unit_Ship.Rudders.prop_fact` | f32 | 0,0.05 |
| `Front_diveplane` | struct |  |
| `Front_diveplane.Objects` | list of strings | e.g. `<marker>`, `NSS_Uboat21_FW_L PLANE`, `NSS_Uboat21_FW_R PLANE` |
| `Front_diveplane.drag` | f32 | 0..0.025 |
| `Front_diveplane.prop_fact` | i32 (always 0) | 0 |
| `Rear_diveplane` | struct |  |
| `Rear_diveplane.Objects` | list of strings | e.g. `<marker>`, `NSS_Uboat21_BK PLANES`, `NSS_Uboat2A_PLANE B` |
| `Rear_diveplane.drag` | f32 | 0..0.025 |
| `Rear_diveplane.prop_fact` | f32 | 0,0.05 |
| `E_propulsion` | struct |  |
| `E_propulsion.max_speed` | f32 | 0..17.5 |
| `E_propulsion.eng_power` | f32 | 0..5000 |
| `E_propulsion.eng_rpm` | f32 | 0..560 |
| `Ranges` | struct |  |
| `Ranges.Surfaced` | struct |  |
| `Ranges.Surfaced.miles` | f32 | 0..46621 |
| `Ranges.Surfaced.knots` | f32 | 0,12 |
| `Ranges.Submerged` | struct |  |
| `Ranges.Submerged.miles` | f32 | 0..340 |
| `Ranges.Submerged.knots` | f32 | 0..6 |
| `Ballast` | struct |  |
| `Ballast.ManBT_flood_speed` | f32 | 0..20000 |

Control surfaces and tanks (Likely, all three sets, 2026-12-12; read by `opensh-sim::data`,
used in `documentation/simulation/README.md`, "Per-boat handling"; per-boat values in
`notes/content/units/boat-handling.md`):
- `Rudders.prop_fact` and `Rear_diveplane.prop_fact` hold 0.05 on every submarine that has
  rudder and plane data; `Front_diveplane.prop_fact` is 0 on every boat. Read as the share
  of a surface's authority left without the propellers' wash (the observer, 2026-12-12: without
  wash the rudder is about 20 times weaker, the stern planes likewise; 1/20 = 0.05). The
  rudder and the stern planes sit behind the screws, the bow planes do not, which matches
  0 on the bow planes; 0 is read as "no wash term" (full authority from the hull's speed).
  Ships: stock 49 of 56 hold 0.05 (with `Rudders.drag` 0.03), 7 hold 0; OAE mostly 0.05,
  7 bodies 0.02 or 0.9; one GWX body holds -10 (drag 0.135). OpenSH does not use the ship
  values yet.
- `Rudders.drag` (stock: 0.05 on most boats, 0.04 Type IID, 0.02 Type XXI) and
  `Front_diveplane.drag` / `Rear_diveplane.drag` (0.025 Type II and VIIC, 0.023 VIIB, 0.02
  Type IX, 0.01 Type XXI) read as a relative size of the surface (Likely from the name and
  the ordering; the unit is unknown).
- `Ballast.ManBT_flood_speed` (VIIC 10 000, VIIB/IID 9 000, IX 7 000, IIA 6 000, XXI
  20 000; OAE VIIC 8 000): a flow per second into the main tanks, Likely kg/s or l/s (the
  VIIC's reserve buoyancy of about 104 t gives 10.4 s against the observed 10 s); for the
  other boats it does not match the dives observed by an agent playing the original stock
  game (2026-12-12), see `notes/content/units/boat-handling.md`.
- `Rudders.Objects`, `Front_diveplane.Objects` and `Rear_diveplane.Objects` name the
  nodes of the unit's `.dat` that turn (all three sets; OpenSH `opensh_assets::surfaces`;
  names and hinges: [../dat/unit-assembly.md](../dat/unit-assembly.md), "Control surfaces").
- Many mod AI-only boats carry a bare `unit_Ship` tree without planes, `E_propulsion` or
  `Ballast`.
