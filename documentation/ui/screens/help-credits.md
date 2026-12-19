# 2D interface screens: credits and help pages

## Credits page

`screens::frontend::Credits`: the porthole scene (`background`, `Page Credits`), the data's
CREDITS title, and the page's animated scroll (`Scroll`, kind 1043, `0x1E000002` in every
set: font 5, centred, cream) filled with OpenSH's own credits (own line 90480, English and
German; `|` breaks lines). The scroll wraps its text to the box and rolls it up from below the
box through its top, then again, one font line height per 0.5 s
(`draw::ANIM_SCROLL_LINE_SECONDS`); lines fade in over one line height at
the box's bottom edge and out at its top (`draw::scroll_fade`); no user scrolling. The data's credits file is not
readable, so its text is not shown. Real-data test
`real_ui_help::real_ui_help_credits`, stills `tools/local/credits/<set>-<lang>-credits.png`.

## Help page

`hud::help` (in the HUD, over the game): the key table's `Help` (F1) opens the layout's
`Page help` over the HUD and closes it again; Escape and the page's `Close` close it. The page's
`Help list` shows one section of the data's help file (`data/Menu/<lang>_help.txt`,
`opensh_formats::help`, `Ui::help`): the section buttons' item ids end in the section number
(stock 4 buttons, the packs 8; each label is string 3950 + the number), the chosen button lit.
It opens on section 1. While open only its buttons take the pointer; keys still reach the game.
A layout without the page (or the text HUD) shows OpenSH's own controls list instead.

The key table's `Help` has contexts Game, Pause, Spectator, Console, Museum, Effects, Final, Edit,
Replay and ModalMsg (`Cfg/Commands_<lang>.cfg`, command 1, `game/controls.md`). In the game
(Game, Pause, Replay) the page is the HUD's, above; with the console open the key opens it over
the console (`window/command_keys.rs`); the contact dialog keeps its rule that no key
works. In the front end `ScreenStack::open_help` shows the same page over the top screen and its
message box (`HelpOverlay`: the page's own state, Close, Escape or the key again close it; every
other input goes to it): the museum, the final page (the mission summary) and the message
boxes of the menus are the data's contexts there, and it works on every other front-end screen
too (a screen that captures keys, the controls page, takes the key first). The keys come from
the table (`FrontEndData::help_keys`, `KeyMap::key_names("help")`, set when the front end opens
and after `keys.ini` changes), so a rebound Help key works. Spectator (multiplayer's
observer, whose page has no items) is not wired to the key; Effects and Edit belong to the
effects viewer and the mission editor, out of scope.

**Sections beyond the layout's buttons.** The packs' layouts have eight section buttons
(`0x22000001`..`0x22000008`, string 3950 + n), stock four; GWX's English help file has a ninth
section ("FLOTILLA NEWS III"; its German and French files have eight) for which the layout has
no button and the string table no label (3959). `hud::help::ensure_buttons` (run when the
interface loads and when the text language changes) adds a button for every section of the file
beyond the last: a copy of the last button, id continuing the numbering (`0x22000009`),
placed one step further along the column, the step being the one between the last two buttons
(the layout's own pattern: 35 canvas units in GWX), labelled with the section's own title
because no string exists (`HelpView::show`). A button whose section the file lacks (the
German file after switching language) is hidden. Real-data tests `real_ui_help_pages` (a
button per section), `real_ui_help_over_the_museum` (the key, every section, Close, Escape).

Help text markup (`draw::layout_text`, any text item): `` `C0xRRGGBBAA` `` colours the text
after it (as the layout's colours), `` `C0x0` `` back to the item's colour; a backtick that
starts no tag is dropped (GWX's German file lacks one). With a tab length set on the item
(`UiState::set_text_tab`: the help file's header number, 120 stock, 210 OAE, 250 GWX canvas
px) a run of TABs puts the pen at that column from the line's start (a fixed
column, not an advance; TABs in a row land on one column, as OAE's doubled and tripled ones;
text already past it is overdrawn by the next word drawn back at the column). Real-data test `real_ui_help::real_ui_help_pages`
(every set, English and German: sections, labels, clicks, Close), stills
`tools/local/credits/<set>-<lang>-help-<n>.png`.
