# 2D interface: in-game HUD and stations (`hud`)

`hud::Hud` binds the HUD page (`Page layout`) and the station pages to a renderer-neutral
`HudModel` and turns clicks and drags into `HudCommand`s. It does not depend on the game
or the simulation; the game converts in both directions.

Code layout (`opensh-ui/src/hud/`): `mod.rs` holds `Hud`, its construction, `update`,
`draw` and the accessors; the rest of its `impl` is split by concern: `layout.rs` (the HUD
page: binding per section and the strip's items each frame), `dials.rs` (`DialKind`, the
needles, dial drags and the wheel), `input.rs` (`handle`, hover and tooltips, clicks),
`drag.rs` (chart sheets and torpedoes), `crew_page.rs` (the crew page's men and titles),
`log.rs` (message log and captain's log) and `modal.rs` (contact dialog, burial question).
The 2D pages are in `pages/` (`mod.rs`: captain's log, radio, recognition manual;
`crew.rs` with its binding in `crew/bind.rs`: the crew and damage screen). Items are
found by name only through `hud::find` (also for the screens). The pointer tooltip of every
control without a tooltip box (`opensh-ui/src/tooltip.rs`, `Hud::pointer_tooltip`) is shared with
the front end's screens (`ui/screens/front-end.md`, "Pointer tooltips").

Per frame:
```rust
let mut hud = Hud::new(&ui);                    // once, after Ui::load
hud.update(&ui, model);                         // fill from the game state (HudModel, kept)
hud.tick(dt);                                   // slide-out panels (or Input::Tick)
let list = hud.draw(&mut ui, viewport);         // DrawList → GpuUi::set / raster
// or hud.draw_except(&mut ui, viewport, &["Page barracks"]) to leave pages out
for input in inputs { consumed |= hud.handle(&ui, &input); } // after draw (hit tests)
for cmd in hud.take_commands() { /* → sim Command, station switch, time */ }
for cmd in hud.take_page_commands() { /* PageCommand: manual, stadimeter, log, radio */ }
for cmd in hud.take_damage_commands() { /* DamageCommand::AssignTeam → CrewCommand::Repair */ }
for c in hud.damage_clocks(&ui, viewport) { /* draw c.text in c.rect (crew station) */ }
if let Some(v) = hud.view_area(&ui) { /* render the 3D optics view into v.rect */ }
if let Some(m) = hud.map_view(&ui) { /* draw the chart into m.chart; m.tools are the page's tool buttons */ }
```

## Files

| File | Covers | Read when |
|------|--------|-----------|
| `model.md` | `HudModel`, the command lists (`AttackCommand`, `PageCommand`), target card, weapons screen, recognition book; `HudCommand` → simulation. | adding a field the HUD shows or a command it sends. |
| `strip.md` | Station title, bottom strip, launched-torpedo icons, hover, pointer tooltips and officer menus, tube lamps, instrument pairs, stealth meter / visibility report. | changing the always-present HUD pieces. |
| `map-and-sheets.md` | `map_view` and map tools, chart sheets, protractor, nomograph, slide-out panels. | touching the map pages or draggable sheets. |
| `pages.md` | 2D pages: captain's log, radio, recognition manual, notepad sheets, hydrophone notepad. | changing a 2D page. |
| `crew-and-damage.md` | Crew page (at sea and barracks) and the damage page over it. | changing the crew or damage screen. |
| `optics.md` | `view_area`, engine-drawn optic overlays, gun sights, periscope lever, height scale, cover and reticle, scene blur. | changing a periscope, UZO, binocular or gun page. |
| `dials-and-tdc.md` | Dials (the logarithmic range face), the TDC page (pattern, salvo), gun page input, typed dial entry; the HUD clock (local time by the boat's longitude). | changing a dial or the TDC page. |
| `contact-dialog.md` | The contact dialog (`hud::spotting`). | touching the contact dialog. |

Tests (general): `tests/it/real_ui_hud.rs` (ignored, real data): three
example states (surfaced cruise,
periscope attack, deep under attack) on every station, close-ups of the dials,
and scripted interactions (telegraph notch, depth drag, compass click, station button,
officer menu → crash dive, time compression, fire and tube on the periscope, all three
sets), the 2D pages (captain's log, radio, crew, the manual with a page from the data,
slid-out stations column and map tools, `map_view` print).
Screenshots in `tools/local/ui-hud/`.
