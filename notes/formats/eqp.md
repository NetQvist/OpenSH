# .eqp — equipment (weapon/mount) assignment per unit

| | |
|-|-|
| **Status** | Confirmed for the syntax and the key set; Likely for node-letter semantics and the date/loadout logic |
| **Provenance** | All 731 `.eqp` files of stock/OAE/GWX parsed (see `cfg.md` for the shared dialect); links verified against the same-base `.cfg` and `.dat` and against `Library/*` binaries (string occurrence only). Header comments written by the data authors inside many files explain loadouts. |
| **Files** | stock 100 / OAE 298 / GWX 333. Folders: `Sea` 56/198/183, `Air` 13/31/68, `Land` 21/45/57, `Submarine` 8/22/23, `Ordnance` 2/2/2. One per unit folder (`<Base>/<Base>.eqp`). |
| **OpenSH parser** | `opensh-formats::ini`; selection and mounting in `opensh-assets::unit` (base set always, chosen `Loadout` overrides per node — our reading, Likely; `SNK` mounted like any equipment by its dates (the VII/IX casing cover, then the snorkel); a gun's `wpn_Cannon` gives its training and elevating nodes, `dat/unit-assembly.md` "Gun mounts"); real-data test `real_units_slow_playable_guns_by_date` checks the dated deck gun of every playable class on all three sets |

Dialect: see `cfg.md` (CRLF, `;` comments, `[Section]`, `Key=value`). 731/731 files parse strictly
(no duplicates, no malformed lines); 4 files are single-line comment-only files without a newline.

## Layout
Only one section family, numbered consecutively from 1 (all files: 0 gaps):

```
[Equipment N]
NodeName=<mount point id>
LinkName=<model/weapon name or NULL>
StartDate=YYYYMMDD        ; optional
EndDate=YYYYMMDD          ; optional
Loadout=<label>           ; optional, aircraft/air-base/submarine variants
```

Entries across sets: stock 1346, OAE 3778, GWX 5073 (10197 total).

| Key | Type | Presence | Meaning |
|-----|------|----------|---------|
| `NodeName` | string `<letter><nn>` (`B01`, `M03`, `A12`) or special (`SNK`, `FLS`); one entry `NULL` | all 10197 | id of a mount point (dummy node) in the unit's model; the model `.dat` contains strings `cfg#<NodeName>_<modelname>`; 841/864 distinct (file,node) pairs in stock eqp are present as such tags in the same-base `.dat` (OAE 2165/2471, GWX 2487/2636 = 97%/88%/94%) |
| `LinkName` | string | all | name of the equipment model to mount on that node, or `NULL` = nothing mounted (1824 NULL); empty value occurs 109x (flak/director placeholders). 601 distinct names. Non-NULL names are found as byte strings inside `Library/*.dat/.sim/.zon/.dsd` in 895/1027 (stock), 1942/3103 (OAE), 3598/4243 (GWX) entries; unresolved ones are mostly names defined elsewhere (per-unit objects, e.g. `Bootsmann*`, `REF_small`, `DMY_Lookout_*`). A few link values are data paths `data/objects/Turm..._hd` (Z nodes = conning-tower objects of submarines). |
| `StartDate` `EndDate` | `YYYYMMDD` | 6216 / 6211 entries (5 have a start but no end) | availability window; the whole range seen is 1900-01-01 .. 2000-12-31, nearly always 1938-01-01 (start, 4229x) and 1945-12-31 (end) = "always"; refits use real dates (1939-1945 starts: 105/231/497/495/455/165/32). Dates always satisfy start <= end. One stock file comment has a typo year `10451231`; not data. |
| `Loadout` | string | 3065 entries | variant label: all entries with the same `Loadout` string form one loadout *set*; entries without it are the default/base set |

A model may hold several mount points with the same `NodeName` (the mod packs' battleships:
four `M01` nodes for the main turrets); one entry fills all of them
([dat/unit-assembly.md](dat/unit-assembly.md)).

Entry patterns (presence of Start/End/Loadout): both dates only 5427; Loadout only (no dates)
2279; both dates + Loadout 784; neither 1702 (plain node + link); start without end 3 (+2 with Loadout).

### Node-letter families (first letter of NodeName; counts over all sets)
Likely meaning from the commonest LinkNames:

| Prefix | Count | Typical LinkNames | Reading |
|--------|------:|-------------------|---------|
| `B` | 2879 | `Bomb250Kg`, `BombDummy`, `Bomb500Kg`, `Bomb100Kg`, NULL | aircraft bomb/depth-charge pylons |
| `A` | 2512 | `20mmGBSingle`, `20mmGBDouble`, `20mm_Mk10`, `2pdrSingle` | anti-aircraft mounts |
| `M` | 1212 | `3InchSingle`, `5in38_Mk21`, `Bootsmann*` | main/secondary guns (and some small-boat crews) |
| `P` | 859 | `DMY_Lookout_*`, `Bootsmann*` | lookouts / crew positions |
| `L` | 679 | `REF_small`, `REF_big`, `GE_SL_75cm` | lights/searchlights/reflectors |
| `S` | 530 | `4_7InchSingleN`, `6inchSingleR`, `PlatformM` | secondary guns, platforms |
| `W` | 485 | `KGun`, `DCRack`, `DCRT`, `DC_thrower_2` | depth-charge throwers/racks |
| `X` | 465 | `VdScharnRad02`, `VdFuMORadar`, `CV_SWO` | radar/aircraft models on special nodes |
| `T` | 223 | `Rocket_rack1`, `21TorpedoTriple`, `21TorpedoQuad` | torpedo/rocket launchers |
| `F` `Y` `Z` `I` `Q` `SNK` `FLS` | 127 / 63 / 75 / 26 / 6 / 52 / 3 | `GE_subFLG`, `Type_271_Bathurst`, `data/objects/Turm9c_2_hd`, `NSS_Uboattype9_SNK_*` | flags, radar variants, conning-tower objects, the submarines' `SNK` snorkel and, before its date, the cover of the casing where it lies (`…_SNK_mask`) |

### Loadouts and dates
- Aircraft (`Air`) and air-base/land platforms: the cfg lists loadout *names* in `[Loadout N] Name`, the `.eqp`
  repeats one block of entries per loadout with `Loadout=<name>`; a header comment in the file says "loadout definitions are in the platform cfg file".
  Verified: every distinct `Loadout` string of an `.eqp` is a `[Loadout N] Name` of the same-base cfg for 29/31 (stock), 132/135 (OAE), 194/194 (GWX).
  Unmatched ones are authoring slips (label in eqp not in cfg).
- Submarines: stock files use only dates (no `Loadout`) to encode conning-tower/AA-mount refits (comments such as "conning with 2 AA mounts"); OAE/GWX submarine cfgs add `[Loadout N]` blocks with names such as `Crew on Deck`/`No_crew` (4+4 files), so `Loadout` appears there.
- Surface ships: no `Loadout`; refits by dates only (e.g. two entries on the same node `A02` with different `LinkName` and consecutive date windows).
- `Ordnance` eqp (mine field, net) are empty comment files ("none for the minefield").

## Stock vs OAE vs GWX
- 100 / 298 / 333 files; 10197 entries total; OAE and GWX only add more units. Path-matched files: stock vs OAE 28 identical, 59 differ, 13 only stock, 211 only OAE; stock vs GWX 29 / 70 / 1 / 234.
- Changed entries stock -> OAE: 1461 changed values (mostly `LinkName` 594 and `NodeName` 431), 293 sections added, 328 removed, 31 keys added, 162 removed; stock -> GWX: 1612 changed values (`LinkName` 723, `NodeName` 483), 270 added / 414 removed sections. Syntax identical.
- Date logic and key set are the same in all three sets; the mods add many more `Loadout` variants and more `LinkName` values (601 distinct overall).

## Open questions
- How the engine picks among loadout sets at runtime and how dates interact (campaign date vs mission date); the cfg `Loadout Type` code.
- Exact meaning of each node letter (needs `.dat` node inspection - dat note); `X`, `Y`, `I`, `Q`, `F`.
- What `LinkName` is resolved against (Library file names, or object names inside Library `.dat`?) - strings are found in Library binaries but the lookup table is unknown; why 13% do not resolve.
- Role of the empty `LinkName=` entries and the single `NodeName=NULL` entry.
