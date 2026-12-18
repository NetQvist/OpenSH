# Under the water beside a surfaced boat (through the day and in weather)

| | |
|-|-|
| **Status** | Confirmed (observed) for what is visible; colour samples measured; readings marked Likely |
| **Provenance** | Observed by an agent playing the original stock game (2026-12-13): the daylight test mission (`daylight.md`: 1 July 1941, open North Atlantic, Type VIIC surfaced and stopped, heading north), the free camera (F12) moved out a few tens of metres to port, turned to face the boat and lowered under the surface in steps, then moved under the boat to the starboard side. Port views look east, starboard views west. Seven clock times on a clear day (00, 05, 08, 12, 16, 20, 22) and overcast, wind 10 m/s and storm at noon; 1024×768. Colour samples: box means of the 3D view (sRGB), a band near the top (the surface seen from below) and a band near the bottom (the deep water), at the second step under the surface and at the starboard side. |

## What every case shows

- From just below the surface the whole underwater hull is seen from the side, the stern fittings at one end; above the waterline the picture is the underside of the surface.
- The picture splits about at the keel's level: above, the underside of the surface, smeared broad streaks and swirls; below, plain even water fading into the distance, no floor, no objects.
- The hull is soft-edged and hazy, its detail muted at a few tens of metres; light and dark patches run all over it (dappled), strongest with a bright high or low sun, weak under overcast, barely visible at night.
- A band of small dark specks hangs along the waterline above the hull.

## Colours

| Case | Surface from below | Deep water |
|---|---|---|
| 00:00, 22:00 | 14,23,29 | 21,32,36 |
| 05:00 (port, towards the sun) | 80,95,99, a bright patch high up where the sun is | 55,74,87 |
| 08:00 (port, towards the sun) | 97,117,126, the brightest, white-grey streaks | 58,86,106 |
| 12:00 | 56,80,93 | 58,87,107 |
| 16:00 (starboard, towards the sun) | 82,105,117 | 55,83,103 |
| 20:00 | 53,66,72 | 56,71,80 (dull grey-blue) |
| Overcast, noon | 69,87,95 | 63,83,93 (grey-green, no blue) |
| Storm, noon | 68,85,93 (90,108,117 with crests) | 63,83,93 |
| Wind 10, noon | 59,83,98, long wave bands | 58,86,106 |

Our reading (Likely): by day the deep water shows the data's `UnderwaterFogColor` at about its
own display values (50,84,103 at high sun, stock Atlantic; `notes/formats/env.md`) whatever the
sun's height and the weather; at dusk somewhat brighter than the table's low-sun entry; at night
a dim blue near 21,32,36. The underside of the surface is about as bright as the deep water,
brighter towards the sun.

## OpenSH comparison

`tools/local/underwater-compare/` (local): the same mission in OpenSH headless, the external
camera 110 m out at the same sides and depths, sheets original | before | after. Fitted from
these: the full exposure metering under water and its compensation, the albedo gain and hue
exponent of the fog colour, the night light, the caustics
(`documentation/rendering/under-water.md`).

Since 2026-12-18 OpenSH draws the specification's model (twoteam/behaviour_spec_two_team.md
5.14 (A), answers_round6_water rows 1 and 2): a straight-line fade by distance into the
fog colour and a tint of the tables' up and down colours by the depth along the view, no
light falling with depth. The specification agrees with the reading above (the far water the
fog colour itself). New against observed (OpenSH: the slice at noon, the camera 20 m down
40 m from the dived VIIC looking level, the deep water near the picture's bottom; the
original: noon, the second step under the surface): 64,93,111 against 58,87,107 (before the
change 23,42,51); the water near the top 74,107,126 (before 79,116,134). Stills:
`tools/local/game/look/r6water/` (local).

## The dived boat close up (the observer, 2026-12-13)

The observer's screenshot of the original stock game (local, not tracked): the Type VIIC dived,
seen under water close beside her from the side, day, clear; bubbles rising. Sampled (sRGB box
means): the upper hull 92,101,104 (saturation 0.12), the lower hull 46,60,63 (0.27, a faint
greenish tinge on dark slate), the water above 57,77,89 and below 54,78,95. The whole hull is
desaturated blue-grey, its contrast low, its colours pulled towards the water's even at a few
metres; soft wavy light streaks on the upper hull. Our reading (Likely): about a third of the
hull's light is replaced by the water's colour within the first metres (the upper hull a
neutral grey near 113 under that veil), the light on it nearly neutral, not the textures'
raw colours under a white sun.

The observer's reports on OpenSH (2026-12-13/14), for comparison: the same view in OpenSH
showed the upper hull near white and the lower hull saturated green with orange rust, high
contrast and no blue veil ("something with the sunlight and brightness makes it look very
green"); looking straight up from under the boat Snell's window was a blown-out white disc
with a hard ragged rim over black ("sun below water causes a weird circle"; better along
the water); a view from astern 60-100 m off along the water, the hull veiled blue-grey
under a soft streaked surface, was liked ("this image looks great"). Fits:
`documentation/rendering/under-water.md`, sheets in `tools/local/uwhull/` (local).

## Propeller wash of the dived boat (the observer, 2026-12-14)

The observer's screenshot of the original stock game (local, not tracked): a Type VIIC dived
and under way (depth and speed not given; the surface's underside close above the tower),
seen under water from close astern, a little to port and below the deck, overcast. A cloud
of fine light-blue to white bubbles (single bubbles one to two pixels at 1741 px wide, the
hull's beam about 250 px) surrounds both propellers and the rudder and wraps the stern: it
reaches about one beam out to port of the rudder, down past the keel and up over the after
casing, densest at the propellers, thinning outward; no long trail behind the boat. A few
separate bubbles rise off the after casing's top and beside the tower. Sampled (sRGB, the
cloud over the hull): mean 51,67,76, the brightest 5 % 76,99,110 (the bubbles about 1.5 ×
the hull behind them), the tint a pale grey-blue. Reading (Likely): the particle library's
propeller wash generator (`notes/formats/controllers/dat-particle-generator.md`):
short-lived (about 2 s) sprites of many tiny bubbles left in the water at the screws and
rising; the separate bubbles over the casing the boat's own hull bubble generators
(`@Secondary_bubbles_…` nodes of its model, `ParticleGenerator`s of 0.01-size white
specks, 20 a second, `Weight` −0.2; drawn by OpenSH since 2026-12-16, below).

OpenSH before and after (`tools/local/propwash/`, local; headless slice, the boat at 12 m,
stop / slow / standard / flank, overcast): before, a 15–25 m trail of large, distinct, grey
bubble rings streaming aft and down, faint at depth; after (the data's generator), a compact
cloud of fine bubbles round each propeller wrapping the stern and rising over the casing,
none when stopped, thinner at slow. Remaining differences: ours a little more teal and
clumpier (the textures' mips average the fine bubbles into patches at 15–20 m), the water
round it bluer and brighter (the water colour, `documentation/open-values.md`). Later
(2026-12-15, `tools/local/visual/`, local; the boat at 12 m, standard and flank, 40 m
astern): ours showed the bitmaps' textures as single shapes (swirls and rings of bubbles,
plainest on the young sprites), the original's cloud none; drawn as three fainter sprites
a particle, ours is an even field of fine bubbles too
(`documentation/rendering/propeller-wash.md`).

## The wash's fall with the camera's distance (2026-12-15)

OpenSH before (`tools/local/wake4/`, local): the packs' far fade read in metres (10 → 35)
emptied the cloud at 35 m from the camera, so the boat at 12 m seen from 40 m astern showed no
wash where the observer's screenshot above shows it dense. Read in the data's length unit
(100 → 350 m) the compact cloud round the screws shows at 12, 25 and 40 m, at standard and
flank, as before at close range.
Second pass: the dived boat's flank is 8 kn. The GWX generator: three bitmaps, `Life` 1.5 ×
`LifeScale` 1.4 = 2.1 s, rates 20 / 35 / 10 × `DensityScale` 0.5, `Size` 0.06 × `SizeScale`
4.5, `Velocity` 0.2 up. Left in the water at 4.1 m/s the cloud trails 8–9 m over the life; read
in the data's 10 m unit (2.7–6.75 m sprites rising 2 m/s) it reaches 12–15 m aft and a few
metres up, as in the observer's flank shot, drawn at 0.12 of the data's opacity so the hull
shows through; at slow a soft cloud a few metres across round the screws.

## Hull bubbles of the dived boat (the observer, 2026-12-16)

The observer's picture of the original (a dived Type VII under way, seen under water from
above and behind): thin strings of small single ring-shaped bubbles rising from several
fixed points on the boat: two or three from the bridge and tower rails, one from the fore
deck near the gun, a looser field of them from the fore casing. Each string is a sparse
chain (a bubble every half metre to a metre) rising 15–25 m with a slight wobble; the
bubbles small (decimetres), pale and see-through; not clouds, not sprays. Reading
(Likely): the model's `@Secondary_bubbles_…` generators
(`notes/formats/controllers/dat-trail-particles.md`, "Hull").

OpenSH after (`tools/local/effects5/bubbles-*.png`, local; headless slice, the boat at 20 m,
standard): sparse strings of 0.1 m pale rings rising off the casing, tower and fore deck,
leaning aft under way (the data's `InertiaCoef` 0); before, none.
