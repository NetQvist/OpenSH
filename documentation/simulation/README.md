# Simulation (`opensh-sim`)

Design of the simulation core. Each
system module documents its own model in a file below; owners keep their file current.

**Value sources.** Every constant follows one precedence (a user decision): (1) the
data files OpenSH loads, (2) real historical
values, (3) a documented guess
only where neither exists. A historical value never overrides a data value; where they differ the data value is kept and
the difference is recorded in the history note. In the files below values are marked
*(data)*, *(historical)* or *(guess)*; unmarked numbers in a sentence
that names a data key are data.

## Files

| File | Covers | Read when |
|------|--------|-----------|
| `core.md` | Scope, core contract (SimState, ticks, orders), who moves what. | changing the tick loop, the order/snapshot contract or which system owns a unit's motion. |
| `performance.md` | Performance: broad phase, visual passes on the worker pool, sparse rows, collisions in harbours, mission loading. | the tick or a mission load gets slow. |
| `performance-long-patrols.md` | Performance over a long patrol: rows of units ever streamed in, removed units' rows, streaming ahead. | memory or the tick grows over a long patrol. |
| `detail-levels.md` | Detail levels: which units run the full model, which a cheap one; the watch, convoys as a group. | a system skips units out of play or a far unit behaves differently. |
| `unit-data.md` | Unit data: module `data`, what the sim reads per unit class from the data files. | a unit value comes from the data or a class loads wrong. |
| `physics.md` | Physics module; telegraph, speed/drag/thrust, steering by the rudder's force (every hull), the helmsman. | changing speed, acceleration, stopping, turning or the telegraph. |
| `depth/README.md` | Submarine depth (folder): depth datum (keel gauge), vertical forces, ballast, dive sequence, per-boat handling, crash dive in shallow water, silent-running depth creep. | touching depth, diving, surfacing, trim or the depth gauge. |
| `orders-and-power.md` | Order execution, attitude (heel, pitch), battery, diesel overload. | changing how orders are carried out, heel/pitch, battery drain or overload. |
| `physics-validation.md` | Type VIIC in the model, target curves, what to check. | checking a physics constant against a target or planning a measurement. |
| `physics-review-ships.md` | Review of surface-ship physics against history; ranked problems, proposed model, validation numbers. | Read before reworking ship motion, stopping, rolling, flooding or ramming. |
| `physics-review-submarine.md` | Review of the submarine motion model against real hydrodynamics; findings, proposed model. | Read before reworking submarine motion or depth keeping. |
| `sea.md` | Sea state, wave field, data keys, hull response and motion in waves, speed loss, sea effects on sensors. | touching sea state, roll/pitch in waves or wave queries. |
| `attention.md` | Attention: time-compression slow-down rules. | changing when time compression drops. |
| `tuning.md` | Tuning per data set (stock/OAE/GWX); the registry of tunables a run may override (`--tune`). | a value differs per data set, or a guess or fit of ours becomes overridable. |
| `fidelity.md` | The fidelity setting: profiles (Faithful, OpenSH+), escort doctrine, the switches. | a behaviour that changes the balance gets a switch, or a system reads one. |
| `supplies.md` | Supplies: fuel, compressed (HP) air, breathing air (CO2, oxygen), engineer's reports. | changing consumables or their gauges. |
| `weapons/README.md` | Weapons: torpedo data, tubes, stores and reloads, firing, runs, hits, run programmes, tube doors, launch depth, pistols and failures, homing, the packs' deck-container rules. | touching torpedoes in the sim. |
| `tdc.md` | TDC: torpedo data computer model. | changing firing solutions. |
| `damage.md` | Damage: the `damage` module, its data and constants, submarine damage. | touching hits, compartments, flooding, repairs. |
| `damage-ships.md` | Damage of surface ships: compartments by cargo kind, flooding rules, loss modes. | touching how ships flood and sink. |
| `damage-control.md` | Damage control: repairs, repair crews, estimates. | touching repairs and who does them. |
| `fires.md` | Fires on board and on the sea. | changing fire spread or burning oil. |
| `sensors.md` | Sensors: the visual sensor (observers, targets, range, tracks); index of the parts below. | touching detection by any sensor. |
| `sensors-light-weather.md` | Daylight, visibility and weather (by position): how light, haze, fog and weather set the visual range. | touching light, fog, weather or the sea state by position. |
| `sensors-periscopes-acoustic.md` | Periscopes as observers and targets; hydrophone and sonar. | touching periscope detection, hydrophone or sonar. |
| `sensors-radar.md` | Radar (a fixed forward set beside a rotating one), warning receivers (with the snorkel head's), decoys, the enemy's radar intercepts. | touching radar, warning receivers or decoys. |
| `sensor-factors.md` | The data sets' extra sensor factors (enemy sensors by year, near the surface, shallow water, thermal layers, moonlight) and the `RealisticSensors` switch. | touching those factors or what realistic sensors changes. |
| `missions.md` | Missions: loading, slice scenario. | changing mission loading. |
| `mission-script.md` | The mission script: names, deaths and credit, objectives, the class count, triggers, events, messages, status, the debriefing. | changing scripted goals, triggers or messages. |
| `ai.md` | AI: behaviour, collision avoidance, ramming. | changing ship AI. |
| `ai-behaviours.md` | Every AI behaviour against the data and its tests (escort search, depth charges, zig-zag, flight, scatter, aircraft, gunnery, the boat's gun crews, crew skill, packs). | checking whether an AI behaviour is data-driven or tested. |
| `aircraft.md` | Aircraft in the sim, their homing torpedoes. | touching air patrols or attacks in the sim. |
| `fittings.md` | Deck fittings the packs' keys work: radio aerial (radio reception and sending), hatches, flag, crew on deck; their graphs' other triggers (reports, hits, guns, telegraph orders) and the deck crew's wave. | touching those keys, the triggers or what the radio needs to receive and send. |
| `guns.md` | Guns: deck and AA guns, AI gunnery, shell damage. | changing gunfire. |
| `guns-limits.md` | Guns: where a ship's mount stands and may fire: arcs, `Fire[]` windows, bearings from the mount, the shadow rule of her own structure (ours). | touching a ship's gun arcs, windows or what a turret may turn into. |
| `guns-numbers.md` | Guns: the numbers the tests give (shelling, escort rates of fire) and what to measure. | checking a gunnery figure. |
| `land-defences.md` | Land defences: coast batteries, flak sites and searchlights of the land layer; shooting at them. | touching coastal guns or the deck gun against land. |
| `searchlights.md` | Searchlights. | touching searchlights. |
| `escorts/README.md` | Escorts and depth charges: the hunt and its plans, the attack run and the charges, contacts, crews and outputs, test numbers (a folder). | changing escort hunts or depth-charge attacks. |
| `convoys.md` | Convoys. | changing convoy formation or behaviour. |
| `sea-floor.md` | Sea floor: the seabed source, depth under the boat, contact with the bottom. | touching the seabed in the sim. |
| `collisions.md` | Collisions between units, and of hulls with quays and piers. | changing collision handling. |
| `hazards.md` | Hazards and aftermath: minefields and nets (boats and ships, dated fields), explosive objects, survivors. | touching hazards or what follows a sinking. |
| `crew.md` | Crew: where efficiency applies, crew state per tick. | changing crew simulation. |
