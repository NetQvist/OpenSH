# Mission editor: data types, working modes and files

| | |
|-|-|
| **Status** | Confirmed (stock manual, text and screenshots); in-game behaviour still to be observed |
| **Provenance** | Stock English mission-editor manual, PDF pages 1–7 and 15 (text) plus the main-window screenshot on page 4, read 2026-12-11; second pass with every page image viewed. Paraphrased, not copied. |

The manual is short: 16 PDF pages, of which page 1 is the title and pages 2–3 the table of
contents. Body pages carry printed numbers equal to the PDF page numbers (printed "4" is
PDF page 4), so the page references in all mission-editor notes are both at once. It
describes the editor shipped with the original game, presented as essentially the same tool
the developers used to build the game's content. It contains only four screenshots: the main
window (p. 4) and the Parameters, Objectives, Triggers and Events dialogs (pp. 8–11; the
Objectives dialog is on p. 9). See `../../formats/mis/sections.md` (the file sections) for a consolidated view of
every object kind.

## Two kinds of editable data

| Kind | What it is |
|------|------------|
| **Mission** | A single engagement of limited duration, ideally confined to a small map area — but the editor imposes no such limit. Missions run *on top of* the campaign engine: the game merges every single mission with the campaign data, so a mission need not fill the world with traffic; the campaign supplies it (the manual jokes this covers players who ignore their orders). |
| **Campaign layers** | The dynamic campaign simulates thousands of units world-wide at once. Its data is split into three layers (below). |

### Campaign layers

| Layer | Contents (per manual) | Stock file it replaces (relative to the install folder) |
|-------|-----------------------|---------------------------------------------------------|
| Random layer | All naval traffic, from convoys to local fishing boats (stored as random groups) | `data\Campaigns\Campaign\Campaign_RND.mis` |
| Scripted layer | Warship patrols, hunter-killer groups, military task forces, minefields | `data\Campaigns\Campaign\Campaign_SCR.mis` |
| Land unit layer | Naval bases, air bases, coastal defences | `data\Campaigns\Campaign\Campaign_LND.mis` |
| Map notes layer | Editing aid only; "not currently used in the game" (paraphrase) | none named |

The overview on p. 4 lists exactly three campaign layers (random, scripted, land); map notes
appear only as a working mode and a save command (p. 5, p. 7).

Inferences (not stated): the campaign is the union of the three layer files; the scripted
layer holds minefields, so ordnance belongs to it (consistent with the scripted mode saving
everything except random groups); nets are not assigned to a layer by the text.

## Working modes (name bar)

The window title ("name bar") shows the current working mode in square brackets after the
file name (screenshot: `<editor name>-Campaign_RND.mis [Normal Mission]`). The mode acts as a
filter on what is saved and decides which validation runs.

| Mode label | Validation | What is saved |
|------------|------------|---------------|
| [Normal mission] | Yes: human-controlled units required; triggers, objectives etc. checked | Everything in the "scene" (that is marked savable) |
| [Random data layer] | None | Only random groups |
| [Scripted data layer] | None | Everything *except* random groups |
| [Map notes layer] | None | Only map notes |
| [Land Units Layer] | None | Only land units |

Inconsistency: the p. 4 screenshot shows the random-layer campaign file open while the title
reports **Normal Mission**, although p. 6 says opening a file selects the matching mode. The
picture may have been taken after New + Merge, or the mode may follow something other than
the file name; the manual does not say. (File name read from a small screenshot; "RND" is
legible after enlargement but not crisp.)

Note on "scripted = everything except random groups": by that rule a scripted-layer save
would also include land units and map notes if they were loaded; the manual does not address
this. Hence the advice to merge other data as not savable (below).

## File menu

| Item | Behaviour |
|------|-----------|
| **New** | Asks for a starting date (and time), creates a new mission from it, switches to Normal mission mode. |
| **Open** (the TOC calls it "Open (Normal Mission, Random layer, etc)") | Loads *all* data in the file regardless of what kind of file was expected, and sets the matching working mode. |
| **Merge** | Loads another file's data on top of what is displayed. The editor asks whether all merged data should be flagged as "to be saved" or not. Recommended: when building a mission (or any narrow-scope file), merge the campaign data as **not savable** so campaign and mission data do not get mixed. Warning: merging can produce duplicated data. |
| **Save** | Saves the savable data permitted by the current mode, so some edited data may be left out. May validate first. |
| **Save (Normal Mission) as** | Validates, then writes all savable data into one complete mission file. |
| **Save Random Layer** | Writes a random layer; to take effect it must replace `Campaign_RND.mis`. |
| **Save Scripted Layer** | Writes a scripted layer; replaces `Campaign_SCR.mis`. |
| **Save Map Notes Layer** | Writes a map notes layer; no game file is named (not used by the game). |
| **Save Land Units Layer** | Writes a land units layer; replaces `Campaign_LND.mis`. |

Data model consequence: every loaded entity carries a **savable flag** (set per merge
operation, at least), separate from its kind; saving filters on both flag and mode.

The manual lists no Exit/Close item and no keyboard shortcuts for File items. The toolbar has
New, Open and Save buttons (see interface note).

## Folder layout stated by the manual

| Purpose | Location (relative to the install folder) |
|---------|-------------------------------------------|
| Single-player missions | `Data\SingleMissions\English\` |
| Multiplayer missions | `Data\MultiMissions\English\` |
| Campaign layers | `data\Campaigns\Campaign\Campaign_RND.mis`, `..._SCR.mis`, `..._LND.mis` |

- Each mission needs its **own folder** inside the missions location, with the **same name as
  the mission file**.
- Mission files and campaign layer files share the `.mis` extension; the format is evidently
  the same container for both (Open accepts either and picks the mode).
- The Mission type flag in Parameters (single/multi) does *not* move the file: the author must
  still save it into the matching folder.
- The `English` folder name suggests per-language mission folders; not stated.
- The manual names a default install path under Program Files (containing the publisher and
  game name; not reproduced). Writing there needs administrator rights; back up campaign
  files before overwriting them or the install may become unusable.
- Casing differs (`Data` vs `data`), implying case-insensitive path handling.

## Workflow summary (assembled from the whole manual)

1. File > New (enter start date/time), or Open an existing mission/layer.
2. For a mission: Merge the campaign layers as not savable to see the traffic the game will
   add, and use the time filter to show the relevant period.
3. Mission > Parameters: title, briefing, single/multi, start date/time, weather.
4. Drag units from the roster tabs onto the map; select, right-click for properties,
   right-click the map to add waypoints; group units; place ordnance (minefields, nets).
5. Mission > Objectives, Triggers, Events.
6. Use the simulation preview (and ETA display) to check timing.
7. Mission > Validate Mission, then Save (Normal Mission) as into the right folder, in a
   sub-folder named like the file.
