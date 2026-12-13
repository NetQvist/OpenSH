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

## OpenSH comparison

Our renders of the same scene (headless, a zone-time mission at 50° N 20° W, the external camera
beside each boat at 136 m and 13.6° down, a centre crop emulating a 43° horizontal field of
view; local only, `tools/local/daylight-compare/`) after the changes of this comparison:
sunrise, sunset and the glitter's side by hour match; hull light by sun side matches within
about 25 %; the noon horizon is blue-grey (180, 188, 195); the overcast night sea reads 7, 12, 15.
Open: the twilight sky at 03:00 and 21:00 is still darker than the original's; our night sea is
brighter (about 10–19, 26–34, 31–43); our overcast sky is brighter (about 125, 144, 158); fog
levels 1 and 2 grey the near view far more than the original's.

## Open questions
- The mission's exact position (to settle zone time against local mean time).
- Fog seen over a longer distance; moonlit nights; winter light; the bridge view by hour.
