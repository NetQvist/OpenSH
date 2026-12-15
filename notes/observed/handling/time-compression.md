# Time compression

| | |
|-|-|
| **Status** | Likely (user observation; details to be recorded) |
| **Provenance** | User observation (2026-12-11), from the user's own play. |

- The manual states time compression ×1 to ×1024, and above ×32 only on the navigation map
  (`notes/manual/player-interface.md`).
- The original game has issues with high time compression past ×1024 (user observation).
  What exactly goes wrong (e.g. missed contacts, collisions, units jumping, instability,
  slowdown) is not yet recorded.

## Open questions
- Which symptoms appear, at which compression, in which situations (open sea, convoys,
  near land, submerged)?
- How the compression level above ×1024 is reached in the original (setting or mod).
- Does the original drop compression automatically on contacts, and at which events?
- Near land: at what distance from a coast or harbour does it drop (the data caps it at
  `LandProximity`, stock 4, packs 128), and is it held there while near? Is it capped while
  the boat is detected or hunted (`HunterState=32`)?

OpenSH's design response: `documentation/decisions/0010-multithreaded-engine.md`
("Time compression").
