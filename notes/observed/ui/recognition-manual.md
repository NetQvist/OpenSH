# Recognition manual: no buoys in the book

| | |
|-|-|
| **Status** | Confirmed (for OpenSH's behaviour reported) |
| **Provenance** | user observation (2026-12-14): the observer's report on OpenSH with the OAE data (one screenshot of OpenSH, not of the original). |

## The report

- "why is a Buoy in the identification book. Some things need to be filtered": OpenSH's
  recognition manual showed a page for one of the pack's buoys (class id, "merchant", no
  silhouette, 2.8 m long, speed 0).
- The three "Identified as …" log lines at the same minute were three clicks on ID, as
  expected (one line per click).

## What the data says (our reading)

- The units without a silhouette (`<Folder>_sil.tga`) in `data/Sea` are exactly the props in
  all three sets: stock the 7 icebergs; OAE also the 6 buoys, the drifting mine and a
  seaplane in the Sea folder; GWX also the 6 buoys and the three Churchill barrier parts. Every other Sea unit
  has one (counts in `notes/content/units/unit-folders.md`, "Recognition manual").
- The buoys' cfgs carry `UnitType` 105 ("Environmental") with `Displacement` and
  `RenownAwarded` commented out; they have no `.sns`/`.eqp`. The roster files them under the
  "Environmental" nation, but that nation also holds real ships in the packs (a tug, a
  fishing boat, supply ships), so the roster is not the filter.
- No observation of the original's book order or page count exists (the manual: one book
  per nationality, `notes/manual/attack-stations.md`).

Used in `documentation/game/periscope-and-tdc.md`, "Recognition manual".
