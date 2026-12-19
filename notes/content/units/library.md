# Library, Objects, Markings and Emblems: shared components

| | |
|-|-|
| **Status** | Confirmed for the name linkage (`LinkName` = a root node name in a Library `.dat`) and file counts; Likely for what individual files are used for (role is read from file and node names) |
| **Provenance** | All `.dat` of `data/Library` and `data/Objects` of `assets/{stock,oae,gwx}` walked with the record framing of `notes/formats/dat/README.md` (node names via type 4 + type 8 records), compared with every `LinkName` of all unit `.eqp`/`.sns` and `Sea/CargoDef.cfg`; `Markings`/`Emblems` read as TGA headers and matched against cfg/ini references and aircraft model node names. Scratch scripts only. |
| **Files** | `Library`: stock 131 / OAE 324 / GWX 279 files (`.dat` 98/200/179, 3 sub folders: `English`, `German`, `tex` in stock). `Objects`: 60 / 109 / 104 (12 / 24 / 23 models). `Markings`: 7 / 30 / 45 `.tga`. `Emblems`: 53 / 44 / 87 `.tga`. |

Units that use these are catalogued in [inventory.md](inventory.md); the formats in `notes/formats/dat/`, `notes/formats/sim/` and `notes/formats/{eqp,sns,zon,dsd,val}.md`.

## How units reference shared components

```
unit .eqp / .sns:   NodeName=A01          mount point in the unit's own model (.dat tag cfg#A01_<name>)
                    LinkName=20mmGBSingle  -> a ROOT node (parent id 0) named 20mmGBSingle in some Library/*.dat
                    LinkName=data/objects/Turm7c_2_hd  -> Objects/Turm7c_2_hd.dat (path form, conning towers)
Sea/CargoDef.cfg:   LinkName=<root node>   cargo models (incarcatura*.dat)
```

Evidence (all unit `.eqp`/`.sns`/`CargoDef.cfg` LinkNames, NULL and empty removed, compared case-insensitively with the root-node names of the Library files of the same data set):

| Set | Distinct non-path LinkNames | Equal to a Library root name | Equal to another Library node | Not found in the set's Library |
|-----|---------------------------:|-----------------------------:|------------------------------:|-------------------------------:|
| stock | 109 | 107 | 0 | 2 (a `Bomb50Kg` slot and `Hydrophone`) |
| OAE | 488 | 371 | 1 | 116 |
| GWX | 470 | 455 | 0 | 15 |

- Path-form LinkNames (`data/objects/<Turm...>`): 11 distinct in stock (13 uses), 20 in OAE, 21 in GWX; every one names an existing file in `Objects` of its own set (0 dangling).
- A Library **file** is a bag of many root nodes (e.g. `guns.dat` has 38 roots = 38 mountable weapons); the **root name** is the identity. File names are irrelevant to the lookup (our note: the engine indexes all roots of all Library files, probably by the type 1001 id index and node names).
- OAE's unresolved names are not random: of its 101 non-resolving names in unit `.eqp`/`.sns` (the 116 in the table also count `CargoDef` and ordnance entries), 40 exist in the Library of another set (12 of them in the stock Library, the rest in GWX's), 61 exist in no set (generic `*_Visual` sensor names, a few crew dummies and gun names; the OAE counts include one artifact of the counting method caused by an empty `LinkName=` value). OAE therefore is not a self-contained data set for equipment; GWX is (97 % resolve, 15 do not).
- Unit cfg and Library never name each other otherwise. Sensors: `.sns` `LinkName` -> root node of `AI_Sensors.dat` (AI units) or `Sensors.dat` (player boats); the simulation coefficients per sensor family are in `Cfg/Sensors.cfg`.

References by Library file (stock; number of eqp/sns entries and distinct names resolved to that file; every other stock Library file is referenced 0 times by name):

| File | roots | entries | distinct names | What the roots are |
|------|------:|--------:|---------------:|--------------------|
| `guns.dat` | 38 | 557 | 34 | surface-ship gun mounts (20 mm to 15 inch twin/quad turrets), torpedo tubes (`21Torpedo*`), a hedgehog-type mortar, dummy |
| `AI_Sensors.dat` | 39 | 229 | 32 | sensor definitions for AI units: generic visual/radar/hydrophone/sonar plus named sets (sonar and radar marks) |
| `Bombs.dat` | 5 | 136 | 4 | aircraft ordnance: 100/250/500 kg bomb, air depth charge, air torpedo |
| `DC_R_KG.dat` | 3 | 95 | 3 | depth-charge thrower and rack (`KGun`, `YGun`, `DCRack`) |
| `platforme.dat` | 7 | 85 | 7 | platforms, crate piles, oil drums (land units, merchants) |
| `Search_Lights.dat` | 3 | 75 | 3 | searchlight reflectors |
| `GUNS_SUB.dat` | 22 | 46 | 9 | U-boat deck guns and flak mounts (single/twin/quad 20 mm, 37 mm, 88 mm, 105 mm; shielded variants; `*_DM` = damaged variants) |
| `Sensors.dat` | 33 | 34 | 8 | player-boat sensors: radar/receiver sets, hydrophone groups, periscope, visual, snorkel heads and masks (`SNK` nodes) |
| `incarcatura.dat` | 7 | `CargoDef` 9 | | cargo types: containers, aircraft crates, barrels, truck, tank (deck cargo: [deck-cargo.md](deck-cargo.md)) |

## Library: contents by role

Stock (98 `.dat`, 780 root nodes), hand-grouped from the root names. A `.sim`/`.zon` next to a `.dat` gives behaviour/damage zones of the same models (Bombs, DC_R_KG, DC_X_H, DepthCharges, GUNS_SUB, guns, Search_Lights, Sensors, Shells, Torpedo, Weapon_CREW, incarcatura, platforme, debris, NavalMine); `.dsd`: AntiSubNet, Shells, Torpedo, TorpedoEject, particles.

| Group | Files (roots) | Notes |
|-------|---------------|-------|
| Ship and sub weapons | `guns` (38), `GUNS_SUB` (22, + `.cam`), `Weapon_CREW` (16), 3 `Damage_*` | gun-crew position dummies (`DMY_...`) for the crewed mounts; three U-boat mounts have a separate damage model |
| Ordnance | `Bombs` (5), `DC_R_KG` (3), `DC_X_H` (1), `DepthCharges` (1), `Torpedo` (11 torpedo types: electric/steam, pattern runners, acoustic...; models: `weapon-models.md`), `TorpedoEject` (1), `Shells` (49 shell types, no mesh), `NavalMine` (1), `MineFieldDummy`, `AntiSubNet`, `AntiSubNetDummy` | the two ordnance units (minefield, net) get their models here |
| Sensors, optics, cameras | `AI_Sensors` (39, no mesh), `Sensors` (33), `Binocular01`, `HBinocular01`, `UZO`, `UZOR`, `Cameras` (28 camera dummies), `EventCamera` (1 waypoint object) | |
| Lights and flags | `Search_Lights` (3), `flag` (40), `flagS` (40) | flag roots are named `<RosterCountry>_FLG/_FLGC` (`flag`) and `_FLS/_FLSC` (`flagS`) for the 20 stock nations (not Environmental); no stock `.eqp` references them, so selection by the unit's country is Likely (unverified) |
| People and figures | `Garda`, `Pescar`, `Pescarus`, `Sudor`, `fanfara`, `fetele`, `mers02`, `motocycle`, `Workers_Santier`, `cuib_mitraliera`, `4_of_ap_N`, `5sol_rbun_N` | figure/prop groups for harbour and land scenes (soldiers, workers, a band, a crowd, a motorcycle, a gun nest); names are not English |
| Harbour, terrain and props kits | `Harbor_kit` (208 roots: buildings, cranes, tanks, factories, sub pens, building plots), `Vegetation_kit` (29 trees), `platforme` (7), `incarcatura` (7), `debris` (12) | |
| Effects and materials | `particles` (62 effect roots with prefix characters `#`, `$`, `&`), `Materials` (74 `$mat_` materials), `Vorbit_agitat` (water agitation), `DLF` (+`.val`: one dolphin object) | |
| Voice, UI data | `Phrases_Voice_1..9` (root + `English/` + `German/` copies: 27 files), `IntroSpeech`, `CH_speech`, `CH`, `CH2`, 8 `Graph*`, `HELMA/F`, `NAV`, `POSW/POSWR`, `PUMP`, `RA`, `SN/SN2`, `WO`, `tex/German.tga` | 51 stock Library `.dat` have no nodes at all (these 27 + 24: the list here plus `UZO`, `UZOR`): animation / state-machine / lip-sync / graph data (`notes/formats/dat/README.md`: `LipsSyncMng`, `StateMachineClass` bodies), not models |

Library files total: stock 98 `.dat` + 33 other (11 `.sim`, 14 `.zon`, 5 `.dsd`, 1 `.val`, 1 `.cam`, 1 `.tga`) = 131 (including the two language sub-folders).

### OAE and GWX Library
- **OAE**: 200 `.dat` (2010 root nodes), 324 files; 9 stock Library files are not carried over (3 `Damage_*`, one binocular, `incarcatura`, `platforme` (+their `.zon`), `Vorbit_agitat`) and 202 are new (109 new `.dat` stems). **GWX**: 179 `.dat` (1673 roots), 279 files; 3 stock files dropped (the three `Damage_*`) and 151 new; 79 of the new file names are common to both mods.
- By role the mods add mainly: gun libraries per nation (British, Italian, US, Polish, Soviet, Dutch... variants), crew/person libraries (boat crews, lookouts, officers, oarsmen, pilots), per-class "docked" ship libraries (destroyer, merchants, submarine), depth-charge and bomb variants, extra search light sets, sensor/antenna sets, flags (`SubFLG`, submarine signal flags), piers/docks/city-block kits, water/stream/funnel-smoke effects, and U-boat snorkel libraries in GWX.
- Rough role counts by file name (approximate, regexp over names): stock / OAE / GWX: weapons 4 / 27 / 18, ordnance 11 / 22 / 19, sensors 8 / 17 / 14, crews and people 10 / 24 / 25, props/harbour kits 5 / 24 / 24, effects 3 / 19 / 8, flags 2 / 6 / 6, lights 2 / 5 / 6 (plus the fixed set of 19 graph/gauge files and 29 voice files in all three).
- Most-referenced Library files per set (eqp/sns entries): OAE: `guns` 566, `Bombs` 527, `AI_Sensors` 518, a crew library 257, two British gun libraries 324, ... ; GWX: `Bombs` 1561, `AI_Sensors` 689, `guns` 598, a further gun library 429, `DepthCharges_ALL` 177, `Search_Lights2` 139, ... ; OAE references 53 Library files by name, GWX 54 (stock 8).

### Hazard models (measured by OpenSH)
Bounds of the rendered geometry, read with OpenSH's model loader (2026-12-13), the same in
the sets that have them:
- `NavalMine.dat`, root `NavalMine`: the mine body 3.81 m across (radius 1.91 m) with its
  mooring chain, 119.4 m tall in all; all three sets.
- `AntiSubNet.dat`, root `Col_AntiSubNet`: one net panel 87.39 m long along +X, starting
  1.09 m before the root, top 0.69 m above the root, hanging 37.15 m below it, 8.3 m deep
  (floats and stays); all three sets. `MineFieldDummy` and `AntiSubNetDummy` have no mesh.
- Lifeboats and men in the water: OAE and GWX only, in a lifeboat-and-debris library (roots
  `Dmy_Raft01`, `Dmy_Raft02`: 4.5 × 5.6 m rafts, OAE's second 3 × 8.8 m; `Dummy_Survivor`,
  `Dummy_Survivor2`: a man of 1.6-1.7 m lying in the water; crates, barrels, a rowing boat, a
  life belt) and lifeboat crew figures (`LifeBoat1_crew.dat`, GWX also `LifeBoat2_crew.dat`:
  seated, waving and weeping men). Stock has none.
- The mine's damage record: `NavalMine.zon` `Explossive` / `AmmoDamageInfo` (stock and GWX
  `MinEF` 200, `MaxEF` 320, `MinRadius` 2, `MaxRadius` 40; OAE 150, 200, 10, 40).
  `MineFieldDummy.dat`: `StaticObject` `SquareLength` 20 (`AntiSubNetDummy.dat` 200).
  `VisibleUnderWater` `Under=true` on `NavalMine` and on the net's `SteelNet`.
- How the packs launch lifeboats (read 2026-12-13): 46 OAE and 91 GWX ship `.val` files
  have one `Lifeboat<size>_01` node (`S`, `M`, `MM`, `L`, `VL`) whose `WaterInteraction`
  (`Depth` −0.4 or −0.5) creates a group root of `Main_dummyLB.dat`: `Small`, `Medium`,
  `MMedium`, `Large`, `Vlarge` `_Main_Local_Dummy` with 1, 2, 3, 4, 5 `deep_NN` slots
  (each its own `WaterInteraction`, `Depth` −0.42..−0.6). Each slot's world dummy has a
  `reference` node with two `WaterInteraction`s creating two of `Dmy_Raft01`, `Dmy_Raft02`
  and `Dummy_Rowboat`: 2, 4, 6, 8 or 10 boats a ship.
- The rafts drift by a position track on their `LB_Mover` node (no animation object binds
  it): `Dmy_Raft01` 325 m (x 60, z 320) over 7200 s in OAE and GWX; GWX's `Dmy_Raft02`
  (`LB_Mover1`) 540 m over 7200 s; OAE's has no mover.
- Men in the water (`Dummy_Survivor`, `Dummy_Survivor2`) are created by the packs'
  `debris.dat` pieces when they land in the water (`Over_Water_NN` nodes'
  `WaterInteraction`, `Depth` 0.07–0.145, `CreateObject` an id of the lifeboat library),
  not by the lifeboat groups (read 2026-12-13). The links to a man: `debris_box_large03`
  `Over_Water_02` → `Dummy_Survivor2` (node at −0.18, 0.15, 1.8 original units from the
  root), `debris_box_small01` `Over_Water_03` → `Dummy_Survivor` (1.09, 0.15, 3.0),
  `debris_box_small02` `Over_Water_03` → `Dummy_Survivor` (−1.05, 0.15, −2.08), and in OAE
  `debris_box_small05` `Over_Water_02` → `Dummy_Survivor2` (0.09, 0.15, 0); GWX's
  `small05` link names an id no node has (many GWX links end in `…999` and resolve to
  nothing: read as disabled). Other `Over_Water` links create rafts (`Over_Water_01_LB` →
  `Dmy_Raft01`/`02`), crates, barrels, the life belt and the rowing boat; OAE adds a second
  `WaterInteraction` per node creating `&debris_water_explosion` (`particles.dat`). Stock
  has no lifeboat library, so its pieces put out nobody.
- What moves (read 2026-12-14): the men in the water (`Dummy_Survivor`, `Dummy_Survivor2`)
  and the rowing boat carry only a `FloatingObject` controller (with `Caustics` and
  `WaterReflection` on the mesh): no mover track and no morph, so they float and do not swim.
  The crew files' figures `SitWave1`, `SitWave2` and `CryBaby1` (454 stored positions each,
  the same in both files and both packs) carry their own looping morph tracks: 9 keys over
  7 s, 10 over 10 s and 11 over 8 s. No set has a rescue-ship class or any data for picking
  survivors up (searched for "rescue" in all cfg files: only GWX's RAF air-sea rescue launch
  roster entry and ship names).
- Which boat the crews sit in (read 2026-12-15, our scene reader and a byte search of every
  `.dat .val .sim .zon .dsd .anm .cam .eqp` of both packs): the crew files are not linked
  from anywhere (their node and controller ids occur only in their own file), so the data
  seats nobody. Their names follow the rafts' meshes: `Dmy_Raft01` holds the mesh
  `LifeBoat1_01`, `Dmy_Raft02` holds `LifeBoat2_02` (beside `LifeBoat1_crew.dat`,
  `LifeBoat2_crew.dat`); the rowing boat's mesh is `DD_Rowboat`, named like the debris
  pieces (`DD_Crate1..3`, `DD_Barrel..4`, `DD_LifeBelt`). Reading (Likely): the crews belong
  to the two rafts, the rowing boat is debris and empty. OAE has only the first crew file.
- The lifeboat sound: `LifeBoat&Debris.dsd` links `Particles.P33_#LifeBoat1` (a looping 3D
  sound, `LifeBoatM.wav`, volume 95, radii 5 / 30 m; `CameraInterior` 0, under water 0.95).

## Objects (conning towers)

`Objects/` holds **conning-tower models** of the player boats: `Turm<type>_<n>_hd.{dat,sim,zon,val,cam}` (5 files each; the root node is `Turm..._High`). Stock 12 models for 4 type families:

| Models | Boat families that mount them (via `.eqp` node `Z01`, path form) |
|--------|-------------------------------------------------------------------|
| `Turm2A_1`, `Turm2D_1`, `Turm2D_2` | IIA uses `2A_1`; IID `2D_1` (1938-42) then `2D_2` (1943-) |
| `Turm7b_1`, `Turm7b_2` | VIIB `7b_1` (to 1941) then `7b_2` |
| `Turm7c_1..4` | VIIC `7c_1` (to 1941), `7c_2` (1942-43), `7c_3` (1944-); `7c_4` is **unreferenced** in stock (11 of 12 referenced) |
| `Turm9c_1..3` | IXB `9c_1` (to 1943) then `9c_2`; IXC `9c_2`; IXD2 `9c_2` (to 1942) then `9c_3` |

Size 4-8 MB per `.dat`, about 21 meshes each (first four checked). Dated tower swaps encode the refits of `Cfg/Basic.cfg` (`[CONING_TYPEn]`: gun slots A/M/S per tower variant). The XXI has no Objects tower (its conning tower is in its own model; its `.eqp` only has flak nodes).

Mods: OAE 24 models (adds IIB, VIIC 5-9, VIIF, IX generic, a US-style tower `TurmUS_3`, IXC 4-5), GWX 23 (same minus the US tower); 20 / 21 of them are referenced by name from the sets' sub `.eqp` files. All 60 stock `Objects` files differ in size in OAE and 51 of them in GWX: the towers are re-authored.

## Markings (aircraft national insignia)

`Markings/CRM_<Country>Mrk.tga`: one square TGA per nation (stock 7, 64x64: American, British, Canadian, German, Italian, Romania, Russia; OAE 30 files of roughly 128-1024 px; GWX 45 of roughly 128-960 px).

- The `<Country>` part equals the **roster country folder name** (`roster.md`) in 100 % of files (0 names not a roster country, all sets).
- Stock: the 6 countries that have aircraft class files in the roster (American, British, Canadian, German, Italian, Romania) are exactly 6 of the 7 marking files (the seventh, Russia, has no stock aircraft). OAE: 30 marking files for 32 air nations (Croatia and France have aircraft but no marking); GWX: all 34 air nations have one, plus 11 files for nations without aircraft.
- Aircraft models carry three named marking nodes `<Type>_Mrk01..03` (wings/fuselage insignia placeholders): in 11 of 13 stock aircraft `.dat`, 12 of 32 OAE and 55 of 69 GWX (others have 0, OAE 2 files carry 2). Likely: the engine picks `CRM_<Origin>Mrk.tga` by the aircraft's roster country (origin) and maps it onto these nodes.
- No text file (cfg, ini, eqp, log, mis) names a Markings file; the link is by naming convention (our note).

## Emblems (boat and flotilla badges)

`Emblems/SubEmblems/*.tga` (player-boat emblems), `SubEmblems/Flotillas/*.tga` (flotilla badges), `AwardsEmblems/*.tga` (stock only, 3 files).

| Set | SubEmblems | Flotillas | AwardsEmblems | Size |
|-----|-----------:|----------:|--------------:|------|
| stock | 42 | 8 | 3 | 64x64 (52 files), one 128x128 |
| OAE | 37 | 7 | 0 | 256x256 (41), 512x512 (3) |
| GWX | 76 | 11 | 0 | 256x256 (all 87) |

- **Flotilla badges are referenced by path**: `Cfg/Flotilla.cfg` `Emblem0..7=data/Emblems/SubEmblems/Flotillas/<n>th flotilla.tga` and the eight `Mat k=` lines of the flotilla menu fragment (`Menu/menu_1024_768.ini`; the same 8 paths in all three sets). Stock: 8/8 exist. GWX: 8/8 exist (3 additional badge files). **OAE: 2 of the 8 referenced files are missing** (the 29th and 33rd flotilla badges: OAE ships 7 badge files).
- The other emblems (stock 42 + 3) are **not referenced by path or name in any cfg/ini/txt/log/mis file** of any set. They are file-name titles in German (e.g. animals, crests, symbols), so presumably the game lists the folder to let the player choose a boat emblem (Likely, not verified; `Cfg/Basic.cfg` has an upgrade category "emblems" `[SPECIAL2]` with no entries). The OAE/GWX mod folders replace most stock emblem files (45 of the 53 stock files are absent in each) with their own sets.
- The conning-barracks menu fragments hold `PozEmblem=x,y` positions: the emblem is drawn over the tower picture of the U-boat page (`Page Uboat` item `EMblema`, 20×20, no material; `notes/content/presentation/menu-assets.md`).
- Every conning tower model has a texture-less emblem material `cfg#E01` on its side quads (`notes/formats/dat/unit-assembly.md`, "Emblem slots"; read from the bytes, 2026-12-15).

## Stock vs OAE vs GWX
- `Library`: 131 / 324 / 279 files, 780 / 2010 / 1673 root nodes; the mods multiply gun, crew, harbour and effect libraries and drop 9 / 3 stock files.
- `Objects`: 12 -> 24 / 23 conning towers, all stock towers re-authored.
- `Markings`: 7 -> 30 / 45 nations, resolutions 64 -> 128-1024 px.
- `Emblems`: 53 -> 44 / 87 files at 4-16x the stock resolution; the three award emblems disappear in both; OAE drops two flotilla badges that its own `Flotilla.cfg` still references.

## Open questions
- How the engine selects flags (`<Country>_FLG*` roots) and national markings (by the unit's origin?); neither is named in unit files.
- Meaning of the `_FLG` / `_FLGC` / `_FLS` / `_FLSC` suffixes (size/state variants?).
- Whether Library lookup is global (all roots of all files) and how clashes are resolved (OAE/GWX have duplicate root names across mod libraries: not counted).
- Role of the 19 node-less data files (`CH`, `HELMA`, ...) and the 9 root `Phrases_Voice_*` vs the language-folder copies (sizes equal the German copies).
- How the player picks a boat emblem and where it is stored (OpenSH's choice: `documentation/campaign/careers/dockyard.md`, "Emblems").
