# Game: accessibility

OpenSH's own options that make the interface easier to see and use. Every default is the
data's look: at the defaults the HUD, the menus and the message log draw exactly as the
layout data places them. The options live in `[Interface]` of the settings file
(`settings.md`, "Interface") and on the Graphics page (`ui/screens/front-end.md`, its three
interface rows past the graphics rows). Apply takes them at once.

## Interface scale

| Setting | Values (default) | What it scales |
|---------|------------------|----------------|
| HUD scale (`HudScale`) | 75–200 %, steps of 5 (100) | the in-game HUD pages (`placement::HUD_PAGES`: the always-present HUD, the camera and console overlays), the event camera's window and its torpedo icons |
| Menu scale (`MenuScale`) | 75–100 %, steps of 5 (100) | the front end's pages (main menu, options, career pages, the pause menu over a running game) |

The ranges and the step are *ours* (`opensh_ui::settings::HUD_SCALE_RANGE`,
`MENU_SCALE_RANGE`, `SCALE_STEP`).

**HUD scale.** The HUD's page scale becomes the window-filling scale times the HUD scale
(`Viewport::ui_scale`). Each piece of the HUD keeps its anchor (screen edge, corner or the
centre, `ui/placement.md`) and its scaled distance to it, so below 100 % the pieces shrink
towards the edges and leave more of the view free, and above 100 % they grow out from them.
A piece grows only up to the size at which it, with every item it holds on the layout
canvas (pop-ups included), fills the window: a piece holding a tall panel such as the
officers' orders menu stops earlier than a small button group. A piece that would then
leave the window is moved back onto it. Hit tests use the same
placement as the draw, so a click lands on what is drawn. The station screens the HUD
shows as whole pages (the torpedo computer, the periscopes, the crew screens) keep the
window-filling scale.

**Menu scale.** A front-end page already fills the window along one axis at 100 %, so the
menu scale only shrinks it: below 100 % the page is drawn smaller and centred, with the
continuation of its backdrop's edges round it (`ui/placement.md`, "Placement on modern
screens"). A page never exceeds the window.

## Text size

| Setting | Values (default) | What it sizes |
|---------|------------------|---------------|
| Message text size (`LogTextSize`) | `Small` 85 %, `Normal` 100 %, `Large` 125 % (`Normal`) | the message log's text in the HUD |

The three steps are *ours* (`opensh_ui::settings::TextSize::percent`). The size multiplies
the layout font's glyphs in the log's text box (`UiState::set_text_scale`); the box itself
stays where the HUD scale puts it. Wrapping and paging follow the text engine's
measurement at that size: larger glyphs wrap sooner, fewer lines fit the box, and the
log's scroll buttons and slider page by the lines that fit (`Hud::set_log_text_scale`).

## Where it is applied

- The window gives the HUD its options when a game starts with it and again on every
  Apply (`GameHud::set_interface`; `GameHud::viewport` is the HUD's viewport with the HUD
  scale for its pages, the event camera's window and its icons).
- The front end draws its pages with the menu scale from the settings in effect
  (`menu::FrontEnd::draw`); scripted menu runs (`--menu-script`) draw and click the same
  way.
- Headless HUD stills keep the defaults.

## Tests

- `opensh-ui` `placement` unit tests: at HUD scale 150 % a piece sits at 1.5 times its
  distance from its anchor and a click there hits its button; at 100 % and 75 % every
  piece is where the page scale and its anchor put it; at 200 % a tall menu stops at the
  window's height and is moved onto it, a strip across the canvas stays at 100 %, a
  full-canvas dialog layer grows by its dialog, nothing leaves the screen; the menu scale
  shrinks a page about the centre and never lets it exceed the window.
- `opensh-ui` `settings` and `screens::graphics` unit tests: defaults, ranges, steps and
  the page's rows; `state` unit test of the text scale.
- `opensh` `config/tests.rs` `interface_options_round_trip_and_default_to_the_data_look`.
- Real data: `opensh-ui` `real_ui_hud_interface_scale` (the command room's HUD at 75 %
  and 200 % with no item that is on the screen at 100 % off it; the log's large text
  taller and fewer lines).
