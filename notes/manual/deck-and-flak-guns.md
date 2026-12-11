# Deck gun and flak guns

| | |
|-|-|
| **Status** | Confirmed (stock manual); in-game behaviour still to be observed |
| **Provenance** | Stock English game manual, printed pages 24–25 (sheet 13) and 53–54 (sheets 27–28, gun hardware), read 2026-12-11. Paraphrased, not copied. Screenshots are small greyscale reproductions. The previous first pass also cited pp. 36–37 (ammunition tutorial); those pages were not re-read for this revision. |

## Common rules (p. 24–25)
- Both gun types are usable **only when surfaced** and **only in good weather**.
- Crew must be **assigned** to operate them. Two ways, same for both:

| Method | Deck gun | Flak guns |
|--------|----------|-----------|
| A. Watch Officer | select him (lower left of screen, right-most officer), pick the **Crew on Deck** option, then the **Man the Deck Gun** order | same first two steps, then the **Man the Flak Guns** order |
| B. Crew Management screen (F7) | double-click the **Deck Casing** location | double-click the **Flak Guns** location |

- Double-clicking assigns "enough crew" to operate the guns (the number is not stated).
- Automatic gun-crew orders (fire at will, ranges, aim points, priorities) belong to the Watch
  Officer: `officer-orders.md`.
- Manual control: choose the station's icon in the upper-left of the game screen, i.e. in the
  Stations panel (`player-interface.md`).

## Deck gun station (key F10, p. 24–25)
Purpose: control the boat's deck gun from the bridge-level position.

| Function | Control |
|----------|---------|
| Enter station | Deck Gun icon / F10 |
| Zoom to optical aiming device | Tab (toggles) |
| Traverse (turn left/right) | Left / Right cursor keys, or mouse |
| Elevation / range (long vs close) | Up / Down cursor keys, or mouse |
| Fire | Space bar |

- In the optical aiming device, the **vertical scale on the left edge** shows the gun's
  current elevation **in metres**, i.e. the range setting. (Our note: the manual says
  "elevation in meters"; most plausible meaning is an aimed range in metres; ambiguous.)
- Up/down = aim at long range / close range.

### Screenshot (p. 25, upper right)
A binocular-style view: dark circular double-lens frame with thin crosshair lines and a
horizontal range scale; through it a grey sea and a smoking ship (dark smoke column rising
from a vessel on the horizon). Along the left a scale strip; at the bottom the usual HUD:
station icons at lower left, three lines of message log in the middle, three round dials at
lower right. (Layout only; text is not legible.)

## Flak gun stations (key F11, p. 25)
- **Up to three** flak gun locations, depending on boat type and version.
- Manual use: Flak Guns icon / F11. If several are present, **F, T and G** jump directly to a
  specific gun (the manual does not say which key maps to which gun; our note: likely in the
  order the guns are placed, unverified).
- Tab zooms the view of the target through the targeting device.
- Mouse: traverse the aiming device left/right; mouse also adjusts range and tracks the
  target. **Left mouse button fires** (unlike the deck gun's Space bar).
- Keyboard aiming for the flak guns is not described (mouse only).

### Screenshot (p. 25, lower right)
A flak gun mount seen from behind its barrel in open daylight with a large black smoke column
rising ahead; a circular aiming reticle with a short post is drawn on the gun; vertical
ammunition clips/rounds stand in the right foreground; a small inset picture sits at the lower
left of the frame; the HUD (icons, log lines, three dials) runs along the bottom. (Layout only.)

## Gun hardware (p. 53–54)
The manual gives background text, with few numbers.

### Deck guns (p. 53)
| Gun | Fitted to | Notes |
|-----|-----------|-------|
| 8.8 cm | Type VII, for much of the war | Not related to the famous 8.8 cm anti-aircraft guns of the army despite the shared calibre |
| 10.5 cm | Type IX | the larger weapon |

General statements:
- Auxiliary weapons; at best used to finish already-torpedoed or helpless targets.
- U-boats were fragile craft built for stealth, so against any target able to shoot back, diving
  deep and escaping was far better.
- Poor gun platforms: low in the water and prone to rolling and pitching in heavy seas.
- Fitting guns continued through much of the war and ended when they were judged to add only
  weight and drag; the advanced Type XXI was designed **without** a deck gun, for better
  underwater performance.
- A few commanders succeeded with them; the example given is a commander who sank several
  merchants with the 10.5 cm gun of a Type IX-B in a named American-waters campaign (1942).
  Against strong escort presence, gunnery would be close to suicidal.

### Machine guns / flak (p. 53–54)
Background (p. 53):
- Allied aircraft were the boats' worst enemy; with centimetric radar and depth charges, patrol
  aircraft made the Bay of Biscay nearly impassable in the second half of the war.
- Before the snorkel, boats had to transit surfaced and dive only when attacked.
- Most types were designed to carry machine guns; usually a single 20 mm.
- Type IX boats (judged more vulnerable to aircraft because of size) normally also carried a
  single **37 mm** gun: heavy, slow-firing, but much harder-hitting; occasionally used against
  shipping with some success.
- Mounts increased over the war; twin 20 mm often replaced singles. A series of Type VII boats
  got quad 20 mm and were designed to escort groups of boats across the Bay of Biscay; these
  special flak boats were "less than successful".
- (p. 54) Practical view: diving deep and avoiding aircraft was better; radar detectors, radar
  and snorkels helped more, though the guns gave a way to fight back.

| Weapon | Figures and description (p. 54) |
|--------|----------------------------------|
| 2 cm/65 C/30 | Made by a German arms firm, developed from an earlier Swiss-designed gun; fully automatic; prone to jamming; small **20-round** magazine, so frequent reloads |
| 2 cm/65 C/38 | Much improved successor; fully automatic; **40-round** magazine |
| Flak 35 Vierling | Very successful variant: four C/38 guns in one quad mount; a three-axis stabilized naval mount appeared in **1944** |
| Twin 2 cm mount | C/38 built into sophisticated twin mounts for U-boats, able to withstand **200 m (550 ft)** diving depth |
| 3.7 cm/L83 | On every major German navy combatant; unique third axis stabilizes the carriage against roll/pitch so it can track aircraft; the mounting's problems led to its abandonment in later 3.7 cm designs; in service until the last years of the war; **semi-automatic** (each shell loaded individually); about **30 rounds per minute** |

Mapping to the first-pass notes: C/30 on early boats, C/38 later, 3.7 cm on Type IX (p. 53)
(our note: the manual does not tie the C/30 versus C/38 to specific boat types or dates).

## Cross-references
- Damage and repair rules (p. 24, same sheet): see `crew-and-damage.md`; not
  repeated here.
- Career upgrades for newer flak guns: `career.md`.

## Open questions
- Manual ammunition handling (types of shell, reload times, ammo count) is not on these pages.
- Hit effects, ranges, rates of fire and damage of each gun inside the game: not stated
  (only the 20-round / 40-round magazines and 30 rpm for the 3.7 cm are given).
- Which of F / T / G corresponds to which flak position; which positions exist per boat type.
- Number of crew needed per gun; what happens to the crew when diving, bad weather appears, or
  the gun is abandoned (not stated).
- Whether "good weather" is a specific sea-state limit and whether the guns stop automatically.
- Whether the p. 25 text "elevation in meters" is a range value.
- Deck gun fire key is Space; the flak gun fire is LMB; whether the deck gun supports LMB too is
  unstated.
