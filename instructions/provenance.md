# Provenance, confidence and value precedence

How every fact in `notes/` (and every value the engine takes from them) records where it came
from. Which sources are allowed at all: `clean-room.md`.

## Every note states its provenance
- Every note in `notes/` states how the knowledge was obtained and its confidence. If unsure
  whether a source is allowed, don't use it — ask the user (`clean-room.md`).
- Write it in these forms:

| Source | Provenance to write |
|--------|---------------------|
| Data files | What was inspected and how many files, per data set: "inspected 40 `.dat` files in stock/data/Objects". Every note states the data sets and file counts it was verified against. |
| Stock manuals/readmes | "stock manual" |
| Our own play of the original | "observed in original (YYYY-MM-DD)" (older notes: "observed in-game") |
| The user's own play and knowledge | "user observation (YYYY-MM-DD)" |
| An agent playing the original | only "observed by an agent playing the original stock game (YYYY-MM-DD)" |
| Reviewed gameplay videos (ADR 0017) | as allowed in `clean-room.md`; confidence at most Likely |
| History sources (ADR 0012) | source, page and access date, in `notes/history/` |
| Audited mod-pack documents (ADR 0020) | "mod-pack documentation (clean-room rewrite, <document folder>)" |
| Two-team specification (ADR 0026) | file and item number with its mark: "twoteam/behaviour_spec_two_team.md 2.4 (A)". Never "observed"; never the game's title, also not in a citation (`naming.md`) |

- Notes from the original install also record which data set the observation came from
  (stock / OAE / GWX) and the install state (stock + compatibility fix, resolution).

## Confidence
Every note and every documented field carries one of:
- **Confirmed**: holds for all files and its meaning is evident.
- **Likely**: holds, but the meaning is inferred.
- **Unknown**: not known; list it under "Open questions" rather than guessing.

## Value precedence
- Data files first, then the two-team specification (ADR 0026; it wins over an
  observation that disagrees, and **A?** items are built as the best reading and marked),
  then observation of the original. For graphics, observation and our own rendering choices
  may override an item. For a mod pack's behaviour, its audited mod document's
  values rank above history and guesses. Historical values come next; guesses last.
- **Search the data before any guess.** Many values sit in the data: weapon and sensor
  records, the sim, zones and main config blocks, unit cfg/sim/zon/dat files, mission and
  campaign files. Look for each value in all three sets (stock, OAE, GWX) and name the
  record it came from; a guess only when none has it (mine damage, flak open-fire
  distances, fire waits and armour levels were all guessed once while the data held them).
- Observations by an agent playing the original stock game are the reference for timings and
  behaviour where no specification item covers them: fit the simulation to them, and never
  explain a measured time away (as screenshot spacing, say) or let a guess, a historical value
  or a recollection override it. Where a specification item covers it, the item wins; a disagreement is noted next to the
  observation and asked of the analysis team.
- History never identifies or confirms a field of the original's data (`clean-room.md`).

## Fitting to observations
- Before adding a fitted offset to a data point, measure the data's own geometry from that
  point (an eye offset fitted to a render once moved the binoculars off centre; the data had
  them straight ahead of the dummy).
- Fit a look on the same pixels of our render and the screenshot (where the background
  matches), and fit the ratio, before settling on a rule; check how the data stores the
  picture first (a 4-bit texture format once explained a "blend rule" fitted to loose
  ranges).
- Inside tolerances and looking right is close enough (`code-conventions.md`, "Close enough").
