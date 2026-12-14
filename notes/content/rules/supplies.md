# Fuel, compressed air and breathing air: what the data and the documents give

| | |
|-|-|
| **Status** | Confirmed for the data values listed (read 2026-12-12); Likely for the dials' meaning; the stock air endurance is a documented statement, not observed |
| **Provenance** | `unit_Submarine.Ranges` of every submarine `.sim` (read through `cargo run -p opensh-sim --example units`), the boats' English museum logs (`notes/formats/log.md`), `data/Menu/cfg/Dials.cfg`, `data/Cfg/Basic.cfg`, `data/Cfg/GameplaySettings.cfg` and the packs' patch settings file of `assets/{stock,oae,gwx}`; mod-pack documentation (clean-room rewrite, `oae/hsie-patch-v16b1`, `oae/oae-edition-manual`, `oae/oae-1.5-readme`, `gwx/kc-manual`, `gwx/kc-gui-guide`, `gwx/kc-revised-game-manual`, `gwx/stock-manual`, `gwx/stock-1.4-readme`), read 2026-12-12 under ADR 0020 (fingerprints matching). Our own words. |
| **OpenSH** | `opensh_sim::supplies` (`documentation/simulation/supplies.md`, "Supplies"); the air model per data set in `opensh-app/profiles/<id>.ini` `[AIR]` |

## What the data holds

**Range tables.** Each submarine `.sim` gives one surfaced and one submerged range point,
`Ranges.Surfaced.miles` / `.knots` and `Ranges.Submerged.miles` / `.knots`. Every surfaced
point is at 12 kt. No data gives a range at another speed, a fuel capacity in tonnes or a
consumption.

| Class | stock nm @ 12 kt | OAE | GWX |
|---|---:|---:|---:|
| IIA | 1 050 | 2 376 | 2 895 |
| IIB | – | 0 | 0 |
| IID | 3 450 | 4 590 | 5 288 |
| VIIB | 6 500 | 8 100 | 9 733 |
| VIIC | 6 500 | 7 830 | 9 713 |
| VIIC/41 | – | 0 | 0 |
| VIIF | – | 6 500 | 6 500 |
| IXB | 11 000 | 10 854 | 14 504 |
| IXC | 11 000 | 13 769 | 18 650 |
| IXD2 | 11 000 | 29 698 | 46 621 |
| XIV | – | 0 | 0 |
| XXI | 11 150 | 13 931 | 11 150 |
| XXIII | – | 0 | 0 |

"0": the class has no range point (its battery and fuel never run down in OpenSH).

**Museum logs** (the boats' `_en.log`, display text): "Range surfaced at 12 knots" and
"Range submerged at 4 knots" (XXI at 6 knots). Stock: the same as the `.sim` except the IXB
(8 700 nm) and IXD2 (23 700 nm), whose `.sim` gives 11 000. The packs' VII logs keep stock's 6 500 nm while
their `.sim` gives more (OAE VIIC 7 830, GWX 9 713). OpenSH uses the `.sim`.

**Dials** (`Dials.cfg`, `Type` with the file's own `DIAL_*` comment and `RealVal`):

| Type | stock | OAE | GWX |
|---|---|---|---|
| 34 fuel | "Fuel level", 0..1 normalized, linear marker | the same, twice (two panels) | the same, twice |
| 35 compressed air | "Compr air level", 0..200 kg/cm² | 0..200, twice | 0..205, twice |
| 36 battery | "Battery level", 0..1 | 0..1, twice | (not of this type) |
| 39 air | "CO2 level", `DIAL_CO2`, 0..1 | "CO2 level", 0..1, twice | "O2 level", `DIAL_O2`, `RealVal=1,0` (backwards), twice |

The type-7 command room's interior dials of the same types: fuel 1..0, compressed air
0–200, CO2 0–1 (`notes/formats/interior.md`).

**Equipment** (`Basic.cfg` `[SUBMARINEn]`, all three sets, 8 lines): a `FuelTank` slot
(command room) and a `Compressor` slot (electric engine room) in every boat type
(`boats.md`). No data gives what their damage does; OpenSH's guesses: a damaged tank
leaks fuel, a damaged compressor recharges at its health's share and loses air
(`documentation/simulation/supplies.md`, "Supplies"). The chief has voice lines for both
("Fuel tanks damaged / heavily damaged / intact", "Compressor damaged / destroyed /
intact"), none for supply levels.

**Realism switches** (`GameplaySettings.cfg`, `realism.md`): `LimitedCompressedAir`,
`LimitedO2`, `LimitedFuel`; stock weights 1 / 6 / 6 %, OAE 4 / 5 / 5, GWX 2 / 5 / 6. The
`[Normal]` preset limits O2 only; `[Hard]` and `[Realistic]` all three.

**The patch settings file** (the packs): no air, oxygen or fuel key (`notes/formats/patch-settings.md`;
checked again 2026-12-13, both packs).

**The chief's report strings** (`en_menu.txt`, all three sets, read 2026-12-13): the chief's
menu has "Fuel Level" (2819), "CO2 Level" (2821; OAE "Use of breathing cartridges") and
"Compressed Air Level" (2822); his lines are "Diesel fuel reserve down to %d%%" and "We're
out of diesel fuel" (4418–4419), "Oxygen down to %d%%" and "We're out of oxygen! We must
surface" (4422–4423; OAE "Resource balance of breathing cartridges %d%%!" and "The crew is
choking !!!"), "Compressed air down to %d%%" and "We're out of compressed air"
(4424–4425), "Oxygen reserve %d%%" (4430) and "Compressed air reserve %d%%" (4431). No
range sentence: the boat panel's "Range:" label (113). GWX names string 1821 (the stock
"CO2" panel label) "Non-renewable Oxygen Supply". No `Message_CH.cfg` entry and no voice
file for any of them: the reports are text only. OAE's wording confirms that its reserve
lines count the breathing cartridges (bottles), which OpenSH's packs reserve is.

## What the documents state

- Stock (`gwx/stock-manual`): the engineer reports fuel, the range at the current speed
  ("faster running burns fuel faster"), the battery, compressed air ("replenished
  automatically on the surface") and the CO2 level ("oxygen is replenished automatically on
  the surface"); blowing ballast uses a lot of air. The stock patch notes
  (`gwx/stock-1.4-readme`): oxygen is now renewed while snorkelling; docking at a friendly
  port refuels and rearms.
- Stock, as the GWX KC manual describes it: oxygen is fully renewable, "after 40 h dived,
  surfacing allows another 40 h". A statement about the stock game in a pack's document:
  to be checked by observation (`documentation/open-values.md`).
- The packs' oxygen model (`oae/hsie-patch-v16b1`, `gwx/kc-manual`): renewable air for
  about 5–7 h submerged (21 % down to 17 %), restored to 21 % on surfacing; at 17 % the
  engineer opens bottled oxygen, lasting about 30–100 h by boat type at the default factor
  1 and never refilled at sea; consumption rises with crew, repairs, flooding work and
  reloading and falls under silent running; the former CO2 gauge shows the bottles. Two
  duration factors (renewable, bottled), default 1, 2 doubles the time. OAE raised its
  renewable factor from 3.0 to 3.5 (`oae/oae-1.5-readme`); its bottled factor is the
  default 1 (`../mods/oae-behaviour.md`). GWX KC ships 2.0 and 2.5 (`gwx/kc-manual`). The OAE
  manual: compressed air blows the tanks, starts the diesels and fires torpedoes; the
  engineer reports half fuel and critical fuel.
- GWX KC gauges (`gwx/kc-gui-guide`): one fuel gauge; compressed air up to 205 atü; bottled
  oxygen up to 160 kg/cm². Its range table (`gwx/kc-manual`, km at 12 kn in a 4 m/s wind):
  stock VIIC 12 038 km (= the data's 6 500 nm), GWX 15 000 km (8 099 nm) "+25 %"; our GWX
  data has 9 713 nm (+49 %). The data wins.
- U-tanker top-up in both packs: fuel to 30 % of capacity, every 2 weeks at most
  (modelled: `documentation/campaign/living-world.md`, "Resupply").

## Findings
- Only one speed per boat is in the data, so the fuel law's speed exponent comes from
  history (`documentation/simulation/supplies.md`, "Supplies").
- GWX alone marks its type-39 dial as an oxygen gauge in the data; OAE keeps the stock
  "CO2 level" dial for the bottles. The air model per set is a profile key (ADR 0019 step 3).

## Open questions
- Stock air endurance and venting time (observe a long dive and a surfacing on the CO2
  gauge); whether the stock CO2 effects tire or hurt the crew.
- What the packs' type-39 dial shows exactly (bottles used or left; the GWX face's
  direction).
- Why some pack classes (IIB, VIIC/41, XIV, XXIII) have no range point.
