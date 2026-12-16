# Station keys, surfaced bridge and UZO (as observed, 2026-12-12)

| | |
|-|-|
| **Status** | As [stations.md](stations.md): Confirmed (observed) for what is visible; interpretation marked "(our note)" |
| **Provenance** | Observed by an agent playing the original stock game (2026-12-12), see [../README.md](../README.md). |

Part of [stations.md](stations.md) (the station screens of the 2026-12-11 screenshots).

## Station keys in a mission started submerged (2026-12-12)

Observed by an agent playing the original stock game (2026-12-12): stock data, default
realism, 1024×768, a stock single mission with a Type VIIC that starts **submerged at about
12 m**; one shot per key, 4 s after pressing it.

| Key | What it shows |
|---|---|
| (start) | the command room, still dark for the first moments after loading |
| F2 | command room looking forward: the planesmen, depth and pressure gauges |
| Shift+F2 | command room from another spot (free look), periscope column in front |
| F3 | attack periscope: round eyepiece (black here), stopwatch, data panel and controls on the right |
| F4 | the same attack periscope: the bridge cannot be manned submerged, the view does not change |
| F5 | navigation map |
| F6 | attack map with the attack instruments |
| F7 | crew management: cut-away boat with every compartment and its crew |
| F8 | mission orders paper with Briefing and Orders (full screen: the bottom bar is hidden) |
| F9 | radio room (wooden cabinets, a bunk) |
| F10, F11 | still the radio room: deck gun and flak are not available submerged |
| F12 | external free camera at the surface; the submerged boat not in sight. `<` puts the camera beside the own boat, `>` on the next ship; the arrow keys orbit while held. **Superseded by the observer's account** (2026-12-13, `../presentation/external-cameras.md`): F12 alone is the free camera over the fore deck and `,` then gives the ship camera on the boat; where this row differs, the account wins |

In every view but F8 the bottom bar stays: crew portraits, message lines, boat silhouette,
telegraph, rudder and depth gauges and the time-compression box. The surfaced views follow.

## Surfaced bridge, deck gun and flak (2026-12-12)

Observed by an agent playing the original stock game (2026-12-12): stock data, 1024×768, a
Type VIIC surfaced and stopped in calm weather; positions are screen pixels.

- **F4 bridge**: first person at the tower's front: the UZO column with its binoculars
  straight ahead, the tower rim across the lower third, the bow beyond it; the horizon at
  mid-screen and level. Title "BRIDGE".
- **F10 deck gun** (zoom 1×): first person at the gun, looking forward along the deck; no
  sight frame. A small red translucent cross at the screen centre: four 1-pixel arms 12 px
  long, starting 8 px from the centre. Right, low: the four shell pictures SS, AA, HE, AP
  (AP highlighted: the gun's loaded kind), under them a white bar (x 904..1000, y 580..588)
  and two numbers, "1" in white at the left (rounds ready) and "40" in grey at the right
  (rounds of the loaded kind aboard). Title "DECK GUN".
- **F11 flak**: first person behind the 20 mm gun on the tower's platform looking aft over
  the wake, the ring sight between the shield plates; shells: only AP lit; the numbers
  "40" and "1000". Title "SECONDARY FLAK GUN". F11 again did not change the view (one flak
  gun).
- The horizon stays level in all three.
- Framing (compared 2026-12-13 with OpenSH's renders of the same stations at 1024×768): the
  bridge's UZO column is about 122 px across (OpenSH 130), the tower rim's joint at the
  right at x 735 in both; the deck gun's sight ring at (278, 355) (OpenSH (271, 352)) and
  the deck's right edge at x 688 on y 640 (OpenSH 690). So the deck stations' 75° is the
  horizontal field of a 4:3 screen, not the vertical one of the rooms
  ([../../formats/interior.md](../../formats/interior.md), "Cameras"). The flak view could
  not be compared at first (OpenSH's eye stood elsewhere); compared 2026-12-15 with the
  eye at its `.cam` place ([../../formats/cam.md](../../formats/cam.md), `EditObjPos`):
  the ring sight between the shield plates at the centre, the barrel from the lower left
  away along the view, as observed.

## UZO with a target (2026-12-12)

Observed by an agent playing the original stock game (2026-12-12): stock data, 1024×768, a
Type VIIC surfaced and stopped, a merchant stopped broadside about 900 m ahead.

- The lens shows a dark reticle: a horizontal ruler at y 176 across the whole lens, ticks
  down every 11.45 px (long ticks every tenth), the centre line at x 388 from top to bottom,
  and a vertical ruler at x 216 with ticks to the right at the same spacing.
- Bearing strip (the page's `Compass` item, 304..473 × 198..214): black figures "340 350 0
  10 20" centred on the aim, fading out towards both ends; ticks every 5° below.
- The paper card right: SHIP (class name), RANGE (m), ANGLE ON BOW (e.g. "90Stb"), SPEED
  (Kts), filled before any lock. Below: GYROANGLE counter, FORE TUBES I–IV and AFT TUBES V as
  round green lamps (loaded), LOCK and FIRE knobs, the stopwatch at the top centre.
- L (lock): a small green triangle at the crosshair, on the target's waterline.
- Tube I's lamp has a yellow ring (the selected tube; the shot before Q already shows it).
  Q (open tube): message "Opening tube 1!"; Enter (fire): the lamp turns red.
- The card's tick (accept) passes its data to the torpedo computer; without it the
  computer keeps its previous (or zero) inputs.
- Weapons screen (I in the command room): the boat's side view, an "Auto Loading" tick top
  left, bow tubes and bow reserves right, stern tubes left, external reserves above the
  hull, stern reserves below; G7a drawn silver, G7e yellow; a click on a torpedo opens its
  card bottom left (name, propulsion, speeds, ranges, guidance, notes). The bow room's
  extra reserves sit on red plates.
