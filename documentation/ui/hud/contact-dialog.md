# HUD: contact dialog

## Contact dialog (`hud::spotting`)
The HUD page's modal group `Group automatic target spotting` (stock id 0x3F330000; a
full-screen `Bkgr capture` layer and the `Message box` with the title text `Message`, the
buttons `Engage`, `Maintain orders`, `Dive` and the check box `Always`; bound by name like the
rest of the HUD). Strings 2670–2672 (the answers), 2673–2677 (WARSHIP / MERCHANT / SUBMARINE
/ AIRCRAFT / GROUND UNIT SPOTTED!), 2678 (Set as default action); the string file's comment
fixes their order. `Hud::show_spotting(ui, kind)` opens it (the tick box clear),
`Hud::spotting()` tells what it is open for, `Hud::take_spotting_answers()` returns
`SpottingAnswer { kind, choice, set_default }`, `close_spotting` closes it unanswered. While
it is open `Hud::handle` swallows every input (keys included) and only its lines and tick
box react. Its look (stock: Engage at the top, then Maintain, Dive, the tick box): drawn as the data
defines it (same in the three sets): `Msg bkgr` fills the 450×300 box with the 50 % black
swatch `bkgr.tga` (crop `0,0,4,4`: a repeat); the title is a
scroll text with a transparent `Color` and white state colours (centred, wrapped); the
answer lines are buttons with `Color` alpha 0x32 over the same swatch (a faint darker bar)
and text in their state colours (grey `0xAAAAAA`, white under the pointer); the tick box
`nc/ch_squarecheck`. No frame and no dimming: the full-screen `Bkgr capture` has `Color`
alpha 0 in all three sets (it only catches clicks). Position: centred on the
screen in every set (`SpottingDialog::centring`). Stock's data has it exactly there; the packs'
layouts leave it at x 455 (OAE) and 538 (GWX), 234 from the top of 1920×1080, up and to the left
of the middle (centred there, *ours*). The game side is
`documentation/game/hud.md`, "Contact dialog". Its "Reset default action" lives in the in-game
options dialog (`screens::frontend::GameOptions`, the layout's `Page Ingame Options`, what
OPTIONS opens mid-mission); OpenSH adds an "Options" button there with
`UiTree::push_item` (an item the layout lacks, under an existing parent, read like the
file's; node indices stay valid) that opens the full settings with the mid-mission
exceptions greyed (`UiState::set_enabled`; `documentation/game/open-points.md`, open points of the
front end). Tests: `screens::frontend::tests`. Dialog tests: `hud::spotting::tests` (synthetic layout),
`real_ui_hud_spotting_dialog` (all three sets: panel over the box, opaque title and lines,
hover white, a click answers).
