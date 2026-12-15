# Deck cargo

What the data says about cargo carried on a ship's deck: the cargo table, the mission key
that picks an entry, the ship models that have places for it, and the cargo models.

| **Provenance** | Data files, read from the bytes, all three sets: `data/Sea/CargoDef.cfg` (1 file per set); every `.mis` file below `data/` (stock 45, OAE 19, GWX 238 files; every unit section with a `CargoExt` key: stock 6412, OAE 20 860, GWX 30 801); every `.dat`, `.sim` and `.eqp` of `data/Sea` searched for the text `cargo` (stock 195 MB, OAE 552 MB, GWX 682 MB), the hits parsed as scenes; the cargo library files `data/Library/incarcatur*.dat`. Scratch scripts and the tests `real_cargo_survey`, `real_cargo_mounts` (opensh-assets) and `real_deck_cargo_missions` (opensh-sim), 2026-12-15. |
|---|---|
| **Status** | Confirmed: the table's layout, the node names and their zero transforms, which models have them, the value ranges. Likely: `CargoExt` is a 0-based index. Unknown: where the original places the cargo (see "Open questions"). |

## The cargo table (`data/Sea/CargoDef.cfg`)

`[CargoEntry n]` sections, n = 1..N (stock 9, OAE 33, GWX 23); keys `NodeName` (the
cargo's name), `LinkName` (a root node of a `data/Library` file, `NULL` none), `StartDate`,
`EndDate` (every entry 1938-01-01 .. 1945-12-31 in all sets) and `CargoType` (0 freight,
1 ammunition, 2 oil; `notes/formats/cfg.md`). Some OAE/GWX headers carry a comment after
the `]`. Entries without a model: OAE 2 (`NULL`), GWX 3.

| Set | Entries | With a model | Model not a root of the set's library |
|-----|--------:|-------------:|---------------------------------------|
| stock | 9 | 9 | 0 |
| OAE | 33 | 31 | 25 (OAE ships only one of the cargo library files: its trucks, containers, crates and drums are missing; the jeeps, landing craft, soldiers and one truck resolve) |
| GWX | 23 | 20 | 0 |

Stock's cargo models sit in one library file (containers, aircraft crates, crates, oil
drums, a truck, a tank, a disguised container); GWX adds four more files of the same name
stem (trucks of two nations by their comments, crates, soldiers and more). Each model is one root node with its pieces as
children, its geometry around the root's origin (a container stack about 5.5 × 2.3 × 7 m).

## The mission key (`CargoExt`)

Each unit (and `RndUnit` of the campaign layers) has `CargoExt` (-1 none). Values seen:
stock 0..7, OAE 0..32, GWX 0..22, always below the set's entry count.

0-based (entry `CargoExt + 1`), **Likely**: compared with each unit's `CargoInt` (the hold's
cargo kind), the entry's `CargoType` agrees for 93 % / 84 % / 82 % of the units with both
keys (stock 1582 of 1707, OAE 6848 of 8133, GWX 9160 of 11 336) when read 0-based, against
74 % / 20 % / 21 % when read 1-based (e.g. GWX `CargoExt` 3 and 4, the ammunition entries
read 0-based, go with `CargoInt` 1 far more often than the others).

The value is the mission's choice per unit; nothing in the data draws it at random (a
campaign `RndUnit` of a random class keeps the layer's `CargoExt`).

## Ship models with deck-cargo nodes

No stock ship model has one. Both packs have the same two:

| Model | Nodes | Parent |
|-------|-------|--------|
| the C3 freighter (`NKC3`, class `C3Cargo`) | `Cargo_Parent_NKC3_Bow`, `Cargo_Parent_NKC3_Stern` | the fore and aft hidden hull halves (`<hull>_F`, `<hull>_B`) |
| a large freighter (`NLLS_`, class `LLS`) | `Stern_Cargo_Parent_NLLS_` | the aft hidden hull half |

The nodes have no mesh and translation and rotation 0 (their node records, after the
file's id index, are the file's last nodes): they sit at the model's origin, inside the hull
under the waterline. No other file of the unit's folder names their ids (searched in the
GWX C3's `.sim`, `.zon`, `.eqp`, `.sns`, `.val`, `.dsd`).

These classes carry cargo in the missions: OAE C3 100 of 100 units with a `CargoExt`, LLS
104 of 104; GWX C3 246 of 246, LLS 138 of 143 (values mostly 1, freight containers).

## Other effects

The table gives no mass or volume; the class cfg's `Displacement` and tonnage are the same
with and without cargo. The cargo library files have `.zon` damage zones of their own (not
read).

## Open questions

- Where the original shows the cargo: with the nodes at the origin, the cargo would sit
  inside the hull. OpenSH places it on the deck (`documentation/simulation/missions.md`,
  "Deck cargo"). Needs an observation of the original with a pack's convoy.
- Whether `CargoExt` also chooses anything on ships without the nodes.
