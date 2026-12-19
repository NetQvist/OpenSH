# Weapons

Module `weapons` (`src/crates/opensh-sim/src/weapons/`: `mod.rs` table and queries;
`launcher.rs` tubes and reloads; `transfer.rs` deck transfers and reload rates; `launch.rs`
orders, doors and the shot; `flight.rs` the tick (launchers, each torpedo's run and outcome);
`run.rs` torpedo motion and hull test; `pattern.rs` run programmes; `stores.rs` the rooms'
stores, restowing and deck orders; `wake.rs` the lookouts' sightings; `load.rs` data).
Straight runners, FaT ladder and LuT zig-zag patterns, and acoustic homing (see
"Programmes" in `firing-and-runs.md`). Values marked *(guess)* are not in the data or history. Data vs history
differences: G7a ranges, gyro limit 135° vs 90°, depth dial 25 m vs 12–15 m; the data wins.

| File | What it covers | Read when… |
|------|----------------|------------|
| `torpedo-room.md` | The torpedo data and the boats' fits, the tubes and their reloads, the stores and moves (restowing, deck orders, what holds deck work). | touching torpedo classes, reload times, the weapons page's drags or the deck containers. |
| `firing-and-runs.md` | Firing, a torpedo's run, hits, the run programmes (straight, FaT, LuT, homing), the tube doors, the launch depth and the list of values to check. | touching the shot, the run, the hit test, the patterns or the doors. |
| `pistols-and-sightings.md` | The pistols and dated failures (magnetic, impact, the packs' failure at firing) and the torpedoes lookouts see; open points. | touching duds, prematures, arming distances or how ships notice torpedoes. |
