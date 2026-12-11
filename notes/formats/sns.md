# .sns — sensor assignment per unit

| | |
|-|-|
| **Status** | Confirmed for syntax and key set; Likely for node-letter meanings |
| **Provenance** | All 718 `.sns` files of stock/OAE/GWX parsed with the shared dialect (`cfg.md`); links checked against same-base `.dat`, `Library/*` binaries and the `Menu` string tables only by byte-string occurrence. Header comments in the files (`sensor configuration file`) give the role. |
| **Files** | stock 98 / OAE 292 / GWX 328; folders `Sea` 56/194/180, `Air` 13/31/68, `Land` 21/45/57, `Submarine` 8/22/23; no `Ordnance` sns. Always `<Base>/<Base>.sns`, beside `.cfg`/`.eqp`. |
| **OpenSH parser** | not yet (shared `opensh-formats::ini`) |

## Layout
One section family, `[Sensor N]`, numbered from 1 without gaps (718/718 files):

```
[Sensor N]
NodeName=<letter><nn>
LinkName=<sensor model/type name or NULL>
StartDate=YYYYMMDD
EndDate=YYYYMMDD
```

Entries: stock 743, OAE 1865, GWX 2175 (4783). Same four keys as `.eqp` (no `Loadout`).
`StartDate`/`EndDate` are present on 4722 entries (all-or-nothing); 61 entries have none. 65 files are tiny (< 200 bytes: a handful of entries).
Dates: range 1938-01-01 .. 1948-12-31; start years 1938 (3869 entries = always), 1939 2, 1940 116, 1941 136,
1942 214, 1943 240, 1944 145; start <= end always. Several entries may use the same `NodeName` with
consecutive date windows: a sensor refit (e.g. an early and a late radar model on the same node).

| NodeName prefix | Entries | LinkName values | Reading (Likely) |
|-----------------|--------:|-----------------|------------------|
| `O` | 785 | `AI_Visual` 476, `Periscope` 68, `M_Visual` 40, `Visual` 30, NULL 132 | visual observation points (lookout / periscope / mast) |
| `R` | 1170 | `Type286`, `Type273`, `ASVMarkIII`, `Type271`, `TypeSC`, `TypeSG`, NULL 658 | radar sets (named by mark/type; NULL = none yet) |
| `H` | 830 | `Type123P`, `Type128P`, `Hydrophone`, `Type138P`, NULL 545 | passive hydrophone/sonar listening (suffix `P` = passive) |
| `N` | 761 | `Type123A`, `Type128A`, `Type147A`, `QCeA`, `QClA`, NULL 540 | active sonar (suffix `A` = active) |
| `D` | 635 | always NULL | placeholder node (all 635 are NULL) |
| `C` | 602 | always NULL | placeholder node (all 602 are NULL) |

The suffix naming (`QCeP`/`QCeA`, `Type123P`/`Type123A`) pairs a passive and an active set per sonar model.
In an escort's file the passive entries sit on node `H01` and the matching active entries on `N01` with the same dates (e.g. an early pair until 1943, a late pair after).

## Links
- `NodeName` -> mount point in the unit's model (`.dat` carries `cfg#<Node>_<name>` tags). Only 282/619 (stock),
  635/1594 (OAE), 738/1802 (GWX) distinct (file,node) pairs are found as such tags; unlike `.eqp`
  (97%), most sensor nodes (`C01 D01 H01 N01 O01 R01`) are *not* separate model nodes - they are
  logical sensor slots.
- `LinkName` -> a sensor definition: 186/261 (stock), 383/631 (OAE), 492/778 (GWX) non-NULL names appear as strings inside
  `Library/AI_Sensors.dat` (and neighbours). `AI_Visual` and a few others do not appear (built-in or defined elsewhere).
  Sensor performance coefficients themselves are in `Cfg/Sensors.cfg` and `Cfg/Sim.cfg` (see `cfg.md`), per sensor *family* (Visual, Radar, Hydrophone, Sonar).
  Cross-reference: `notes/manual/sensors-and-radio.md`.

## Stock vs OAE vs GWX
- Files 98 / 292 / 328; entries 743 / 1865 / 2175. Path-matched: stock vs OAE 38 identical, 47 differ, 13 only stock, 207 only OAE;
  stock vs GWX 56 identical, 41 differ, 1 only stock, 231 only GWX; OAE vs GWX 87 identical, 108 differ.
- Differences are value changes only (stock -> OAE: 298 changed values, 34 sections added, 31 removed, 8 keys removed;
  stock -> GWX: 218 values, 27 added / 27 removed). Same syntax and the same six node families in all sets;
  mods add more radar/sonar `LinkName`s (66 distinct link names overall incl. NULL).

## Open questions
- Whether `C`/`D` nodes (always NULL) are inert placeholders or are read for something (e.g. cloud/crew-based detection).
- Resolution of `LinkName` (66 names) to sensor properties; which are table lookups in `Library` binaries and which built-ins (`AI_Visual`, `M_Visual`).
- The role of `O` `Visual`/`M_Visual` vs `Periscope` per unit type.
