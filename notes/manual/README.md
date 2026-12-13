# Notes from the stock manuals

Structured, paraphrased notes from the stock install's English documentation (game manual,
mission-editor manual, quick-reference card, printed campaign map), read 2026-12-11. Not verbatim copies: the
manuals are copyrighted. Source of facts: what the manuals *state*; actual in-game behaviour
must still be confirmed by black-box observation. The German manuals were not used (same
content assumed, not checked).

Page numbers in the game-manual notes are the manual's **printed** page numbers, not PDF
sheet numbers.

## Game manual
| File | Covers | Read when… |
|------|--------|------------|
| `controls.md` | Default key bindings and labelled screen layout (quick-reference card). | you need a default key or the labelled screen layout. |
| `game-modes-and-menus.md` | Main menu modes: naval academy, single missions, multiplayer, museum, difficulty. | you build a main-menu mode or the difficulty settings. |
| `career.md` | Career flow, renown, start years, flotilla/boat assignment, base menus, saves. | you work on the career flow, renown, flotillas or base menus. |
| `player-interface.md` | HUD: quick controls, time compression, message log, stations, officers, external camera. | you build the HUD, time compression, message log or officer panels. |
| `attack-stations.md` | Periscopes, UZO, notepad, recognition manual, chronometer, TDC dials. | you build the periscope, UZO, notepad, recognition manual or TDC. |
| `torpedo-attacks.md` | Attack procedure, range/AOB/speed estimation, gyro limits, spreads. | you implement the attack procedure or estimation aids. |
| `torpedoes.md` | Torpedo types, speeds/ranges, pistol faults, pattern-running and homing rules. | you need torpedo types, settings, faults or pattern/homing rules. |
| `crew-and-damage.md` | Ranks, qualifications, compartments, efficiency, assignment, damage and repair. | you work on crew qualifications, compartments, damage or repair. |
| `deck-and-flak-guns.md` | Deck and flak gun stations and data. | you work on the deck or flak gun stations. |
| `sensors-and-radio.md` | Navigation map tools, radar, hydrophone/sonar, radio, captain's log. | you work on the map tools, radar, hydrophone, radio or log. |
| `officer-orders.md` | Order menus for every officer, with numeric limits. | you implement an officer's order menu or its limits. |
| `uboat-types.md` | Stats for the 11 boat types. | you need the manual's stats for a boat version. |
| `enemy-threats.md` | Escorts, aircraft, enemy sensors, depth charges and evasion. | you work on escorts, aircraft, enemy sensors or evasion. |

## Campaign map
| File | Covers | Read when… |
|------|--------|------------|
| `campaign-map.md` | Grid-square system, convoy codes and years, Axis bases and years, routes, air cover. | you work on the grid, convoy routes, bases or air cover. |

## Mission-editor manual (`mission-editor/README.md`)
| File | Covers | Read when… |
|------|--------|------------|
| `mission-editor/overview.md` | Missions vs campaign layers, working modes, file menu, folder/file layout. | you need the editor's data model or file layout. |
| `mission-editor/mission-parameters.md` | Mission parameters (date, weather), objectives. | you implement mission date, weather or objectives. |
| `mission-editor/triggers-events.md` | Trigger types and event fields. | you implement triggers or events. |
| `mission-editor/interface.md` | Editor menus, toolbar, preview, explorer tree, map and coordinate system. | you need the editor's map and coordinate system. |
| `mission-editor/units-ordnance.md` | Unit properties, waypoints, minefields, anti-submarine nets. | you implement unit properties, waypoints, minefields or nets. |

## Known inconsistencies in the manuals
Recorded in the individual files: one unlabelled boat stats block (assigned to VIIC/42 by
layout), an IXC/40 operational depth that differs from its sister types, a torpedo speed
given as both 44 and 45 kt, the recognition-manual key given as both N and M, the
stations-panel position (upper right vs. upper left), and some order-menu entries that are
in the PDF text layer but blank on the rendered page.
