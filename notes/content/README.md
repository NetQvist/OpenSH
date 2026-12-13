# Data content

What the original's data **contains** (as opposed to how files are encoded, which is in
`../formats/`). Clean-room, from the data of stock, OAE and GWX; each note states its
provenance and checks.

## World and units
| File | Topic |
|------|-------|
| `world.md` | World extent, coordinate system (120 km/degree), regions, ports. |
| `units.md` | All unit folders (sea, air, land, submarine, ordnance), unit type codes, companions. |
| `submarines.md` | The 8 playable boats (and the manual's 11 versions), AI submarines. |
| `roster.md` | Countries, classes, hulls, sides and availability by date. |
| `library.md` | Shared components (Library, Objects/conning towers, Markings, Emblems). |

## Presentation
| File | Topic |
|------|-------|
| `interior-and-crew.md` | Interior rooms per boat, cameras, clickable objects, crew figures, animation sets. |
| `sound-and-voice.md` | Sound table, speech (roles, voices, languages), music. |
| `menu-assets.md` | Menu pages, UI asset folders, strings, movies. |
| `textures.md` | Common texture library (low/normal tiers). |
| `missions-and-misc.md` | Campaign layers, single/multi missions, academy, museum, editor assets, other folders. |

## Game rules (tuning tables)
| File | Topic |
|------|-------|
| `game-rules.md` | Overview and index of the rule tables; mission-file resolutions. |
| `rules-sim.md` | Simulation constants, contacts, crew AI, air strikes, effects. |
| `rules-sensors.md` | Sensor detection coefficients. |
| `boat-electronics.md` | The boats' radar, warning receivers and sonar decoys: sets, fits, strings. |
| `asw-library.md` | Anti-submarine library: acoustic sets, depth charges, launchers, escort fits. |
| `weapon-models.md` | Torpedo, depth-charge, hedgehog and aircraft-store models in the weapon libraries; how the game draws them. |
| `rules-realism.md` | Difficulty presets and realism percentage. |
| `rules-supplies.md` | Fuel, compressed air and breathing air: data, pack models, gauges. |
| `rules-career.md` | Renown, ranks, medals, time, academy. |
| `rules-crew.md` | Crew ranks, morale/fatigue, compartments, crew rosters. |
| `rules-boats.md` | Boat types, prices, torpedoes, towers, guns, equipment upgrades. |
| `boat-handling.md` | Handling data per submarine type (rudder, planes, wash, tanks, museum dive time) and what OpenSH derives from it. |
| `rules-flotillas.md` | Flotillas, bases, start boats, patrol grids, torpedo supply. |
| `naval-grid.md` | Where the naval grid squares lie (measured from the printed and in-game maps), numbering, pool squares at sea. |
| `rules-damage-zones.md` | Damage zone table. |
| `damage-page.md` | Damage page cfgs, art states, layout items, strings, boat equipment table. |
| `rules-commands.md` | Command table and default key bindings. |
| `rules-misc.md` | Voice messages, ace scoreboard, localisation, mod tuning file, environment. |

## Mod-pack behaviour (from the audited mod-pack documentation, ADR 0020)
| File | Topic |
|------|-------|
| `oae-behaviour.md` | OAE: behaviour differences from stock, which data carries each, what OpenSH does (profile keys, follow-ups). |
| `gwx-behaviour.md` | GWX: the same; our data is the KC edition, with the older GWX 3 manual bundled. |
