# Boat types, torpedo and gun availability, prices, equipment upgrades (Basic.cfg part 3)

| | |
|-|-|
| **Status** | Confirmed for structure, cross-references (zone ids, string ids, gun/ammo/torpedo indices) and values; Likely for the economic meaning (price = renown cost, dates = earliest availability) |
| **Provenance** | `[SUBMARINE0..3] [SUBMARINE_AMMO0..10] [SUBMARINE_AMMOLIMITS1..4] [TORPEDO_TYPE0..9] [CONING_TYPE0..12] [AMMO_TYPE0..10] [Z01] [M01] [A01] [A02] [S01..S03] [EQUIP0..6] [SPECIAL0..2] [COLOR_0..2]` of `data/Cfg/Basic.cfg`, plus `submarine.cfg`, of `assets/{stock,oae,gwx}`; string ids resolved in `data/Menu/en_menu.txt`; zone ids resolved in `data/Zones.cfg`; compared with `notes/manual/uboat-types.md`, `notes/manual/torpedoes.md`, `notes/manual/deck-and-flak-guns.md`, `notes/manual/career.md` and the observed U-boat screen in `notes/observed/career/career-menus.md`. |
| **Files** | `data/Cfg/Basic.cfg`, `data/Cfg/submarine.cfg` (state dump). |

Boat type index (`Type`): 0 type II, 1 type VII, 2 type IX, 3 type XXI. Version index (`Version`)
within a type is the order of the versions below. "Renown" is the in-game currency of
`notes/manual/career.md`.

## `[SUBMARINEn]`: boat type, versions, crew complement, compartment/equipment table

| Section | Versions (name, available from, stock) | Crew min..max: officers / petty officers / seamen | Days in base |
|---------|----------------------------------------|-----------------------------------------------------|-------------:|
| `[SUBMARINE0]` type II | IIA 1939-07, IID 1939-10 | 2..4 / 5..9 / 10..14 | 28 |
| `[SUBMARINE1]` type VII | VIIB 1939-10, VIIC 1940-04, VIIC/41 1943-10, VIIC/42 1944-01 | 3..5 / 9..16 / 20..30 | 28 |
| `[SUBMARINE2]` type IX | IXB 1939-10, IXC 1941-07, IXC/40 1942-10, IXD2 1943-01 | 3..5 / 10..19 / 24..32 | 28 |
| `[SUBMARINE3]` type XXI | XXI 1944-04 | 4..6 / 14..24 / 26..34 | 28 |

Keys per version `k`: `Version<k>`, `Name<k>`, `Month<k>`, `Year<k>`; plus `NbVersion`,
`DaysSpentInBase`, `NrMin/MaxOff`, `NrMin/MaxPO`, `NrMin/MaxSeamen`.

- The IIA barracks bars (observed in the observer's screenshots of the original (2026-12-11, `notes/observed/career/career-menus.md`) (officers 4/4, petty 6/9, sailors 13/14) match the stock maxima
  (4/9/14, total 27). The manual gives no crew size (new fact).
- Dates are the dockyard availability month in the career. The manual's "first launched" years differ
  (IID 1940, VIIC/42 1943, IXC 1939, IXC/40 1941, IXD2 1942): the data lags the launch year by 0 to
  2 years, and the flotilla start table (`flotillas.md`) can put a player in a boat before its
  purchase date (e.g. the 7th flotilla 1943 start boat VIIC/41, available from 1943-10).
- The second half of each block is a **compartment/equipment table**: `NbComp`, then per compartment k:
  `Comp<k>=<compartment id>; <name>`, `Nb<k>` (number of equipment slots), and per slot j
  `Subs<kj>=<slot name>`, `<slot name>=<slot index>; <E_slot name>`, `TimeRecovery<kj>` (1, 2 or 3:
  a per-item repair class, Likely; the time unit is not in the data. Not days in base: the
  base stay has its own keys, `[TIME] NbDaysInBase` 28 / 21 / 20 in stock / OAE / GWX and
  `DaysSpentInBase` 28 in each of the four `[SUBMARINEn]` blocks of all three sets, while the
  137 `TimeRecovery` values, 53 × 1, 28 × 2, 56 × 3, identical in the three sets, sit with
  each equipment slot and rise with the item: periscopes and antennas 1, diesels and electric
  engines 3; repair time: `damage-page.md`, `documentation/open-values.md`). Compartment ids: 0 tower watch (periscopes,
  antennas, warning receiver), 1 radio/sonar (hydrophone, radio, radar, sonar), 2 command room (main
  pump, fuel tank), 3 diesel engines, 4 electric engines (+ compressor), 5 bow torpedo room (bow
  planes, tubes, hydrophone receivers), 6 bow quarters (forward batteries), 7 stern quarters, 8 stern
  torpedo room (stern planes, rudders, propellers, stern tube, decoy launcher), 9 deck gun (+ snorkel),
  10 flak guns. Type II uses ids 0..7 and 10 (nine compartments); the XXI puts planes, rudders and
  propellers into the electric engine compartment (12 slots) and lists the snorkel with the tower.
- The last block of each section is **`<zone id>=<equipment slot index>`**, 28 to 38 lines. The zone
  ids are the `[Zones List]` indices of `Zones.cfg` (`damage-zones.md`): e.g. zone 26
  (attack periscope) = slot 0, zone 4 (aerial) = slot 2, 49 (hydrophone) = slot 4, 53 (pumps) = slot
  7, 21/55 (diesel engines) = slots 9/10, 62 (deck gun) = slot 24, 28 (snorkel) = slot 25, 140
  (radar warning receiver) = slot 40, 138/143/144 (decoy launcher variants for VII/IX, XXI, II) = slot
  42, 121/118/120/119 (XXI planes, rudder, propellers) = slots 19/21/22/23. Checked: every slot of
  the 37 pairs for type VII has a zone with the matching part name, the ids differ per boat type
  where hull variants have their own zones. Data slips: zone 65 has no zone section in `Zones.cfg`
  (name `blabla`) but is mapped to slot 27 (second flak gun); in the XXI block slot 27 maps to zone
  123 (a fuel tank zone). This is how damage on a zone is turned into damage of a repairable
  equipment slot (Confirmed link, mechanism Likely).

## `[SUBMARINE_AMMOn]`: default loadout and price by year

Sections 0..10 in boat order (IIA, IID, VIIB, VIIC, VIIC/41, VIIC/42, IXB, IXC, IXC/40, IXD2, XXI;
the file comment names them). Header keys: `Type`, `Version`, `ForeTubes`, `AftTubes`,
`ForeResIntern`, `ForeResExtern`, `ForeResExtra`, `AftResIntern`, `AftResExtern`, `ShellSlots`,
`NbYears`, `SNK_MASK` (snorkel mask object name, VII/IX), and a per-boat ordinal `Renown=2..11` (Unknown).

| Boat | Fore / aft tubes | Reserve fore int / ext / extra | Reserve aft int / ext | Shell slots |
|------|------------------|-------------------------------|------------------------|------------:|
| IIA, IID | 3 / 0 | 2 / 0 / 0 | 0 / 0 | 4 |
| VIIB | 4 / 1 | 4 / 1 / 2 | 1 / 1 | 10 |
| VIIC | 4 / 1 | 4 / 1 / 2 | 1 / 1 | 12 |
| VIIC/41, VIIC/42 | 4 / 1 | 4 / 1 or 3 / 2 | 1 / 1 | 10 |
| IXB, IXC, IXC/40 | 4 / 2 | 4 / 5-6 / 2 | 2 / 2 | 12 |
| IXD2 | 4 / 2 | 4 / 8 / 2 | 2 / 4 | 16 |
| XXI | 6 / 0 | 17 / 0 / 0 | 0 / 0 | 10 |

Manual check (`notes/manual/uboat-types.md`): tubes bow/stern IIA 3/0, IID 3/0, VII 4/1, IX 4/2, XXI 6/0: **agrees**
for all. Reloads: VII internal 7 / external 2 (data: fore 4 + aft 1 internal = 5, plus external 1+1
= 2, plus 2 "extra" fore: the manual's 7 internal appears as 4 + 1 + 2), IXB 8/7 vs data 4+2 internal +
2 extra = 8, external 5-6 + 2 = 7-8, IXC 8/8, IXD2 8/12 (data external 8 + 4 = 12), VIIC/42 7/4 (external 3 + 1), XXI 17 internal
**agrees**; type II reloads 2 (data) vs manual 3 (IIA) / 2 (IID): IIA differs by one (the data's
2 = IID). So `ForeResExtra` counts torpedoes beyond the internal rack (Likely).

`ForeResExtra` = the bow room's **extra reserves**: torpedoes stowed under the forward room's
floor plates, shown on red plates on the weapons page ("Extra Reserves", string 621; label
`extra reserves` of `Page torpedo`, beside the outer row of the bow reserve columns). Observed
by an agent playing the original stock game (2026-12-12): they are the last places of the bow
room's store (VIIC: 4 normal + 2 extra = 6), loaded with the same time and crew; a tube
reloaded by itself takes the last filled place (so the extra ones first), whatever the type;
a torpedo taken out of a tube goes to the first free place; the page treats red places like
any other (swaps, loading, refilling from the deck containers); the yearly entries
(`ForeResExtra<y><i>`) fill them too (a 1939-41 VIIC leaves with T I in both, the XXI has
none). The original draws the extra torpedoes among the normal reserves on the page.
Counts (`ForeResIntern` + `ForeResExtra`, aft, deck fore + aft), stock: II 2+0, 0, 0+0; VIIB
and VIIC 4+2, 1, 1+1; IX 4+2, 2, 5-8 + 2-4; XXI 17+0, 0, 0+0 (table above). OAE and GWX
(1941 fits, printed by `opensh-sim/tests/it/real_weapons_page.rs`): as stock except IXB deck 5+3,
IXD2 4+4 extra and deck 6+4 (both mods); VIIC 4+2 in all three sets.

Per year Y (`Year<y>=<year>`, `NbYears` rows, 1939..1945; later boats start later):
- `ForeTube<y><i>`, `AftTube<y><i>`, `ForeResIntern<y><i>`: the torpedo type index (see below) that
  the **default load** puts in each tube/rack for that year (the manual: the basic load is free).
  The default moves with the year: all type 0 (steam) in 1939, type 2 (electric) from 1940-41, type 3
  from 1943 (1944 for type II), types 1/4 (pattern runners) from 1943-44, type 6 in 1945.
- `Z01_<y>` conning tower variant, `A01_<y>` `A02_<y>` light flak, `M01_<y>` deck gun, `S01_<y>`
  heavy flak: default gun-kit indices (see below), -1 = none.
- Equipment installed by default in that year, as string ids of `en_menu.txt` (see EQUIP): `SuperCharger_`,
  `Batteries_` (1263 = first battery), `AftBatteries_`, `Hydrophone_` (1270), `Radar_`,
  `RadarWarningReceiver_`, `Decoy_Launcher_`, `Sonar_`, `Snorkel_` (1262 = snorkel), `SonarCoatings_`,
  `RadarCoatings_`; -1 none.
- `Renown<y>`: **purchase price in renown** of the boat that year (Likely; observed in the observer's screenshots of the original (2026-12-11, `notes/observed/career/career-menus.md`: the IIA shows
  "Renown 0", `Renown<y>=0` for IIA).

| Boat | Price by year 1939..1945 |
|------|--------------------------|
| IIA | 0 for all years |
| IID | 500 flat |
| VIIB | 2500 flat |
| VIIC, VIIC/41 | 3000 flat |
| VIIC/42 | 3500 (1943, 1944) |
| IXB | 9000, 7500, 6500, 5000, 4000, 3000, 2000 (falls each year) |
| IXC | 9000 (1940), 7500, 6500, 5000, 4000, 3000 (1945) |
| IXC/40 | 4000 (1941), 3500, 6500, 5000, 4000 (rises in 1943: a data oddity) |
| IXD2 | 12000 (1942), 5000, 6000 |
| XXI | 30000 flat |

Agrees with the manual: getting a newer boat **early** costs a lot of renown, the price falls as the
boat gets older (type IX) or rises with capability (XXI 30000).

### The single missions' boat list (Likely)

The single-missions page's boat list is these sections' rows: one entry per `[SUBMARINE_AMMOn]` year
row, labelled with the version's `[SUBMARINE<Type>]` `Name<k>` and the year, in section order.
Evidence: the observed labels "VIIC (1939)", "VIIC (1940)", "VIIC (1941)" (the VIIC section starts in
1939 although the VIIC's roster class appears in 1940 and its `[SUBMARINE1]` version in April 1940;
`notes/observed/ui/front-end-menus.md`); the manual's screenshot shows "IID (1945)" directly above
"VIIB (1939)" (`notes/manual/game-modes-and-menus.md`): the IID section's last row, then the VIIB
section's first, on a 1940 mission; the observer (2026-12-15) saw the XXI mission offer at least two
XXI versions and another boat: stock's XXI section has 1943, 1944 and 1945, and the window of three
rows ending on the mission year shows "IXD2 (1945)", "XXI (1943)", "XXI (1944)"; the menu layout's
list declares `NumItems=60`, stock's row count (7+7+7+7+4+3+7+6+5+4+3; OAE and GWX 59, their XXI
section starting in 1944). Every mission therefore offers the same list in a set; the mission's class
in the mission year is the one first chosen (observed for a 1941 VIIC mission whose unit `CfgDate` is
1940). Mission files carry no alternative boats (`notes/formats/mis/sections.md`).

## `[SUBMARINE_AMMOLIMITS1..4]` (rounds per shell slot, by gun calibre)
1 = 105 mm, 2 = 88 mm, 3 = 37 mm, 4 = 20 mm (the section comments; stock 20 / 40 / 400 / 1000,
OAE and GWX 140 / 220 / 400 / 2000). A "slot" is a unit of shell storage of `ShellSlots` (boat
row: 4, 10, 12, 16) holding at most that many rounds of one gun calibre (*Guess*, Possible).
Evidence from the data: stock's `[AMMO_TYPEn]` rounds are whole multiples of the limit of their
calibre (88 mm AP 40, HE 160, SS 40 = 1, 4, 1 slots; 105 mm AP 40, HE 60, SS 20 = 2, 3, 1; 37 mm
SK C/30 AP 400, AA 800; 20 mm 1000 per barrel, the quad 4000), so a type's load is a number of
slots. OAE and GWX loads are not multiples (OAE 37 mm AP 495 over 400; GWX 105 mm HE 218 over
140), so the limit is not a clamp on a default load. Nothing in our data lets the player
re-allocate slots; the unobserved base loadout screen is the likely user. We read the four
limits layered (`CareerRules::ammo_limits`, `max_ammo_per_slot`, `shell_slots_for`) and apply
no clamp to the default loads.

## `[TORPEDO_TYPE0..9]`

| Idx | Designation (file comment) | Available from | Prototype from | Renown cost |
|----:|----------------------------|----------------|----------------|------------:|
| 0 | T I (G7a), steam | 1939-01 | - | 0 |
| 1 | T I FaT I (G7a) | 1942-10 | 1941-05 | 100 |
| 2 | T II (G7e), electric | 1939-01 | - | 0 |
| 3 | T III (G7e) | 1942-06 | 1941-05 | 0 |
| 4 | T III FaT II (G7e) | 1943-03 | 1942-09 | 250 |
| 5 | T IV (G7es) acoustic homing | 1943-07 | 1942-11 | 500 |
| 6 | T V (G7es) acoustic homing | 1943-10 | 1943-01 | 800 |
| 7 | T I LuT I (G7a) | 1944-03 | 1944-03 | 350 |
| 8 | T III LuT II (G7e) | 1944-09 | 1944-09 | 450 |
| 9 | T XI (G7es) acoustic homing | 1944-07 | 1943-11 | 1000 |

Likely: "available" is the normal supply date and the prototype date the earliest purchase date
(for more renown/limited numbers; not stated). Manual (`notes/manual/torpedoes.md`): the T III variant was
"developed 1942" (**agrees**, 1942-06), the LuT "only about 70 built" (1944 entries), the basic
steam load free (idx 0 and 2 cost 0). OAE adds `[TORPEDO_TYPE10]` (1944-05, prototype 1943-12,
key spelled `PrototypMonth`) and cuts all prices (e.g. 1 -> 50, 9 -> 250); GWX adds type 10 at
cost 500 and keeps the prices.

## `[CONING_TYPE0..12]` (conning towers)
Keys: `Idx`, `Year`, `Month` (available from), `SubNb` and `SubType<k>/SubVersion<k>` (boat
versions that can mount it), gun kit defaults `A01`, `A02`, `M01`, `S01`, `Renown`.

| Idx | Tower | From | Fits | Weapon positions (A=light flak, M=deck gun, S=heavy flak) | Cost |
|----:|-------|------|------|----------------------------------------------------------|-----:|
| 0 | IIA/1 | 1939-01 | IIA | A1 | 0 |
| 1 | IID/1 | 1939-10 | IID | A1 | 0 |
| 2 | IID/2 | 1943-01 | IID | A1 A2 | 300 |
| 3 | VIIB/1 | 1939-01 | VIIB | M1 A1 | 0 |
| 4 | VIIB/2 | 1942-01 | VIIB | M1 A1 A2 | 400 |
| 5 | VIIC/1 | 1940-04 | VIIC, /41, /42 | M1 A1 | 0 |
| 6 | VIIC/2 | 1942-01 | same | M1 A1 A2 | 500 |
| 7 | VIIC/3 | 1943-01 | same | M1 A1 A2 S1 | 1000 |
| 8 | VIIC/4 | 1943-06 | same | S1 S2 S3 only (three heavy-flak positions, no deck gun and no light flak; a flak-boat style tower) | 1500 |
| 9 | IX/1 | 1939-10 | IX, all 4 | M1 A1 | 0 |
| 10 | IX/2 | 1940-01 | IX | M1 A1 A2 | 500 |
| 11 | IX/3 | 1942-01 | IX | M1 A1 A2 S1 | 1000 |
| 12 | XXI/1 | 1944-04 | XXI | A1 A2 (no deck gun) | 0 |

Observed in the observer's screenshots of the original (2026-12-11, `notes/observed/career/career-menus.md`): conning tower tab "IIA/1", sheet "deck gun none, heavy flak none, light
flak 1 emplacement, renown 0": **exactly** `CONING_TYPE0`. Manual: XXI has no deck gun (agrees). The
upgrade of the tower is the big refit: `[Z01] DaysSpent=21`.

## Gun kits `[Z01]`, `[M01]`, `[A01..A02]`, `[S01..S03]`
`[Z01]` (`DaysSpent=21`, `NbGuns=13`): `Idx<k>`/`Dummy<k>` = the 3D object of each conning-tower
model (`data/objects/Turm<...>_hd`). The other sections are the mount choices of a position:
`DaysSpent=2`, `NbGuns`, `Idx<k>` (an `[AMMO_TYPE]` index) and `Dummy<k>` (the mount/model name,
equal to the `LinkName`/dummy names of the submarine `.eqp` files):

| Section | Position | Idx -> Dummy |
|---------|----------|---------------|
| `[M01]` | deck gun | 0 105 mm, 1 88 mm |
| `[A01]`, `[A02]` | light flak | 9 20 mm (XXI mount), 6 twin, 7 single shielded, 8 single, 10 twin shielded |
| `[S01]`..`[S03]` | heavy flak | 2 37 mm twin (automatic), 3 37 mm single, 4 37 mm (manual), 5 20 mm quad |

## `[AMMO_TYPE0..10]`
Idx, `Year`, `Month` (gun available from), rounds carried per type `AP`, `HE`, `AA`, `SS`, `Renown`
(0 for all):

| Idx | Weapon | From | Rounds |
|----:|--------|------|--------|
| 0 | 10.5 cm deck gun | 1939-01 | AP 40, HE 60, SS 20 |
| 1 | 8.8 cm deck gun | 1939-01 | AP 40, HE 160, SS 40 |
| 2 | 3.7 cm twin | 1943-12 | AP 1600, AA 2400 |
| 3 | 3.7 cm single | 1943-12 | AP 800, AA 1200 |
| 4 | 3.7 cm (older) | 1939-01 | AP 400, AA 800 |
| 5 | 2 cm quad | 1943-05 | AP 4000 |
| 6 | 2 cm twin | 1940-07 | AP 2000 |
| 7 | 2 cm single (newer) | 1943-01 | AP 1000 |
| 8 | 2 cm single (older) | 1939-01 | AP 1000 |
| 9 | 2 cm twin, type XXI | 1944-04 | AP 2000 |
| 10 | 2 cm twin shielded | 1943-07 | AP 2000 |

(`SS` is probably "star shell" or "special"; Unknown.) Manual (`notes/manual/deck-and-flak-guns.md`): the type VII
carries an 88 mm and the IX a 105 mm gun; 37 mm only on larger boats; consistent.

## `[EQUIP0..6]` and `[SPECIAL0..2]` (system upgrades)
Common keys per item k: `NameIdx<k>` (string id of `en_menu.txt`, ids 1260-1305: resolved, the
earlier open question), `Year<k>`/`Month<k>` available from, `NbSub<k>` and `Sub<kj>` (boat type
indices that can fit it; `Vers<kj>` restricts the version), `Renown<k>` cost, `Name<k>` (model
name; one per boat type `Name<kj>` where the model differs), category `DaysSpent` (base days to
install). Special fields: `SpeedBoost` (diesel), `Energy` (battery capacity factor).

| Section | Category | Items (availability, cost) |
|---------|----------|-----------------------------|
| `EQUIP0` | engine upgrade (3 days) | supercharger 1 (1940-02, 500, speed x1.1), supercharger 2 (1940-11, 1500, x1.2), **snorkel** (1943-07, 400; fits VII/IX/XXI) |
| `EQUIP1` | batteries (3 days) | 7 items; by boat type; energy 1.0 / 1.25 (II), 1.0 / 1.15 / 1.30 (VII), 1.0 / 1.25 (IX/XXI); cost 0-1500, dates 1939-01..1941-10 |
| `EQUIP2` | hydrophones (1 day) | GHG (0), KDB (300), Balkon-type (750, 1943-10) |
| `EQUIP3` | sonar | S-set (500, 1942-04; VII, IX), Nibelung-type (1000, 1943-10; VIIC/42, XXI) |
| `EQUIP4` | radar | 5 sets, 1942-02 / 1943-02 / 1944-03 / 1944-03 / 1944-08; cost 250 / 750 / 1000 / 1200 / 1500 |
| `EQUIP5` | radar warning receiver | 4 sets, 1942-08, 1943-11, 1943-12, 1944-05; cost 100 / 200 / 250 / 400 |
| `EQUIP6` | sonar decoys | 5 models, 1942-03 .. 1945-01; cost 250 / 350 / 450 / 550 / 650 |
| `SPECIAL0` | anti-sonar coating | 1941-08, 1000; improved 1944-02, 2000 |
| `SPECIAL1` | anti-radar coating | 1944-01, 1500 |
| `SPECIAL2` | emblems | `DaysSpent=0`, `Nb=1`, `Renown0=0`, `Name0=` empty in all three sets: no pictures, dates or rights (manual: emblem rights depend on patrol performance, not renown); menu string 1302 "Side Emblem" (GWX "Conning Tower Emblem"), 1306–1308 "Emblem 1/2/3", 1607/1642 "Current Emblem: " |

Observed in the observer's screenshots of the original (2026-12-11, `notes/observed/career/career-menus.md`): U-boat > Equipment tab for the IIA in 1939 lists only **Batteries** and
**Hydrophones** (and no radar/sonar/engine items). Data: IIA (type 0) can fit batteries and
hydrophones from 1939; radar from 1942-02, sonar from 1942-04, decoys 1942-03, snorkel 1943-07 are
VII/IX only (types 1/2): **agrees**. Manual list (engine upgrades, snorkel, batteries, hydrophones,
sonar, radar, radar warning, sonar decoys) equals the seven `EQUIP` categories.

`submarine.cfg`: `[EQUIPMENT_N]` N=0..19 (`Idx`, `Idx_Version=0`, `Cantity=2`): a state dump of the
player's equipment counts, not a rule table. `[COLOR_0..2]`: RGB triplets 255/216/0 (yellow),
254/118/0 (orange), 196/0/0 (red), likely the three status colours of equipment icons.

## Stock vs OAE vs GWX
- `Basic.cfg` sections 92 / 93 / 93 (the new one is `TORPEDO_TYPE10`). Changed values stock to OAE:
  505 in `SUBMARINE_AMMO` (loadouts and prices rewritten; 22 keys added, 52 removed), 56 in `EQUIP`
  (44 added, 8 removed), 9 in `CONING_TYPE`, 19 in `AMMO_TYPE`, 14 in `SUBMARINE`; stock to GWX: 464
  in `SUBMARINE_AMMO`, 36 in `EQUIP` (51 added), 8 in `AMMO_TYPE`, 2 in `CONING_TYPE`.
- Availability: OAE IXB 1940-04, XXI 1945-03; GWX IXB 1939-12, XXI 1944-04 (stock 1939-10 / 1944-04).
- Crew complement: OAE larger (IIA petty officers 6..9, seamen 13..20; VII 9..18 and 18..28; IX 10..20 and
  20..30); GWX equals stock for type II/VII/IX except IXC/40 details and VII seamen.
- Prices: OAE cheapens torpedoes; ammo limits per slot 140 / 220 / 400 / 2000 in both mods.

## Open questions
- Meaning of `SS` ammunition, of the per-boat `Renown=2..11` ordinal, `MedalSettings`.
- Whether the price rises 1943 for IXC/40 and IXD2 are intentional.
- How `Renown<y>` interacts with the year of the career when buying a boat before its `Month/Year`.
