# Simulation: escorts and depth charges

Module `asw` (`src/crates/opensh-sim/src/asw/`): the escorts' hunt of a boat, their plans, the
depth-charge and hedgehog attacks and the charges in the water. How escorts hunt follows the
fidelity setting's escort doctrine, Faithful (the default) or Hard, through one table
(`asw::Tactics`; `hunt-and-plans.md`, "Escort doctrine"). Split by topic; the file names
below are relative to this folder.

| File | What it covers | Read when… |
|------|----------------|------------|
| `hunt-and-plans.md` | The module, its data, and the rules of the hunt: who hunts, modes, triggers, plans, the attack plan, group roles (the listener), the night sweep, shared detections, the torpedo alarm, giving up, and the escort doctrine table (Faithful and Hard). | changing how escorts find a boat, plan together or give up, or what a doctrine does. |
| `attack-and-charges.md` | The attack run: lead point, approach, the run across, racks and K-guns, depth settings, the hedgehog, the charges and their explosions, ramming, randomness, hunting speeds. | changing an attack run, a depth-charge pattern or the charges. |
| `contacts-and-crews.md` | Fixes, radar, star shells, crew skill, regaining a contact, neutrals, ships out of the fight, the outputs, the slice escort scenario, the other ASW aids. | changing how an escort holds a contact, its crew or its night lights. |
| `measurements.md` | The tests' numbers, the playtests of the screen alert, the night and the academy's convoy course, and what is still to measure. | checking an escort figure or adding a measurement. |
