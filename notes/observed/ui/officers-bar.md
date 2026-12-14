# Observations: the officers' bar and its order rows

Source: the observer, 2026-12-14, screenshots of the original stock game (unmodified
install) and the observer's statement. Parts the observer marked as estimates are marked
*estimate*. The data decides where it has the answer (the layout's `Group officers`, the
menu strings).

## Screenshots (the original, stock)
- Sonar man selected: above the six portraits a row of three square order icons, 1:1
  cells of the order sheet: a notepad (report), dotted circles (hydrophone), a point with
  sound arcs (sonar). The faces match the data's portrait cells (CE, NO, WP, two men with
  headphones, the watch officer in a cap).
- Watch officer selected, inside the boat: his portrait lit (capped officer, sixth slot);
  six order icons (crosshair target, deck-gun crew, shells, deck gun, flak gun, ship
  silhouette); the hovered icon framed orange, its name "Nearest visual contact" in the
  menu font on the strip above the row. The boat's depth on that shot is not known.
- OpenSH before the fix (same day): the sonar man's three buttons showed the whole order
  sheet squeezed into each button (tiny blurred glyphs); the watch officer's portrait was
  dark (submerged, the watch officer had gone below with the watch and counted as off his
  post).

## Statement
- Six portraits left to right, tags from the menu strings 609–614: Chief Engineer (CE),
  Navigator (NA), Weapon Officer (WE), Sonarman (SO), Radioman (RA), Watch Officer (WO).
  Left click opens his orders; right click goes to his station.
- CE: Propulsion (standard/recharge, rig for/secure from silent running, raise/lower
  snorkel); Dive modes or Maneuvers in the same slot (knuckles port/starboard and double,
  decoys); Emergency (crash dive, blow ballast); Periscope depth (direct); Reports (fuel,
  battery, compressed air, CO2).
- NA: Plot course (to the map); search patterns 1–3; reports (max range at current speed,
  time and range to course end, depth under keel, weather); return to course.
- WE: Torpedo attack (identify target, solution, fire); choose target (nearest ship,
  warship, merchant, recommended); solution on map; weapons management.
- SO: Report (repeat last, nearest contact, nearest warship contact); Hydrophone (normal
  sweep, follow nearest sound contact, follow nearest warship); Sonar (estimate/precise
  range).
- RA: Report (contacts, send contact report, then weather or patrol report in the same
  slot); Request or Radar in the same slot (radar once fitted); Gramophone or Radio in the
  same slot.
- WO: choose deck-gun target; Crew on deck or Torpedo attack in the same slot (man deck
  gun, flak, both, send up the watch); weapons management; deck gun (fire at will/hold,
  short/medium/long, aim point); flak (fire at will/hold, ranges, aircraft priority);
  Nearest visual contact or Reports.
- *Estimates*: speed/heading/depth work with nobody at a post; extra orders need a man
  there. Recharge needs surface or snorkel depth; snorkel orders a snorkel and about 10 m
  or shallower; decoys the launcher; silent running caps at Ahead Slow and stops reload
  and repair. Course reports and return to course need a plotted course; depth under keel
  pings. The realism option "No Weapon Officer assistance" (2326) removes identify and
  solution (2356). The sonar man hears only submerged; the Sonar group only with active
  sonar. Radar group once fitted; radio at surface/periscope/snorkel depth. Deck work
  needs the boat surfaced; guns need fitting and ammunition; no deck gun, empty group.
- The man shown is whoever holds the post on the crew page. An empty post or a man out of
  action: the extra orders are refused with the matching line of 4970–4975 (helm, charts,
  weapon officer, radioman, sound station, watch officer). The original often shows the
  helm line 4970 for any empty post; OpenSH is to use the matching line. Fatigue,
  qualification and wounds change performance; the post still counts as filled.
- OAE and GWX keep the six portraits and the layout; equipment dates move the "or" slots.

## Against the data (our note, 2026-12-14, an agent reading the three sets' files)
- The "or" slots: in each set's layout (`data/Menu/menu_1024_768.ini`, `Group officers`)
  the second button of a slot is transparent (`Color=0xFFFFFF00`) and opens nothing: "CE
  Dive modes" (2802), "RO Request" (2901), "RO Radio" (2903), "WA Torpedo attack" (2931),
  "WA Reports" (2936) have no order row under `Group orders` in stock, OAE or GWX, and
  "Send weather report" (2907, `0xFF000000`) is a transparent entry of the radioman's report
  row (GWX has none). No equipment table or date in the data names these buttons. The data
  thus gives each slot one usable entry; the statement's switch by equipment and dates
  cannot be read from it (the radar's own presence, by the fit's dates, still decides
  whether its row has orders).
- The radio room (compartment 1) has two places and every roster of the three sets puts two
  radiomen there (`NrComp=1`, no officer `Index`): the data gives the sound man and the
  radioman no post of their own beyond the room; which place is whose is not in the data.
- The basic orders: the observer's screenshot of 2026-12-13
  (`notes/observed/crew/crew-screen.md`) shows a speed order refused with "No officer at
  helms station!" while the CE, NO and WP were all away; the stock manual (p. 28) and the
  first statement above said speed, heading and depth work with nobody at a post. The
  observer's correction (2026-12-14, below) takes the screenshot over both: **the
  screenshot decides**; the manual's p. 28 is the manual's claim, not the game's behaviour.
- How the refused speed order was given is not recorded. In each set's layout the CE's
  rows hold no speed order (stock's `Speed dials` and `Direction dials` / `Depth dials`
  under "Helmsman orders" are transparent and open nothing), so in stock a speed order
  comes only from the HUD's dials, a typed dial value or a key; and the CE's portrait was
  dark on that shot. Our reading: the original checks the direct controls too; OpenSH
  refuses helm orders from every control (*Likely*).
- The data's lines for the other checks: 4408 "We have to surface, sir!", 4812 "Could not
  send report!", 654 "No more ammunition!", 715 (crew outside while submerged); which of
  them the original uses for these orders is not observed. The equipment lines of the
  correction below (4414, 4417, 4522, 4523, 4909, 661) and 4970–4975 are in all three sets'
  text tables (GWX words 4970 "The required station is unmanned!", OAE and GWX word 661
  for the flak guns).
- Silent running (stock manual, p. 29): Ahead Slow set and kept as the maximum, torpedo
  loading and repairs stop. Snorkel (p. 28): 10 m or shallower; the data's per-class
  `SnorkelDepth` (GWX VIIC 12 m) decides in OpenSH.
- The sound man hearing only submerged: OpenSH's hydrophones listen only within their
  set's listener heights (`MinSensorHeight`/`MaxSensorHeight` where the set's data gives
  them; OpenSH's player set defaults to a keel below 8 m, *ours*); whether every set's data
  gives such limits was not checked here.

## Correction (the observer, 2026-12-14, statement)
- The recorded screenshot is right and outranks the earlier "always works" and the manual.
  When an order's post is empty or its man out of action, the order is refused with a
  spoken line and nothing happens. Speed, course, rudder and depth orders given through
  the officers or the order panels belong to the Chief Engineer's post; with nobody there
  they are refused. Lines (stock): 4970 helm, 4971 charts, 4972 weapon officer, 4973
  radioman, 4974 sound station, 4975 watch officer. As far as the observer can tell the
  original shows 4970 for every refusal; OpenSH keeps each post's matching line (the
  helm's is 4970, so speed, course, rudder and depth refusals read as the screenshot).
- Unknown to the observer: whether the bridge controls (telegraph, rudder and depth
  dials, keys) bypass the check (our reading above: they do not).
- The "or" slots: the one visible button stays. For missing equipment the original keeps
  the full order row and the officer refuses aloud; no empty rows. Lines (stock): decoy
  launcher 4414 "Decoys not available!"; snorkel 4417 "Snorkel not available!"; deck gun
  4522 "No deck gun available!"; flak 4523 "No flak gun available!"; active sonar 4909
  "Sonar is off!" (the observer's best match); radar: no line, the order does nothing,
  silently; too few men at the flak 661 "Not enough crew for managing this flak, sir!".
