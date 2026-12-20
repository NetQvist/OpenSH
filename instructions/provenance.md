# Value markers, confidence and precedence

How a value in OpenSH's code and `documentation/` says where it comes from. Which sources may
be used: `sources.md`.

## Markers
Every documented value carries one marker:

| Marker | Meaning |
|--------|---------|
| *data* | Read from a data file OpenSH loads; name the file or record ("`Sim.cfg [Mech] Waves amplitude`"). Name the data sets it was checked in. |
| *reference* | A reference target OpenSH matches. Changed only by measuring again against the reference, never by feel or a playtest; a test that checks it keeps its tolerance. |
| *historical* | A real-world value from a history source (`sources.md`). |
| *tuning* / *our fit* | Set by OpenSH to meet a target from its own playtests or tests. |
| *ours* / *our choice* | A rule OpenSH decides for itself. |
| *guess* | A placeholder until something better is known; listed in `documentation/open-values/`. |

## Confidence
Every documented data field carries one of:
- **Confirmed**: holds for all files and its meaning is evident.
- **Likely**: holds, but the meaning is inferred.
- **Unknown**: not known; list it under "Open questions" rather than guessing.

## Value precedence
- Data files first, then *reference* values, then historical values, then our tuning and
  choices; guesses last. A *reference* value never overrides what a data file carries.
- **Search the data before any guess.** Many values sit in the data: weapon and sensor
  records, the sim, zones and main config blocks, unit cfg/sim/zon/dat files, mission and
  campaign files. Look for each value in all three sets (stock, OAE, GWX) and name the
  record it came from; a guess only when none has it (mine damage, flak open-fire
  distances, fire waits and armour levels were all guessed once while the data held them).
- History never identifies or confirms a field of the data; formats come from the bytes
  (`format-analysis.md`).

## Fitting to targets
- Before adding a fitted offset to a data point, measure the data's own geometry from that
  point (an eye offset fitted to a render once moved the binoculars off centre; the data had
  them straight ahead of the dummy).
- Fit a look on the same pixels of two stills (where the background matches), and fit the
  ratio, before settling on a rule; check how the data stores the picture first (a 4-bit
  texture format once explained a "blend rule" fitted to loose ranges).
- Inside tolerances and looking right is close enough (`code-conventions.md`, "Close enough").
