# The sea by wind speed (wave size, whitecaps)

| | |
|-|-|
| **Status** | Confirmed (observed) for what is visible; sizes read off the pictures are estimates (Likely); the data's band values are Confirmed as values, their meaning Unknown |
| **Provenance** | Observed by an agent playing the original stock game (2026-12-13), the daylight series (`daylight.md`): the same test mission at noon with wind 3 m/s (clear), 10 m/s (clear) and 15 m/s (overcast, rain 2, fog 1), two Type VIIC boats surfaced and stopped, the ship camera on each boat's starboard side, 1024×768, pictures in the first minute. Data: `data/scene.dat`, the sky scene's `EnvSim` and `EnvData` records, one file per set (stock, OAE, GWX), read with `opensh-inspect scene --full --values`. Comparison with OpenSH: local sheets in `tools/local/waves/` (not in git). |

## What is seen

The camera stands about 85 m from the boat and 30 m above the water, looking about 21° down
(fitted: a render from there frames the 67 m hull and the horizon as the pictures do).

| Wind | Seen |
|---|---|
| 3 m/s | No whitecaps. Broad, smooth undulations over the whole sea, crests a few times the boat's beam apart (estimate 15–25 m), low: the hull's waterline stays even, nothing washes over it. |
| 10 m/s | Steep waves with clear light and dark faces, crests a few tens of metres apart (estimate 40–70 m). White patches scattered over the sea: soft-edged, mottled grey-white, several boat-beams across near the boat (one about 20 m wide), smaller and denser towards the horizon; a few per cent of the near sea white (bright pixels 2–12 % of the sea below the boat in the two views). Waves wash over the fore deck; a crest hides part of the hull. |
| 15 m/s | Large waves and white crests all over, foam lying in streaks and irregular patches along the wave faces; the boat mostly hidden by the waves, only the tower and part of the hull showing. Bright pixels 3–14 % of the near sea under the rain and fog. |

Reading (Likely): wave height grows with the wind to several metres at 15 m/s (the 4.7 m
freeboard-and-tower boat hidden at 85 m from a 30 m eye); the waves are shorter and steeper
than a fully developed sea of the same wind (88 m at 10 m/s, 197 m at 15 m/s by
Pierson–Moskowitz), and whitecaps cover several times the open ocean's measured share (about
1 % at 10 m/s, 4 % at 15 m/s).

## The data's wave bands

`EnvSim.Wind.WavesProperties`, four bands by wind (m/s); `Scale` X / Y / Z:

| Band | Stock | OAE | GWX |
|---|---|---|---|
| 0 | 5 / 0.05 / 5 | 5 / 0.05 / 5 | 5 / 0.05 / 5 |
| 4 | 5 / 0.14 / 5 | 5 / 0.075 / 5 | 5 / 0.075 / 5 |
| 8 | 5 / 0.17 / 5 | 5 / 0.1 / 5 | 5 / 0.09 / 5 |
| 15 | 5 / 0.28 / 5 | 5 / 0.25 / 5 | 6 / 0.33 / 6 |

`SeaFoam` (stock / OAE / GWX): `IncreaseAngleMin` 0.1 / 0.4 / 0.3, `IncreaseAngleMax` 0.2 /
0.6 / 0.6, `IncreaseSpeed` 1.2 / 2.0 / 0.9, `DecreaseSpeed` 0.4 / 0.6 / 0.6, `TextureScale` 30
in all; `UseSlope` true in all. `EnvData.MaxWaveHeight` 256 / 256 / 250, `ChoppyWave` 0.03 /
0.0375 / 0.0375.

Reading (Unknown, not used for the values): `Scale.Y` grows with the wind band while X and Z
stay (GWX widens them at 15 m/s), which would fit a fixed wave pattern made taller with the
wind (stock 0.17 → 0.28 from 8 to 15 m/s, × 1.65, where a fully developed sea grows × 3.5);
`SeaFoam` with `UseSlope`, rates and angle limits would fit foam that builds on steep
slopes and fades over seconds. Neither unit nor meaning can be read from the data alone.

## OpenSH comparison

The sea at these winds is fitted to the pictures (`documentation/ocean.md`, "Spectrum";
`documentation/rendering/ocean/shading.md`, "Whitecaps"):

| Wind | Before: `H_s` / peak wavelength / whitecaps | Now |
|---|---|---|
| 3 m/s | 0.20 m / 8 m / none | 0.45 m / 18 m / none |
| 10 m/s | 2.25 m / 88 m / 1 % | 3.0 m / 65 m / 4 % |
| 15 m/s | 5.05 m / 197 m / 4 % | 5.0 m / 95 m / 9 %, streaks along the wind |

Before, the 10 m/s sea drew as flat ripples with a few small, crisp white specks; now steep
faces and soft whitecap patches like the original's. Still unlike the original: the storm's
foam reads greyer under our rain and fog; the 3 m/s sea's undulations are finer; the boat
rides high on the crests at times (the hull's heave resonance lies near the 10 m/s waves'
period) where the original's sits low with the sea over the deck.

Spray off the crests (2026-12-14, our note): the original's storm stills at 15 m/s (the
user's, `storm.md`) show soft white over a few breaking crests, the daylight series' none
that can be told from foam; none at 10 m/s. OpenSH throws spray off the highest crests
from 11 m/s (`documentation/rendering/effects/particles.md`, "Storm spray"): at 15 m/s faint wisps
blown off crests near the boat and on far crests, none at 10 m/s.

## Open

- Wave period and height measured over time (a video at 5, 10 and 15 m/s: crest passing
  times at a fixed mark, the boat's bow rising and falling).
- Whether foam builds and decays over seconds (`SeaFoam` rates) and whether spray flies off
  the crests in a storm (not seen in these stills).
- The sea at 5 and 7 m/s (no pictures yet; ours is interpolated).
