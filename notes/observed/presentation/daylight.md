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

## Open questions
- The mission's exact position (to settle zone time against local mean time).
- Fog seen over a longer distance; moonlit nights; winter light; the bridge view by hour.
