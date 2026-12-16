# Menu layout at runtime: widgets, in-game HUD and station pages

Split by topic from the menu layout note; status, provenance, file counts and open questions: [overview.md](overview.md).

## Widgets at runtime (from the bytes and the observed screens)
- **Check boxes** (`1033`): 8 material slots = interaction state × 2 + checked (slots 0/1
  disabled, 2/3 normal, 4/5 selected, 6/7 highlighted; file names end `0..3` / `1d,2d,1,2,1o,2o`;
  Likely). `CheckBoxWidth` (stock 0 ×66, 32 ×27, a few 1/24/40/46) is the box size, drawn
  square at the left, label to its right (`TextPosFlags=2`; 1 probably box right,
  Unknown); `TextOffsetY` lowers top-aligned labels.
- **List boxes** (`1037`): 12 slots; 8..11 are the scroll arrows (8 up, 10 down, 9/11
  probably pressed); `VisibleItems` rows of equal height over the rect; arrows at the
  right edge top and bottom (matches the observed lists). Row text colours from
  `StatesColors`: slot 1 normal, 2 selected (orange), 3 hover. Rows come from the game
  (missions, boats) or `TextID<n>`.
- **Horizontal list boxes** (`1041`, the language selectors): slots 4..7 the pill
  back (`Display=3`), 8/9 left arrow, 10/11 right arrow; the value shows centred; arrows
  step the value.
- **Sliders** (`1034`): slots 0..3 the track (`Display=3`), 4..7 the thumb (16x16);
  `SliderValue`, `SliderNumSteps` (value snaps to steps), `Vertical`. On the video page two
  separate buttons with ball images sit at the track ends; OpenSH steps the value with them
  (ours; Unknown).
- **Edit boxes** (`1035`): `TextMaxLen` characters. None on the attack or TDC pages in
  any set (searched 2026-12-13, the `1024_768` layouts of the three sets: 18 edit boxes,
  for names, passwords, chat, the captain's log and two unnamed front-end boxes).
- **Dials** (`cfg/Dials.cfg`, `[DIALS] DialsNo=44`, `[Dial<k>]`): `Name`, `Type`, `Cmd`
  (command id), `Dial` (group item id), `CrtVal` (needle item: the current value), `NewVal`
  (second needle: the ordered value), `DialVal` (angles in degrees, pairs with) `RealVal`
  (value range), `Circular` (43 of 44), `CmdOnDrag`, `RelativeDrag`, `Logarithmic` (1
  dial), `Dynamic`, `SndStep`, `SndList`. Value → angle linear between the two pairs
  (Likely; log mapping of the one logarithmic dial Unknown).
- **Message box**: root group `Page message` (`0x10000000`; stock at 320,300, centred on
  the 1024x768 canvas), title `0x10000001` (TextFlags 0x15), text item id `0x64`, four
  buttons `0x7..0xA` left to right on a nine-sliced paper (`CBS03`). The mods place only
  buttons `0x7` and `0x8`. Strings: 10 Yes, 11 No, 12 OK, 59/2375 "Are you sure?", 1960
  "Quit game?". Tooltip group `0x11000000` (`Tip text`, `Tip box` with a nine-sliced border).
- **Modal groups**: full-canvas groups inside a page are pop-ups (they hold a click-capture
  layer); hidden until opened.

## In-game HUD and station pages (from the bytes, checked against renders and observations)
- **Officer menus** (`Page layout`): an officer button `&>X` opens order group `X`; `&X`
  is an order, `&>Page X` / `&WA>Page X` open pages. Entries with `Color` alpha 0
  (`FFFFFF00`) are unused and not shown (e.g. `Speed dials`, `Direction dials`, `Depth
  dials`, `&>CE Dive modes`, `RO Request`, `RO Radio`, `WA Torpedo attack`, `WA Reports`).
  With them hidden the counts match the observed menus (chief engineer 5 categories; rows
  of 6/5/2/3 orders; navigator 4, weapons 4, sonar 3, radio 3 categories). Likely.
- **Tooltips**: `ToolTipText` (string id) with `ToolTipBox` (the id of the text item that
  shows it, e.g. the strip above the officers). Likely (observed caption position).
- **Selection / Highlight**: two frame items in the HUD, gold `D2AA00` = selected officer,
  orange `D26400` = hovered button; drawn over the target button. Likely.
- **Dial types** (`Dials.cfg` `Type`): 0 depth, 1 speed, 4 throttle, 5 rudder, 12 compass,
  13/14/40/41 chronometer hands, 15–33 TDC settings, 34 fuel, 35 compressed air, 36
  battery, 39 CO2, 42 notepad angle on bow. The mods keep the codes and add dials (OAE 140,
  GWX 152 in all), so binding by type works across sets. Likely. The packs' type 56 is the
  TDC input switch (`Cmd=Toggle_TDC_autoupdate`, OAE's comment `RealVal=0,1; 0-auto or
  1-manuel`) on the TDC, periscope and UZO pages; further type-56 entries with another
  command (`radar_toggle_sweep_focus`) share its needle and are holders. Stock has no such
  dial: its TDC page's check box `Autoupdate` (tooltip 2247 "Manual input on/off") is the
  switch. Read from the files, 2026-12-15.
- **Attack map `Target`** (`Page attack map`, child `Target` 0x32000003): `maptarget.tga`
  (512², a bearing rose 0..345° round a centre, alpha), `Color` alpha 0x80, 479 px in the
  layout; OAE also has an earlier compass item named `Target;Neuer Eintrag … Kompass` with a
  duplicate id. What it marks: Unknown (read from the files, 2026-12-15).
- **Navigation map night filter** (`Page navigation map`, `Night filter` / OAE `Nav Map
  Night Filter` 0x31000005, the page's first item, the whole chart): stock and OAE use a
  24-bit `night_filter.tga` without alpha (stock an orange lamp glow, OAE a pale one), with
  `MatFlags=0x9` and `Color=0xFFFFFFFF`; GWX a 32-bit picture with alpha, `MatFlags=0x29`,
  `Color=0xFFFFFFA8`. Of the stock items with `MatFlags=0x9` only four have 24-bit pictures:
  this filter and three opaque page backgrounds (captain's log, mission orders, radio
  messages), so the flags give no blend rule. An opaque picture over the whole chart can
  only light it: read as a multiply over the chart (Likely, from the data; not observed).
  Drawn opaque, it hid the chart at night on stock and OAE.
- **Interior page** (group `Page interior`, id 0x33000000; the key table's `Hydrophone_view`
  names it as its `Page`, with string 3722 "HYDROPHONE"): one child `Bloc notes` (a notepad
  at 738,767, 286×286, picture `notes.tga`) with `Type` (string 1999 "TYPE:"), `Type val`,
  `Next type` (the right-arrow picture), `Bearing` (string 1998 "BEARING:"), `Bearing val`
  and `Accept` (a crop of the periscope sheet). Same in all three sets. The type words are
  most likely strings 820–823 (Unknown, Warship, Merchant, Submarine). Likely (names and
  strings; the page's behaviour not observed).
- **Throttle** (`DialVal=45,-15`, `RealVal=0,10`): the end angle below the start means a
  clockwise sweep through 0 (300°). The face's ten 30° segments have their dividers at
  45° + 30° k (measured on the rendered face): the needle at value `i + 0.5` sits in
  segment `i`; 0..4 astern (red, right), 4..5 stop (bottom), 5..10 ahead (left, flank at
  the top left). Likely.
- **Speed** `RealVal=0,10.3` is m/s: the face reads 0–20 knots over the same sweep. Likely.
- **Rudder** `RealVal=35,-35`: positive values are port (needle left of 0, `Bb` side).
- **`Circular=No`** (fuel): a linear marker; `DialVal` is the marker's travel in canvas px
  (bottom edge below the group top). Likely.
- **`NoStretch` crops past the texture edge wrap**: the gauges pop-up (`Bkgr` of `FBAC
  levels`) starts at u 0.789 of a 512-wide sheet and is 512 px wide; wrapped it shows the
  fuel column followed by battery, compressed-air and CO2 gauges, as in the original. Likely.
- **Periscope water level** (`Water level` group): the item name `Gradation (4,33)(10,228)
  (20,412)` is a calibration, (depth m, px above the group bottom); the yellow `Sub level`
  column is the keel depth and `Periscope level` the red marker; the `Glass` item (467x22)
  needs a 90° turn to cover the vertical scale (centres agree). Likely.
- **Stealth meter**: stock levels are named by minutes to detection (`3 min - highest` ..
  `1000 min - lowest`) plus `Contour`; OAE renames them `Fog_*` (a weather display there).
- **Optics openings**: stock periscopes have surround pieces (`Black` day, `RedLight`
  night; `Left/Right/Top/Bottom` plus corners) around a 590x590 opening at canvas (68,48)
  (centre 0.355, 0.445 of the screen as observed); UZO `Filter` with `Background left/…`;
  binocular `Viewport`. OAE and GWX keep those groups off-canvas or empty and draw the frame
  as one full-screen `Background` with a transparent lens; OAE also adds a `Reticule`.
  The binocular pages differ: OAE turns `Bkgr` itself into a 1920x1080 picture (two round
  lenses side by side) and keeps the stock quarter pieces under it on a blank texture;
  GWX keeps `Bkgr` a group holding a 1920x1080 `Background` picture with one round lens
  left of centre, a ranging reticle (marks every 8/16° to 32/16°) and a range table
  printed beside it (2026-12-15, the data). Neither has a `RedLight` group (no night
  lighting on the binoculars in any set).
- **Day surround and frame** (the data, 2026-12-15): the stock periscopes' `Black` pieces
  are `redmask.tga` (284 × 284, white, alpha falling to 0 over about 80 texels inside the
  quarter circle) tinted `0x64` (black at alpha 100), `RedLight` the same tinted
  `0x96000050` (red at alpha 80); the UZO's `Filter` pieces are `Binocular.tga` tinted
  `0x8C` (black at alpha 140); GWX keeps a full-screen `Dark Mask` (`0x64`) in its `Black`
  groups. All lie under the page's own `Background` frame (`Periscope.tga`, `uzo.tga`,
  the mods' frames), whose lens has its own soft rim; the original's rims match that frame
  alone (`notes/observed/ui/ui-blending.md`), so by day the surround does not shade the
  lens (*our reading*, Likely; what it is for is not observed). On the binoculars the
  `Bkgr` pieces (`Binocular.tga` tinted `0xFF`) are the frame.
- **Flat-cut lenses** (the data, 2026-12-15): OAE's and GWX's observation periscope frames
  have a round lens cut flat at the top and bottom (OAE about 1008 × 780 texels of its
  1920 × 1080 frame, GWX 864 × 660; the top and bottom edges are chords of 608 and 560
  texels, as a circle of the lens's width cut at that height gives). The attack periscopes'
  and OAE's UZO lenses are whole circles.
- **Periscope cover** (`Cover` group: `Top cover`, a fade, over `Bottom cover`, black;
  2026-12-15, the data): stock and OAE list it first on the attack and observation pages,
  before the frame; GWX lists it after the torpedo panel, at 65,62 with sheets 1500 px wide
  (x 65..1565, reaching under the panel at x 1315) and the fade overlapping the black sheet
  by 45 px (fade 65,−238 1500x395, black 65,112 1500x1000; the lens reaches above y 112).
  Read as: the cover sits under the frame and shows only through the lens. GWX's UZO has a
  plain `Cover` picture (156x156 at 1315,671 on its panel, where the periscopes have the
  lever) instead of a group.
- **Slide-out panels** (`HorizSlide`/`VertSlide` on a Group, canvas px; 2026-12-12). Key
  census of all three sets: besides the interaction keys above, no visibility or toggle key
  exists, so these two keys are the only layout-side way panels hide. Evidence: stock
  `Group shortcuts` (the stations column) `HorizSlide=-30` and the navigation/attack map
  `Buttons` strips `VertSlide=30` are exactly the pieces observed collapsed to a sliver and
  expanding on hover (`notes/observed/ui/hud.md`, `notes/observed/ui/stations.md`); `[Settings] SlidingSpeed`
  (stock 200 px/s, OAE 999999, GWX 12000) is their speed. The amount is about the group's
  size and pushes it off its nearest canvas edge (top-down shift = `(HorizSlide,
  -VertSlide)`): a sliver or nothing remains. Mod panels using it: OAE `Group feedback`
  0x3F010020 (big compass, 601x601, `VertSlide=601`; a second group of that name, the
  quick controls, follows it), the six-dial compass group 0x3F0C0000 (`VertSlide=601`),
  `FBAC levels slideout` (`HorizSlide=-512`), `Lagewinkelscheibe` (AOB disc in the
  navigator's orders, `HorizSlide=600`), `Angriffscheibe` (attack disc in the weapons
  officer's orders, `VertSlide=720`), `Rudder` and `Depth 260` (`VertSlide=-344`), the
  periscope pages' `Bearing` group inside `TorpedoesAttPer` (`VertSlide=960`),
  `Group shortcuts` (`HorizSlide=-54`); GWX `DOpticsTDC`/`NOpticsTDC` on UZO, night and
  attack periscope (785,0 1144x274, `VertSlide=222`), the TDC page's `TDC` group
  (`HorizSlide=1095`), `Angriffscheibe` (`VertSlide=744`), `Group shortcuts`
  (`HorizSlide=-24`). Reading: collapsed by default, open while the pointer is over the
  sliver or the open panel. Confirmed for the stock pieces (observed), Likely for the mods'
  panels (same keys; with it the stock buttons are uncovered on all three sets). OAE's
  navigation map `… Handle menu` BitmapArrays with child templates are draggable pull-outs,
  not slides (Unknown, not bound).
- **GWX big compass overlays**: GWX nests `Group feedback` (1150,230 640x640) and `Large
  Compass` inside the bottom strip's `Group feedback`, far above the strip, without slide
  keys; read as overlays the strip opens on demand and hidden by default (Likely).
- **GWX HUD strip pictures** (2026-12-12): two check boxes in `Group messages` carry the
  strip's art: `Dials switch` (910x198, `CheckBoxWidth=910`, i.e. the box is the whole item)
  with `gwx_dials_0`/`_1` (dark and lit faces of telegraph, rudder with `Hauptruder`, compass
  ring and depth gauge, plus two small buttons; the dark one has a translucent band, alpha
  105), and `Icons switch` (942x130) with `gwx_icons_0`/`_1` (the log's icon plate). Slots
  `0,0,1,0 | 1,0,1,1` by (state, checked); slot 2 (normal, unchecked) is the lit picture,
  as in the observer's side-by-side screenshot with GWX (2026-12-12). The dial groups
  (`Throttle`, `Rudder`, `Heading`, `Depth 25/200`, in `Group feedback`, which comes first
  in the file and so lies in front) draw their scale overlays (`*_m`, `*_s`) and needles
  over that picture; `Rudder` has no face of its own. Tooltip string 5008. Confidence:
  Likely. The strip's other backings `Bkgr block 1–4` use `BarBkgrTransp.tga` (4x4, 32-bit,
  descriptor without alpha bits, every texel 0,0,0,0): transparent (observed: no box);
  the 50 % dark panels are `bkgr.tga` (`Bkgr msgs`, `Bkgr dials`, `Bar dials`).
- **32-bit TGAs without alpha bits** (census of all three sets, 2026-12-12): stock 2 (both
  graded alpha), OAE 30 (13 all 255, 1 all 0, 16 graded), GWX 10 (2 all 255, 1 all 0, 7
  graded). The interface decodes their fourth byte as alpha (`assets::decode_tga`); the
  all-zero ones are the transparent dial-bar backings above. Likely.
- **Anchoring at very wide aspects** (the observer's side-by-side screenshot with GWX,
  2026-12-12, about 2576 px wide, measured): the bottom strip pieces (`Group messages`
  394–1205, `Group feedback` 1154–1867) and the `Title` sit at the centred canvas's offset
  (about 330 px); `Group shortcuts` (x −1) at the left edge; the chart tabs (`Charts`
  1860–1921, nested in `Group messages`) and the chronometer `Dial` (1890–2207) at the
  right edge, the sheets running off-screen so only their labelled left strips show. Read
  as: pieces reaching a canvas edge stick to it, the rest move with the centred canvas.
- **GWX renames** the observation periscope page `Page night periscope` (same page id
  0x2B) and its night lighting group `DimmedLight` (stock `RedLight`); the frame art is
  `Background` with a transparent lens as in OAE.
- **Target markers**: `SeaTarget` / `AirTarget` StaticBitmaps (the two halves of
  `target.tga`, 16x16) on the optics pages are target designation marks the engine
  positions; the layout parks them inside the view (stock binoculars 103,335), where they
  showed as a stray gun icon. Hidden until a target is designated (Likely).
- **Notepad sheets** (optics `Solution`): `SolParams` rows plus transparent Buttons `Ship`,
  `Range`, `Angle on bow`, `Speed`, `Expert targeting` over them; sheet groups `Range`
  (`Ship val`, `Mast val`, `Angle val`, `Range val`, `Get angle` = the stadimeter button, 2
  states), `Angle on bow` (`AOB dial`, `AOB crt val` needle with `Display=5`, `Angle on bow
  val`), `Speed` (`Ship val`, `Time val`, `Speed val`, `Range1..3 val`, `Start chrono`),
  `Accept/Reject`. Reading: a row button opens its sheet over `SolParams`, accept/reject
  close it (Likely). Labels: strings 2001–2009.
- **Progress bars**: `RGB=fill, background` (`0xRRGGBBAA`), `Horizontal`, `Dir`; the crew
  page's efficiency bars use `0x38B173FF, 0x223E2FFF`. Drawn as a background rectangle
  with the fill fraction from the runtime value.
- **Captain's log** (`Page captain log`): one large StaticText (the log), buttons by
  string 4020–4023 (First/Previous/Next/Last), 4025 (Add Log Entry) opening
  `AddLogEntryGrp` (EditBox `LogText`, `TextMaxLen=1014`, `Ok`, `Cancel`). **Radio
  messages**: two ListBoxes (`VisibleItems=7`), an overlapping StaticText (message view),
  buttons 4030/4031 (send status/contact report) and `BackB` (GWX `BackB back to
  messages`). **Recognition manual**: groups `Cover`, `Unit`, `Unit info`, `Browsing`,
  `Critical zones`, item `Profile` (the silhouette), `Name`, value texts with labels
  2016–2022, `Selected` check, `Prev unit`/`Next unit`. Likely (names and observed pages).
- **Crew page** (`Page barracks`, 0x67): one flat page for the barracks in base and the
  crew screen at sea. Per compartment a CheckBox (strings 245–256) with a 22x22 icon at the
  same left x, a ProgressBar under it, a box frame (`BB00`), a 32x40 leader slot, and
  `petsea01` figure BitmapArrays (16x40 cells, the looks) laid out in the box (the largest
  arrangement, see `notes/content/rules/crew.md`); `crew_sign` place markers and `QSmall`
  badges at the places (each figure `0x277…` has its badge `0x276…` with the same low id,
  16x16, 8 px right and 29.3..30 px below the figure's top: at his feet; 9 cells, the
  qualifications 365.. in order; the figures `0x273…` of the base list have `0x274…`, the
  list rows three each `0x27066001..9`; all three sets, Likely 2026-12-14; observed one
  badge per figure), `comp-2`/`Snorkel` compartment overlays on the cutaways, the
  cutaway BitmapArray (`Typ2/Typ7/Typ9/Typ21` states), `Info` (date, boat) and an unnamed
  text under it (hull integrity, string 589). Base-only: the Enlist/Dismiss/Awards
  buttons, the Radio rows, crewman detail texts, the title (string 18). Which items the
  at-sea screen shows is our reading of the observation (`notes/observed/ui/stations.md`),
  Likely.
- **Text of faded items** (Likely, 2026-12-12): a Button or Scroll text with its own
  `StatesColors` and a `Color` alpha below 0xFF draws its text with the state colour's
  alpha (`Color` fades the bitmap only). Stock items so: the contact dialog's three answer
  lines (`0xFFFFFF32`) and its title (`0xFFFFFF00` scroll text), the HUD's time buttons
  `Plus`, `Minus`, `Pause` (`0xFFFFFF32`; observed legible "+", "−", "P"), the help page's
  and the in-game options' text buttons (`0xFFFFFF00`), the notepad labels below; the
  officer-menu entries with alpha 0 are hidden by the HUD anyway.
- **Contact dialog** (`Page layout` group `Group automatic target spotting`): see
  `documentation/ui/hud/contact-dialog.md`, "Contact dialog"; no frame, and its full-screen `Bkgr capture`
  is transparent in all three sets (no dimming).
- **In-game options** (`Page Ingame Options`, 0x3D): `Dialog Box` with `Game options`
  (title 3032, button `Reset default` = string 3034 "Reset default action"),
  `Multiplayer options` (title 3033, check boxes 3030/3031), `Btn Ok` (12), `Btn Cancel`
  (88). Unchanged in OAE; GWX makes the dialog smaller; the mods keep the string ids.
- **Notepad labels**: the optics' `SolParams` rows `Ship`, `Range`, `Angle on bow`,
  `Speed` are Buttons with `Display=0`, a fully transparent `Color` and their own
  `StatesColors` (`0x111111FF`): the labels are drawn in the state colour alone (dark, as
  observed); their `… val` texts hold the values. The tick of the `Accept/Reject` group
  is the card's accept. No realism switch near it in the data.
- **Weapons page** (`Page torpedo`, G40): `AutoLoading` CheckBox (string 29); groups
  `ForeTorpedo` (bow tubes `Torpedo4_1..6`, bow reserve `Torpedo6_1..17` in three columns
  from the right, a `BackTorpedo…` plate under each slot, tube plates `0x6F8E8E`, reserve
  plates `0x585858`, lamps `Tube I..VI` on `coning.tga` in three cells grey/red/green,
  labels 618/620/621), `AftTorpedo` (`Torpedo3`, `Torpedo3_1` stern tubes, `Torpedo5`,
  `Torpedo5_1` stern reserve, lamps `Tube I..II`, label 617), `ExternTorpedo`
  (`Torpedo1`, `Torpedo1_1..3` stern-side containers, `Torpedo2`, `Torpedo2_1..7`
  bow-side containers), `TorpedoRooms` (labels 619, 616), `Description` (`TorpDesc`
  ScrollText, `TorpedoPict` 14-cell picture, `TorpedoBack`), `Submarine` (BitmapArray,
  cells by boat type), `Go`, the drag helpers `Sel`, `Sel1`, `Shadow` and the gun markers
  `S01..S03`, `A01`, `A02`, `M01`, `CT`. Slot pictures are 14-cell BitmapArrays on
  `tmstor00.tga`; cell n is torpedo type n (`[TORPEDO_TYPEn]`; type 0 silver, type 2
  yellow, matching the observed G7a and G7e). The card text is menu string 622 + the type,
  `|` separating its lines (name, propulsion, speeds, ranges, guidance, notes). All Likely
  (names, strings and the observed screen).
- **Deck gun page** `Range` item: a BitmapArray at the page's left edge (94,512, 64×256)
  with a 4×4 corner of `bkgr.tga` and tooltip string 2216 (Range); no scale is drawn in
  `deckgun.tga` and no dial entry names it. OpenSH draws its own range scale there.
- **Station title strings**: 3700–3727 (3D stations), 3740–3745 (map, attack map,
  crew/damage, orders, captain's log, radio messages). Readout strings: 2700 `Kts`, 2704
  `Port`, 2705 `Stb`, 2027 `m`, 2702 `x`, 955 `0;min`.
