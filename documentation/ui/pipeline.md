# 2D interface: pipeline, layout, canvas, drawing quality, headless tool

## Pipeline

| Step | Module | What |
|------|--------|------|
| Parse | `opensh_formats::menu` | `MenuLayout`: fonts, settings, page list, items (ids, y-up `Pos`, materials with `Crop`, text ids, colours, raw keys); `StringTable` |
| Tree | `tree` | `UiTree`: parents from `ParentID` (fallback: the id's group, then page), one canvas per layout, absolute top-down canvas rectangles |
| Place | `placement` | `PagePlacement`: uniform scale, centred screen pages, anchored HUD pieces |
| Assets | `assets` | `TextureStore` (TGA → RGBA8 + sRGB-correct mip chain), `FontStore`/`BitmapFont`, `load_strings` |
| Shape fields | `field` | distance fields of glyph and turning-piece outlines, made at load (`ShapeField`, see "Shape fields") |
| Draw | `draw` | `Ui::draw(pages, viewport, state, overrides) -> DrawList` (quads, fills, placed rects) |
| Raster | `raster` | CPU backend: `rasterize(list, textures, w, h, background) -> RgbaImage` |
| GPU | `gpu` | GPU backend glue: `GpuUi::set(renderer, list, textures, w, h)` → `Renderer::set_ui`; `gpu::render_image` (headless) |
| State | `state` | `UiState`: hover, pressed, keyboard focus, selected, disabled, hidden, values, texts, list rows, sliders, angles, scroll, animations; hit-testing, keys, `UiEvent`s |
| Widgets | `widgets` | `Display` modes (centred, three-/nine-slice, rotation), check box, list and slider geometry; the animations' rules (`widgets/motion.rs`) |
| Text | `format` | printf subset for the strings' `%d`/`%s`/`%.0f` placeholders (`format(template, &[Arg])`) |
| Dials | `dials` | `cfg/Dials.cfg`: needle items, value ↔ angle |
| Front end | `screens`, `missions`, `settings` | screen stack, the menu flow, single-mission list, settings model |

## Keyboard focus

Each `UiState` has one keyboard focus (`state/focus.rs`, *ours*): the control the pointer
last came onto or clicked, or that a key moved to. Focusable are the visible, enabled,
interactive controls of the last draw (`DrawList::placed`), except a backdrop (a control
more than twice another's size covering its centre: a page's click-capture layer) and a
control parked wholly left of or above the screen. The arrow keys move it by geometry, as
the layouts carry no links between controls: from the focused control's centre, only
controls whose centre lies at least half a pixel further in the key's direction count, those
whose centre lies past the focused one's far edge first (so a neighbour in the row a few
pixels lower never takes Down), scored by the distance along the direction (centre to
centre) plus twice the gap between the two rectangles across it (0 where they overlap, so a
column of buttons of mixed widths aligned on one edge is walked entry by entry); the lowest
score wins (ties: the smaller centre offset across, then draw order), nothing that way keeps
the focus, and a control covering the focused one never takes it. Tab goes to the next
control in reading order (top to bottom, left to right) and wraps; with nothing focused,
Down, Right and Tab take the first control in reading order, Up and Left the last. Screen
rectangles are used throughout, so it works at every screen size and canvas, with no assumed
layout height.

The focused control's keys come first: a list takes Up/Down (a row, scrolled into view;
Up past the first row, Down past the last or on an empty list move the focus on, so a list
never traps the arrow keys), Page Up/Down (a page), Home/End (first and last row),
Left/Right (`Stepped`) and Enter (`Activated`, the selected row); a selector Left/Right
(its value, stopping at the ends unless `set_wrap`) and Enter (`Activated`); a slider
Left/Right (Up/Down when vertical) one of its `SliderNumSteps`; any other control Enter as
a click. An edit box taking typed text keeps Backspace, Enter and Escape; Up, Down and Tab
leave it. A control moved to by a key draws in its hover look (`Interaction::Highlighted`, the button's hover slot) until the
pointer comes onto another control, and the control under the pointer loses its hover look
meanwhile (one hover look at a time); a screen's help texts follow it (`Screen::hover`).
`UiState::holds_keyboard` is true while an edit box takes text or a list or selector has
the focus. The menus take every key; in game the window hands keys to the HUD only while
its console or a dial's typed value is open (`game/controls.md`, "Keys in the menus"), as
the HUD's own lists and buttons never take the keyboard focus.

A list arrow held by the pointer ends when the button's release goes elsewhere: the screen
stack ends it when a message box or the help page comes over the screen, or a release lands
on another screen, and a held step that opens one stops the steps after it.

## Animations

The interface's small animations are presentation only: their rules are pure functions in
`widgets/motion.rs`, their clocks live in each `UiState` (`state/anim.rs`) and advance with
`UiState::tick`, and drawing reads them. None holds input back: input during an animation is
taken at once, and a press, the wheel or a key (`ScreenStack::finish_animations`; a pointer
move does not) first ends every running animation as at its end (*ours*).

| Animation | Rule | Values |
|-----------|------|--------|
| Show and hide fade | `UiState::show(id, on, Some(time))`: the item's alpha moves at `1 / time` per second (negative for a hide) from where it is towards full or clear; a hidden item is hidden once clear; `None` switches at once, and `set_visible` ends a fade. `Ui::draw` multiplies the alpha down the subtree (`widgets::fade_cmds` on each item's commands) | the front-end pages 0.2 s (*reference*, `screens::PAGE_FADE_SECONDS`) |
| List reveal | `UiState::reveal_list(id, time)`: the rows show only in the last 20 % of the timer (*reference*, `LIST_REVEAL_HIDDEN`), their alpha rising to full at its end (`list_reveal_alpha`) | 0.2 s (*guess*, `LIST_REVEAL_SECONDS`) |
| Selector scramble | `UiState::scramble(id)`: a value selector's new value shows lower case with every letter moved by a seeded random shift (`scrambled`, `scramble_shift`), a new shift each step, the steps counting down to the plain text | 6 steps (*guess*, `SCRAMBLE_STEPS`) of 0.05 s (*ours*, `SCRAMBLE_STEP_SECONDS`) |
| Typed text | `UiState::type_text(id, chars)`: the text's characters appear one by one (`typed`) | 30 a second (*guess*, `TYPED_CHARS_PER_SECOND`) |
| Count-up | `UiState::count_up(id, from)`: the text's first number counts up from `from` to its value (`counted_up`) | 1 s (*guess*, `COUNT_UP_SECONDS`) |
| Ease | `widgets::ease` (smoothstep) on page and control moves: the slide-out panels (`hud::slides`) move eased over the time their `SlidingSpeed` gives them | smoothstep (*guess*) |

Typed and counted texts are applied where an item's text is drawn (`UiState::shown_text`),
the scramble where a selector draws its value (`UiState::selector_text`), the reveal where a
list draws its rows (`UiState::list_alpha`). The screens' use of them is in
`ui/screens/front-end.md` ("Page fades and menu animations").

Typical use: `Ui::load(vfs, "en", CanvasPolicy::Auto)`, `ui.tree.find_page("main")`,
`ui.draw(&[background, main], Viewport::new(w, h), &state, &overrides)`, then either
`raster::rasterize` (CPU reference, headless) or `GpuUi::set` (GPU, drawn over the
frame by the renderer; see "GPU backend") over `DrawList::cmds`; feed
pointer events to `UiState::pointer_moved/pressed/released` with `DrawList::placed`.

## Reading the layout (summary of the format note)
- `Pos` is y-up and parent-relative: absolute top (y-up) = parent's + `y`, the item hangs
  `h` down from it; pages are `0,0,0,0`, so top-down y = canvas height − absolute y.
- Siblings are listed front to back: draw in reverse file order (backgrounds come last).
- `Crop` is (u, v, w, h) in texture fractions, origin top-left; negative w/h mirror.
  `Display=0` draws 1:1 from (u, v) for the item's size (the crop size is a placeholder);
  other modes stretch the crop over the item. Crops running off the texture are cut, not
  stretched, unless by less than a texel: that is the crop's rounding (the stock
  binoculars' quarter pieces `0.00195313, 0, 1, 1` of 256 texels), read as the edge, and
  the piece keeps its whole item (cut, it fell 1.7 px short of its mirrored twin at
  2492 × 1319 and left a seam).
- Textures: a 32-bit TGA whose header declares no alpha bits still uses its fourth byte
  as alpha (`assets::decode_tga`; GWX `BarBkgrTransp.tga` and OAE `BkgrDepthRudder.tga`, all
  texels alpha 0, are the transparent backings of the dial bar; read as opaque they drew
  black boxes behind the GWX dials and log). A 16-bit colour (pixel or colour-map entry)
  is opaque whatever its alpha bit says (`opensh-formats::tga`, `Header::sixteen_bit_colour`;
  real-data test `real_textures16_decode_opaque`).
- Check boxes whose `CheckBoxWidth` is the item's width are pictures over the whole item
  (GWX `Dials switch` 910x198: the four dial faces incl. the rudder's `Hauptruder` and the
  compass ring; `Icons switch` 942x130: the log's icon plate; slot 2, the normal unchecked
  state, is the lit `_1` picture). Squeezed into a square box they showed as thin ellipses.
- Colours are plain `0xRRGGBBAA` numbers (`0xFF` = opaque black). Bitmaps are multiplied
  by `Color`; text by `Color` × the state colour (`StatesColors`, or `CmdStatesColors`
  for interactive items). Buttons pick the material slot of their look
  (`state::ButtonLook`): disabled 0, normal 1, selected 2, hovered 2 (else 3, the only
  highlight of slot-3-only message-box bars), down 3 — down only while the pointer that
  pressed the button is still on it, or while the game lights it (`set_lit`); dragged off
  it springs up and the release clicks nothing; fallback slot 1, then 0. The push buttons
  (periscope, UZO and TDC fire buttons, card tick/cross, cover and gramophone buttons)
  repeat the normal cell in slot 2 and keep the pressed cell in slot 3; GWX's firing lever
  has a hover cell of its own (safety tag lifted). Text keeps the state colours (hovered
  text in the highlighted colour). Bitmap arrays show slot `UiState::value`; check boxes/radios slot 0/1.
- Text: `Text` id → string; `|` breaks lines (markup after `|` not decoded); trailing
  blanks count; of `;`-separated alternatives (`Kts;knots`) the first is shown (our
  choice, open). One layout for every box (`draw::layout_text`, lines from
  `draw::break_text`; *reference*):
  - `TextFlags`: 0x1 centre, 0x2 right, 0x4 vertical centre, 0x8 bottom (over 0x4),
    0x10 word wrap, 0x20 single line, 0x100 no clipping and no breaking.
  - Breaking: with 0x10 a line breaks before a word that does not fit, after a space,
    a `|` or a comma, and a word wider than the box is split between its letters; without
    it a line breaks before the first letter that would pass the box's right edge. A glyph
    wider than the box takes a line of its own, so a box narrower than every glyph holds
    one glyph a line. 0x20 and 0x100 never break (the text's own `|` still does, ours), and
    such a line is kept whole however long it is. With 0x10 the blanks at a break are
    dropped; without it a run of blanks cut off on its own is dropped (blanks before a
    letter on the next line stay); breaking never leaves a line without a glyph (ours).
    At most 1 024 lines with glyphs (a safety bound on real content: blank lines from
    `||` do not count, ours).
  - Alignment: by the line's advances less one letter spacing; a centred or right-aligned
    line wider than the box starts at its left edge. Vertical centring and bottom
    alignment only when all the text's lines fit the box's height, scrolled or not
    (lines × line height, less the line gap for one line); else from the top.
  - Clipping (not with 0x100): a glyph whose right edge passes the box's is dropped with
    the rest of its line, except a line's first glyph (one wider than the box is drawn
    from its left edge); a single line is so cut by the box's width, never by its length.
    Only whole lines within the box's height are drawn. Scrolling
    texts show their lines from the scroll position and also clip to their box.
  - The main-menu ticker is the text of the ticker page (`Page fore`, `draw::TICKER_PAGE`):
    it scrolls in from the right, unbroken and unclipped by its zero-width box (ours).
    OpenSH's own overlays (the HUD's clocks, the dial entry box, the plot tools' figures,
    the gun's readouts) draw with 0x100.
- Movies (`.bik`) are not decoded; their area shows what lies beneath.

## Canvas per layout
The whole layout is drawn on one canvas, in its own pixels, y up from the bottom-left
(`CanvasPolicy::Auto`). Its size is read from the layout's full-screen items
(`tree::layout_canvas`): items whose absolute `Pos` is `0,H,W,H` and at least 320x240
(backdrops, night filters, click-capture layers); the size most of them share wins, a tie
the larger (*ours*). Any size is allowed (a layout for 1360x768 or 1366x768 is read as
such); without a full-screen item the canvas is 1024x768. Stock: 1024x768; OAE and GWX:
1920x1080. A page a pack left at stock coordinates therefore lies in the lower-left
1024x768 of the larger canvas, and a page a pack moved stays where the pack put it: OAE's
recognition manual at the left edge (x 0..576), the pause banner centred on x 961.
`Stock`, `Wide` and `Sized { width, height }` force one canvas; `UiTree::layout_canvas`
gives the canvas in use.

**Stock-page list.** `UiTree::recentre_stock_pages(names)` puts named pages back on the
stock 1024x768 canvas, where they are placed centred on their own: the profile's `[UI]
StockPages` (*ours*, read through `opensh::profile::ui_stock_pages`; OAE: the main menu's
ticker page `fore` (`placement.md`, "Ticker placement"), the console, in-game options,
multiplayer chat and login pages; GWX: those and the multiplayer mission settings; stock:
none). The game HUD (window and headless still) reads the list from the profile's settings
with the user's override file; the front end from the built-in profile. Each page is
checked when the front end's and the game HUD's interfaces load: a page the layout lacks, or one whose items reach outside 1024x768
(items parked wholly off the layout's canvas, like GWX's multiplayer box at x −2000, do
not count), stays on the layout's canvas with a warning (`StockPageIssue`). `UiTree::set_canvas` moves one page to
another canvas (its items keep their y-up positions); the event camera's page follows the
HUD page's canvas (`documentation/game/event-camera.md`, "Event camera").

**Drags.** Every press in the interface (the weapons page's torpedoes, the crew page's and
the barracks' men, the packs' chart sheets and protractor disc, the maps) becomes a drag by
one rule, `placement::drag_started`: the
pointer's travel from the press point, converted to layout pixels with the scale its
piece is drawn at (`Placed::scale`, the HUD scale included; the maps use the chart's layout scale), is more
than 4 across or more than 3 down or up (*reference*; per axis). A press that stays inside
is a click; a drag stays one until released. While a picture is dragged (`Hud::dragging`,
`ScreenStack::dragging`) the window shows the data's `Drag` cursor
(`game/controls.md`, "Mouse cursors").

**Pointer tooltip.** The tooltip a control shows beside the pointer (HUD and screens alike,
timing in `opensh-ui/src/tooltip.rs`) is the layout's top-level `Tool tip` group
(`tooltip::TipLook`, *data*, `menu_1024_768.ini` group `0x11000000`, the same in stock and
OAE; GWX's text is bigger):

| Item | Stock, OAE | GWX | Drawn as |
|------|------------|-----|----------|
| `Tip box` | `border.tga`, `Display=4`, `Color=0xC8C8C8C8`, 170 × 22 | the same, 180 × 32 | the picture nine-sliced (the item widget's `Display=4`) and tinted by its colour: a 1 px frame and dark middle at 200/255 |
| `Tip text` | font 1, `Color=0xC8C8C8C8`, `TextFlags=0x5` | font 18 | the line in its font, colour and flags (centred both ways in the box) |

The box is as wide as the font's measured width of the text plus 8 layout pixels
(*reference*); its height is the item's. The items sit at their `Pos` from the pointer, x to
the right and y downwards: 0 across and 32 down in all three sets, just under the 32-pixel
cursor pictures (*our reading* of the group's offsets; the group's own `Pos` moves nothing).
Box and text move back together to stay on the screen, and the tooltip's opacity
(`tip_alpha`: 0.5 s wait, 0.2 s fade in, gone 7.5 s after the pointer came, observed) fades
the whole group. A layout without the group (or without its `Tip text`) shows no pointer
tooltip. `Ui::cursor_tooltip`; `Ui::tooltip_boxes` finds the boxes in a draw list (tests).
Tests: `the_tooltip_look_is_the_layouts_tool_tip_group`,
`the_tooltip_box_is_the_text_plus_8_at_the_groups_offset_and_stays_on_screen`,
`the_tooltip_box_is_nine_sliced_in_its_colour_and_fades_as_a_whole`.

## Drawing quality
- Texels filtered in linear light with premultiplied alpha; layers blended in gamma space
  (sRGB-encoded values, premultiplied) (`documentation/rendering/ui-backend.md`,
  "Blending"); output sRGB RGBA8. Items whose `MatFlags` lack bit 0 draw their pictures
  opaque; the pictures of `TexFmt=0x5` items are loaded with 4 bits per channel, rounded
  (`assets::to_rgba4`; the crew page's half-black boxes so let 8/15 of the background
  through); both by texture key prefixes (`assets::mark_material_blends`).
- Downscaling: trilinear over the mip chain (`opensh_render::mipmap`, alpha-weighted).
- Upscaling: Catmull-Rom bicubic on level 0, clamped to the premultiplied range (the GPU
  can use an edge-directed or a sharp-bilinear filter instead, and crisp text:
  `documentation/rendering/ui-scaling.md`; the CPU raster always draws Catmull-Rom).
- Sampling never reads outside the quad's crop (no bleeding between sprite cells); quad
  edges are anti-aliased by pixel coverage. Unturned pictures of the layout are placed on
  whole screen pixels (`draw::snap_to_pixels`), as the stock layout lies at its native
  resolution: pieces that meet on the canvas meet on screen at any scale (with fractional
  edges both covered part of the shared pixel and the clear colour showed through a 1-px
  seam: the stock binoculars at 1920 × 1080 and 2492 × 1319, CPU and GPU alike). Turned
  quads and fills keep fractional edges.
- An item tinted fully transparent at run time (`UiState::set_tint` with alpha 0) draws
  nothing but stays placed (its rectangle still counts, e.g. for an optic's opening).
- Bitmap fonts: the atlas glyph rectangles (clamped to the atlas) drawn like any other
  sprite (magnified, with their shape fields: "Shape fields"). Metrics from the glyph
  table (`assets::BitmapFont`): advance = the glyph rectangle's width plus the header's
  letter spacing (*data*; 1 in the condensed 12-px face of every set and in three GWX
  faces, 0 elsewhere), in font pixels, scaled with the text (ours); line height = the
  tallest glyph plus the header's line gap (*data*; 0 in every face); space = the width
  of glyph 127, else of the digit `0`, else half the widest glyph (*reference*; no face
  has a space glyph), plus the spacing.
  Typographic quotes no face has (cp1252 „ ‘ ’ “ ”, used by some German and French
  strings) borrow the plain `"` / `'` glyphs (ours); a code without a glyph (the no-break
  space) advances by a space (`game/languages.md`, "Fonts").

## Shape fields
Geometric elements are redrawn at native resolution and text is drawn as a distance field;
this is the outline treatment for the art that is an outline: the font glyphs and the
turning pieces (`Display=5`: dial needles, pointers, rings, knobs). The data's art is
bitmaps with anti-aliased edges; OpenSH keeps drawing the data's pictures (colours, layout,
advances, line heights, TABs, `TextStyle` all unchanged) and only redraws their outline:

- **Outline** (`field::contour`): the half-coverage line of the rectangle's alpha, traced
  by marching squares between texel centres (the rectangle continues as its edge texels,
  as its quad's sampling does). Corners the anti-aliasing cut off (a cut of at most 1.5
  texels between straight runs of at least 1.5 texels turning by 35° or more) are restored
  where the runs' lines meet, within a texel of the cut.
- **Field** (`field::msdf`): a multi-channel signed distance field of the outline at 2
  field texels per texel, saturating 2 texels from it (after Chlumský's MSDF: edges
  between corners coloured so the two at a corner share one channel, distances extended
  past a corner along the edge's line; texels whose channels disagree with the outline
  fall back to the plain distance). Built on all cores when the texture loads (the
  turning pieces' crops, `field::requests`) or the font loads (its glyph rectangles, for
  the atlases crisp text takes, `assets::crisp_text_atlas`): 0.09–0.2 s for a set's fonts,
  0.14 s (stock) to 1.6 s (OAE) for its turning pieces; 4.5 MB (stock), 8.8 MB (GWX),
  13.9 MB (OAE).
- **Soft art** (`field::layers`): art drawn soft in the data (drop shadows, fading tails,
  faint rims and glows, see-through glass: partly covered texels, alpha 0.1–0.9, with no
  neighbour across one half) is the outline between two smooth layers of alpha, one
  inside it and one outside, both measured from the bitmap. A texel away from the outline
  is its side's layer; a texel on it is the two layers mixed by the share of the texel
  inside the field's outline (4×4 samples), so it gives the layer of the side holding
  most of it, solved from its alpha with the other side's layer spread in from the texels
  beside it (twice over, each side from the other's latest). The layers are kept beside
  the field at its resolution (bilinear from the texels). Drawn magnified, the outline is
  sharp and each side keeps the data's alpha (the shadow's darkness and blur, the tail's
  fade) and its own colour (the texels on its side only). The tail of a fade has no step
  where it crosses one half: both layers are its alpha there; past that crossing it lies
  wholly outside the outline and its sides stay as soft as the bitmap's (the outline
  narrows toward the crossing, as the half-cut of a fading stroke does). A soft rectangle over
  256×256 texels (`MAX_SOFT_TEXELS`: the mods' dial discs and compass cards, 0.3–2 s each)
  or with no hard edge anywhere (no step of at least one half from the outer to the inner
  layer, `MIN_HARD_STEP`: a plain fade or glow) keeps its bitmap.
- **Check, per rectangle** (`field::Verdict`): a rectangle gets a field only if the field
  gives back the bitmap: its outline covers each texel as the bitmap's own half-cut
  (bilinear alpha above one half) does to within a quarter of the texel
  (`MAX_AREA_DIFF`, else `Mismatch`; tried with and without restored corners), and for
  soft art the outline and layers cover each texel to within a quarter of its alpha
  (`MAX_LAYER_DIFF`; where the outline cuts a tip shorter than its anti-aliasing the inner
  layer cannot make up for it), else `Soft`. All others keep their bitmap.
  `real_ui_fields_census` prints every verdict.
- **Drawing** (GPU: `documentation/rendering/ui-scaling.md`, "Shape fields"; CPU raster:
  `raster::RasterOptions::crisp`, `field::FieldView::shade`, the same arithmetic): with
  crisp text on, a quad whose source is a rectangle with a field and that is magnified
  takes its coverage from the field (one-pixel ramp at any size). Crisp art takes its
  colour from the texture as before (empty texels inside the rectangle carry their
  neighbours' colour for the restored corners; premultiplied sampling never sees them
  otherwise). Soft art is its inner layer inside the outline and its outer layer outside,
  each coloured from the 2×2 texels on its side (the magnifying filter's colour where all
  four are). Drawn 1:1 or smaller the bitmap is drawn unchanged; crisp text off draws
  every bitmap as before. The CPU raster mirrors the GPU (also crisp text's re-cut of the
  font atlases without a field) to within 1/255 (`gpu_soft_art_matches_the_cpu_raster`);
  `rasterize` keeps crisp text off, `rasterize_with` takes the option, the `page` example
  with `--crisp-text`.

What the stock set gets (`real_ui_fields_census` lists every rectangle of all three sets):

| Art | Field | Bitmap kept |
|-----|-------|-------------|
| Glyphs of the 13 faces crisp text takes | 818 of 1 009 glyph rectangles (with layers where drawn soft) | glyphs whose outline and layers do not give back a faint or see-through stroke (`Soft`, 58), small faces' one-texel diagonals whose outline differs (`Mismatch`, 133); faces crisp text does not take |
| HUD gauge needles (`Indicators.tga`: battery, compressed air, CO2 and the like), the compass's ordered-course needle, the depth gauge's needle face, the hammer pointer, one TDC pointer (`tdc1.tga`, the 24-texel crop) | all of these | – |
| The other TDC needles and pointers (`tdc.tga`, `tdc1.tga`), the chronometer hands, the large indicator pointer, the periscope's glass and needle, the volume knob, the logo | all of these, with layers (rims, shadows, fading tails, glass) | – |
| The map's target mark (479² texels) | – | soft art over `MAX_SOFT_TEXELS` |
| Dial faces, scales, tick marks, rims, bars and frames | – | painted into opaque pictures with the rest of the art: no outline to redraw |

The mods keep the bitmaps of their soft dial discs, compass cards and wide pointers over
256² texels (OAE 11, GWX 10 rectangles, the map's target mark among them) and of a few
smaller soft pieces the check turns down (OAE 3: the hands of the larger chronometer and a
depth pointer; GWX 5).

## Headless tool
```
cd src
cargo run --release -p opensh-ui --example page -- --data ../assets/stock \
    --page background --page main --aspect 16:9 --out ../tools/local/ui/main.png
```
Options: `--page` (repeat to stack; name, unique part of a name, or hex id), `--aspect W:H`,
`--height`, `--lang`, `--canvas auto|stock|wide`, `--ui-scale`, `--background RRGGBB`,
`--hover x,y`, `--tick SECONDS` (menu time, the ticker's position), `--show-modals`, `--list` (pages with canvas and mode), `--dump` (item tree),
`--keys` (with `--dump`: each item's less common keys, e.g. `HorizSlide`, `IdGroup`).
A 1920x1080 page renders in 0.2–1 s (release, first use loads and mips the textures).
