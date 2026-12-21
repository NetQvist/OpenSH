# Officers' orders

The officers' portraits in the HUD's bottom bar open their menus: a click on the portrait
shows his category row, a category (`&>Row`) opens its order row, an order (`&Name`) is
given (`opensh-ui` binds them from the layout, `hud/` docs). Every set's layout
(`data/Menu/menu_1024_768.ini`) defines its own rows; OpenSH maps each order entry by its
layout name (`opensh_hud::game_hud::ops`: `officer_order`, `menu_op`) to a player action, a
simulation command or a game operation. The data's keyboard commands of the same orders
(no key in any set unless named; the remapping page binds them) go the same way
(`keymap::op`, `KeyOp::Officer`). Test: `real_officers_every_menu_order_works` checks that
every order entry of the three sets does something. A probe on the HUD side,
`real_officer_orders_not_carried_out` (`opensh-hud`, ignored, needs the data, run on every
configured set): opens each officer's menu, clicks every order button and every button of the
rows they open, and lists any order that comes out as "not available" together with the
stations column's non-station buttons (UZO Up / Down, Lower Attack / Obs Periscope, the packs'
fitting buttons), so an order that does nothing shows up by name. Measured: stock 33 orders,
OAE 43 and 10 column buttons, GWX 37; none not carried out in any set.

## What the menus give

| Officer | Orders (layout names) | What happens |
|---|---|---|
| Chief engineer | propulsion (Standard, Recharge, snorkel up / down, silent running), maneuvers (knuckles, Leave decoys), emergency (Crash dive, Blow balast), reports (fuel, CO2, air), periscope depth; OAE's Heading to view, Surface, captain's bunk view; GWX's "CE NEW Maneuvers" (Rudder left / right / amidship, maintain depth, dive, surface, snorkel depth, periscope depth) and "use periscope" (each scope up / down) | the keyed commands of the same orders (`GameOp::Command`: `deploy_decoys`, `heading_to_view`, `rudder_hard_to_port`, `order_maintain_depth`, `dive`, `snorkel_depth`, `captains_bed_view`, `rise_whole_periscope`, ...). GWX's rudder entries are the hard rudder of the stock keys (*our reading*), its periscope entries move the scope all the way |
| Navigator | Plot course, Pattern 1–3, reports (the stock entry "Time to turn" is the maximum range at the current speed, its tooltip 2847; Time / Range to course end; Depth under keel; Weather), Return to course | "Plot course" opens the navigation map with the course tool in hand ("Plotting course!", 4700). A pattern goes on from the plotted course's end and is followed ("Plotting search pattern!", "Search pattern plotted, sir!", 4703 / 4704; below). The reports: "Maximum range at current speed is N km!" (4716; the fuel's range at the present speed from the supplies; else 4717), "Time to end is N hours!" (4718: the remaining course over the present speed; at under about half a knot 4719), "Range to end is N km!" (4720); without a course "No course plotted, sir!" (4713) |
| Weapons officer | target nearest ship / merchant / warship / recommended, Identify target, Solution to target, Fire torpedo, Solution on map, Weapons management; the packs' Open / Close tube | the target orders below; Solution on map opens the attack map (the TDC's solution drawn there); Open / Close tube are `Q` / `W` (the salvo's doors) |
| Sound man | reports and hydrophone orders (`game/controls.md`), "Estimate / Precise range to contact" | the range orders ping along the locked target's bearing (`Command::SonarPing`) and answer at once from the contact's range: "Range to target is N!" (4915, 10 m steps) or the range word (4916–4918, the data's `Contacts.cfg` ranges); without a lock on a contact "No target selected!" (4914). *Ours*: the answer does not wait for the echo |
| Radio man | reports and requests (`game/hud.md`), radar One sweep / Continuous sweep / Turn off, gramophone Play / Stop / Prev / Next | the radar entries are the packs' radar keys' orders; the gramophone below |
| Watch officer | target choice, crew on deck (man the deck gun, the flak, both, Watch crew), deck gun and flak orders, Nearest visual contact, GWX's Weather | the target orders below; Watch crew mans the bridge (`CrewCommand::Station(Bridge)`); the gun orders below |

**The target orders** (`officer_targets`; both officers' menu entries and the data's
`WP_Target_*` / `WA_Target_*` commands). "Target nearest merchant / warship / ship" takes
the nearest enemy of that kind within 8000 m *(reference)* that the boat holds or has in
plain sight, wherever the view looks; neutrals, own ships and submarines never. "Target
recommended": the weapons officer takes, within `CrewAI.cfg`'s `Recomended Torpedo Range`,
the enemy that needs the smallest gyro angle from the tube chosen, reckoned with a 30-knot
torpedo *(reference)*; the watch officer, within `Recomended Deck Guns Range` and the deck
gun's traverse, the one lying closest to beam on *(reference)*. The weapons officer locks the
TDC on his target and with assisted targeting sends his estimate; the watch officer gives his
to the deck gun, whose fire orders stand as they are. Answers: 4506–4508, 1053; none found:
4530 for a recommendation, else 4914 (*ours*). The realism switch "no weapons officer
assistance" stops only "Solution to target" and "Identify target" *(reference)*.

**The gun crews' orders** (`guns_ui::officer_order`, `crew_order`; the data's `DGuns_*` /
`AAGuns_*` commands likewise): a `DGuns` entry is for the deck gun, an `AAGuns` entry for
the flak (fire at will and hold fire included; entries without the prefix go to both).
Short / medium / long range limit fire at will to the ranges (deck gun 1000 /
3000 / 8000 m, flak 500 / 1000 / 2000 m: `GunCommand::Engage`); the aim orders set where
the deck gun aims on a ship (hull, command deck, weapons, waterline: `GunCommand::Aim`);
the flak's "aim fighters / bombers", "closing targets", "any targets" and "engage all
aircrafts" set which aircraft it takes first (`GunCommand::AirTargets`; the last two
both any). The model is in `simulation/guns.md`. The gunners answer with the data's lines
(1056–1062 deck, 1065–1072 flak) and the watch officer's voice files
(`speech::Report::GunOrder`).

**Search patterns** (`map::reports`): the data's `Menu/Patterns/Patterns.cfg` names three
mission files; each has one unit with waypoints. The pattern is the waypoints' offsets from
the first one, which is where it starts. It goes on from the last point of the plotted course
(from the boat without one) and is followed. It is never turned, only mirrored east-west and
north-south to go on the way the course's last leg runs (without a course: the way the boat
heads; as drawn on any heading between north and east). In stock all three are search legs of
about 90 km; the packs' second and third are the Kiel Canal out and in
(their menus' names), so they are right for a boat at the canal's mouth heading into it.

**The gramophone** (`opensh_gamesound::gramophone`): the records are the audio files of
the sound table's `Music.Gramophone` folder (`data/Sound/Gramophone/`: stock and OAE one
record, GWX 29), in file-name order; Play plays the record on the turntable from its
start, Next / Prev the next or previous (round the list), Stop stops; a record that ends
is followed by the next. The table's `Music.GramophoneNoise` (the needle) loops under it.
It plays on the music bus (the music volume sets it), and the situation music is silent
while a record plays (*ours*). The log notes
each order ("Gramophone: play", *ours*: the data has no line). The order is not saved.

## When an order is refused

`opensh_hud::officer_gate` checks each officer's order before it is carried out, from the
menus and from the data's keyed commands alike (`KeyOp::officer_order`); the orders that
become simulation commands are checked again there (`opensh_sim::crew::posts`,
`simulation/crew.md`).

| Rule | What OpenSH does |
|---|---|
| Posts | Six posts, one per portrait (`crew::Post`): the CE, NO, WP and watch officer by the roster's officer `Index`; the radioman and the sound man the radio room's first and second man (the data's compartment 1, two places; *our reading*). A post is empty while nobody holds it or its man is dead; wounds and fatigue only change his performance. An empty post's portrait is dark and opens nothing. |
| Orders | Every officer's order is refused while his post is empty, with his post's line: 4970 helm (GWX "The required station is unmanned!"), 4971 charts, 4972 weapon officer, 4973 radioman, 4974 sound station, 4975 watch officer (`messages::post_refusal`, no speaker); nothing is done. Only the captain's own screens need nobody (plot course, solution on map, the pages, the bunk view, the periscopes). |
| Helm | Telegraph, speed, course, rudder and depth are the chief engineer's orders, from every control: the officers' rows (the CE's periscope depth, the packs' rudder, heading-to-view, dive, surface, maintain-depth and snorkel-depth entries), the HUD's dials and typed values, and the keys; with his post empty each is refused with 4970 (the simulation's `post_of`). The dials and keys are checked too (*our choice*: the stock layout gives speed orders only on the dials and keys). The navigator's plotted course is not steered meanwhile. |
| In the simulation | Besides the helm: the CE's crash dive, blow ballast, snorkel, silent running, propulsion mode and decoys; the sound man's ping; the radioman's radar, warning receiver and reports; the watch officer's gun orders; the navigator's echo sounding (`CrewRefusal::PostEmpty`). |
| Missing equipment | The rows show in full whatever is fitted; an order for what the boat lacks is refused with the data's line and nothing happens: decoys "Decoys not available!" (4414), snorkel "Snorkel not available!" (4417), deck gun "No deck gun available!" (4522, `CrewRefusal::NoDeckGun`), flak "No flak gun available!" (4523, `NoFlakGun`), active sonar "Sonar is off!" (4909, `SonarOff`, the sound man's voice line); a radar order without a radar does nothing and says nothing. An order to both guns goes to the one fitted. Every set's text table has these lines. |
| Recharge | Only surfaced or snorkelling: else "We have to surface, sir!" (4408, the chief's voice line; `CrewRefusal::RechargeSubmerged`). |
| Snorkel | Only with a snorkel fitted (the fit, by the data's dates per set: `SimState::fit`, the year's default fit when no career set one) and raised with the keel at most 1 m below the class's `SnorkelDepth`; else "Snorkel not available!" (4417). Lowering always works. |
| Decoys | Only with the launcher fitted: "Decoys not available!" (4414; `DecoyRefusal`). |
| Silent running | Rigging rings a faster telegraph down to Ahead Slow (Slow Astern astern, *ours*), a faster telegraph order is taken as Ahead Slow, a speed order is answered at most at Ahead Slow (a crash dive excepted, *ours*); reloads stop (`weapons::reload_rates` 0) as do repairs and the pumps (`simulation/damage.md`). |
| Navigator | Course reports and return to course without a plotted course: "No course plotted, sir!" (4713). "Depth under keel" sounds with the echo sounder (`Command::EchoSounding`): no enemy hears it; only the extra `ping_betrayal` makes it betray the boat to hydrophones within 1.5 × the boat's sonar range (the AI sonar's without one; *guess*; `simulation/sensors-periscopes-acoustic.md`, Echo sounding). |
| Weapons officer | The realism switch "No Weapon Officer assistance" (2326) refuses identify, solution and his targets with the switch's line. |
| Sound man | His hydrophone hears only with the keel in the set's sensor heights (the data: submerged). |
| Radioman | Reports and requests (contact, patrol, weather report, nearest contact, new grid, abandon) only at radio depth: surfaced or the keel at most 1 m below the deeper of periscope and snorkel depth (`Depths::radio_depth`; the career's requests too); else "Could not send report!" (4812). The gramophone always works. |
| Watch officer | Deck work (targets, crew on deck, the gun rows) only surfaced: else 715 (*ours*: the crew page's line); fire at will with no rounds left at the gun: "No more ammunition!" (654); fire at will at a flak with men but too few to work it: "Not enough crew for managing this flak, sir!" (661, `CrewRefusal::FlakCrewShort`; the flak empty: 655). |

**The "or" slots.** Each layout puts a second, transparent button on five category slots
(CE Maneuvers / Dive modes 2802; RA Radar / Request 2901; RA Gramophone / Radio 2903; WO
Crew on deck / Torpedo attack 2931; WO Nearest visual contact / Reports 2936) and on the
radioman's patrol report (Send weather report 2907). In none of the three sets does the
layout give the hidden twins an order row or an order, and no equipment or date in the data
names them: OpenSH shows the visible button of each slot only (the twins, fully
transparent in the data, stay hidden). The chief engineer's "Maneuvers" shows surfaced and
submerged alike; "Dive modes" never shows (same position, transparent, no order
panel). The three transparent
buttons labelled "None" (2800) on the helmsman's row are never drawn or bound. The
rows are full whatever the boat has; missing equipment is refused when ordered (above).

## The TDC and torpedo setters

The data's `Set_TDC_*`, `Set_torpedo_*`, `Set_salvo_mode`, `Set_spread_angle` and
`Select_*_tube_index` are the dial commands, which carry a value; as keys
(no set binds them) they do one step (*ours*, `keymap::orders`): torpedo depth +1 m, the
next speed setting, the pistol switched, straight run and leg +100 m, second gyro and
pattern angle +5°, spread +1° (the TDC page's buttons); salvo on / off; the next salvo
preset (`Select_salvo_tube_index`); the next tube (`Select_single_tube_index`,
`Select_torpedo_tube`, as `Y`); `Set_TDC_target_range`, `_angle_on_bow`, `_target_speed`
send the notepad's value to the TDC, `Set_TDC_bearing` the view's bearing (the optic
input off, as a hand-set bearing).

## Commands without a menu entry

The data's keyboard file names more officers' commands than the menus give; no set binds
a key to them (the remapping page does). OpenSH's functions (`keymap::op`, `KeyOp`;
test `real_officer_reports_commands_and_reports`, every set):

| Command | What happens |
|---|---|
| `WP_Report_tubes_status` | the weapons officer, each tube in order: "Tube N ready / loading / empty, sir!" (strings 659, 649, 648; his numbered voice lines, the unnumbered `Tube_*_sir` past tube 6); a reload under way, stopped or not, is loading (`opensh_gamesound::events::status_reports`) |
| `WP_Report_damage` | the weapons officer's equipment (the periscopes, tubes, guns, external storage: the items whose voice lines are his), one line per group of the data's lines (the bow tubes' slots are one) at its worst state: "<item> damaged / destroyed, sir!" (`Report::Equipment`); nothing damaged: "No damage to repair" (string 41, no voice line) |
| `WA_Report_damage` | the watch officer's report of the whole boat: the hull (below 99 %), each compartment damaged (1 % and up) or destroyed, the worst flooding, every damaged group of equipment, each line in its own officer's voice; nothing: "No damage to repair" |
| `WP_Compute_solution` | "Computing solution for forward / aft tubes!" by the selected tube (4501 / 4503), then with a target (the TDC's lock, else the contact in the view) whose card is filled, the lock and the data to the TDC as "Solution to target" gives them and "Solution ready, sir!" (4504); else "Cannot compute solution for forward / aft tubes!" (4511 / 4512). Refused at the realism setting without the officer's help. The single aft tube's line (4502, `Computing_solution_for_aft_tube`) is not used: both packs' message files give that voice file to their "detected" and "spotted" messages |
| `Activate_deckgun`, `Activate_flakgun`, `Activate_A01gun`, `Activate_A02gun` | the gun manned and its station taken (the flak commands their seat, as `F` / `T` / `G`); not while dived (as the stations); a gun the boat lacks: "We have no such gun, sir!" |
| `Deactivate_gun` | the crew of the gun shown goes below (at no gun station: every manned gun's); none manned: "Flak Gun not active, sir!" (655) or, at the deck gun, "Not enough crew on Forward Deck room, sir!" (647) |
| `Gun_manual_mode` | the gun shown from the crew's fire at will to holding fire for the player's Space, and back (*ours*: OpenSH's gunners always lay the gun; the data names the modes in "%s not auto / not manual, sir!", 656 / 657) |
| `WA_Engage_target` | both guns on the locked contact (else the one in view), fire at will (*ours*) |
| `Watch_crew` | his menu's "Watch crew": the bridge manned |
| `Estimate_range_to_contact`, `Precise_range_to_contact` | the sound man's range orders (his "Sonar" menu, above) |
| `Activate_hydrophone`, `Deactivate_hydrophone`, `Toggle_hydrophone` | the sound station manned, left, or either (`H`'s station; *our reading*: the player at the hydrophone listens, the set is always on) |
| `Toggle_open_close_torpedo_tube` | the selected tube's outer door opened or closed |

All the lines come at once (*ours*), logged and
said even when the same line was said just now (`EventLog::report_asked`).
