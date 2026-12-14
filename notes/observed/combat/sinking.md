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
- One torpedo amidships on the stock C2: "Torpedo Impact!", then "NA: Enemy Unit Destroyed"
  2.0 s later (keel rule, `documentation/simulation/damage.md` "Damage"); the card blanks with the loss; the
  halves part, lie over to opposite sides, one overturns, the other stands steep and goes
  first; both gone about 60 s after the loss, so OpenSH runs a few seconds ahead of the
  observation at 70 s. Side-by-side shots (observation, before, after) kept locally only.
- Break and fire (2026-12-12, second pass): the break bursts again at the hit (strength 2.5)
  and three more blasts follow along the middle of the hull within 3.2 s, big blasts throw
  burning wreckage trailing smoke, fires in holds and bunkers burn out through the deck,
  flames reach about three times a fire's size (20 m for a hold fire) and a sinking
  part's fire burns on at the waterline; the keel break tears the fuel bunkers open and spills
  burning oil at the break, which burns on the sea (fires at the surface with black
  columns) after the sections have gone. Side-by-side shots (observation, before, after)
  kept locally only.
- Aftermath, hit and fires (2026-12-14, against these shots and the particle library;
  side-by-side shots kept locally only): the torpedo hit is a white column without a
  fireball (the data's torpedo explosion is white water, 226, 233, 233, and a white
  splash of 0.8 s, no fire generator), the fire coming with the break 2 s later; flames
  yellow-white with a light on the sea about three times as strong, also from burning oil
  on the water; the broken sections lose their way within seconds and the overturned
  half trims 40° by its broken end, standing high at 40 s after the loss and going
  under by 70 s; burnt-out oil leaves its black column drifting off for a minute; the
  debris and the thinning slick stay on the sea for about 23 min after the loss, and
  the external camera on the sunk ship stays at the surface over them.
- Curtain, orange balls and white-out (2026-12-14, against the readings above;
  side-by-side shots kept locally only): the hit stood as grey cloud puffs with the hull
  showing through and its drops fell until 8 s; now a white wall (a white base and
  streaks of falling water, 180–185 in sRGB against the observed 233) rising within 1–2 s
  and gone by about 3.5 s, mist after. The break's fireball was a white-yellow ball of
  about 30 m; now orange balls of about 6–12 m cooling over 2–4 s. The white-out (not
  reproduced before) now overexposes an optic trained on the ship by up to 2.8 stops from
  5.2 s after the hit for about 7 s (the sea 78 → about 200, the hull lighter, the smoke
  dark), the bridge's view hardly at all.
- Hull marks (our note, 2026-12-14, re-reading the stills): none of the shots shows a struck
  side close enough to tell scorch marks; the break-up shots through the UZO (44.7 and
  53.5 s) show the hull dark and rust-brown along its length with fire and smoke at the
  break, no distinct blot. The marks' look comes from the data (`notes/formats/val.md`,
  `VisualDamage`) and the observer's account (2026-12-14: dark scorch and dirt splotches
  where shells and torpedoes struck, growing with the damage).
- Mod packs (observer input, the observer, 2026-12-12, from play; not observed here): one
  contact hit amidships rarely breaks a medium merchant; she lists and settles over many
  minutes. OpenSH: the OAE and GWX C2 do not break on one contact hit, list 5–7° and are
  lost by flooding after 17 (OAE) and 24 min (GWX); a magnetic detonation under the keel
  breaks 98 % of the packs' merchant classes with keel boxes, a contact hit 25 % (OAE) and
  3 % (GWX); with ammunition aboard the OAE C2 breaks when the hit hold cooks off
  (`documentation/simulation/damage.md`, "Damage", keel).
- Reload: with `RealisticReload` off (the Normal preset, 29 %: the switch is on only in Hard
  and Realistic) OpenSH takes 120/792 of `load_time` × 600 s per tube (120 s for stock) and
  reloads one tube per room at a time, matching the observed 2 and 4 min; with it on, the
  long `load_time` × 600 s (guess) is kept.
