# Faults OpenSH fixes

Behaviour that would go wrong for the player in a known fault, and the rule OpenSH keeps
instead. Every row holds in every data set and every fidelity setting: a fault is never
offered behind a switch, never as an option and never as a pack setting
(`simulation/fidelity.md`). A pack whose numbers sit close to a fault keeps OpenSH's rule;
how its balance moves is measured, never restored with the fault.

## The rows

| File | Groups |
|------|--------|
| `fixes-crew-combat.md` | Crew and career; combat and sensors. |
| `fixes-world-and-interface.md` | World and campaign; mission logic; presentation and sound; interface; data reading. |
| `fixes-saves-multiplayer.md` | Saves and robustness; multiplayer. |

Columns of every table:
- **Fault avoided**: what a player could see go wrong.
- **OpenSH's rule**: the behaviour OpenSH guarantees; the topic file has the detail.
- **Sets**: the data sets the fault and the rule touch (stock, OAE, GWX).
- **Test**: the crate, the test module (`it` is the crate's `tests/it` binary) and the test
  that holds the rule; *real data* marks a real-data test. "No test yet" rows are listed in
  `missing.md`, "Fixes without a test".

A change that fixes a fault, or proves one cannot happen, adds its row to its group's file
with its test.

## OpenSH's own options

OpenSH's own extras and the packs' optional rules are switches, not fixes. Every one, its
kind and its default is in `simulation/fidelity.md`; the escort doctrines (Faithful and
Hard) are there too.
