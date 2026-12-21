# 2D interface screens: runtime state and the front end

## Runtime state (`state`)
`UiState` holds everything the data does not: `set_visible`, `set_enabled`,
`set_selected` (check boxes, radio groups via `IdGroup`), `set_value` (bitmap-array frame),
`set_text` (replaces an item's string; use `format::format` for templates), `set_rows` /
`select_row` (lists and selectors), `set_slider` (0..1), `set_angle` (degrees clockwise,
`Display=5` items), `set_scroll`, `set_wrap` (a selector's value wraps at its ends),
`tick(dt)` (ticker, the held list arrow's repeat and the animations: `show` with a time,
`reveal_list`, `scramble`, `type_text`, `count_up`, ended at once by `finish_animations`;
`ui/pipeline.md`, "Animations"). Input:
`pointer_moved/pressed/released`, `wheel`, `text_input`, `key` (an edit box's Backspace,
Enter, Escape) and `nav_key` (every interface key, with the keyboard focus; `ui/pipeline.md`,
"Keyboard focus") with `DrawList::placed`; they return `UiEvent`s (`Clicked`, `Toggled`,
`Selected{item,row}`, `Scrolled`, `DialTurned{item,degrees}`,
`SliderChanged{item,fraction}`, `TextEdited`, `TextSubmitted`, `Activated{item,row}` (a
double click on a list row, Enter on a focused list or selector), `Stepped{item,forward}`
(Left/Right on a focused list)). A list's arrow steps when it is pressed and every 0.1 s
(*reference*, `state::ARROW_REPEAT_SECONDS`) of interface time while the pointer holds it
there (`tick` keeps the steps for `take_repeats`); two clicks on one row within 0.5 s
(*guess*, `state::ROW_DOUBLE_CLICK_SECONDS`, the HUD's double-click window) activate it. `state::modal_groups` lists a page's pop-up groups (hidden by
`hide_modal_groups`). Needles: `dials::load(vfs)` gives each dial's needle item and
`DialDef::angle(value)`. A turned item becomes one `DrawCmd::Rotated` (the crop mapped
onto the item's rectangle, cut like the unturned image, turned clockwise about
`draw::rotation_pivot`, the rectangle's centre: the layout has no other pivot, the art is
centred on its hub); both backends turn it while drawing, from the item's own texture: the
GPU per pixel (`opensh_render::UiCommand::Rotated`, `rendering/ui-backend.md`, "2D interface"), the
CPU raster with the same math, so they agree at every angle (`gpu_ui_matches_cpu_raster`).
No rotated copies exist and the angle is continuous (no steps). A GPU-only interface (the
game's HUD) uploads only the textures a frame draws (`GpuUi::upload_ids` with
`gpu::textures_of`), each once with its mips, and then frees the CPU pixels of the uploaded
file images (`release_pixels(|id| gpu.is_uploaded(id))`); `GpuUi::bytes` is what its GPU
copies hold.

## Screens and the front end (`screens`)
A small retained state machine. A `Screen` names its pages (back to front), fills its
state on `enter`, reacts to `UiEvent`s and returns a `Nav` (`Stay`, `Push`, `Pop`,
`Replace`, `Ask(Dialog)`); actions for the game go out through `ScreenCtx::emit`.
`ScreenStack` keeps the screens and one message box (`Page message`, Escape = last answer;
placed before it is drawn by `place_dialog` by a fixed rule,
: its group at (320, 300) of
the 1024 × 768 layout counted from the bottom (`DIALOG_POINT`; on a larger canvas the
1024 × 768 area at its middle, *ours*), whatever the layout's `Pos` (GWX's is the canvas
origin), every part keeping its layout offset from it (stock's paper x 300-596, lines
326-468 from the top); the shown answers placed afresh by their number, 64 × 32, their top
33 above the group's point (`DIALOG_BUTTON_TOP`), x from it 96 / 63, 129 / 31, 96, 161 /
−1, 64, 128, 193 (`DIALOG_BUTTON_X`), on the first buttons the layout places (the packs
place two); the title and the text follow the text layout of every box
(`ui/pipeline.md`, "Text": an overfull title shows its first line)), routes `Input` (`PointerMoved/Down/Up`, `Wheel`, `Text`,
`Key`, `Tick`), handles back buttons (`BackB`) and Escape, and draws. Keys go to the top
screen's `UiState::nav_key` (the focus, lists, selectors, Enter as a click), the held list
arrow's steps of a `Tick` to the screen as events, then `Screen::tick` to the top screen
when no message box or help page covers it (the mod options page shows the layers its
worker finished); a key a screen took as a chord
(`Screen::chord`, the controls page waiting for a key) does nothing more as a key. In the
message box the arrow keys move between the answers and Enter gives the focused one.
Activated rows take the screen's default action: a single mission starts
(`SingleMissions`), a patrol save loads (`LoadSaves`, the load question first when later
saves of its run go), a saved career loads (`LoadCareerPage`, as Load). A screen that drags
things gets each pointer event first (`Screen::pointer` with a `PointerEvent`: phase, the
point and every item drawn under it with its scale; `Some(nav)` takes it from the items):
`stack.handle(&mut ui, input) -> Vec<Action>`, `stack.draw(&mut ui, viewport) -> DrawList`.
Scripted input: `item_by_text`, `item_named`, `item_rect`, `click_item`, `click_at`,
`dialog_button`.

### Page fades and menu animations
When the top screen changes (`Push`, `Pop`, `Replace`, `Root`), the pages the new screen
does not share with the old one fade in over 0.2 s (*reference*, `PAGE_FADE_SECONDS`, at
rate 1 / time) while the old screen's own pages fade out under them over the same time;
pages both show stay as they are, and the pages left are drawn over them (a shared
`background` stays under both). The pages left are only drawn (never hit, no tooltips)
and dropped once clear. The first screen of a stack comes up at once (*ours*: nothing to
fade from). Each opened screen also reveals its lists' rows (the last 20 % of a 0.2 s timer)
and types in its titles (static texts named `Title`, 30 characters a second; *ours* which
items: `Page Uboat`'s `UBOAT`, the in-game options' titles). A selector whose value the
player changes (arrow, key, held arrow) shows the new value scrambled for 6 steps of 0.05 s.
The career office's calendar day counts up from 1 to the date over 1 s when the office opens
(not on return from its sub-screens). The message box and the help page appear at once.

No animation locks input: the controls take the pointer and keys during every fade, and a
press, the wheel or a key first ends all running animations (`finish_animations`: the left
pages gone, the new ones full, lists shown, texts whole) and is then handled as usual; a
pointer move leaves them running. A draw right after a navigation without a `Tick` shows the
fade's first frame (the page left, at full strength); scripted screenshots (`opensh` menu
scripts, the real-data flow stills) show the new page after a `Tick` of 0.2 s or more.

`screens::frontend` builds the flow on the layout's pages, finding items by string id
(the mods renumber items but keep strings): `MainMenu` (GO TO GAME only while a mission
runs, EXIT asks "Quit game?"), `SingleMissionMenu` (with OpenSH's REPLAY entry to `replays::ReplayList`, `Page Replay`,
and the pause menu's added Save Replay: `game/replays.md`, "In the menus") → `SingleMissions` (mission list from
`data/SingleMissions/<language>/*/*.mis` with title and briefing, boat list
`SubmarineList` = `missions::list_boats`: every `Basic.cfg` `[SUBMARINE_AMMOn]` in file
order, one row per `Year<y>`, labelled "`Name<k>` (`year`)" from its `[SUBMARINE<Type>]`
(stock 60 rows, OAE and GWX 59; the layout's `NumItems=60`); the mission's boat in the
mission year chosen (`missions::default_boat`: the version the player class ends with, its
year at or before the mission's, else its first) and scrolled to the window's last row; no
rows for a mission without a player boat; Start sends the row as `MissionLaunch::boat`
(`simulation/missions.md`, "The player's boat"), "Realism N%", Start) →
`Realism` (17 switches, presets applied at once, percentage, descriptions on hover,
Accept after "Are you sure?" (Yes keeps the switches and leaves); ticked labels
keep the normal colour, only the tick shows the check), `Options` (three language selectors listing the languages the set has, `game/languages.md`) → `Video` (check boxes, particle
slider) / `Sound` (music, four knobs -135..+135° = 0..1, shown in dB) / `Controls` / `Graphics` / `Mod options` / `Game rules`, `Credits`
(below), the multiplayer pages (below).

`screens::controls` (OpenSH's own page, *ours*: the stock options have no key
remapping, only the keyboard language): the options page gets a "Controls" button (a narrowed
copy of its "Video settings" button, under it); the page is the options page
(`Page settings`) with its selectors and buttons hidden, a copy of the saved careers list
(`ListCareer`, left-aligned, 12 rows) with one row per command OpenSH implements ("text:
keys", the data's `Str` text, else the command name), a status line (a copy of the page's
top-left text) and four copies of its buttons: Change key (then the next key pressed, with
Shift/Ctrl, becomes the command's only key and leaves any other command; Escape cancels),
Clear, Defaults (the data set's keys) and Apply changes (`Action::KeysChanged` with the
changed commands; the game rewrites `keys.ini` and reads the table again). The labels are
English (the data has no strings for them). The rows come from `FrontEndData::keys`
(`KeyRow`); the window sends every named key press as `Input::Chord` (`Screen::chord`).

`screens::graphics` (OpenSH's own page, *ours*: graphics settings of our own renderer):
"Graphics" beside "Controls" on the options page; the page is built the same way
(`controls::{add_list_page, enter_list_page}`: the list, status line and button copies)
with one row per setting ("label:  value", `graphics::Row`): window mode, resolution,
vertical sync, frame rate limit, render scale, upscaling, brightness (gamma), anti-aliasing,
texture filtering, shadows, sea reflections, bloom, motion blur, field of view, sharpening,
interface scaling, crisp text, surface detail, HDR output and paper white, the three
interface rows HUD scale, menu scale and message text size (`Row::HudScale`,
`Row::MenuScale`, `Row::LogTextSize`, `[Interface]`, kept in the page's own
`InterfaceOptions`; lines 91600–91608; `game/accessibility.md`), then OpenSH's own
game option "Record replays" (`Row::RecordReplays`, `[Replays] Record`, off by default; kept
in the page's own `ReplayOptions`, Next on, Previous off; its label and note are in the own
lines' option block 90460–90479, past the graphics rows' full block; the clouds and
"Lingering foam" rows, `[Video] LingeringFoam`, on by default, the "Bow waves" row,
`[Video] HullMaps`, 1–8 and 4 by default, and the "Flood water" row have theirs there too).
"Underwater visibility" follows sea reflections. It starts off and applies to the
submerged external orbit camera (`[Video] UnderwaterVisibility`, lines 90465 and 90475).
"Crew look at you" follows flood water (`Row::CrewLook`, `[Video] CrewLook`, on by default,
lines 90466 and 90476; Defaults turns it on again). "Distant rain" follows the clouds
(`Row::DistantRain`, `[Video] DistantRain`, on by default, lines 90467 and 90477).
The last three rows are OpenSH's autosave options (`Row::Autosave`, `Row::AutosaveHours`,
`Row::AutosaveSlots`, `[Saves]`, kept in the page's own `SaveOptions`; lines 91660–91666;
`game/saving.md`, "Autosaves").
"Previous" and "Next" step the selected row
within what the display and GPU offer (`DisplayCaps` in `FrontEndData::display`, filled by
the window: the monitor's resolutions, the MSAA counts, adaptive vsync, HDR output; the HDR
row is shown only where the surface offers it), stopping at the ends; Defaults (OpenSH's);
Apply changes emits `SettingsChanged` (keys: `game/settings.md`, "Graphics"); the status
line notes a row's meaning. English labels (the data has no strings).
`screens::mod_options` (OpenSH's own page, *ours*: the packs bring a launcher of their
own): "Mod options" right of "Graphics", shown only when the data set has optional mods
(`FrontEndData::mod_options`, `ModOptionsData`); built the same way, one row per option
(`[x]` on, `[  ]` off, `[-]` not installed) in the player's layer order, On / Off for the
selected row (turning one on turns the others of its exclusive group off,
`mod_options::toggle`), None, Apply changes (`SettingsChanged` with
`Settings::mod_options`), "< Previous" / "Next >" (move the row's layer), Conflicts and
Mod sets (views of the same list, "Mod list" back; the sets view adds Load set, Delete set,
Save set and a copy of the save page's name box); the status line shows the row's
description. Behaviour: `game/front-end.md`, "Mod options".
`screens::advanced_realism` (OpenSH's own page, *ours*): "Advanced realism" right of "Mod
options"'s place (the game rules page's button, relabelled), always shown; built the same
way: the profile, the escort doctrine, the "Data set options" heading and the pack options,
the "OpenSH extras" heading and the extras (`advanced_realism::Row`); a switch reads
"on/off (pack default: on/off)" ("(default: …)" for an extra); Previous / Next, Pack
defaults (every override cleared), Apply changes; the status line shows the row's note.
Labels and notes: OpenSH's own lines 91500–91589 and 90520–90599. Behaviour:
`game/front-end.md`, "Advanced realism". It reuses the model of `screens::fidelity` (the
game rules page, no longer opened from the options page): one row per rule
(`fidelity::Row`): the profile
(Faithful, OpenSH+), the escort doctrine (Faithful, Hard), then the switches of
`FrontEndData::fidelity` (`FidelityData`, filled by the game: every extra, the pack options
the data profile carries values for). A switch reads On or Off, "(set)" when the player's
choice differs from the profile's; Previous / Next step the row (a switch stepped back to
the profile's value drops the choice), Defaults, Apply changes (`SettingsChanged` with
`Settings::fidelity`); the status line shows the row's note. Labels and notes are OpenSH's
own lines 90520–90599. Behaviour: `game/settings.md`, "Game rules".
Items under a page with no rectangle of its own are placed on its canvas
(`UiTree::push_item`).

`Action`s: `StartMission(MissionLaunch{mission, boat: Option<BoatChoice>, realism})`,
`StartCareer(CareerLaunch)`, `ResumeGame`, `SettingsChanged(Settings)`, `Quit`,
`Entered(name)`, `EndPatrolAtPort`, `ContinueMission` (the end page's Continue, before
`ResumeGame`), `NotAvailable(name)`.

The game creates `FrontEndData { settings, realism, missions, boats, game_running }`
(`settings::RealismModel` from `opensh_sim::realism::RealismSettings` presets and
weights, `missions::list_single_missions(vfs, lang)`), then
`ScreenStack::new(&mut ui, data, Box::new(MainMenu))`, feeds window input and draws with
`GpuUi::set` each frame. Station and HUD pages use the same pieces without the stack:
`ui.draw(&pages, viewport, &state, &overrides)` with a `UiState` updated from game state
(`set_text`, `set_angle` from `dials`, `set_value`, `set_visible`) and the returned
`UiEvent`s mapped to orders.

**Pointer tooltips** (`opensh_ui::tooltip`). Every control (a picture array, button, check box,
slider, edit box, radio, list or scroll text) that has a `ToolTipText` and no `ToolTipBox` of
its own gets a tooltip beside the pointer, on every menu screen and on the in-game HUD alike
(the TDC and the other station pages included); a control with a `ToolTipBox` shows its text in
that box at once. A static picture gets one too when the layout gives it a
`ToolTipText` (`tooltip::has_pointer_tip`; OAE's weather-meter levels, `ui/hud/strip.md`); a static
picture without one never hides the tooltip of a control below it. A screen shows them unless it turns them off (`Screen::cursor_tooltips`
is true by default). The topmost control under
the pointer counts, so a picture that takes no clicks, such as a decoration in a personnel file,
shows its text too. Timing (`TIP_DELAY`, `TIP_FADE`, `TIP_END`; test `tooltip_waits_fades_and_ends`):
nothing for the first 0.5 s the pointer rests on the control, then the box fades in over 0.2 s,
stays while the pointer stays, fades out over the last 0.2 s and is gone 7.5 s after the pointer
came; moving to another control starts the wait again. The box stays where the pointer was when it
began to show (`PointerTip::show`; test `tooltip_stays_where_it_appeared`). Look (`Ui::cursor_tooltip`):
the layout's `Tool tip` group, its box as wide as the text plus 8, under the pointer, kept on
the screen, the whole group faded by the tooltip's opacity (`ui/pipeline.md`, "Pointer
tooltip"). No tooltip while a
dialog or the help page is up. Tests `only_controls_without_a_box_take_a_pointer_tooltip`,
`a_screen_control_shows_its_tooltip_after_the_wait`; on the HUD `real_ui_hud_tdc_buttons_show_pointer_tooltips`
(all three sets, ignored: needs the data).

Window demo: `cargo run --release -p opensh-ui --example frontend -- --data ../assets/stock`
(prints the actions). Real-data flow test, 15 screenshots per data set in
`tools/local/ui-flow/<set>-NN-<step>.png`:
`cargo test -p opensh-ui --release --test real_ui_flow -- --ignored --nocapture`
(stock 10, OAE 7, GWX 57 missions; Normal realism 29/32/36 %).

## Multiplayer pages

`screens::frontend::net` drives the data's `Net …` pages (name, join by address, the
host's settings, the session room, results and ranking, the battle chat, the final and status
pages) with plain models: `ui/multiplayer-pages.md`.
