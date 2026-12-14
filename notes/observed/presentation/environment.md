# Environment rendering (sky, sea, light, night, underwater) as a reference

| | |
|-|-|
| **Status** | Confirmed (observed) for what is visible; interpretation marked "(our note)"; colour samples are measured |
| **Provenance** | User screenshots of the running original game (stock, with the version label shown in the menu, and the compatibility fix), 2026-12-11, 1920×1440, JPG, analysed 2026-12-11. 28 shots, black-box only (no data read except our own `notes/formats/env.md` and a re-parse of the stock Atl EnvColors table for the comparison). Pixel colours sampled from the JPGs (5×5 to 21×21 box averages, JPG-compressed, so ±3). Screenshots: `tools/local/observations/2026-12-11/environment/` (local only). |

Open-sea scenes of the player's boat in the external camera, at several clock times, plus
underwater views and a torpedo launch. File names are capture timestamps (`20-32-12` etc.).
HUD clock is in the bottom-right corner. The 3D view fills the whole window; the bottom HUD bar
(y 1195-1440) is translucent and shows the scene colour through it (dark teal by day, warm at
sunset, near black at night). Which region table (Atl/Med/Arct) and weather index the mission
used is not known; sampled values are compared with the stock Atl table (our note).

## Shots
| Shot(s) | Clock | Content |
|---------|-------|---------|
| 20-32-12 | 16:50 | Surfaced boat, camera ~10 m up and abeam; thin hazy overcast, no sun in view, flat horizon, a few tiny ship/mast specks at far left. |
| 20-32-14, 20-32-20 | 16:50 | Camera ~1-2 m above water, looking at the sun. Sun disc with halo, low flat coast with conifers at the horizon, wide silver sheen on the sea. |
| 20-32-16 | 16:50 | Camera pitched up at the sun (zenith view), no sea. |
| 20-32-22, 20-32-23 | 16:50 | Away from the sun: denser blue-grey cloud streaks, dark sea, coast with trees at the left. |
| 20-32-25 | 16:50 | Low camera, hazy pale sky, tiny objects at horizon, speckle noise on the far water. |
| 20-32-29 | 16:50 | High camera (~40 m) looking down at the boat and the coast; sea in steep view. |
| 20-32-47 | 19:35 | Sunset: sun just above horizon, six ships in silhouette on the horizon, warm sheen on the sea ("EXTERNAL VIEW" label). |
| 20-32-49, 20-32-50 | 19:35 | Away from the sun: blue zenith to mauve/pink horizon, pink cloud streaks, dark violet sea. |
| 20-32-56 | 19:35 | Underwater at 12 m looking up: surface from below, boat at left, bright mottled patch. |
| 20-33-01 | 19:35 | Camera at the surface towards the sun at the horizon; fired-tube message; torpedo picture-in-picture window (bottom-left), ships on the horizon with thin smoke. |
| 20-33-07, 20-33-13, 20-33-18 | 19:35 | Underwater beside the boat: air bubbles from the tube area, stern/screw, torpedo window. |
| 20-33-19 | 19:35 | Underwater, looking away from the boat: plain deep fog gradient. |
| 20-33-24 | 19:35 | Torpedo camera, letterboxed full-screen (black bars top 180 px, bottom 180 px). |
| 20-34-07, 20-34-10 | 16:50 | Submerged boat seen from underwater at ~5 m depth: surface above, sea floor visible below; bubbles/particles above the hull. |
| 20-34-44, 20-34-52 | 01:17 | Night in the harbour: stars, lit windows, cranes, lamp halos, boat hull barely visible. |
| 20-35-41, 20-35-42, 20-35-47 | 01:20 | Night at sea, 16 kts: lighthouse on a mole, boat silhouette with pale wake, stars, second lighthouse at right. |
| 20-36-49 | 06:07 | Pre-dawn, boat seen from astern at 13 kts with bow/stern foam; uniform dark blue-grey sky. |
| 20-37-13 | 06:16 | Early dawn: sky lighter, dark band at the horizon, boat a black silhouette with a thin wake. |
| 20-37-46 | 07:17 | Sunrise: sun disc just over the horizon, orange sky, boat lit from behind. |

## Rendering findings by topic

### Time of day and sun
- Clock times seen: 16:50 (sun high, white), 19:35 (sun a few degrees above the horizon, warm),
  01:17-01:20 (night), 06:07 (pre-dawn), 06:16 (dawn blue), 07:17 (sun on the horizon, warm).
  (our note: sun altitude estimated from the screen position of the disc, 19:35 about 5-8 deg,
  07:17 about 1-3 deg; the date/latitude of the mission is not known.)
- **Sun disc**: a bright round disc (about 80 px across at 1920 px width) clipped white
  (255,255,255 by day, 255,255,196 at sunrise, near-white-yellow at sunset), inside a soft
  radial halo/bloom 400-600 px wide and a faint **vertical streak** (a thin ray rising above
  and below the disc, no horizontal one). By day the halo is pale blue-white
  (sampled 208,225,235 at +250 px, 189,209,223 at +500 px); at sunset it is yellow to orange
  (254,255,212 at +100 px, 245,220,189 at +250, 200,181,165 at +500); at sunrise
  (236,183,130 at +150 px, 186,145,110 at +400). No lens-flare ghosts.
- The sun is a sky-dome feature that stays visible low over the horizon; ships stand in front
  of it correctly (20-32-47).
- No moon was seen in any night shot.

### Sky
- The sky is a dome with a fisheye-mapped texture (consistent with `SkyColors_*.dat`, see
  `notes/formats/env.md`): clouds appear as soft, elongated streaks that converge
  radially towards the zenith (20-32-23, 20-32-16), with no parallax, no sharp edges and no
  moving geometry. Clouds are thin altostratus/cirrus type, never cumulus.
- The cloud density depends on the view direction: towards the sun the sky is pale and almost
  uniform (20-32-12, -14, -25), away from it there are darker blue-grey cloud banks
  (20-32-22, -23, zenith 112,139,161 vs 219,236,249 near the sun). So the dome texture is
  not uniform; the sun side is brighter and hazier (our note).
- Day gradient: zenith bluer/darker (136,154,179 near the sun side; 112,139,161 on the cloudy
  side) to a pale horizon (about 165,177,187 at the horizon, 190,208,219 mid-sky).
- Sunset gradient (19:35): blue zenith (67,104,128) via grey-teal to a warm orange-pink glow
  around the sun, pink cloud streaks, and **a mauve band 30-40 px tall directly on the horizon**
  (121,111,120) with a visible hard lower edge (20-32-47, 20-37-46, also 20-37-13 as a dark blue
  band). It looks like the lowest ring of the dome (the dome rim lies slightly below the
  horizon, `notes/formats/env.md`) with its own colour (our note).
- Night: sky is near black (4,5,7) with **white point stars** (1-2 px dots, grey-white up to
  about 212,213,215, roughly 15-60 visible per frame in the upper half, constant brightness, no
  twinkle seen in stills). The stars stay fixed relative to the sky (they rotate with the
  camera, not with the screen). Only a very faint blue lift near the horizon (9,17,24).
- Pre-dawn 06:07: the sky is a uniform dark blue-grey (36,49,62) from zenith to horizon, a few
  very faint stars (dots just brighter than the sky); no gradient, no horizon line.
- 06:16: gradient from (76,97,111) zenith to (104,124,135) low; a dark blue band at the
  horizon darker than both the sky and the sea.
- No rain, snow, fog banks or storm clouds are visible in any shot. All weather seen is
  "light haze with thin cloud".

### Sea surface
- **Colour** (steep view, 20-32-29 from 40 m up): near (36,55,61), mid (44,62,69), i.e. the
  base water colour is a dark teal. It brightens with grazing angle towards the sky colour
  (Fresnel-like): same scene at the horizon (151,163,173), see below.
- **Waves**: low swell with a wavelength of roughly 10-30 m and an amplitude of well under a metre
  plus fine ripples; the swell is clearly shaped (broad rounded humps with soft troughs, 20-32-14,
  20-37-46); the silhouette at the horizon stays flat (our note: the surface reads as a
  normal-mapped plane with a small geometric displacement; an inference about the technique,
  not visible as such). The sea at 19:35 and 07:17 shows
  larger, smoother rolling swell than at 16:50, where it is choppier (our note: wind/sea state
  may differ per mission; no value readable).
- **No whitecaps**: no breaking-wave foam anywhere on open water. Foam exists only in wakes,
  bow waves and spray.
- **Reflection of the sky** is clearly present: the sea carries the sky's colour and brightness
  (grey-white sheen below the hazy sun at 16:50, orange-yellow below the sunset/sunrise sun) and the
  reflected cloud texture shows through the ripples. At the horizon the water has nearly the
  same colour as the sky (no visible seam in hazy daylight shots, 20-32-12: sky 162,172,182 vs
  sea top 132,146,155).
- **Sun glitter**: a wide, soft, diffuse glare lobe under the sun (not a sharp disc image);
  by day neutral white to silver (219,220,214), at sunset/sunrise a warm column widening towards
  the camera (246,229,198 up to clipped 255,255,198; 211,191,159 at sunrise), modulated by the
  ripple normals into streaks and patches.
- **Reflection of objects**: none visible for distant ships and land (6 ships on the horizon at
  20-32-47 have no mirror images), nothing for the coast. Near the boat there are dark smeared
  patches on the water at the hull (20-37-46, 20-32-12), which look like a distorted reflection or
  shadow of the hull cut up by the waves (Likely, not conclusive). So (our inference) the reflection is sky-based
  (a texture lookup) and not a full planar mirror of the scene (consistent with the `reflex_*`
  map in `notes/formats/env.md`; the `Reflection=true` controller flag may still act on near objects).
- **Aliasing**: at grazing angles the far water shows dark sparkle dots / noise (20-32-14,
  20-32-25 around the horizon): the fine ripple detail is not filtered with distance.
- **Transparency**: the surface is opaque from above in all shots; no sea floor or submerged
  hull is visible through it from outside (the 5 m boat in 20-34-07 is seen only from below).
- **Distance blend**: the sea fades smoothly into the fog/sky colour with distance (20-32-29:
  steep 37,56,63 -> 67,85,95 -> 114,129,140 -> 151,163,173 -> 164,174,184 at the horizon).

### Horizon, fog and haze
- The horizon is a clean line (sea meets sky dome) at all times; no mist wall. The distance blend
  of the sea in daylight is soft; objects at the horizon (land strip, ships) keep a readable
  silhouette; a low coast with trees at several km is bluish grey and low contrast but visible
  (20-32-14).
- Land (20-32-14, -22, -29): flat green-brown coast, rendered as a thin textured strip with
  billboard-like conifers and broadleaf trees; sand-coloured beach line; looks low-poly and
  fades into haze at the far end.
- **Fog colour equals the horizon colour of the sky**: the daylight horizon (165,177,187 at 16:50,
  samples 162-168,172-181,182-191) matches stock `FogColor` 166,176,187 (alt 45 and 15). Hence
  "fog" is not a separate coloured wall; sea, land and ships are blended towards the colour the
  sky has at the horizon (our note).
- Far ships are not hidden by fog: ships at the horizon in 20-32-47 stay dark silhouettes (their
  colour is not fog tinted, only low in contrast against the bright horizon).
- Draw distance: effectively to the true horizon (many km); no pop-in or clipping seen. Exact
  value not measurable.

### Lighting on models
- Direction: a directional sun light; the boat in daylight (20-32-12) is lit mid-grey with a
  brighter deck (125,142,149) and darker hull side (68,80,76): side lighting from the sun plus a
  bluish sky ambient; no hard cast shadows (no shadow of the boat on the water, none from the cranes
  on the quay in the earlier harbour shots).
- Sunrise (20-37-46): the boat is seen against the sun and is almost black-brown (hull 43,29,19)
  with warm rim only; the hull colour follows a **brown ambient** (stock Atl `AmbientLightColor`
  at 2 deg is 56,29,14).
- Sunset 19:35 and dawn: hulls become dark and warm/brown; at 06:16 the boat is a pure
  silhouette (black).
- Night: hulls near black (barely above the sea colour); the quay buildings show only
  self-lit window textures (window colour 163,168,138, warm white; door lamps with a warm halo of
  about 60 px radius, 63,39,23) and the yellow crane is still readable (dim yellow-brown) while
  the dark sky is 4,5,7 (our note: ambient light only; no point-light pools on the ground).
- Light sources at night: the lighthouse lamp is a white glow sprite (155,155,151 core, a soft
  halo of about 40 px), no beam; a second lighthouse and a small distant navigation light were
  seen.
- The wake of the boat at night is **brighter than the boat and the sea**: a pale blue-white
  stripe (29,46,62 on a 9,17,24 sea; whiter at the stern, 20-35-47) - the wake and foam are
  drawn unlit or with an own colour (our note, matches `ShipWake*Color`).

### Wakes, spray and particles
- Surfaced at 13 kts (20-36-49, from astern): white bow foam fans out left and right of the
  stem and a white foam bed at the stern; foam is textured and soft-edged.
- At 16 kts (20-35-41 .. -47): a long narrow straight pale wake behind the stern, 3-4 boat lengths
  visible, faint at its far end, slightly widening.
- At sunrise (0 kts, boat still moving through, 20-37-46): dark wiggly foam/spray patches at the stern
  with white edges, breaking the glitter (our note: probably a blotchy foam sprite layer).
- Underwater: rows of small round bubbles (dots 2-6 px, white-grey; our note: probably billboards) rising from the
  tube area and the tower in curved columns (20-33-07, -13); cyan-grey turbulence puff behind
  the screw (20-33-13, -18); dark ragged flakes above the hull near the surface in 20-34-10
  (seen against the bright surface from below: bubbles/foam sheet from the wake).
- Torpedo (20-33-13 .. -24): a white bubble trail of many small round bubbles behind it, widening
  with distance; the torpedo model: grey body with a teal warhead and copper propeller.
- A small picture-in-picture window (about 420×280 px, white frame, close icon) appears at the
  bottom-left of the 3D view during the launch and follows the torpedo; its water background is a
  grey-teal gradient, lighter than the main view's.

### Underwater views
- Colour by day, 5 m (20-34-07): mid-water (60,86,100) to (62,89,108) (blue-teal), brighter near
  the surface, a vertical gradient: lighter and warmer-grey up, bluer-darker downwards. In the
  stock table `UnderwaterFogColor` is 50,84,103 for alt 45/15: matches the sample
  (about 1.15x brighter).
- **The sea floor is visible** at this location (20-34-07, -10): a flat brown-grey plane
  (68,78,80, 70,81,83) with soft darker blotches, covering the lower 45 % of the picture and fading
  into the blue fog at about y 780-830 (horizon of the fog). So the sea floor is rendered (at
  least in shallow water), with only a very soft texture, and it takes the fog colour with
  distance. Not visible in the 12 m shots at 19:35 (looking horizontally, deep colour only).
- Visibility: a boat of 70 m length is dim at 30-40 m and its ends fade by about 50 m
  (20-33-13, 20-32-56); the hull colour at 20 m is about (68,80,76) -> (50,66,75).
- The observer's side-by-side screenshot of the original stock game (2026-12-12; the academy
  navigation course at its start, 16:50 in June, a sound of relief 46; external camera under
  water beside the surfaced boat): the whole hull and the floor about 10–20 m under the keel
  in view, dark and grey-blue; far water about 15,24,29 (the hue of `UnderwaterFogColor`
  50,84,103 at about 0.3 of its brightness, darker than the 5 m shots above), the hull
  11,19,23, the floor 19,32,38 far to 32,40,43 near, no visible texture colour (grey silt).
- Colour at 19:35 (12 m): (55,73,85) horizontally, darker (27,41,53) looking at deeper water
  (20-33-19), (57,75,87) / (60,78,90) looking up. Brighter than the table's low-sun
  `UnderwaterFogColor` (40,52,57 at 2 deg), so the underwater colour at 19:35 sits between the
  15 deg and 2 deg sets (our note).
- **Surface seen from below** (20-32-56): a mottled grey-teal layer; the rippled surface makes
  radial/curved streaks (fisheye-like distortion) and a **bright vertical patch** in the sun
  direction (111,122,123 vs 60-75 around): a soft light window, no sharply defined shafts. In
  20-34-07 the surface is a dark band of small noisy ripples just above the boat and the near
  surface is brighter than the water below.
- Hull: weathered mottling like caustics (light patterns drifting on the hull, vertical bands)
  (20-33-13, -18, 20-34-10); the hull colour is strongly fogged (grey-blue).
- No visible bubbles or particles other than those listed; no fish or plankton.

### Night look
- Overall a very dark navy: sea (9,17,24) / (9,18,23-25), sky (4,5,7), a faint lighter band
  at the horizon (9,17,24 at 500-650 px) a few px tall.
- Stars (above), lit windows with additive halos, lighthouse glow sprites, bright wakes; the boat
  hull and quay are silhouettes. No moon glitter on the sea, no moon disc.
- The sea still shows the wave pattern as slightly lighter ripple streaks (sky ambient
  reflection).

## Sampled colours (RGB, box-averaged)
| Shot | Clock | Sky zenith | Sky mid | Sky near horizon / horizon band | Sea near | Sea far (at horizon) | Underwater (if any) |
|------|-------|-----------|---------|-------------------------------|----------|----------------------|--------------------|
| 20-32-12 | 16:50 | 177,196,212 | 190,208,219 | 168,181,191 (above), 162,172,182 at the line | 92,110,120 | 127,141,150 | |
| 20-32-14 | 16:50 | 219,236,249 | 208,226,238 | 205,218,225 | 219,220,214 (glare) | 183,188,186 | |
| 20-32-23 | 16:50 | 112,139,161 | 124,149,169 | 116,137,157 | 57,75,85 | 155,166,176 | |
| 20-32-29 | 16:50 | 132,153,167 | 102,119,129 (sea) | 166,176,186 | 36,55,61 | 151,163,173 | |
| 20-32-47 | 19:35 | 149,176,187 | 211,196,176 | horizon band 121,111,120; 146,130,126 below | 118,121,117 | 167,165,156 | |
| 20-32-49 | 19:35 | 67,104,128 | 101,129,151 | 151,153,160 | 121,110,120 | 158,130,126 | |
| 20-32-50 | 19:35 | 113,126,143 | 110,124,142 | 112,110,123 | 69,73,82 | 78,78,87 | |
| 20-32-56 | 19:35 | | | | | | 111,122,123 (patch) / 93,107,113 / 60,78,90 |
| 20-33-01 | 19:35 | 92,124,145 | 125,156,174 | 210,197,188 | 246,229,198 | 255,255,198 | |
| 20-33-07..18 | 19:35 | | | | | | 55-61,73-79,85-91 |
| 20-33-19 | 19:35 | | | | | | 38,54,69 top / 20,31,43 bottom |
| 20-34-07 | 16:50 | | | | | | 60,86,100 / 62,89,108 / floor 68,78,80 |
| 20-34-44 | 01:17 | 4,5,7 | 4,5,7 | 4,5,7 | 6,8,11 | 8,10,13 | |
| 20-35-41 | 01:20 | 4,5,7 | 4,5,7 | 6,13,21 / 10,19,28 | 7,14,17 | 9,17,24 | |
| 20-36-49 | 06:07 | 36,50,63 | 36,48,62 | 35,49,62 | 30,41,46 | 36,49,57 | |
| 20-37-13 | 06:16 | 76,97,111 | 83,105,118 | 92,111,124 (left 104,124,135) | 51,60,70 | 63,72,81 | |
| 20-37-46 | 07:17 | 118,136,146 | 205,193,171 | 202,161,121 / band 134,107,96 | 64,65,63 | 72,57,44 (under sun) | |

## Comparison with the EnvColors table (`notes/formats/env.md`)
Stock Atl, weather 0 (identical to weather 1) values re-read for this comparison (RGB):

| Alt | FogColor | CloudsColor | SunColor | SunHaloColor | AmbientLight | WaterLight | UnderwaterFog |
|-----|----------|-------------|----------|--------------|--------------|-----------|---------------|
| 90 | 208,226,239 | 255,255,255 | 255,255,255 | 255,230,254 | 70,85,84 | 38,57,68 | 50,84,103 |
| 45 | 166,176,187 | 255,255,255 | 255,255,255 | 132,132,132 | 70,85,84 | 38,57,68 | 50,84,103 |
| 15 | 166,176,187 | 255,255,255 | 255,255,255 | 102,83,68 | 84,80,71 | 38,57,68 | 50,84,103 |
| 2 | 98,81,90 | 175,124,122 | 250,197,171 | 252,186,88 | 56,29,14 | 33,46,52 | 40,52,57 |
| -2 | 49,62,82 | 120,99,92 | 255,79,28 | 253,193,104 | 53,30,17 | 33,46,52 | 40,52,57 |
| -9 | 43,60,74 | 69,79,89 | 0,0,0 | 0,0,0 | 32,32,32 | 29,40,46 | 21,33,43 |
| -15 | 0,2,9 | 61,69,78 | 0,0,0 | 0,0,0 | 13,19,30 | 11,20,21 | 12,21,24 |

What visibly corresponds (Likely unless noted):
- **FogColor = horizon/far colour**: daylight horizon 162-168,172-181,182-191 vs 166,176,187
  (matches alt 45/15, so the 16:50 sun was in that bracket: halo pale, not warm, fits "45");
  pre-dawn 06:07 uniform sky 36,49,62 vs -9 set 43,60,74 (about 0.85x); night sky/horizon
  (1-9,4-17,12-24) vs -15 set 0,2,9; sunset mauve horizon band 121,111,120 vs the 2 deg set
  98,81,90 (brighter in the screenshot since sky glow adds).
- **WaterLightColor = base water colour in steep views**: 36,55,61 / 44,62,69 vs 38,57,68
  (day); night sea 9,17,24 vs -15 set 11,20,21. The far sea tends to FogColor.
- **UnderwaterFogColor** day: 60,86,100 .. 62,89,108 vs 50,84,103 (within about 15 %). Night
  underwater not seen.
- **CloudsColor**: the pink cloud streaks at 19:35 (about 190,150,150) match the 2 deg set
  175,124,122; day clouds white.
- **SunColor / SunHaloColor**: white disc at day, warm halo at low sun (252,186,88 at 2 deg vs
  observed yellow-orange halo at 19:35 and 07:17); the halo is pale at day (the 45 deg set
  132,132,132 is grey-neutral, observed halo is blue-white from the sky, so the halo is probably
  added to the sky colour). Sun disc is clipped white regardless (our note).
- **AmbientLightColor**: brown-dark hulls at sunrise/sunset (56,29,14 at 2 deg, hull 43,29,19 at
  07:17) and black hulls at night (13,19,30). Fits well.
- **SunLightColor** (221,171,130 at 2 deg) is not separately readable on the boat since it is
  backlit in all low-sun shots (the lit side faces away).
- **Colours do change with sun altitude as the table implies**: day -> warm dusk -> blue
  twilight -> black, and dawn mirrors this. Every reading fell near an existing table key or
  between neighbours; the changes appear continuous (blended), not stepped (20-32-12 vs
  19:35 shots: the 19:35 underwater colour (55,73,85) lies between the 15 deg and 2 deg sets).
- **Counter-evidence**:
  - `SunReflectColor` is near black (11,13,13) at 2 and -2 deg, but the sea shows a strong warm
    glitter at 19:35 and 07:17. So the glitter colour is not this property (probably a
    multiplier of something else, or it is applied to a different effect) (Open).
  - 06:16 (dawn) is blue-grey without orange, whereas the -2 / 2 deg sets are orange/brown and
    19:35 is warm. The alt keys alone (symmetric) do not explain a cold dawn at 06:16; the
    sun may be lower than -2 at that time (between -2 and -9 the fog goes 49,62,82 -> 43,60,74,
    blue) (our note), then 07:17 is warm near 2 deg. Probably just altitude.
  - The dark horizon band at 06:16 (below fog colour) and the mauve band at sunset have no
    named property (dome rim / sky tile row, our note).
- `SunLightMultiplication` (5.0 at 90 deg) and the `UnderwaterUp/DownColor` factors cannot be
  read from the shots.
- `ShipWake*Color` (near white above water): wakes are white by day, pale blue-white at night
  (brighter than the lit scene).

## Answers to open questions of `exterior-rendering.md`
| Open question there | Answer from these shots |
|---------------------|-------------------------|
| Sea reflection env map or screen-space? | Sky is reflected via a lookup in the sky/reflection texture: sea colour follows the sky (incl. warm sunset glare, cloud streaks), no mirror images of ships or land. A near-hull dark smear exists (Likely a distorted hull reflection or shadow). A texture lookup, not a full scene mirror (Likely). |
| Moving shadows (boat on water), cloud layer at sea? | No boat/ship shadow on the water in any shot; no shadow of hull on water even in strong low sun. Clouds: yes, a thin static sky-dome cloud layer, direction-dependent density, no parallax. |
| How the water blends with the quay | Not covered (no quay in these shots). |
| Wake/foam textures at speeds | 13 kts: white bow wash and stern foam bed; 16 kts: long thin straight wake, pale blue-white at night; torpedo: bubble trail. |
| Real draw distance and fog | Effectively unlimited out to the true horizon; fog is a blend towards the sky horizon colour (= `FogColor`), soft, no fog wall; coast/ships remain visible at the horizon. Numeric distances unknown. |
| Night, rain, storm; periscope surface views | Night seen (stars, lit windows, lighthouse, bright wakes). Pre-dawn/dawn/sunrise/sunset seen. Rain, snow, storm and periscope views still not seen. |
| Sun glint | Wide diffuse glitter lobe under the sun, colour follows the sky/sun colour, no sharp mirror disc. |
| Underwater | Gradient fog, sea floor visible in shallow water, hull mottled by light patterns, surface from below as rippled layer with a bright window. |

## Open questions
- Which weather index/region table was active (the shots look like the "light haze, thin
  cloud" set); no rain/storm/fog examples (`Clouds`, `Precip`, `Fog` mission values).
- Exact sun altitude per shot (needs date/position), to read the key interpolation precisely.
- Role of `SunReflectColor` (black at low sun, yet strong glitter observed) and
  `SunLightMultiplication`.
- Dark horizon bands (dawn, sunset): which asset/property.
- Is the sea floor rendered at all depths or only shallow water? Sea floor appears at 5 m camera depth.
- Whether the stars come from a texture tile of the sky dome or from separate points; why no moon.
- Draw distance in metres; wave amplitude and sea-state dependence on weather.
- Hull-reflection smear: real reflection or contact shadow.
