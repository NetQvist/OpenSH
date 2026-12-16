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

## OpenSH against these

- Volumetric (ours, our graphics option): broken clouds are rounded, billowing bodies
  with white sunlit tops, darker bases and the flat deck's cover fraction; much denser and
  more contrasty than the stock look above. The flat deck keeps harder edges than the
  stock look too.
- GWX banks in the 19:35 fog: ours show the overhead and horizon banks as soft blotches in
  front of the fogged sky; the observation's long streaks are weaker in ours, and our fog
  sky is darker and greyer than the observation's pale grey-blue (the sky and fog
  brightness, not the banks).
