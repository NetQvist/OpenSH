# 2D interface screens: naval academy and museum

`screens::academy`: `AcademyMenu` (`Page NavalAcademy`: the player's name, the five
course buttons, strings 1350–1354, and the certificate's five result lines, items
`0x0B000016`..`0x0B00001A` in course order, each the profile's best grade, strings
1411–1414, or "No exam yet", 1410) → `AcademyCourse` (`Page Academy`: course title,
Training/Exam radio pair, the course manual `NavalAcademyManual_<en|ge|fr>.log` in pages
with Prev/Next (below), "Results: %s" with the course's
grade, Start → `StartMission` with the course's `.mis` from
`data/NavalAcademy/<course>/<language>/<title>/` and `exam: Some(course)` when Exam is
checked; View Tutorial → `OpenVideo` with the real file of the course's `.wmv` (beside its mission; the shell opens it in the system's own player, nothing in quiet mode; no in-engine playback)). The rules (`AcademyRules`: levels, bonus, side
multipliers from `Basic.cfg`), grades, results and the per-profile certificates
(`AcademyRecords` in `Settings::academy`) live there too; the game scores the exam
(`game/front-end.md`, "Naval academy"); `academy::career_bonus` adds `AcademyBonus` to a new
career's renown when every course is passed.

OpenSH adds one check box to the course page (`academy::add_teaching_box`, item `0x190000F0`,
a copy of the Exam check box without its group, text or tooltip, on Exam's row 60 layout
pixels to its right and 280 wide, *ours*), labelled with OpenSH's own line 91756 ("Teaching
overlays"): OpenSH's teaching overlays (`game/teaching.md`). It shows `[Academy] Teaching` and
a click sets it and saves the settings at once (`SettingsChanged`); a course started with it on
gets the course's lesson.

The manual (`academy::manual_pages`, shown in the page's `ManualText` item, canvas 769 x 244,
font 1): each `[Log Entry n]`'s `EntryText` is one paragraph, `|` a line break inside it; a short entry without a full stop is a heading and starts a page, the
page holds the heading and up to two paragraphs, a blank line between
them. The pages are cut to the box: the text is wrapped in the item's font and a page takes
paragraphs only while the lines fit the item's height (13 lines; the longest navigation page
would need 16); a paragraph too long for a page alone is cut at its own `|` breaks, then at
a word gap, and the rest goes on the next page under the same heading. The panel's height
and font come from the layout (`academy::manual_box`), so a mod's layout repaginates. A
course whose manual has no entries (OAE's Naval Artillery file is 17 bytes) shows an empty
panel, both page buttons hidden. Real-data test `real_ui_modes_academy_manuals_fit` (every
set, English, German, French: no page overflows).

`screens::museum` (`Page Museum`): `MuseumCatalog::load` joins
the roster's class files of `Sea`, `Submarine` and `Air` per country with the unit folders
that have a model and the `<root>/<Language>Names.cfg` display names; five columns:
Nationality (`ListNat`, the roster's folder names in their listing order, case-insensitive:
"RedCross", "Romania", "RSI"), Category (`ListCategory`: Warships,
Merchants, U-Boats, Aircraft, strings 1437/1436/1435/1438, in that order), Class
(`ListClass`: warships from battleships down, the auxiliary cruiser after the light
cruisers; then by name; `museum::type_rank`), Versions (Year) (`ListVersions`, 1939–1945 inside
the class's dates) and Info (`InfoScroll`, the unit's museum log in the text language,
else English). Choosing a row resets the columns to its right. The screen publishes the
chosen model, equipment date and category (`FrontEndData::museum_view`); the game draws it under the
page in the `Capture mouse` area (`museum::view_item()`; `museum::cut_hole` opens the
page's opaque backdrop there and drops that item's translucent quad). Opens on the first
row of each column (stock: American, Warships, Bogue Escort Carrier; the mods: Albania).
Classes are grouped by roster folder and listed when their unit folder has a museum log
(the props without one are not: stock's icebergs; the mods' logged `Environmental` dock,
tug, barrier and buoys are); `Sea` types below 100 are warships, 100 and up merchants.
