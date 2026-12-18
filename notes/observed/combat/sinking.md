# Torpedo attack on a stopped armed merchant (2026-12-12)

| | |
|-|-|
| **Status** | Confirmed for what the screenshots show; interpretations Likely (marked "(our note)") |
| **Provenance** | observed by an agent playing the original stock game (2026-12-12); stock data, set-up below. |

Observed by an agent playing the original stock game (2026-12-12): stock data, default
realism (29 %, the Normal preset), 1024×768, time compression ×1 throughout. Six
screenshots (local only): the contact dialog, the UZO on the target, the tube opened, the
torpedo camera 10 s after the shot, the view 60 s after it, and the merchant firing with the
damage messages in the log. Interpretations are marked "(our note)".

## Contact dialog
- A C2 cargo ship came into sight with the boat surfaced and stopped. A modal box appeared
  over the command room: the title "MERCHANT SPOTTED!" and three lines, top to bottom "Engage
  target!", "Maintain current orders!", "Dive to periscope depth!", with a "Set as default
  action" tick box under them.
- No key worked until a line was clicked. Left alone, the box stayed up for 12 minutes; the
  game ran on behind it (the clock advanced). Whether it changes time compression could not
  be read (the run was at ×1).
- (our note) Strings, ids and positions of the box are in the data: menu strings 2670–2678,
  the HUD page's group `Group automatic target spotting` (`notes/content/presentation/menu-assets.md`
  style lookup by name). OpenSH: `documentation/game/hud.md`, "Contact dialog".

## The attack
- UZO on the merchant: 899 m, angle on the bow 89° starboard, speed 0. The tube was opened,
  then fired: the log showed the sonar man's "Enemy ship engaging us" at the moment of the
  shot, then the weapons officer's tube report and "We're under attack".
- (our note) The merchant opened fire when the torpedo was launched, not on sight.
- The torpedo missed (no hit in the 60 s after the shot). 60 s after the shot the merchant
  made 7 kn, heading unchanged (the angle on the bow drifted from 89° to 84° with the
  bearing).

## Torpedo camera
- On launch a small picture-in-picture window opened at the bottom left (about x 4–228,
  y 486–630 of 1024×768), with a close button at its top right: a camera following the
  running torpedo from behind and above, the torpedo pushing a white bow wave just under the
  surface. It still showed the torpedo 60 s after the shot.
- A small torpedo icon appeared at the top left of the screen (about x 60–175, y 10–20).
- (our note) The window matches the layout's `Page event camera` group `Event cam`
  (Pos 2,284,228,150 with a 16×16 `Close` button at 200,-14); the video options' "Event
  camera" check box switches it. The icon's source is not known (Likely the event camera's
  marker; the HUD texture `torpsh.tga` has the shape).
- (our note) OpenSH's placement of that page lands the group exactly on the observed
  window (2,484 to 230,634 at 1024×768; the layout counts `Pos` y upwards). The icon is
  not `torpsh.tga` (a black silhouette, the weapons screen's sprite shadow) but the first
  row of the torpedo sprite sheet `tmstor00.tga` (silvery body, blue-green warhead), drawn
  1:1 with the row's corner at about 54,5. More shots of the camera: `torpedo-camera.md`.

## Ten minutes under the merchant's gun
- The merchant (a stock C2, which carried a deck gun) shelled the stopped, surfaced boat at
  about 900 m for ten minutes and never closed to ram.
- The log reported, over those minutes, damage to and then repairs of: the hydrophone, the
  radio room, the diesel engines (port and starboard), the bow torpedo room, the deck gun,
  the forward deck and the watch tower. Each item was reported repaired within about one to
  two minutes.
- The boat stayed afloat and level; no compartment was lost.
- (our note) The notes' "shots every 5 s / every 15 s" are the spacing of the screenshots,
  not a rate of fire.

## Later runs (same boat and settings, 2026-12-12)

Observed by an agent playing the original stock game (2026-12-12), four more test missions
with the same British C2 and the boat surfaced and stopped, heading north:
- A stopped merchant 900 m ahead showed the sonar man's "Enemy ship engaging us" at the
  mission start, before any shot; "We're under attack", "We're taking damage" and "Hull
  damaged" followed within seconds and its funnel smoked. Stern-on at 900 m it got under
  way at once: the card read 6-7 kn and 1099 m about 85 s after the shot.
- The boat was never sunk in these runs; the crew repaired the damage.
- (our note) An armed merchant that sees the surfaced boat engages it on sight; the first
  run's "opened fire at the shot" was the same alarm (the clock shows only minutes). OpenSH:
  `ai::alarm`, `documentation/simulation/README.md` "AI".

## Open points (our note)
- The stock C2's equipment file mounts no gun at any date, yet the observed C2 fired one: the
  gun's source is not known (OpenSH's real-data test gives a stock C2 the stock Liberty's
  guns).
- The merchant's speed between 60 s and its top speed (only 7 kn at 60 s and about 200 m run in 85 s are known).

Specification used (confB, 2026-12-18): ships now gather way by twoteam/
behaviour_spec_two_team.md 1.13 (A for the law): no ramp, the screws follow the order in
about a second, a constant-power push over the speed, capped only by a non-zero `.sim`
`max_force` (none in any set's ships). OpenSH's stock C2 now makes 10.8 kn 60 s after the
alarm and runs about 376 m in 85 s (`real_shelling_merchant_gets_under_way`; before: 6.9 kn
and about 200 m with a static-thrust fit and a merchants' power ramp tuned to this
observation and to the observer's rule of thumb, both removed). The observation above stays
recorded; the spec suggests a cap explains it, but no data set holds one: a question for the
analysis team.

Specification used (round 9, 2026-12-19; twoteam/answers_round9_boat.md confB B 1.13 (A)):
no added mass, the resistance from the power, and three throttle laws (an order's, the
waypoints' fixed share, the group's station law). The alerted stock C2 flees on an order:
13.2 kn 60 s after the alarm and about 466 m in 85 s (`real_shelling_merchant_gets_under_way`).
A stock C2 from a stop told 7 kn (`real_merchants_c2_from_a_stop_by_law`): by an order 7.0 kn
after 60 s and 285 m in 85 s, sailing her waypoints 4.2 kn and 148 m, keeping station 300 m
behind a 7 kn group 11.5 kn and 425 m. The observation above (7 kn, about 200 m) stays
recorded.
- Hit rate and damage per hit of the merchant's gun; the dialog's effect on compression.

# Torpedo hits, break-up and sinking (2026-12-12)

Observed by an agent playing the original stock game (2026-12-12): stock data, realism
29 % (the single-mission default), 1024×768, time compression ×1; the boat surfaced and
stopped heading north, a C2 merchant set up in several test missions. Screenshots about
every 2 s (local only); times are seconds after the Enter key that fired tube 1 (the game
clock shows only minutes). Interpretations are marked "(our note)".

## A moving C2 broken by one torpedo
- Set-up: the merchant steamed east at 7 kn across the bow about 500 m ahead; the UZO
  card read 501 m, angle on the bow 99° starboard, 6 kn before the shot. Tubes 1, 2 and 3
  were fired at 0, 13.8 and 25.3 s.
- 31.7 s: the ship intact (553 m, 119° starboard, 7 kn); the torpedo camera showed a
  torpedo close to the hull.
- Impact between 33.8 and 36.0 s: a huge white water column and a column of fire across
  the middle of the hull, both above the masts in the binocular view; "WE: Torpedo
  Impact!". The UZO card still showed the ship (562 m, 118°, 7 kn).
- 38.1 s: the hull broken in two at the hit, smoke and fire on the break; "NA: Enemy Unit
  Destroyed"; the card blank (every field "-").
- 40–45 s: flash and smoke filled the view, then three burning pieces could be told apart.
- 53.5 s: the bow and stern sections lay over, rolling away from each other.
- 60.2 s: one section at a steep angle, the other turned its red underside up.
- 70.9 and 77.3 s: only the overturned red hull part out of the water, fire beside it,
  black smoke drifting.
- 79.5 s (external view from the boat): two small burning pieces on the horizon under a
  column of black smoke.
- The other torpedoes did not hit the sinking parts: the log showed one "Torpedo Impact!".
  No gradual list or trim before the break: the ship split, and the parts rolled over.
- No tonnage or score message and no end screen in the single mission; the log went on with
  "WE: Tube 1 ready, sir!" at 12:02 and "WE: Tube 2 ready, sir!" at 12:04 (fired 12:00):
  about 2 min per tube, one after the other.
- (our note) The impact came about 35 s after the shot, the loss about 2 s after the
  impact; "nearly gone" about 45 s after it. The card blanked with the loss, not with the
  impact.

## The hit's look, read from the same shots (our note, 2026-12-14)
Read again from the screenshots of the run above and of two torpedo-camera insets showing
hits on a stopped C2 at 500 m (same source, same day), pixel values in sRGB at 1024×768;
the impact
lies between 33.8 and 36.0 s (taken as about 35 s).

### White curtain
- At the hit (an inset taken at the moment of a hit at 500 m): a low white burst at the
  hull's side, under half the masts' height.
- About 2 s after a hit (inset): a tall white fan about twice the masts' height, about as
  wide as it is tall at the top.
- At 36.0 s (binocular view, 562 m): a wall of white water hides the hull's side from the
  waterline up and reaches above the top of the view; about 60 m across (against the
  masts' height); a bright white base (233, 234, 233) and vertical streaks of falling
  water higher up, the sky seen through them.
- At 38.1 s: the wall is gone; a low grey haze stands where it was.
- Reading: the curtain rises within 1–2 s, stands about 2 s and is gone 3–4 s after the
  hit (Likely; shots about 2 s apart).

### Orange balls
- At 38.1 s (the break): a small orange glow at the break, a few metres across, under
  grey smoke.
- At 44.7 s: orange balls of fire a few metres to a deck house across, yellow at the
  core, among grey and black smoke along the middle of the hull.
- At 53.5 s: orange-yellow fires on the sections (the ship's fires).

### White-out
- At 44.7 s the whole binocular view is overexposed: the sea 96 → 228 (against 31.7 s),
  the hull's dark paint 70 → 155, the clear sky near white; the black smoke still dark and
  the fires still seen. Not at 36.0 or 38.1 s; normal again at 53.5 s. With "flash and smoke
  fill the view" at 40–45 s: it lasts some seconds, from about 5 s after the impact.
- Reading: an overexposure of about 2.5 stops rather than a white veil (dark things stay
  dark); its cause is not known (Likely).

## A hit that did not break the ship
- A stopped C2 broadside 500 m ahead: a hit about 31.6 s after the shot, the water column
  at the stern end of the hull. The ship stayed afloat and steamed on, smoking. Its slow
  sinking was not watched.
- Another stopped C2 at 300 m: the torpedo ran along the hull below the waterline without
  exploding (a miss).

## Open points (our note)
- What the third burning piece at 40–45 s is: the models have two hull halves only
  (`notes/formats/dat/README.md`, "Hidden hull halves"), and a broken ship splits into bow and
  stern halves only (observer input, the observer, 2026-12-12, from play). Re-read against the
  shots: at 60.2, 70.9 and 77.3 s a tall fire stands at the waterline next to the hull
  parts, mirrored in the water, and at 79.5 s fire burns at the sea surface under a black
  column after the hull parts have gone; at 44.7 s smoke and flashes are spread along the
  middle of the hull. The likeliest reading is wreckage thrown out by the blast trailing
  fire and smoke, then oil burning on the water by the wreck (a guess; the shots do not
  show a piece in flight).
- Whether the break depends on the keel zone alone (`notes/content/rules/damage-zones.md`)
  or also on its armour level; how a merchant sinks after a hit that does not break it.
- The reload time at other realism settings (`RealisticReload`, on in Hard and Realistic).

## OpenSH against it (our note)
- The fires are the simulation's burning zones (`documentation/simulation/fires.md`),
  each playing the data's fire effect its zone links (`#Fire_small`, `#Fire_big`), so a
  ship afloat burns at each zone that caught fire (the sink test's C2 with GWX data at
  45-300 s after the hit: three fires along the deck, the hull afloat). Read at the data's
  sizes the packs' big smoke is a wall of puffs 30-300 m wide; drawn at 0.6 of that and
  thinning with age it makes one plume per fire, leaning downwind and merging above the
  ship, still blacker and smoother at the fringes than the screenshots' brown-grey wisps
  (our sprites keep only a texture's detail, not its colour).
- Flames: the packs' fire texture is an orange fireball; at three times the data's size
  they come out a deck house across as observed. The fire light is orange and short.
- The data's debris library holds eight box-shaped kinds of 1.7-3.9 m at scale 1, no
  scale in their nodes (`opensh_app` real test
  `real_sprites::debris_kinds_are_metre_sized_boxes`), larger than the pieces seen here;
  OpenSH draws them at 0.4 of that, floating low, more of them, washing out along the
  waterline and left on her track (`documentation/rendering/sinking.md`, "Debris"). The
  GWX library also has object particle generators for explosion debris
  (`notes/formats/controllers/dat-particle-generator.md`), not drawn.
- The capsize is one of the simulation's loss kinds (`LossMode::Capsize`: list past the
  deck edge or a negative stability); whether a merchant hit amidships capsizes is the
  simulation's choice, not the renderer's.
- The hull marks' sizes are the data's (`VisualDamage`: 3-10 m radius on a merchant),
  in line with the holes several metres across seen here.
- The observer's picture of ours (2026-12-16, a burning merchant at dusk): about 25 small
  fires in a row along her waterline and beyond her stern, covered by one opaque black ball
  about three ship lengths wide and as high; each fire a small hard white cone (blown-out
  white with a tan edge), all alike. Reproduced headless (`tools/local/effects5/fire-*.png`,
  local; OAE's big smoke grows past 100 m and lives 50 s, the stock oil fire's flames summed
  tens deep). Since: fires near each other share one column's worth of smoke, wide puffs
  thin out, the flames' summed glow is capped and they vary and flicker
  (`documentation/rendering/sinking.md`, "Fire"); the OAE plume is a smaller leaning column,
  the flames orange.
