# Campaign: careers, the career save file

## Career save file (`save`, format 1)

The file format, the base version and the profile check are in `saves.md` (text saves of
earlier builds are refused). It is a JSON file named `<captain>-<yyyymmdd>.career` and kept
in the careers folder next to the settings file. Beside the header members, `career` holds
the `Career` as it derives its save (`career/state.rs`): `captain`, `flotilla`,
`flotilla_string`, `started`, `date` (times as ISO `YYYY-MM-DDTHH:MM` strings), `boat`
(type, version), `boat_name`, `hull` (the boat's name, `U-2`), `renown`, `renown_earned`,
`rank`, `crew` (officers, petty, seamen), `torpedoes` (type, count), `stock` (the torpedoes
on sale: `left`, type and count, and what they were `drawn` for, `patrols`, `flotilla`, `month`; missing in
older saves: drawn on load), `realism`, `seed`, `ended` (`null`, `war_over`, `dismissed`, `boat_lost`), the stay
in base (`refit_days`, `arrived`, `flotilla_since`, `planned`), `orders` (the next patrol:
`number`, `start`, `grid`, `base_string`, `base_name`, `departure` (mission metres),
`heading`, `boat`, `boat_name`, `station_hours`), `patrols` (each patrol done: `number`,
`start`, `end`, `grid`, `base`, `boat`, `objectives`, `renown`, `hull` (0..1), `deaths`,
`completed`, `kills` with `time`, `class`, `name`, `kind`, `side`, `tonnage`,
`renown_awarded`, `unit_type` (the class's `UnitType`; missing for an imported kill and in
older saves: none)), `fit` (tower, gun positions, slots, emblem picture), `barracks` (`men`,
`recruits`, each with name, grade, experience, patrols, qualifications, medals,
compartment, wounds and bonuses; `tokens`, `tier`, `next_id`), `decorations`, `log` and
`last_tanker` (the boat's last U-tanker supply, `null` without one; missing in older saves:
none) and `ironman` (an ironman career, `game/saving.md`, "Ironman careers"; missing: not
one).
A newer format, a damaged or cut-off file and a save of other data are refused. A save
without fit, crew, recruits or torpedo stock
(older development files) gets the year's standard fit, a crew, recruits and a stock on load, and
one whose recruits cannot man the boat gets new recruits (`CareerData::complete`). A save
resumes at the start of the next patrol; a career patrol in progress is kept in a patrol save
(`saves.md`, "Patrol saves"). A career in the stock format is imported into such a save
(`career-import.md`).
