# Weapon models: torpedoes, depth charges, hedgehog bombs, aircraft stores

| | |
|-|-|
| **Status** | Confirmed for where the models are and their sizes (parsed and drawn by OpenSH); Likely for which mesh is the sinking depth charge (read from node names) |
| **Provenance** | OpenSH's own parsers on `assets/{stock,oae,gwx}` (2026-12-12): `opensh-inspect scene` on the library `.dat`, the real-data group `real_weapon_models` (`src/crates/opensh/tests/it/real_weapon_models.rs`) and headless stills of the game (`tools/local/game/torpedo/`). Cross-read with `library.md`, `asw-library.md`, `../../formats/dat/README.md`, `../../formats/sim/README.md`. |
| **Files** | `data/Library/Torpedo.dat` (+ `.sim`), `Bombs.dat`, `DC_X_H.dat`, `DepthCharges.dat`, the rack libraries `DC_R_KG.dat` (stock, OAE) and GWX's `DepthCharges_ALL.dat`. |

## How a weapon names its model

- **Torpedo**: one root node per torpedo class in `Torpedo.dat`, named
  `<prefix>_Torpedo_<designation>` (designation e.g. `G7a_TI`, `G7e_TIII_FATII`,
  `G7es_TXI`); the class's `amun_Torpedo` controller in `Torpedo.sim` targets that root.
  11 roots in each set; the same root ids in all three sets.
- **Charges and stores**: the simulation's charge or store is a library root node by name
  (`asw-library.md`: launcher `ammo_storage` names the charge; aircraft loadouts name the
  store). The root carries the model when it has geometry.

## Torpedoes

Each root has the body mesh and children: two screws `…_propeller01` / `…_propeller02`
(meshes), a pistol `…_detonator` (mesh; not in the mods' G7es/G7ut models) and a mesh-less
`…_trail` node (mesh-less; carries the running torpedo's bubble trail generator, Likely).

Wake data (read with the controller reader, 2026-12-13, all three sets; Confirmed values,
roles Likely): every `…_trail` node (11 per set) carries the same `ParticleGenerator` (the
bubble sprites `$bubble01`, `$bubble01_alpha`, `$bubble02_alpha`, particle sizes 0.04-0.06,
opacity 0.5; in stock the same for steam and electric types, in OAE and GWX longer-lived for
steam and faint and short for electric, `notes/formats/controllers/dat-effects.md`, "Torpedo
bubbles"): the underwater bubble stream, drawn by OpenSH. Only the
three steam (`G7a`) models (straight, FaT, LuT) carry a `ShipWake` strip, the white line on
the surface: start half width 0.15 at −2 along (`StartParameters`), opacity 0.2 → 5
(`MinOpacitySpeed`, `FullOpacitySpeed`), `Height` 0 … 10, `TotalWakeTime` 5 s (stock), 7 s
(OAE), 30 s (GWX), the foam frames `foam01..12`. In 10 m units (`notes/formats/val.md`,
`ShipWake`, "Units and height bands", Likely): ±1.5 m, 20 m behind the origin, faint from
2 m/s and full only at 50 m/s (a third to half as bright at the running speeds), laid with
the torpedo 0–100 m deep, so at any running depth. The electric types have no surface
strip. OpenSH reads the strip's half width, time, opacity speeds and depth band per class (`opensh_sim::weapons::load_torpedo_classes`,
`TorpedoParams::surface_wake`; real-data test `real_torpedoes_classes`: on the three steam
models only, in every set) and draws it as a thin white line over the bubble track
(`WakeKind::Bubbles { strip }`, `documentation/rendering/effects/README.md`); the bubble track's own width
and times are *open values* fitted to `notes/observed/combat/torpedo-camera.md`.

| Set | Body length (m) | Diameter (m) | Triangles per model |
|-----|-----------------|--------------|---------------------|
| stock | 7.14 / 7.17 (`G7e` / `G7a`) | 0.56 | 3,436 / 3,536 |
| OAE, GWX | 7.16 / 7.39 / 7.45 (`G7es`/`G7ut`, `G7e`, `G7a`) | 0.57-0.61 | 5,700 / 7,658 / 10,324 |

- The model faces −Z (nose) with the root's origin inside the body (stock: −3.50 .. +3.67 m
  along Z); the screws sit at the tail, Z about +3.40 (`…02`) and +3.47..3.54 (`…01`).
- The screw nodes' origins are **not** on the shaft: every screw node of every set has its
  origin at (−0.09, +0.09, +0.135) while its vertices lie round the body's axis (the
  mods' screw bounds centres within 4 mm of it; stock's `G7a` screws off by about 5 cm, the
  blades being uneven). OpenSH turns them about model Z through the body's bounds centre.
- Two screws on one shaft: by the names, contra-rotating (as torpedoes are built; the data
  gives no sense or speed).
- The mods re-author the meshes (more triangles, textures in GWX); names and layout stay.
- OAE also has an aircraft torpedo root with the same screw/detonator/trail layout in its
  bomb library.

### The boats' tubes (2026-12-13)

The torpedo tubes are not separate models: each boat's model has, per tube, an outer
shutter in the hull's skin and the tube's round cap behind it, moved by the model's own
keyframe tracks over 5 s (shutter 0–3 s, cap 2.7–5 s; [notes/formats/dat/README.md](../../formats/dat/README.md),
"Torpedo-tube doors"; names from the unit `.sim`, [notes/formats/sim/README.md](../../formats/sim/README.md),
`wpn_SubTorpedoSys`). The launch's bubbles are a library particle generator named by
`eject_effect` (drawn by OpenSH at the mouth). OpenSH draws the torpedo leaving from the cap's
middle (`documentation/rendering/moving-parts.md`, "Torpedo launches").

## Depth charges

The depth-charge roots (`Depth_charge` in stock; OAE's national marks; GWX's two) have
**no geometry** in any set. The mesh of a charge leaving a stern rack is a node of the
rack (`DCRack` root): `DCRack_BarrelFall` (and `…BarrelFall01`), 30 vertices, a drum
0.69 × 0.45 × 0.46 m (stock, GWX) / 0.76 × 0.45 × 0.57 m (OAE), its long axis across
(model X). Likely: the rack's falling barrel is what the original shows rolling off and
sinking. Thrower meshes (`KGun_barrel`, GWX's `…_fly` nodes) are other candidates. GWX's
`DCRack` lives in `DepthCharges_ALL.dat` (its `DC_R_KG.dat` is a 231-byte stub). A node
named `Depth_charge` with a large (about 200 m) mesh exists in a mod library besides the
root: only root nodes identify a library object.

## Hedgehog bomb and aircraft stores

| Root | Stock | OAE | GWX |
|------|-------|-----|-----|
| `DC_X_H` (hedgehog bomb) | 0.23 × 0.20 × 0.97 m | same | same |
| `Bomb100Kg` / `Bomb250Kg` / `Bomb500Kg` | identical 1.0 m meshes (37 vertices) | 0.6 / 0.84 / 1.33 m | 1.05 / 1.52 / 1.86 m |
| `AirDepthCharge` | the same 1.0 m mesh | 1.3 m | 1.1 m |

- All lie along Z. The nose is −Z: on the falling stores the rounded end leads when they
  are drawn nose along the velocity (stills), and the fuller half of the hedgehog bomb
  (the warhead; mean distance from the axis 0.079 m vs 0.054 m) is at −Z.
- Further roots: OAE `Bomb1000Kg`, `Bomb2000Kg`, `AirDepthCharge1..3`, `BombDummy`; GWX
  `Bombs_Air.dat` (`ASW_Bomb30Kg` .. `800Kg`, four Japanese air depth charges, one shared
  mesh) and `BombDummy`.

## Open questions

- Which mesh the original shows for a sinking depth charge, and whether a thrown charge
  uses the thrower's barrel mesh: observe in the original.
- The role of the torpedo `…_trail` node and whether the screws turn at a data-given rate.
