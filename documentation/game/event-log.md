# Game: event log

### Event log

Lines read `HH:MM ROLE: text` (game clock; the last four are shown, the newest orange, older
white; `src/crates/opensh/src/{events,speech,messages}.rs`; `events/reports.rs` turns
simulation events into reports, `events/observe.rs` watches the boat's state). Every line is a `speech::Report`:
its text (data string or fallback) and its voice line come from the same report. Roles: CE
chief engineer, WO watch officer, WE weapons officer, SO sonar man. Sensor and damage reports (string ids of
`Menu/en_menu.txt`): SO sound contact with type, speed word, aspect word, bearing and
range class (815, 821/822, 4240+, 840–842; the aspect by where the contact points: "Closing!"
when the boat lies within 60° of its bow, "Moving away!" within 60° of its stern, else
"Constant distance!", a stopped contact included; `opensh_sim::sensors::acoustic::aspect_of`), "Enemy is pinging us" (598), "Depth charges in
the water" (603), sonar echo (fallback text); CE flooding in a compartment (635 with the
compartment names 636+ of the hull compartment's location, for a leak and for a
compartment's flooding rising, `FloodingChanged`; the same line is said once), compartment
damaged (633, `CompartmentDamaged`: its structure's first damage since it was whole) and
repaired (707, `CompartmentRepaired`), both with the location's name 636+, and destroyed
(634), system damaged/destroyed (633/634 with the system names), each piece of
equipment damaged/destroyed (633/634 with its name 451+slot, `EquipmentDamaged`) and
back in service (`EquipmentRepaired`: "repaired" 707, "ready" 708 or "intact" 709 by the
word of the item's voice line in the data, *our reading*: engines, tubes, guns and
periscopes ready; pumps, fuel tanks, compressor, batteries, planes, rudders and snorkel
intact; radio, radar, hydrophones and items without a voice line repaired; said by the
officer whose voice line it is: periscopes,
tubes and guns the weapons officer, radio and radar the radio man, hydrophone the sound man,
the rest the chief), "We cannot stop the flooding!!!" (4518, `FloodingUncontrolled`; the
weapons officer, whose line it is in the data), "We're taking damage" at crush depth (604), each room's flooding level
rising once per level (under a third full, from a third, from 60 %; `observe::flooding_line`, from 2 % full as before; the damage page's own levels unchanged) (592–594), a warning at 90 % of crush depth (514), "We are diving too deep" below
crush depth (515), CE the diesel overload warning when Flank is ordered with the diesels running under the packs' rule (4893, `Report::OverloadWarning`, text only, after the telegraph echo; stock has no such line, then nothing is shown), the battery, the fuel and the airs down to 50/25/10 %, gone, and recharged (4418–4425, 4429–4431; `simulation/supplies.md`, "Engineer's reports"),
rig/secure for silent running (1003/1004), crew refusals (the refusal strings); WE tube
ready (659), "We've been spotted" when an enemy gains contact on the boat (596), "We're under
attack" when shells hit it (602), "Enemy ship is ramming us" on a collision with an enemy ship
(606), "Meediiiiiic!!!" then "Men down on the deck!" when a man of the crew is newly
wounded or killed (590/591, `game/sound.md` "Casualty calls"); SO "Enemy ship engaging us" when a warship fires at the boat (599). Reports: WO sightings of ships, submarines and aircraft
("Ship spotted, sir! Bearing 045! Medium range!", 810–812; the range class comes from the contact
range word of a first report is fixed: short below 1000 m, medium below 3000 m, else long, at
any distance; `Contacts.cfg [ContactRange]` serves only
the sound man's reports on request), radar contacts of
ships and aircraft (814; a radar-only submarine is not reported). **One report per new contact**:
a contact is reported only when no sense
of the boat (lookouts, radar, hydrophone) held it at the look before
(`EventLog::observe` notes what they hold, `EventLog::extend` compares), by the first sense
in the order lookouts, radar, hydrophone when several gain it at once; a ship first heard and
then seen gets the sound report only, and a held sound contact is not reported again when its
words change. The line is written at once, whether or not the officer is still speaking, with
no limit on how many follow each other (*reference*): a convoy of thirty ships gives thirty
lines, while waiting voice reports merge (`audio/crew-speech.md`). Dropped by every sense (their decay times, `Contacts.cfg`), the next detection
is a new contact. "Enemy aircraft
engaging us" (600), "Firing at will" / "Holding fire" for gun orders (1054+, with the
watch officer's voice lines), "Star shell, sir!" when an escort's star shell burns within
12 km and the boat can look (surfaced or at periscope depth; *our text and range*); WE
tube fired and "Torpedo in the water" (706), torpedo impact, dud, missed; for the boat's
own torpedoes "Torpedo detonated prematurely, sir!", "Detonation under the keel!" and
"Torpedo running in circles, sir!" (*our texts*: the data has none); SO "Splashes close by,
sir! Hedgehog!" for a hedgehog salvo within 3 km (*our text and range*); SO ship sinking. WO
for a periscope order the simulation cancels (`SimEventKind::PeriscopeStopped`; *our texts*,
no data string has one): "Cannot raise the attack periscope, we are too fast, sir! Slow to
7.5 knots or less." (the data set's periscope speed limit, named in knots; "Lowering the
... periscope" when a raised one comes down), "..., we are diving, sir!", "..., it is out
of action, sir!"; text only.
Mod-pack lines (the two files at the root of OAE's and GWX's speech folder; no data file
names them): SO "Incoming torpedo, sir!" when an aircraft drops a homing torpedo at the boat
(`IncomingTorpedo`; the packs only, `ReportRules::incoming_torpedo`, profile `[REPORTS]
IncomingTorpedo=1`; stock says its own drop line; a ship's torpedo gives no warning in any
set); WO "Smoke on the horizon, sir!"
(`SmokeOnHorizon`; the packs only, `ReportRules::smoke`, profile `[REPORTS]
SmokeInterval=12`) in place of a new contact's "Ship spotted"
(no range limit), when it is day (not while
the game's sun clock says night, `EventLog::set_night`), the boat is
surfaced, the weather at the boat is clear or light fog (fog level 0 or 1; without a weather,
a visibility of at least 10 km), the ship sails with enough enemy ships within 4 km (the
radius *ours*) to make a group of at least `Small Contact Min Size` ships (the data's
`Contacts.cfg`: stock 3, the packs 4), and the last
smoke report is 12 game hours back, and any group of at least `Small Contact Min Size` enemy warships or merchants in the contact plot counts (the new ship's or another, a radio-known one: the career's radio contact plot, each standing report's ship count, given to `EventLog::set_radio_groups` whenever the plot changes) (the packs fix the 12 hours); neither line has a data string, and stock has no voice file for the torpedo line
(text only there). After either substituted report the next report of any officer is
said as itself, voice included: nothing takes its place (test
`the_report_after_a_substituted_one_is_said_normally`). The smoke line's voice file:
`audio/crew-speech.md`, "Substituted reports".

**The packs' rule lines** (`Report::Pack`, `speech::PackLine`; the set's own string, said
only where the set has it, `Messages::has`, so stock shows none; text only, no set ships a
voice line for them; who says each: the watch officer the fog *reference*, the others *ours*): WO "Fog sighted" / "Fog disappears" (4818 /
4814) at the watch's fog warning (`SimEventKind::FogWarning { setting_in }`,
`simulation/attention.md` "Fog warning"); WE the sea holding the tube work (4827) when
`StoresView::reload_held_by_sea` turns on and "Reloading torpedoes" (4826) when it turns
off with tube work still under way (the first look and a hold that ends with nothing to do
say nothing; `EventLog::observe`); CE "Torpedo has hit us!" (4995) when an aircraft's homing
torpedo hits the boat (`SimEventKind::HomingTorpedoHit`, only with the pack option
`pack_air_homing_torpedoes` on); the escorts out of depth charges: the line whose id the
data set's out-of-charges rule names (`SimEventKind::EscortsOutOfCharges { message }`, no
officer's code; a message id 0, OAE's, says nothing), with time compression dropped to ×1
(`simulation/attention.md`). The chief's oxygen-limit line (4817, `Report::OxygenLimit`) is
said when the boat opens her oxygen bottles (`SimEventKind::BottlesOpened`), once per
opening (`simulation/supplies.md`). A crash dive refused for the deck work (the alarm line
4822) gives the wait as the started minutes plus one, `floor(s / 60) + 1` (125 s read "3";
*reference*; `speech::dive_wait_minutes`); a plain dive refused (4823) the minutes rounded
up; "We can dive now" (4824) when the deck is secured. The minimum key (Shift+N) logs the
set's own line, 4997 on and 4998 off, where the set has them, else OpenSH's own line with
the minimum and "on"/"off" (`Messages::minimum_compression`). Ranges the officers report in metres (the sound man's
sonar echo) are rounded by the data set's `ReportRules::range_steps` (profile `[REPORTS]
RangeSteps`; both packs 50 m to 500 m, 100 m to 2 km, 200 m to 4 km, 500 m to 9 km,
1000 m to 12 km, 2000 m beyond; stock to the metre; given to `EventLog::new` from `SetRules::reports`). The docking line
(WO, 4615) comes with the supply prompt (`campaign/living-world.md`, "Resupply"); the "follow
the escort" lines (4612-4614) stay unused: they answer the escort-to-base request, which no
set's layout gives a button. The escorts' and convoys' own decisions (an escort called in or giving up, a convoy's
emergency turn, scatter, stragglers) are nobody aboard's knowledge: debug log only; CE "Hull damaged, sir!" for the player's boat. Order echoes come from
the crew's acknowledgements (`SimEventKind::OrderAcknowledged`, after the crew's delay): CE
"Ahead full", "Set speed 8 knots!" (4426), "New course 045 degrees!" (4428), "Hard to port" /
"Rudder 15 degrees to starboard!" / "Rudder amidships" (1026–1028, 4400/4401), "Surface the
boat", "Periscope depth", "Snorkel depth" (1033), "New depth 25 meters!" (4427), "Crash
dive", "Rising/Lowering snorkel!" (4415/4416); only from the acknowledgements (the snapshot
shows an order at once, the crew answers seconds later: echoing both said the first order
twice). "Current depth 11 meters" when an ordered depth is reached, "Current depth 20 meters" each time the keel passes a multiple of 10 m on the way down or up, and the depth at once when a depth order is for where she already is (maintain depth). Identical lines are not repeated within 10 s (*ours*; 60 s for pinging,
engaging, under attack, spotted and the casualty calls; 30 s for star shells, hedgehogs and uncontrolled
flooding).

A ship of another unit lost: "Enemy Unit Destroyed" / "Friendly Unit Destroyed" / "Neutral
Unit Destroyed" (strings 4140–4142, Navigator "NA", no voice; `Report::UnitDestroyed`,
`events::allegiance`: a neutral side, a side other than the player's, else friendly): "NA: Enemy Unit
Destroyed" about 2 s after "WE: Torpedo Impact!" on a C2 broken in two, and no "Ship
sinking" or tonnage line. `Report::ShipSinking` (SO) stays in the speech table but is no
longer sent. The TDC card blanks when its target is lost (the lock is released): the card still shows the target at the impact and is blank with the message.

Window mode builds its log the same
way and calls `EventLog::observe` for every published snapshot.

### Where a line's text comes from

Code holds string ids only, never message text (`opensh_formats::lines::LineTable`, loaded
for a text language by `opensh_assets::language::load_lines`, used by
`opensh_player::messages::Messages`, `opensh_campaign::world::WorldTexts` and the shell's
menu lines). A line resolves in order:

1. **The set's own string** in the text language (`data/Menu/<lang>_menu.txt`, through the
   VFS; an id it lacks from `en_menu.txt`; `game/languages.md`), up to its first `;` and
   without trailing blanks: the sets' authors comment after a `;` (the hydrophone lines
   name their arguments there).
2. **OpenSH's own table** for what only OpenSH reports (no set has an id for it: mines, nets,
   survivors, star shells, the sonar echo, deck fittings, periscope rules, the intercept
   orders, ...): `src/crates/opensh-formats/strings/en_opensh.txt`, same `[STRINGS]` form,
   ids from 90000 (every set's table ends by 5020), built into the program, with our own
   German translation `de_opensh.txt` (same ids). A data set or a mod overrides any line by
   id with a `data/Menu/<lang>_opensh.txt` (`en_opensh.txt` for English). In German a line
   resolves by id from the layer's German file, our German table, the layer's English file,
   our English table: a missing German line is the English one. A set without German texts
   shows the English own lines. Code names the ids
   (`messages::own`, `world::text_ids::OWN_*`, `requests::text_ids::OWN_*`, and for UI text
   `opensh_player::text_ids`, `screens::own`).
3. **Nothing**: a line another set has but this one lacks (the packs' own lines in stock) is
   not shown and not said; the feature may still run. A line no table has is logged once per
   table (`warn`); debug builds and tests (`Messages::showing_ids`) show its bare id `#<id>`.

**UI text follows the same rule**: the text of pages, panels, HUD lines, maps, settings
rows, the mod options page, the career pages, debrief, recognition manual, crew and radar
pages, the TDC panel and notepad, and the F1 controls list. A set's line is used by its id
wherever one says it (map tool names, TDC labels, camera names, telegraph orders, "Previous" /
"Next", "Yes" / "No", the manual's data labels, map titles 3740 / 3741, which every set has);
otherwise the text is an own line. OpenSH's own options (graphics, controls, mod options)
are own lines. The F1 list is one own line per row, key and action split by a tab (a section
title has an empty key); the sets' help text has no ids. Where a pack-only line has an own
stand-in, the code takes the set's line if it has one (`Messages::has`), else the own one (the
new-grid request). The code names the UI ids in `opensh_player::text_ids`,
`opensh_ui::screens::own` (own lines of the menu screens; `Ui::menu_string` falls back to the
own table) and `opensh_campaign::career::patrol_ids`.

What stays in code: notation, not words (unit symbols m, km, kn, s, min, %, °, ×; acronyms
TDC, AOB, UZO, FXAA, TAA, MSAA, AP / HE / AA / SS; the officers' role codes `WE:`, `RA:` in log
lines; check marks and arrows; number formats), names the data never shows (layout item
names, command and config keys, art keys), and developer text: the viewer and inspect tools,
the perf and weather debug overlays, headless and `--perf-log` output, tracing logs, panic
messages and test assertions.

Unit tests use small string tables in our own words or the bare ids. The real-data tests
`real_messages_every_report_resolves_or_is_silent_in_its_set` (every report) and
`real_ui_text_ids_resolve_in_each_set` (every id constant of the code's text id modules, and
every own line) check each set: a data id is missing only where another set has it.
