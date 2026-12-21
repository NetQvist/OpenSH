# Damage page: layout data, art states, strings, equipment table

| | |
|---|---|
| **Provenance** | `data/Menu/cfg/game/damage_0..3.cfg`, the `Page barracks` items of the menu layout (`notes/formats/menu-ini/README.md`), the sheets under `data/Menu/Data/Damage/` (converted with `opensh-inspect tga`), `data/Menu/en_menu.txt`, `[SUBMARINEn]` of `data/Cfg/Basic.cfg` and `data/Zones.cfg`, of `assets/{stock,oae,gwx}`; read from the bytes and through `cargo test` (`tests/it/real_ui_damage.rs`, `tests/it/real_damage_control.rs`). |
| **Files** | `data/Menu/cfg/game/damage_<n>.cfg`, `data/Menu/Data/Damage/*.tga`. |
| **Used by** | `opensh-ui` `hud::damage`, `opensh-sim` `damage::equipment`, `damage::repair` (`documentation/ui/README.md`, `documentation/simulation/damage-control.md` "Damage control"). |

## The damage cfgs

One INI per boat type: `damage_0` Type II, `damage_1` VII, `damage_2` IX, `damage_3` XXI (the
`[SUBMARINEn]` index; Confirmed by the comments in each file and the art names). OAE points
some equipment marks of all four files at a `Subsis70.tga` its data does not hold (2–7 per
file; `tests/it/real_ui_damage.rs` lists them); GWX changes `damage_1` and `damage_2` (the
snorkel sprite and its place). Comments after `;` (Romanian and English).

Positions: `Pos=x,y,w,h` on a 1024 × 768 canvas, **y measured up from the bottom edge to the
sprite's top edge**: top-down y = 768 − y (Likely: with that reading the Type VII radio room
`592,561,43,83` spans canvas rows 207–290, the bottom of the cutaway strip the layout places
at rows 163–291, and every compartment and flooding sprite lands on the cutaway).
OAE and GWX place the sprites as stock does (but GWX's snorkel) and put the crew page on
the 1920 × 1080 canvas (wide items; the cutaway keeps `Pos=0,605`, rows 475–603 there): the
positions stay y-up from the bottom edge, so on that page top-down y = 1080 − y, as for the
page's own items (Likely: read so, every compartment and flooding sprite lands on the
cutaway again).

| Section | Meaning | Contents |
|---|---|---|
| `[IDk]` | Compartment overlay of crew compartment id `k` (1 radio room, 2 command room, 3 diesels, 4 electric motors, 5 bow torpedo, 6 bow quarters, 7 stern quarters, 8 stern torpedo; Confirmed by the comments). Types II and XXI have seven (`ID1..7`; the II has no stern torpedo room). | `Pos`, `Materials=11`, `Mat i=<path>`, `Crop i=u,v,w,h` (fractions of the sheet `Comp-<type>.tga`). |
| `[ICONk]` | The same location on the small repair silhouette ("damage icon compartments (on the small submarine-> for repair!)"). | As `[IDk]`, sheet `Repar<type>_1.tga`. |
| `[FLk]` | Flooding overlay of crew compartment id `k + 1` (`FL0` radio room .. `FL7` stern torpedo). | One material, `Fludin-<type>.tga`. |
| `[SUBS<slot>]` | Mark of equipment slot `<slot>` (the `Basic.cfg` slot index; the comment names the slot). | `Pos`, `Materials`, `Mat 0`, `Crop 0`; or `Nb=<n>` variants with `NameIdx<i>` (menu string of the variant: 1270–1288 hydrophones, radars, sonars), `Pos<i>`, `Materials<i>`, `Mat<i> 0`, `Crop<i> 0`. Sheets `SSistem.tga`, `Coning.tga`, `Snorkel.tga`. One Type VII radar variant writes `Crop 0` for `Crop0 0` (a data slip; read as the variant's crop). |
| `[CLK_DAMk]` | "clock damage till 30 %": a countdown's place for compartment `k + 1`. | `Pos` (20 × 12). |
| `[ICON_DAMk]` | "icon damage till 30 %" beside it. | `Pos` (20 × 32) only; the picture is the crew page's item `0x6700_0369 + k` (below). |
| `[CLK_FLk]`, `[ICON_FLk]` | "clock floodingmax" and its icon. | As above; the icon's picture is item `0x6700_0379 + k`. |
| `[Snorkel]`, `[Hydrophone]`, `[Hydrophone_Rec]`, `[SONAR]`, `[Radar]`, `[Decoy_Launcher]` | Sensor/fitting variants per type ("poate fi doar unul pe un anumit tip de submarin": only one per boat type). | Not bound yet. |

## Art states (Likely)

`Comp-<type>.tga` and `Repar<type>_1.tga` hold 11 rows per location: rows 0–1 the undamaged
location hovered / selected (no picture when plain), then three rows each for yellow, orange
and red, each plain / hovered / selected. Read from the converted sheets: the tints step from
none to red in that order; which of the three per colour is hover and which selected is
Likely. The page picks the colour from the damage level (OpenSH: < 1 % none, < 30 %
yellow, < 75 % orange, else red, *guess*) and "selected" where the damage-control team
works.

## Layout items (`Page barracks`)

The crew page carries templates the engine (Likely) re-places per boat (all `BitmapArray`, laid out
for the Type II sheet `comp-2`):

| Ids | Use |
|---|---|
| `0x27A5_00nn` | Compartment overlays, `nn` = crew compartment id + 1 (`0x27A5_0001` bridge .. `0x27A5_000B` flak), 11 states each. |
| `0x27A6_00nn` | The small silhouette's location icons, same numbering. |
| `0x27A7_0001..08` | Flooding overlays, crew ids 1..8. |
| `0x27A8_0001..2C` | Equipment marks, `nn` = slot + 1 (44 slots); unused slots parked at `-1,769` 0 × 0. |
| `0x27A1_0001` | The cutaway (`Typ2/7/9/21.tga`, value = boat type). |
| `0x6700_0329` | The small repair silhouette (`Repar22`, `Repar7`, `Repar9`, `Repar21`, `Repar7c4`, `Repar2`; value = boat type for the first four, Likely). |
| `0x6700_0061`, `0x6700_00D1`, `0x6700_0041`, `0x6700_0051` | The damage-control team's check box (string 256), efficiency bar, box and leader seat (the crew page binds them). |
| `0x6700_0326` / `0x6700_0328` | "assigned to" (string 690) and the target text (300 × 19, empty in the layout). |
| `0x6700_001C`, `0x6700_000F`, `0x6700_0010` | `Min Max Crt` (89), `%s %s%s` (80), `TOTAL CREW` (81). |
| `0x6700_0325` | Hammer (`ciocan.tga`, 32 × 64, head at the centre, handle down; `Display=5`, turned about the rect's centre at run time) at canvas 291, 92 (top-down), right of the small silhouette. *Our reading*: it swings while the team works at a location. |
| `0x6700_031B` | The team title's badge (`QBig.tga` cell, 22 × 22 at 55, 9 top-down), left of "damage control team". |
| `0x6700_0416` | Validate button. |
| `0x6700_0369..0370`, `0x6700_0379..0380` | `Static bmp` 24 × 32 on `icons.tga` (64 × 32, two 24-px cells): `0369 + k` the first cell (`Crop 0=0,0,0.375,1`), `0379 + k` the second (`0.375,0,0.375,1`); at y 543, in the same x order as the cfgs' `[ICON_DAMk]` / `[ICON_FLk]` (Likely: the clock icons, `k` by id). Same in all three sets. |
| `0x6700_0349..0350`, `0x6700_0359..0360` | `Static text` 24 × 12, `Text=0`, at y 522 above those icons (Likely: the clocks' text places; OpenSH draws the clocks itself at the cfg's `[CLK_*]`). |

The layout's text items above the clock icons are empty and sit at a template boat's
places; OpenSH draws the countdowns itself at the cfg's `[CLK_*]` places.

## Strings (`en_menu.txt`)

| Ids | Text (shortened) |
|---|---|
| 36, 37 | compartment, subsystem (column heads) |
| 41 | No damage to repair |
| 109 | Cannot repair this compartment while submerged! |
| 380, 381 | "Quarters flooded!", "Compartment flooded!" (all three sets; OpenSH's refusal of men or the team sent into a flooded room, our reading) |
| 409, 410 | Cannot assign dead / wounded crew to the repair team! |
| 415, 416 | "Quarters destroyed!", "Compartment destroyed!" (all three sets; OpenSH's refusal for a destroyed room, our reading) |
| 451 + slot | the equipment slot's name (Confirmed for slots 0–43 in stock and GWX) |
| 501 | Damage Control |
| 502, 503 | compartment / subsystem description templates (with "Flooding Recovery: %s") |
| 504 | No repair team available |
| 505 | Assign the repair team to |
| 550–555 | Normal, Minor, Light, Serious, Heavy, Critical (damage levels) |
| 556–559 | Functional, Damaged, Not Working, Destroyed (equipment status) |
| 560–563 | the boat destroyed (collision, pressure, flooding) |
| 570–574 | No Flooding, Leaking, Light, Serious, Critical Flooding |
| 589 | HULL INTEGRITY %s % |
| 592–595, 604 | flooding and hull messages |
| 633, 634, 635 | "%s damaged, sir!", "%s destroyed, sir!", "Flooding in %s, sir!" |
| 636–646 | location names by crew compartment id 0..10 (Watch Tower .. Flak Gun) |
| 690 | assigned to |
| 707 | "%s repaired, sir!" |
| 708, 709 | "%s ready, sir!", "%s intact, sir!" |
| 720 | Flooding Recovery |
| 2315, 2345 | realism option "Realistic repair time" |
| 4424, 4425 | "Compressed air down to %d%%, sir!", "We're out of compressed air, sir!" (GWX without ", sir") |
| 4517, 4518 | "Pressure hull breached!!!", "We cannot stop the flooding!!!" |

## Equipment table (`Basic.cfg` `[SUBMARINEn]`)

`Comp<k>=<crew id>` opens a location, `Subs<kj>=<slot name>` lists its items with
`TimeRecovery<kj>` (1–3, the repair class), `<slot name>=<slot>` gives the slot index and
`<zone>=<slot>` lines tie `Zones.cfg` zones to slots (`boats.md`). Read in file order: a
`TimeRecovery` line belongs to the last item without one. Data slips: the flak lines repeat
the key `TimeRecovery90`; slot 27 maps to zone 65, which has no section (OpenSH: 100 hit
points). `Zones.cfg` gives `HitPoints` per zone and `Destructible=Yes` only for the tubes,
rudders and the deck gun.

Stock Type VII hit points: periscopes 40, antennas 60, radar warning receiver 200, hydrophone
200, radio 150, radar 200, sonar 100, main pump 300, fuel tank 200, diesels 100, motors 100,
compressor 150, tubes 200, planes 100, hydrophone receivers 100, batteries 150, rudders 150,
propellers 200, decoy launcher 150, deck gun 50, snorkel 60, flak 100. Repair classes: sensors,
radio, pump 1; tubes and guns 2; engines, motors, batteries, planes, rudders, propellers,
fuel tank, compressor, snorkel 3.

## Open questions

- Which art row is hover and which selected; whether the big overlays react to the pointer.
- Which state each clock icon's picture stands for (OpenSH: by the places' names, the
  first cell beside the repair clock, the second beside the flooding clock) and the
  clocks' format (OpenSH: stock `mm:ss`; the packs' estimates in whole hours, `hh:mm`,
  rounded up: mod-pack documentation).
- Whether `TimeRecovery` changes the repair speed at all (OpenSH uses one pace for every
  repair, `documentation/simulation/damage.md` "Damage control").
- How the page chooses the sensor variant (`Nb`): our reading, the variant whose `NameIdx`
  is the fitted set's menu string (the same ids as the boat fit's `Hydrophone`, `Sonar`,
  `Radar`, `Decoy_Launcher` keys of `Basic.cfg`; `Hydrophones_Receivers` with the
  hydrophone's); every sensor of the slice's default fit is one of its slot's variants in
  all three sets (`opensh-sim` `real_damage_control_sensor_variants_name_the_fit`).
- The bridge, deck gun and flak overlays for types with only eight `[IDk]`.
