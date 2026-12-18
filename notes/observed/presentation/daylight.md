# The boat through the day and in weather (daylight comparison)

| | |
|-|-|
| **Status** | Confirmed (observed) for what is visible; readings of times and conventions marked Likely; colour samples measured |
| **Provenance** | Observed by an agent playing the original stock game (2026-12-13): one test mission written again for each case with only the time and weather changed, 1 July 1941, open North Atlantic (the exact position was not recorded), two Type VIIC boats surfaced and stopped 400 m apart, one heading north and one south; 1024×768, time compression 1×, pictures in the first minute. The ship camera (F12, then the comma key) shows each boat's starboard side, bow to the right, from a little above the water, so the north boat's view looks west and the south boat's east. 18 clock times on a clear day and 11 weather cases. Colour samples: box means of the 3D view (sky band just above the horizon, open sea below the boat, the 20 % of hull pixels farthest from the sea colour), sRGB. |

## Times of day (clear sky, calm sea)

| Clock | Seen |
|---|---|
| 00, 02, 22, 23 | Night: black sky with a few stars, very dark blue sea with faint streaks, the boats dark outlines. |
| 03 | Blue twilight: the picture dark blue-grey, horizon visible, the boat dark grey with some detail. |
| 04 | Dawn: hull and tower warm brownish, sea dark blue, both views alike. |
| 05 | Sunrise: looking east an orange-pink band on the horizon, a bright glitter path and the boat a dark silhouette; looking west the hull lit pale cream. |
| 06, 07 | Morning: hulls pale grey-white, sea dark teal, light haze over the horizon. |
| 08, 10 | Looking west (sun behind): hull bright. Looking east (into the sun): wide silver glitter, hull darker greenish grey. |
| 12 | Both views alike, no glitter: the sun to the side of both. |
| 14, 16 | Reversed: the glitter and the darker hull looking west. |
| 18–19 | Looking west a peach low sky, broad silver-gold glitter, the boat dark brown; looking east the hull lit almost white with a warm tint. |
| 20 | Sunset: orange glow on the western horizon under a darker blue sky; the east-facing view shows the hull lit warm orange-brown. |
| 21 | Dusk: both views dark blue-grey, the horizon lighter, the hull dark. |

Reading (Likely): the sun rises between 04:00 and 05:00 and sets between 20:00 and 21:00 by the
game clock, darkness 22:00–02:00, and the sun stands east at about 08:00, south at noon and west
at about 16:00: local noon near 12:00. With a position in the open North Atlantic (around
20° W) that is the nautical zone time of the place (UTC − 1 there), not UTC, which would put
the sun about an hour and a half later. OpenSH reads a mission file's start time so
(`documentation/simulation/missions.md`); a zone-time mission at 50° N 20° W reproduces every
row above within the hour.

## Weather

| Case | Seen |
|---|---|
| Clouds 1 (noon) | As clear in the side views; from a low camera scattered white clouds on a blue sky. |
| Clouds 2 (noon) | Overcast: grey sky, darker greyer sea, flat light, hull duller with no bright side. |
| Fog 1, fog 2 (noon) | At a few hundred metres hardly different from clear; the horizon still a line and the far sea still teal. |
| Rain 1, rain 2 (clouds 2) | Grey sky, horizon lost in mist, thin white rain streaks over the whole picture; rain 2 a little denser. |
| Wind 10 m/s | Steep waves, many white breaking crests and foam patches, waves over the fore deck. |
| Storm (clouds 2, rain 2, fog 1, wind 15) | Grey and rough, white crests everywhere, rain streaks, horizon hidden, the north boat mostly hidden by waves. |
| Fog 1 at 06:00 | Like clear 06:00, a hazy white horizon. |
| Clouds 2 at 19:00 | Grey evening, dull blue-grey sky and sea, no sunset colour. |
| Storm at 22:00 | Almost black: rain streaks faintly lit, dark blue sea with pale crests, the boats hard to make out. |

## Measured colours (sRGB; north view / south view where they differ)

| Case | Sky just above the horizon | Sea | Hull |
|---|---|---|---|
| 00:00 | 3, 4, 6 | 7, 13, 17 | 4, 7, 10 |
| 03:00 | 36, 50, 62 | 19, 27, 31 | 10, 11, 12 |
| 05:00 | 95, 101, 115 / 189, 152, 127 | 33, 46, 49 | 117, 97, 78 lit / 53, 58, 59 into the sun |
| 08:00 | 148, 162, 175 / 171, 183, 193 | 28, 47, 53 / 45, 63, 68 | 119, 121, 114 lit / 101, 113, 115 into the sun |
| 12:00 | 159, 177, 193 / 180, 195, 207 | 31, 51, 57 | 112, 116, 108 / 105, 109, 103 |
| 19:00 | 204, 172, 143 / 97, 106, 120 | 44, 57, 60 / 32, 46, 50 | 23, 17, 13 into the sun / 122, 107, 88 lit |
| 20:00 | 152, 127, 103 / 51, 63, 80 | 30, 40, 45 / 25, 36, 39 | 14, 8, 5 / 35, 24, 16 |
| 21:00 | 80, 101, 113 | 22, 32, 37 | 7–9 grey |
| Clouds 2, rain (noon) | 84, 97, 107 | 34, 46, 50 | 74–82, 82–95 |
| Clouds 2 at 19:00 | 86, 93, 105 | 31, 40, 43 | 31, 30, 31 / 60, 69, 67 |
| Storm at 22:00 | 0–1, 2–3, 10 | 7, 12, 16 | 11–13, 15–17, 19–22 |

What follows (our note):
- A hull side turned away from the sun is only a little darker than the lit one by day (about
  0.85 of it in sRGB), and an overcast hull is mid-grey: the original's ambient is strong.
- The overcast sky (84, 97, 107) equals the stock Atlantic table's weather-2 `FogColor` and
  the noon horizon lies between the 90° and 45° `FogColor`s (`notes/formats/env.md`): the
  horizon shows the tables' fog colour.
- At dusk the horizon stays lighter than the sea and blue-grey; at night the sea (7, 13, 17)
  is brighter than the sky (3, 4, 6).
- No moon was seen on these nights.

## Rain streaks (measured)

Measured on the rain and storm pictures above (2026-12-14, box statistics of the 3D view's
upper part, grey levels): at noon in rain 2 the streaks stand about 20–25 levels over a grey
background of 94 (99th / 99.9th percentile 113 / 119); at 22:00 in the storm about 35–45 over a
background of 3 (39 / 50). The streaks are thin (a pixel or two), short (a few per cent of the
picture's height), very many and even over the picture; at noon in rain at 3 m/s of wind they
fall near vertically, in the 22:00 storm at 15 m/s they slant about 35°; in the noon storm at
the same wind they again look near vertical (unexplained).

## Night bridge (measured)

From an earlier session's pictures (observed by an agent playing the original stock game,
2026-12-12: a single mission on 15 January 1941 at 22:00, no moon drawn, the bridge view, a
Type VIIC surfaced; box means, sRGB, 1024×768): the officer's face 23, 28, 33, his hand 9, 9,
12, the white paint of the bearing transmitter 14, 23, 30, the bridge rail 8, 12, 16, the sea
12, 22, 31, the sky 4, 5, 6. Everything on the bridge reads blue-grey; skin is no warmer than
the paint (our reading: the night light is blue, and faces and paint take it alike).

## Fog profile (measured)

From the fog 1 and fog 2 pictures above (same agent, same session): the sky is the same as
on the clear day; only the sea towards the horizon is a little lighter. Fitting the sea's
colour between the clear day's and the horizon's along the view gives the fog's share about
0.05 at 1.2 km, 0.16 at 2.9 km, 0.40 at 4.8 km and 0.73 at 6.2 km (our reading of the camera
geometry: eye about 32 m up, 13.6° down): faster than exponential, with about 12 km to 2 %
contrast, and alike for both levels. Near the boats the two pictures do not differ from clear.

## Twilight against the sun clock (our reading)

At our sun clock for 50° N 20° W (zone time UTC−1) the sun is 9.1° below the horizon at 03:00
and 10.3° below at 22:00. The original's 03:00 is a blue-grey twilight (sky about 37, 50, 63),
its 22:00 is night (sky 4, 5, 6). Either the mission's position differs from ours, or its
clock does; at first the twilight's end was fitted steeply between 9° and 10.6° below;
since the position fit below it ends between 10° and 12.5°. The stock Atlantic tables' `FogColor` by sun height: 208, 226, 239 at 90°,
166, 176, 187 from 45° to 15°, 98, 81, 90 at 2°, 49, 62, 82 at −2°, 43, 60, 74 at −9°, 0, 2, 9 at
−15°; weather 2: 84, 97, 107 from 90° to 15° (the overcast noon sky as observed exactly).
`notes/formats/env.md` has the format.

### The position fitted to the twilight (our reading, 2026-12-14)

The asymmetry above resolves with the mission's position free: the stock Atlantic tables'
`FogColor` (the original's horizon band, which its pictures show as `sky-5` below) matches the
original's horizon at 00, 02, 03 and 04 h by our clock at 50° N 20° W, but at 21:00 it reads
like the −9° row (40, 56, 69 against 43, 60, 74) and at 22:00 like the −15° row (0, 2, 9),
where our sun is only 4.1° and 10.3° down. Fitting the sun's height (1 July, zone time
UTC−1) to the elevations those colours and the pictures imply (03 h −9°, 04 h −2.5°, 05 h
sun up, 20 h just above the horizon and lighting the hull, 21 h about −8°, 22 h and 02 h
about −14°) gives **48° N, about 17° W** (residuals within 2°; 50° N 20° W is off by 4° at
21:00 and 22:00). At that position: 03:00 −9.5°, 04:00 −2.4°, 05:00 +6.0°, 20:00 +1.0°,
21:00 −6.9°, 22:00 −13.0°. The comparison now renders its missions there
(`tools/local/sky2/`, local only); the hull colours then follow the tables'
`AmbientLightColor` by sun height too (warm brown at −2.4°, grey at −9.5°, blue at night).
Likely, not confirmed: the original's mission position was not recorded.

Refit (2026-12-15) with the tables' `FogColor` band and the sky picture's tiles together
(the band and the dome picture of each hour, below): 03:00 about −10.2°, 04:00 about −3°,
05:00 +5.5°, 19:00 about +7.5°, 20:00 about −2°, 21:00 −9.4°, 22:00 −15° or lower gives
**about 46° N, 15.5° W** (residuals under 0.5°). The comparison renders there since. The
original's views "south" at 03:00 and 21:00 are its north view again (the two north/south
differences equal the north/other-view ones: 2.7 against 2.3 and 4.0 against 3.6 sRGB), as
at 04, 06 and 07 h; those south views are left out of the comparison.

## OpenSH comparison

Our renders of the same scene (headless, a zone-time mission at 50° N 20° W, the external camera
beside each boat at 136 m and 13.6° down; local only, `tools/local/daylight-compare/` and
`tools/local/sky-fix/`), sRGB box means, original against ours:

| Case | Original | Ours |
|---|---|---|
| Clear noon, horizon contrast (sea 30 px below over sky, linear) | 0.39 | 0.37 |
| Clear noon sea 30 px below the horizon | 111, 130, 142 | 122, 137, 148 |
| Clear 08:00 sea 30 px below the horizon | 104, 121, 131 | 105, 122, 133 |
| 03:00 sky / sea / hull | 37, 50, 63 / 29, 39, 45 / 10, 11, 12 | 32, 42, 52 / 21, 37, 47 / 8, 10, 10 |
| 21:00 sky | 86, 108, 120 | 89, 65, 67 |
| 22:00 sky / far sea | 4, 5, 6 / 10, 19, 24 | 19, 19, 24 / 11, 21, 27 |
| Overcast noon sky / hull | 84, 97, 107 / 74–82 | 108, 115, 127 / 90–96 |
| Overcast noon storm sky / far sea | 84, 97, 107 / 47, 59, 64 | 87, 97, 105 / 49, 60, 68 |
| Fog 1 noon far sea | 47, 68, 78 | 52, 70, 83 |

Second round (2026-12-14, the missions at the fitted position 48° N 17° W, our renders
before and after the twilight, fog and hull-tone changes; `tools/local/sky2/`, local only),
sRGB box means, original / before / after (north view where the views differ):

| Case | Original | Before | After |
|---|---|---|---|
| 03:00 sky / hull | 37, 50, 63 / 10, 11, 12 | 28, 38, 47 / 7, 11, 14 | 40, 52, 64 / 10, 11, 11 |
| 04:00 sky south (towards the sun) / hull | 50, 63, 81 / 31, 22, 15 | 90, 66, 67 / 9, 10, 12 | 63, 62, 73 / 32, 21, 18 |
| 20:00 hull into the sun / lit | 14, 8, 5 / 35, 24, 16 | 10, 9, 10 / 56, 23, 16 | 14, 8, 7 / 44, 23, 16 |
| 21:00 sky (2° up) north / south | 86, 108, 120 both | 55, 51, 59 / 36, 46, 58 | 83, 101, 121 both |
| 21:00 horizon band / hull | 40, 56, 69 / 9, 9, 9 | 39, 40, 50 / 8, 12, 15 | 48, 61, 76 / 9, 9, 8 |
| 22:00 sky / hull | 4, 5, 6 / 5, 8, 11 | 8, 9, 11 / 1, 2, 2 | 7, 9, 11 / 2, 2, 2 |
| Fog 2 noon: sea 1.3 km out / horizon contrast | 112, 132, 143 / 0.40 | 181, 185, 189 / 0.98 | 132, 141, 150 / 0.52 |
| Fog 1 noon: sea 1.3 km out / horizon contrast | 112, 131, 143 / 0.39 | 174, 180, 184 / 0.76 | 114, 125, 135 / 0.40 |

The fog levels are now drawn to the shared visibility the watch uses (12 / 10 / 2.1 km,
`documentation/rendering/weather.md`). The clear day (08–16 h, overcast, rain) is unchanged (mean difference 0.02 levels), the
under-water views too. Still open: the 21:00 far sea (ours 28, 41, 51 against 76, 82, 89:
the original's sea reflects its bright sky near the horizon); the night hull (ours a
black silhouette 2, 2, 2 against 4–5, 7–8, 10–11) and the night sea's hue (ours green-black
8, 14, 14, the original navy 7, 15, 23); the sunlit hull at 05:00 and 20:00 still warmer
than the original's.

Third round (2026-12-14, same missions and measuring; `tools/local/sky2/`, local only:
`nbase` before, `nfin` after), original / before / after, north view where they differ:

| Case | Original | Before | After |
|---|---|---|---|
| 21:00 sea 30 px under the horizon | 76, 82, 89 | 28, 41, 51 | 70, 81, 90 |
| 21:00 sea 290 px under / horizon contrast | 36, 47, 54 / 2.27 | 24, 39, 50 / 0.51 | 31, 42, 51 / 2.07 |
| 21:00 sky (2° up) / horizon band | 86, 108, 120 / 40, 56, 69 | 83, 101, 121 / 48, 61, 76 | 84, 102, 121 / 47, 59, 74 |
| 00:00 sea near / far | 10, 18, 24 / 4, 8, 17 | 7, 16, 19 / 6, 14, 16 | 5, 16, 23 / 5, 14, 20 |
| 22:00 sea near | 10, 19, 24 | 11, 16, 17 | 10, 16, 20 |
| 05:00 hull lit (north) | 117, 97, 78 | 148, 119, 89 | 143, 120, 99 |
| 19:00 hull lit (south) | 122, 107, 88 | 145, 122, 91 | 139, 123, 107 |
| 20:00 hull lit (south) | 35, 24, 16 | 44, 23, 16 | 37, 23, 17 |
| 06:00 hull lit (north) | 121, 122, 115 | 175, 163, 136 | 172, 163, 144 |

Changed: through twilight the sea's reflection sees the sky over the haze band and more of
the glow, grey; the night water body in half the blue night ambient's hue; a sun below 20°
in the data's sunlight hue, all of it from 4° (`documentation/rendering/ocean/README.md`,
`lighting.md`, `weather.md`). Unchanged (no box mean moved by 3 levels or more): the clear
day 07–18 h, overcast, rain, storm, the fog levels at noon, wind 10, 03:00 and the dawn hull
at 04:00, 19:00 overcast, the 22:00 storm, and the 13 under-water views (identical). Moved
a little with the low sun's hue: the sky and sea at 05, 06, 19 and 20 h and fog 1 at 06:00
(a few levels cooler, towards the original). Still open: the 21:00 far sea is blue where
the original's is grey; the night sea lacks the original's red (no data colour supplies
it); the night hull; the lit hulls by day are about 1.4 × too bright throughout (not a
low-sun matter; settled in the fourth round below).

Fourth round (2026-12-14, same missions and measuring; `tools/local/sky2/` and
`tools/local/hullbright/`, local only: `nfin` before, `hb3` after), the lit hull (the 20 % of
the box farthest from the sea), original / before / after:

| Case | Original | Before | After |
|---|---|---|---|
| 05:00 north (sun 6°) | 117, 97, 78 | 143, 120, 99 | 132, 109, 88 |
| 06:00 north | 121, 122, 115 | 172, 163, 144 | 128, 126, 111 |
| 07:00 north | 120, 122, 115 | 173, 168, 149 | 126, 128, 115 |
| 08:00 north | 119, 121, 114 | 168, 167, 152 | 121, 128, 118 |
| 10:00 north | 119, 122, 114 | 153, 157, 146 | 112, 125, 120 |
| 12:00 north / south | 112, 116, 108 / 105, 109, 103 | 125, 132, 125 / 118, 125, 119 | 101, 117, 114 / 98, 115, 112 |
| 14:00 south | 117, 119, 111 | 150, 154, 144 | 111, 125, 119 |
| 16:00 south | 119, 121, 114 | 166, 166, 152 | 118, 127, 119 |
| 18:00 south | 126, 128, 121 | 170, 162, 139 | 124, 123, 108 |
| 19:00 south (sun 9.5°) | 122, 107, 88 | 139, 123, 107 | 120, 106, 91 |
| 20:00 south (sun 1°) | 35, 24, 16 | 37, 23, 17 | 36, 22, 16 |
| Fog 1 at 06:00 north | 124, 126, 119 | 169, 160, 141 | 125, 122, 108 |
| Scattered clouds noon north | 107, 110, 103 | 126, 131, 125 | 89, 100, 100 |
| Wind 10 noon north | 103, 110, 105 | 138, 143, 143 | 126, 135, 137 |

The cause (our reading): the original's light on models is flat, its sunlit hull about the
paint's own colour at every hour and its shaded side about 0.85 of that, where the physical
sun on ours (exposed for the same sky and sea, which match) lit a face turned to it about
twice as bright in linear light as the original's and left the shaded side at a third. Not the
exposure (the sky and sea match) nor the materials (the hull's stored diffuse colour is
white, specular level 51, gloss 128; the same curve shows the sky and the sea right). Changed: the direct sun on models a share of
the physical (0.25 from 15° up, 0.6 at 10° and below) and the fill raised to half the
sun's irradiance (`documentation/rendering/lighting.md`, "Fill light"). Unchanged (no box
mean of the sky, the sea or the horizon contrast moved by 3 levels or more): every case's sky,
sea and fog; the hulls at night, 03:00, 04:00, 21:00, overcast, rain and storm (identical);
the 13 under-water views and the command room (identical). Moved a little the other way: the
hulls looking into a low sun (19:00 north 34, 29, 25 against 27, 23, 20 before and the
original's 23, 17, 13; 20:00 north 21, 12, 9 against 14, 8, 7 and 14, 8, 5). Still open:
hulls looking into the sun by day stay dark (our exposure meter darkens for the glitter, the
original's picture does not: settled in the fifth round below; at 07:00 and 06:00 south the
original shows no glitter at all); the noon hull a little bluer; the
scattered-cloud noon hull darker; the overcast hull still brighter (92, 97, 99 against
74–82).

Fifth round (2026-12-14, same missions and measuring; `tools/local/sky2/`, local only: `ex0`
before, `ex1` after): the exposure meter's ceiling into the sun
(`documentation/rendering/lighting.md`, "Exposure"). Tower side (median of a box on the
tower) and the sky and sea, original / before / after:

| Case | Original | Before | After |
|---|---|---|---|
| 08:00 south tower / hull side | 64, 79, 76 / 40, 53, 53 | 46, 54, 50 / 30, 39, 44 | 75, 85, 81 / 51, 65, 72 |
| 16:00 north tower / hull side | 63, 78, 76 / 39, 53, 57 | 45, 51, 48 / 28, 37, 43 | 69, 77, 73 / 44, 58, 67 |
| 18:00 north tower | 66, 70, 62 | 42, 41, 35 | 67, 67, 59 |
| 06:00 / 07:00 south tower | 115, 119, 114 / 114, 119, 112 | 46, 43, 38 / 45, 50, 45 | 73, 69, 62 / 79, 86, 78 |
| Fog 1 at 06:00 south tower | 115, 119, 114 | 40, 38, 33 | 74, 70, 62 |
| 08:00 south sky 50 / 5 px above the horizon | 173, 185, 195 / 166, 176, 187 | 145, 153, 154 / 173, 172, 169 | 185, 192, 193 / 207, 206, 204 |
| 08:00 south sea 30 / 290 px under | 203, 206, 205 / 89, 103, 109 | 152, 152, 149 / 106, 110, 111 | 191, 191, 188 / 148, 152, 154 |

The cause (our reading): a view of the sea away from the sun meters 1.7–2.1 EV under the
horizon sky; one into the sun, with its glitter and the bright sky round the sun, only 0.1–0.6
under, so our meter darkened it by about 1.1 EV (08:00: +0.03 EV against +1.18 looking west),
while the original's sky is as bright both ways (166, 176, 187 by the horizon). The exposure
looking into the sun rose by 0.74–1.05 EV (19:00 north by 0.11); every other view's exposure is
unchanged (the other 51 views within 3 levels: identical), the under-water views and interiors
are not metered with it. The earlier "hull 36, 40, 38" at 08:00 south was the shadow under the
hull: the 20 % of the box farthest from a bright glitter sea are the dark waterline, so the
tower box is used here. Still open: looking into the sun our horizon sky and near glitter are
brighter than the original's (above); at 06:00 and 07:00 looking east the original shows no
glitter at all and a lit pale hull, though it shows glitter at 05:00 (sun 6°) and at 18:00 and
19:00 (19° and 9.5°) looking west: no rule by the sun's height explains it, and the tables'
`SunReflectColor` is keyed by the sun's height alone, the same morning and evening (our note:
the original's sun may stand further north in the morning than ours, or its glitter depends
on something else); ours is left as it is. Overcast without rain (clouds 2, noon): our tower
65, 64, 67 against 46, 49, 49 and the sky 130, 141, 150 against 84, 97, 107, while the sea
matches (38, 56, 67 against 46, 58, 64 far) and the rain cases' hulls match (rain 1 tower
57, 60, 65 against 59, 65, 68): one exposure or fill change for cloud cover 2 would darken
the rain hulls and the sea too, so it is left open (the registered hull, `tools/local/hullbright/reg.py`,
even reads the overcast hull as matching: 98, 102, 102 against 85–106).

Sixth round (2026-12-14, same missions and measuring; `tools/local/sky2/`, local only: `lk1`
before, `lkG` after; `look.py` adds the tower box and the corrected views below).

**Mislabelled views** (our reading of the pictures): at 06:00 and fog 06:00 the "south" picture
is the north boat again (it differs from the north picture by 3.5 levels on average, as two
shots of one view do, against 17–40 between real north and south views), so there is no view
into the sun at 06:00; at 04:00 and 07:00 the camera switched one press late and the third
picture (the "north again") is the south view (at 07:00 with a wide glitter and the darker
hull, at 04:00 the orange dawn horizon). So the original shows glitter at 07:00 as at 05, 08,
18 and 19 h: the "no glitter at 06–07 h" above was this, and no rule is needed. The 04:00
south values in the second round were the north view.

Changed (`documentation/rendering/ocean/README.md`, `weather.md`, `lighting.md`,
`documentation/rendering/effects/wakes.md`): the glint's soft cap falls towards steeper views; the clear day's haze
has no sun forward-scattering (fog keeps it); the twilight glow's reflection is a warm grey;
under a dry overcast deck with the sun high the sky pass draws the sky at 0.45 and the object
fill is halved (raised in heavy rain); the deck seen as bright as the horizon under it. Original
/ before / after:

| Case | Original | Before | After |
|---|---|---|---|
| 08:00 south sky 5 px up / sea 290 px under / hull | 166, 176, 187 / 89, 103, 109 / 101, 113, 115 | 207, 206, 204 / 148, 152, 154 / 59, 66, 63 | 170, 175, 177 / 94, 107, 114 / 101, 112, 118 |
| 07:00 south (the third picture) sky 5 up / sea 290 under / hull | 166, 176, 187 / 85, 101, 108 / 113, 124, 126 | 213, 210, 205 / 86, 98, 105 / 205, 203, 199 | 162, 167, 171 / 67, 83, 93 / 113, 119, 120 |
| 16:00 north sky 5 up / sea 290 under | 166, 176, 187 / 72, 89, 96 | 202, 202, 201 / 81, 96, 106 | 170, 174, 179 / 66, 84, 96 |
| 18:00 north sky 5 up / sea 290 under | 166, 176, 187 / 104, 116, 119 | 226, 222, 215 / 205, 202, 197 | 186, 183, 177 / 115, 122, 123 |
| 19:00 north sea 290 under / tower | 89, 99, 100 / 43, 38, 29 | 118, 122, 126 / 42, 35, 29 | 96, 107, 113 / 49, 41, 35 |
| 05:00 south sky 5 up / tower | 120, 111, 121 / 39, 32, 24 | 170, 155, 153 / 48, 37, 30 | 139, 132, 139 / 57, 44, 36 |
| 20:00 north sky 5 up | 119, 105, 95 | 169, 144, 138 | 115, 103, 114 |
| 21:00 north sea 30 under | 76, 82, 89 | 70, 81, 90 | 76, 81, 89 |
| Overcast noon sky 50 / 5 up | 84, 97, 107 both | 110, 118, 130 / 130, 141, 150 | 82, 88, 99 / 79, 88, 96 |
| Overcast noon tower / hull | 46, 49, 49 / 74, 82, 78 | 65, 64, 67 / 92, 97, 99 | 50, 54, 56 / 68, 72, 75 |
| Overcast noon sea 30 / 290 under | 67, 78, 87 / 46, 58, 64 | 61, 78, 93 / 38, 56, 67 | 66, 83, 98 / 44, 62, 73 |
| Rain 1 sky / tower / hull | 84, 97, 107 / 59, 65, 68 / 82, 94, 95 | 117, 128, 137 / 57, 60, 65 / 73, 78, 82 | 98, 108, 117 / 58, 62, 67 / 75, 80, 85 |
| Rain 2 tower / hull | 63, 69, 74 / 84, 96, 99 | 51, 57, 62 / 60, 66, 72 | 55, 60, 65 / 66, 72, 77 |
| Storm tower | 59, 65, 69 | 49, 55, 59 | 54, 58, 63 |

The towers into the sun at 08, 16 and 18 h are unchanged (the exposure ceiling holds there).
Unchanged within 3 levels: every night, twilight, fog, wind and away-from-the-sun view but the
sky just over the horizon, which fell 4–5 levels towards the original's (noon 210 → 206
against 185); the noon south sea 30 px under 126 → 122 (141). Moved away: with less near
glitter the meter exposes the low sun's views 0.3 EV brighter, so the towers into the sun at
05:00 (57 against 39, was 48) and 19:00 (49 against 43, was 42). Not done: the night sea's red
(00:00 near sea 5, 16, 23 against 10, 18, 24): a fixed night hue for the water body reached
it at 00:00 but turned the 22:00 sea red (16, 17, 20 against 10, 19, 24), where the data's
night hue already fits; and the overcast 19:00 (sky 48 against 86, everything but the sea dark;
an exposure matter, left out of the overcast fits by the sun-height ramp).

The clear day now has a crisp horizon over a dark teal sea; sunrise, sunset and the glitter's
side by hour match; the glitter is a soft sheen, no longer a clipped column. Open: our 21:00
sky is pinkish where the original's is blue; our 22:00 sky is still brighter (the twilight
against the clock above); the dawn hull (04:00) is grey where the original's is warm
(31, 22, 15); the night hull at 136 m is a black silhouette (2, 2, 2 against 4, 7, 10) and the
clear night's far sea is greener (7, 17, 19 against 10, 18, 24); the 18:00 glitter near the camera is brighter than the original's (164 against
104); the overcast 19:00 sky is darker (43, 46, 53 against 86, 93, 105); fog 2 still greys the
far sea more than fog 1. The moon: on 15 January 1941 at 22:00 our moon is 17.5 days old
(waning gibbous) and above the horizon, astronomically right; the original draws no moon in
any observed night picture (`environment.md`).

### The data's sky (our renderer against the same pictures)

With the sky drawn from the data (`../../formats/sky-scene.md`; renders 2026-12-14 at the
fitted position, the model's sky before → the data's sky; original first):

| Case, view north | Sky 50 px up | Sky 5 px up |
|---|---|---|
| Clear 00:00 | 4, 5, 6 · 8, 11, 14 → 3, 5, 8 | 0, 2, 9 · 4, 8, 12 → 1, 3, 8 |
| Clear 03:00 | 37, 50, 63 · 40, 52, 65 → 22, 39, 57 | 35, 49, 62 · 28, 38, 47 → 18, 34, 49 |
| Clear 12:00 | 152, 171, 189 · 182, 195, 202 → 189, 199, 207 | 185, 199, 211 · 206, 210, 213 → 201, 208, 213 |
| Clear 21:00 | 86, 108, 120 · 84, 101, 121 → 76, 85, 90 | 40, 56, 69 · 47, 59, 74 → 43, 52, 61 |
| Clear 22:00 | 4, 5, 6 · 8, 9, 12 → 17, 27, 34 | 0, 2, 9 · 6, 7, 10 → 8, 14, 21 |
| Fog 1 06:00 | 145, 160, 172 · 174, 177, 181 → 154, 166, 176 | 166, 176, 187 · 173, 177, 181 → 169, 177, 184 |
| Fog 2 noon | 153, 172, 189 · 186, 190, 193 → 160, 172, 184 | 185, 199, 211 · 186, 189, 193 → 173, 182, 191 |

Closer: the clear night, fog (the sky blue above the band, not fog grey), the 21:00 sky's
blue. Unchanged: overcast, rain and storm (the deck covers the sky). Further: 03:00 and
04:00 darker, 22:00 still the dusk picture (tile 1) where the original is night; the
original seems to reach its night picture sooner than our sun clock (the twilight against
the clock above). A step to the lower key's picture instead of the blend fits 22:00 and
19:00 but makes 03:00 black (2, 3, 4): not taken.

### Display colours (our reading, 2026-12-15)

The data's sky picture of each hour, premultiplied by its alpha over black and taken as
display colours (sRGB as stored), equals the original's sky 50 px above the horizon at
almost every observed hour, and its horizon band is the tables' `FogColor` exactly
(overcast 19:00: 86, 93, 105, the weather-2 row between 15° and 2°): the original shows the
data's colours as they are, with no exposure of its own. Ours now exposes each frame so the
band comes out as stored and draws the picture through the inverse tone curve
(`documentation/rendering/lighting.md`, "Exposure"); the light on hulls, the fill floors
and the overcast fill were fitted again under it (fill share 0.4, object sun 0.5, low sun
1.6, night floor 3.5, dawn floor 3, overcast fill scale 2), the clear haze drawn whole, the
reflection picture looked up flattened, the sea body under the deck scaled to the deck.
Renders at 46° N 15.5° W (original · before → after; observed by an agent playing the
original stock game; the comparison's renders local only, `tools/local/daylight/`):

| Case | Region | Original | Before → after |
|---|---|---|---|
| Clear 03:00 north | sky 50 px up | 37, 50, 63 | 19, 35, 50 → 35, 50, 63 |
| Clear 04:00 north | sky / hull | 50, 63, 81 / 31, 22, 15 | 33, 49, 71 / 34, 23, 19 → 51, 63, 80 / 28, 21, 21 |
| Clear 06:00 north | sky / sea 30 px down | 145, 160, 173 / 109, 125, 135 | 165, 176, 186 / 77, 101, 116 → 151, 163, 173 / 83, 101, 114 |
| Clear 12:00 north | sky / hull | 152, 171, 189 / 112, 116, 108 | 193, 203, 210 / 101, 117, 114 → 172, 185, 198 / 88, 99, 96 |
| Clear 19:00 south | sky / hull | 94, 105, 119 / 122, 107, 88 | 151, 161, 174 / 93, 76, 63 → 110, 118, 129 / 111, 93, 76 |
| Clear 21:00 north | sky / hull | 86, 108, 120 / 9, 9, 9 | 65, 91, 105 / 10, 10, 10 → 93, 116, 129 / 18, 19, 20 |
| Clear 22:00 north | sky | 4, 5, 6 | 3, 4, 8 → 2, 3, 5 |
| Overcast noon | sky / hull | 84, 97, 107 / 74, 82, 78 | 75, 81, 92 / 68, 73, 76 → 89, 97, 107 / 53, 52, 53 |
| Overcast 19:00 | sky / hull | 86, 93, 105 / 31, 30, 31 | 40, 41, 47 / 15, 14, 14 → 90, 94, 104 / 34, 32, 32 |

Mean absolute difference over all cases, sky 50 px up: day 19.6 → 4.4, twilight 25.3 →
20.6, weather 13.5 → 4.9; all regions 12.9 → 11.4. Worse: the twilight sea (21:00 far sea
45, 68, 83 against 36, 47, 54; before 20, 33, 42), the day sea near the horizon away from
the sun (sea 30 px down by day 26.6 against 20.9 before), the towers' lit sides by day
(about 70–90 against 115–121), the overcast and rain hulls (53 and 42–58 against 74–84).

## Open questions
- The mission's exact position (to settle zone time against local mean time).
- Fog seen over a longer distance; moonlit nights; winter light; the bridge view by hour.
