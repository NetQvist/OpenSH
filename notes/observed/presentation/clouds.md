# Clouds in the sky: what they look like

How the original game's cloud cover and the GWX sky scene's cloud banks look on screen, as
targets for `documentation/rendering/clouds.md` and `documentation/rendering/sky-banks.md`.
The data side is in `notes/formats/sky-scene.md` ("Cloud banks").

## GWX, overcast with heavy fog, low sun

Source: an agent playing the original game with the GWX mod pack (2026-12-16). Naval
Academy convoy-attack training mission, game clock 19:35, the message line reading heavy
fog (visibility 1.5–2.5 km), free camera at the water and raised; 1920 × 1080.

- Level view: the whole sky a grey-blue cover with long, pale, soft streaks and wisps
  running roughly across the view; lighter and darker bands alternate, modest contrast, no
  blue sky. Towards the horizon the cover becomes a lighter, even haze that meets the sea
  without a sharp line.
- Straight up: soft, blotchy grey-blue billows of light and dark at a large scale, no
  edges, no single cloud standing apart; turning while looking up gives the same picture.
  So the overhead bank gives a texture, neither nothing nor a uniform grey.
- Towards the sun: the sun a small crisp white disc seen through the cover, no halo and
  no rays; the cover round it only slightly lighter. The cover dims the sun little.
- Raised as far as the camera goes: the cover looks the same as from the water (anchored
  to the viewer like the sky); a pale wall of mist stands round the far sea. No cloud was
  seen from the side or from above.
- The fog does not hide the sky's streaks: in heavy fog the banks stay readable.

## GWX, overcast-ish weather (the observer's screenshots)

Source: the observer, 2026-12-16 (screenshots of the original with GWX: a burning merchant
with debris, a destroyer on the beam, the boat on the beam in spray). Long horizontal
grey-blue banks stacked above the horizon, darker than the sky behind them near the
horizon, lighter wispy streaks higher up; layered depth. In the clearer picture only faint
horizontal banding near the horizon.

## Stock, broken clouds at noon

Source: an agent playing the original stock game (daylight series, 2026-12-13; clouds 1 at
noon, the sky above the horizon). The partly cloudy sky is soft and low in contrast:
pale, thin, wispy streaks and broad diffuse patches, light grey-white on a pale grey-blue
sky, no hard edges and no dense white blobs, fading smoothly into a bright hazy horizon.

## Measured colours and what the data gives (2026-12-16)

Measured as mean sRGB of regions of the pictures above (1920 × 1080; the GWX level view's
horizon at about y 555): GWX heavy fog at 19:35, level view, upper sky 107, 131, 146, sky
above the horizon 123, 145, 159, horizon 116, 141, 156, sea 51, 67, 73; straight up 106–110,
128–132, 143–146; towards the sun 136, 156, 170.

Against the GWX colour tables (`data/Env/EnvColors_Atl.dat`, read from the bytes) at the
mission's sun height (6.8°, the convoy-attack mission's own date, place and hour run in
OpenSH): weather type 0's `FogColor` is 126, 146, 160, type 1's 82, 112, 133 and type 2's
62, 72, 80 (type 2 is 62, 72, 80 at every height from 6° up). The observed haze is type 0's
in hue and level, so this weather used the clear-weather tables (the mission's `Clouds` 1
with `CloudsRand`; our reading: the cover seen was the banks and the light cloud layer in
fog, not the overcast deck). The GWX sky picture at that hour is 90–116, 114–137, 127–150
from the top of the level view down, about the observed sky above the haze.

## Storm, noon (all three sets)

Source: an agent playing the original game with the GWX mod pack, with the OAE mod pack, and
the original stock game (2026-12-16): a test mission at noon in July, wind 15 m/s, rain,
fog and heavy cloud. Level view, sky / sea (mean sRGB): GWX 56–62, 60–71, 62–78 (darkest at
the top) / 25, 32, 34; OAE 180, 205–206, 210 / 91, 110, 113 (by far the brightest); stock
85–103, 98–114, 108–126 / 48, 59, 65. GWX's haze raised 10–20 s is 62, 72, 80: weather type
2's `FogColor` as stored. The three differ as their own tables and pictures do.

## Stock, sunset in clear air (convoy-attack mission, 19:35)

Source: an agent playing the original stock game (2026-12-16; 1024 × 768). Towards the sun:
a large glowing yellow-white sun with a broad glare and a glitter path, the sky banded
peach, pink and lilac to pale blue, thin flat stretched cloud streaks in layers (lower ones
pink-orange lit from below, upper ones grey-blue), soft and low in contrast. Away from the
sun: blue-grey with pale pink wisps, darker grey layers low over the horizon, a thin lilac
horizon line. Straight up: blue (66–70, 98–102, 120–124) with large faint lighter and darker
patches, no edges.

## OpenSH against these

- Volumetric (ours, our graphics option): broken clouds are rounded, billowing bodies
  with white sunlit tops, darker bases and the flat deck's cover fraction; much denser and
  more contrasty than the stock look above. The flat deck keeps harder edges than the
  stock look too.
- GWX heavy fog at 19:35 (the mission run in OpenSH with the clear-weather tables and heavy
  fog, flat clouds): level view 123, 144, 157 / 125, 146, 159 above the haze, sea 44, 59,
  65; straight up 132, 148, 159 (even, without the original's blotches); towards the sun a
  small crisp white disc. With the overcast deck forced instead (weather type 2) the sky
  was 67, 76, 83: the earlier dark grey sky came from the type-2 tables, not from the
  pipeline.
- Storm at noon in OpenSH: GWX sky 59, 73, 84, OAE 162, 178, 181, stock 82, 98, 112.
- Stock sunset in OpenSH: the flat deck's hard-edged patches over a dim lilac sky (sky 123,
  115, 125 towards the sun, straight up 100, 104, 119), far from the soft bright streaks
  above.
