# Unit data

## Unit data

Module `data` (`src/crates/opensh-sim/src/data.rs`; notes: `notes/content/units/README.md`,
`notes/content/units/submarines.md`, `notes/content/units/roster.md`, `notes/formats/sim/README.md`, `cfg.md`).

- **Names.** `.mis` `Class=` values are class ids: the unit cfg's `[Unit] ClassName`, not
  the folder name. `UnitCatalog::build(vfs)` scans `data/Sea/*/` (ships) and
  `data/Submarine/*/` (submarines) and `data/Air/*/` (aircraft, see "Aircraft"), one cfg per folder (`<Folder>.cfg` first). `find`
  matches the class id, then the folder name (both case-insensitive); `resolve` also
  follows a roster alias (`data/Roster/*/*/<name>.cfg` → its `[UnitClass] ClassName`).
  `load_unit_class(vfs, name)` takes a folder name directly, else builds a catalog per call;
  loaders of many classes use one `UnitCatalog` and `UnitCatalog::load` (each class is
  read once per catalogue and cloned after; a class that fails to load is tried again).
  A boat's assembled model, which the class, the escorts' tower box and the periscopes
  read for a few values, is built once per load (`data::boat_model`, shared through
  `opensh_assets::shared` while held).
- **Files.** `<stem>.cfg` (required), `<stem>.sim` (optional; a missing or broken one
  leaves cfg values and defaults), `model` = `<stem>.dat` path.
- **Values** (SI inside; knots × 1852/3600, nautical miles × 1852, horsepower × 745.7 W):

| Field | Source (first found wins) |
|-------|---------------------------|
| `ShipParams.hull.length` / `beam` | cfg `Length` / `Width` (`Beam` alias; a decimal comma is accepted) |
| `hull.draught` | cfg `Draft`, `.sim` `obj_Hydro.Surfaced.draught`, else 0.06 × length |
| `mast` | cfg `Mast` (`None` if absent: stock submarines) |
| `unit_type` | cfg `UnitType` (`is_merchant()` 100–105, `is_warship()` 0–13) |
| `mass` | `.sim` `obj_Hydro.mass`, else (also where it is 0) its `Surfaced.displacement`, both long tons (1 016.05 kg; `params::LONG_TON`) for every floating unit, ship or submarine (twoteam/answers_round6_hull.md, twoteam/answers_round7_dive.md r6dive DIV 9.5 (A)); else 1 000 long tons (`data::DEFAULT_DISPLACEMENT`); the cfg `Displacement` is never the mass (twoteam/answers_round9_boat.md r7dive DIV 9.5 (A)). A tonnage shown from it (a kill without a recognition figure, a mission's tonnage goal) is the mass over a long ton, the data's figure |
| `propulsion.max_speed` | `.sim` `Propulsion.max_speed`, else cfg `MaxSpeed` (knots); submarines: the cfg's when it differs by more than 0.5 kt (below) |
| `propulsion.power` / `rpm` | `.sim` `Propulsion.eng_power` (horsepower: stock VIIC 3200, Fletcher 60000, matching historical shp; Likely) / `eng_rpm` |
| `telegraph` | cfg `[EngineProperties]` (submarines); ships: the stock table |
| `SubmarineParams.electric` | `.sim` `E_propulsion.max_speed` (else cfg `MaxSpeedSubmerged`; the cfg's on a mismatch, below), `eng_power`, `eng_rpm` |
| `cfg_speeds` | cfg `MaxSpeed` / `MaxSpeedSubmerged` (both present) |
| `submerged_mass` / `surfaced_mass` | `.sim` `Submerged.displacement` / `Surfaced.displacement` (long tons), else 1.14 × the surfaced / the mass |
| `sim_surfaced_draught` / `submerged_draught` | `.sim` `obj_Hydro.Surfaced.draught` / `Submerged.draught` (a submerged 0: the model's height; a surfaced one at or above the submerged: half of it) |
| `fr_ratio` / `max_force` | `.sim` `obj_Hydro.fr_ratio` (the forward three hull sections' share; 0.5 where none) / `Propulsion.max_force` (the screws' push cap × the weight; 0 = none) |
| `plane_places` | the first model node named in the `.sim`'s `Front_diveplane` / `Rear_diveplane` `Objects` (`data::plane_places`: its own offset along the hull within its node less the centre of gravity's place at `fr_ratio` of the hull part's box, and its height); none found: the planes push at the centre of gravity |
| `rudder_place` | the same from the `.sim`'s `Rudders.Objects` (a submarine's under `unit_Ship`), where the rudder's force acts (twoteam/answers_round9_boat.md r7dive DIV 9.4 (A)); none found: the stern planes' place |
| `model_keel` | the model hull's lowest point (`data::model_keel`; places the drawn model, not the gauge) |
| `model_shift`, `hull_length` | the drawn model's offset from the reference point (its hull part's lowest point at the gauge's datum, its centre of gravity at `fr_ratio` of the hull part's box on the body's line) and that box's length, over which the six sections lie (`data::shift_model_points`, `data::hull_box`; twoteam/diving_spec_two_team.md 3.1, 4.1 (A), round 7) |
| `depths` | cfg `[Properties]` `SurfaceDepth PeriscopeDepth SnorkelDepth CrashDepth MaxDepth TorpLaunchMaxDepth` (defaults = stock VIIC); `keel` (the gauge's datum) the `.sim`'s surfaced draught, else the cfg's `Draft` ("Depth datum") |
| `range_surfaced` / `range_submerged` | `.sim` `Ranges.Surfaced/Submerged` `miles`, `knots` |
| `rudder_drag` / `rudder_prop_fact` | `.sim` `Rudders.drag` / `prop_fact` (submarines: "Per-boat handling"; ships read, unused) |
| `dive_plane_drag` / `dive_plane_prop_fact` | `.sim` `Front_diveplane` / `Rear_diveplane` `drag` / `prop_fact` |
| `drag_surfaced` / `drag_submerged` | `.sim` `obj_Hydro.Surfaced/Submerged.drag` (`UD` the up-and-down resistance, `FR` the resistance ahead where a plant gives no power; `LR` read) |
| `ballast_flood_speed` | `.sim` `Ballast.ManBT_flood_speed` (the main-tank flood time with the ballast) |
| `museum_dive_time` | the `Dive time:` field of the unit's English museum text (`<stem>_en.log`, `notes/formats/log.md`); description only, unused by the handling |
| `handling` | `SubmarineHandling::derive` from the above ("Per-boat handling") |
| `gc_height` | `.sim` `gc_height` (the centre of gravity above the keel: roll, and the weight's point in the depth model) |

- Speeds: the `.sim` normally wins (it carries the power and drag the speed belongs to).
  When a submarine's cfg `MaxSpeed` or `MaxSpeedSubmerged` differs from it by more than
  0.5 kt (`SPEED_MISMATCH`, *tuning*), both cfg speeds replace the `.sim`'s and the `.sim`'s
  power and drag stay. Only the stock IXD2 differs (`real_submarine_speeds`,
  `tests/it/real_submarines.rs`, all three sets): its `.sim` holds the IXC's 18.3 / 7.3 kt, its
  cfg 19.3 / 6.9 kt, which matches the manual (19.2 / 6.9) and what OAE and GWX put in
  their own IXD2 `.sim` (19.3 / 7.0 and 19.3 / 6.9): a copied `.sim`, so the IXD2 runs at
  19.3 / 6.9 kt. Every other boat of the three sets is within 0.3 kt. Some mod AI-only boats
  have no submerged speed in either file (0 kt submerged): GWX VIIC/41, XIV, Scuka, Undine
  and the resupply boat carry a bare `unit_Ship` `.sim` tree (no `E_propulsion`) and no cfg
  `MaxSpeedSubmerged`; DLF and HBW (both mods) have no submerged speed either. They cannot
  move submerged yet.
- Telegraph speeds (`real_submarine_slow_telegraph_speeds`, `tests/it/real_submarines.rs`, all
  three sets): every submarine class from rest, 900 s at each ahead step,
  surfaced and at 30 m; the eight playable boats (`HumanPlayable=YES`) are asserted within
  0.5 kt of `fraction × max` and all reach it (OAE's table has AheadSlow 0.20 / Full 0.85,
  so OAE Full is 14.4 kt on the VIIC against 16.0 on stock and GWX). The table prints for
  every class.
- Real-data group `real_units` (`tests/it/real_units.rs`): every unit loads — stock 77
  (56 ships, 8 submarines, 13 aircraft), OAE 254 (200 / 22 / 32), GWX 278 (186 / 23 / 69),
  0 failures, all with a model; 7 / 7 / 10 without power data (default time constant). Stock VIIC: 17.0 / 7.6 kt,
  67.4 × 5.3 × 4.8 m, 761 / 865 t, 2386 / 559 kW, depths 5.8 / 12 / 10 / 70 / 300 m.
