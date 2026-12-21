# Game: teaching overlays

OpenSH's own teaching aids, off by default: a lesson panel that walks the player through an
academy course step by step, a "what is this" line under the station controls' tooltips, and a
guided first patrol in a new career. They are presentation only: the lesson reads what the
game shows and never gives an order, so a mission's data, its scoring and the simulation are
the same with them on or off (real-data test `real_hud_teaching_leaves_the_course_unchanged`).

## Setting

`[Academy] Teaching=1` in the settings file (`game/settings.md`), set by the check box OpenSH
adds to the academy's course page (`ui/screens/academy-museum.md`). The lesson a game offers is
fixed when it starts; turning the setting off while playing hides the panel and the "what is
this" lines at once, turning it on shows "what is this" (a lesson only starts with a game).

## Lessons

`opensh_hud::teach` (`lessons.rs`, `steps.rs`, `panel.rs`); the game side is
`window/hud_layer.rs` (`TeachLayer`, `Game::teach_frame`).

A lesson is an ordered list of steps; each step has a text (OpenSH's own string table, ids
91750-91899, English and German), an optional highlight, the key-table commands whose keys it
names, and a completion condition. The last step of every lesson says the lesson is complete
and stays until the panel is closed.

| Lesson | Offered | Steps (completion) |
|--------|---------|--------------------|
| Navigation | the course, training or exam | open the navigation map (station shown); plot a course (a waypoint added); measure with the ruler (a ruler line, circle or protractor added); mark a position (a mark added); get under way (telegraph ahead) |
| Naval Artillery | the course | go to the deck gun; choose a target (a gun station has a target); fire (rounds went down, or a gun firing) |
| Flak Artillery | the course | go to the flak gun; fire |
| Torpedoes | the course | go to the attack periscope; raise it (ordered up); identify the target (a class chosen in the recognition manual); range with the stadimeter (the notepad's range changed); set the angle on the bow (the TDC's target course changed); speed from two marks (the TDC's target speed changed); fire (a new torpedo of the boat) |
| Convoy Attack | the course | find the convoy on the navigation map; plot an intercept course; dive to periscope depth (submerged); lock a target; fire; get away (silent running) |
| First patrol | a new career's first patrol only | leave port (telegraph ahead); set a course (a waypoint added); dive (submerged); surface |

The courses are the data's (`data/NavalAcademy/<course>`, menu order); a lesson's name is the
course button's menu string (*data*: strings 1350-1354), the first patrol's OpenSH's own line.
A launch offers a lesson only when the overlays are on: an academy course (training or exam)
its course's, a new career (no saved career behind the launch) the first patrol; a saved game,
a replay or any other mission none, so the first patrol is offered once and never again.

A condition on a value the player changes ("a waypoint added", "the TDC's speed changed", "a
torpedo fired") compares the frame with the frame the step began on; a condition on a state
("at the station", "submerged") holds as soon as the state does, so a step already done when
it comes up is passed at once. Torpedoes already running at the first frame are not counted.

What the lesson reads each frame (`teach::Observed`): from the snapshot the telegraph, surfaced
or not, silent running, the attack periscope's order, the TDC's target course, speed and lock,
the boat's torpedoes, and the gun stations' targets, rounds and firing; from the interface the
station shown, the plotted course's waypoints, the maps' marks and measuring drawings, the
notepad's identified class and range.

## Panel

A small panel at the top centre of the HUD, drawn into the HUD's draw list in the data's
tooltip font and text colour (*data*: the layout's `Tool tip` group, `Tip text`): "Lesson:
<name>", "Step n of m", the step's text (wrapped) and "Keys: ..." with the keys bound now to the
step's commands (*data*: the key table, `game/controls.md`, with the player's `keys.ini`; "no key
bound" for a command without one). An `X` at the title line's right end closes it; the rest of
the panel takes no input (clicks and the pointer pass through to the HUD). Only the station HUD
draws it (not the interim text HUD, `--overlay-hud`), and not behind the boat-lost page.

The step's highlight is an amber frame round what it points at, found by the data's own names
in the HUD's last draw: a stations-column button (the layout's `Group shortcuts`, the button's
name as `Station::from_button` reads it), a map page's tool button (`MapTool::from_button`, name
and tooltip), or an item by its layout name (the periscope page's `Get angle`, the stadimeter);
nothing is drawn while it is not on screen.

| Value | Source |
|-------|--------|
| Panel width 380, margin 6, top 48 (layout pixels, times the HUD's scale) | *ours* |
| Panel background `8 12 18 200` | *ours* |
| Highlight frame amber `255 200 40`, 2 layout pixels | *ours* |
| Font and text colour | *data*: `Tool tip` group |

## What is this

With the overlays on, a stations-column button or a map page's tool button under the pointer
shows a one-line OpenSH description as a second tooltip right under the data's own (the same
`Tool tip` box and text, `opensh_ui::tooltip`, one box height lower, with the data tooltip's
wait and fade). The lines are OpenSH's own (ids 91760-91775 by the station's place in
`Station::ALL`, 91780-91793 by the tool's place in `teach::lessons::MAP_TOOLS`); other controls
show none.

## Tests

Unit (`opensh-hud`, `teach::tests`): the steps advance on synthetic frames (the torpedo course
step by step, the convoy course's torpedo count, the first patrol); change conditions hold only
after a change; the snapshot's part of the frame; every lesson and "what is this" line exists in
OpenSH's English and German tables inside 91750-91899, every key command is one the key table
implements; the panel's text. `opensh::config` tests the setting's round trip.
Real data (`real_hud_teaching_leaves_the_course_unchanged`, stock): the Torpedoes course as an
exam, scripted, with and without the lesson watching: the same state hash and exam result.
