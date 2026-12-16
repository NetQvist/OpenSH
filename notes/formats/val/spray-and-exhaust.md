# .val: spray and exhaust generators

Part of [val.md](../val.md); the bow and stern spray generators and the exhaust generators.

## Spray generators

Read from the bytes of every ship and boat `.val` (`data/Sea`, `data/Submarine`) with its
same-name `.dat` in all three sets (2026-12-14): each `FastParticleGenerator` targets a node of
the `.dat` (named `…_siajB`, `…_siajF`, `…_siajF2`, and for boats `…_siajF01`, `…_siajF01_02`,
`…_siajF02`); its place is the node's rest transform through its parents, lifted to the
waterline as the model is. Stock 49 surface classes (47 with three generators, 2 with four),
OAE 181, GWX 170 (two to four each); every class has the same layout (Confirmed over the three
sets):

- *Stern* (`siajB`): one generator on the centre line a few metres inside the stern, on the
  waterline; `twirl_soft` particles (`Materials.dat`, tinted blue-green), `Life` 1–2 s, rates
  500–600, `SpeedDirection` straight up or none: low churned water behind the screws.
- *Bow* (`siajF` and `siajF2`, the boats' `siajF01…`): two or three generators on one point at
  the stem, on the centre line (within 0.4 m; one OAE/GWX liner 3.7 m off it, a carrier
  1–1.4 m), at the waterline (within 0.6 m on most; a few hulls 1–3 m below), 0–4 m aft of the
  hull geometry's foremost point (median 1.3–1.9 m), 6–11 m on the battleships' and carriers'
  raked stems: the stem at the waterline. Two OAE models put theirs about 30 m ahead of their
  geometry (OpenSH clamps the bow to half the hull's length). The pair throws to port and to
  starboard (`SpeedDirection` mirrored in x); the boats add one with no direction (foam at
  the stem), the motor torpedo boats one thrown up the middle.
- Particle types by `Material`: warships' bow `splash_vert01` (thrown up and out,
  `SpeedDirection` (±0.8, 0.55–0.6), rate 1000 each, size 0.2–0.4 m); merchants' and small
  craft's bow `splash_vert` (thrown flat, (±0.98…1, 0–0.2), rate 250–500, 0.3–0.4 m); the
  boats' bow `bubble01_alpha` (thrown flat, rate 500, and the foam one at 2000).
- Bow `Life` (the longest of the thrown ones; stock / OAE / GWX classes): 1 s destroyers,
  escorts, corvettes, light cruisers (20 / 30 / 47); 1.5 s motor torpedo boats; 2 s the
  boats, battleships, carriers, heavy cruisers and small merchants (13 / 67 / 67); 3 s and
  4 s the larger merchants (14 / 80 / 46); 0.75 s one GWX class. `LifeScale` is 1 in every
  one read.

Rule (OpenSH, `opensh_fxdata::ship_spray::bow_spray`): the bow's generators are the foremost
one (least distance to the bow) when it lies ahead of the model's origin, with every
generator within 0.5 m of it; their spray is that of those that throw (a non-zero
`SpeedDirection`). It picks the `siajF` group in every class of the three sets; the only
others it meets are two OAE/GWX dock models whose generators sit on a small boat inside.
No boat's generator sits on a mast (periscope, snorkel): the stern-and-bow layout above
holds for the boats too, so a mast's feather has no spray data of its own (OpenSH draws
each the same, `documentation/rendering/effects/wake-wash-and-cost.md`, "Mast feathers").

### Stern and bow values of the Type VIIC (read 2026-12-15; stock and GWX the same)

- Stern (`siajB`): `$twirl_soft`, `Life` 1.5, `Rate` 600 (± 500), `Size` 0.2 (curve
  0.5, 1, 1.5, 1, 1), `SpeedDirection` (0, 0, 0), `Velocity` 0.9, `Weight` 0.2, the colour
  keys' opacity 0.5, 0.4, 0.1, 0; `EmissionArea` (0.05, 30), `LifeTime` 10, `RunMode` 1,
  `UseShipWakeColor` and `LocalMovement` true; height window −0.3…0.4, speed window
  0.15…0.4 (`MinParameters`: velocity 1, weight 1, size 0.8, opacity 0.4, life 0.5,
  density 1).
- Bow pair: `$bubble01_alpha`, `Life` 2, `Rate` 500, `Size` 0.3, `SpeedDirection` (±0.3, 0,
  0) (length 0.3, not a unit vector), `Velocity` 0.9 (curve 1.2, 0.5, 0.3, 0, 0), `Weight`
  0.2 (curve 10, −2, 2, 9, 4), colour-key opacity 0.1, 1, 1, 0.2, 0; `EmissionArea` (0.02,
  30); `Wind.LocalWind` (0, 0.4, 0) on one; height window −0.25…1.0, speed window 0.2…0.5
  (`MinParameters`: velocity 0.5, weight 0.6, size 1, opacity 0.2, life 1.3, density 0.7,
  `LocalWind` (0, 0.3, −0.4)). The centre foam generator: rate 2000, no direction, height
  window −0.28…−0.1 (only while the stem dips).

### Bow spray sizes side by side (GWX, read 2026-12-16)

| Class | Bow `Size` | Growth over life | `SpeedDirection` | `Velocity` | `Life` | `Weight` |
|---|---|---|---|---|---|---|
| Type VIIC | 0.3 | 0.5 → 0.7 | ±0.3, 0, 0 | 0.9 | 2 | 0.2 |
| KLS merchant | 0.35 | 1 → 2.5 | ±0.6, 0, 0 | 0.9 | 4 | 0.2 |
| Flower corvette | 0.2 | 1 → 2 + | ±0.6, 0.4, 0 | 0.9 | 1 | 1.0 |

Whatever the unit, whether `Size` is a width or a radius and whether the growth curve is a
multiplier, the merchant's bow sprites come out about four times the boat's (0.35 × 2.5
against 0.3 × 0.7), while the observed merchants and warships show a low mound (1–1.5 m)
and the boat a low wide band of spray at the waterline, about 1–1.5 m high at the stem and
reaching 3–4 m out (`notes/observed/presentation/exterior-rendering.md`, refs 27 and 28; an
earlier reading of a 2–3 m plume was wrong). The boat's bow bitmaps carry no upward throw
(direction flat, the weight curve 10, −2, 2, 9, 4 pulling them down but briefly), which
fits that band; their single throw speed (0.9 ± 0.1) and the 30° cone alone draw it as a
thin line at its reach. Every bitmap of these generators has `WindCoef` 1 (VIIC, KLS,
Flower). OpenSH's readings and fits: `documentation/open-values.md`, "Hull spray".

## Exhaust generators

The packs' boats carry two more `FastParticleGenerator`s on nodes of their own inside the
`.val` (`SELRB`, `SERBR`, port and starboard aft on the casing), with materials embedded in the
`.val` named `$…_Exhaust_L1…L3` / `R1…R3` (`black_smoke` textures). OAE: the Type XXI, IIA,
IID, VIIB, VIIC, IXB, IXC, IXD2; GWX the same and the IIB and IXB4 variant. Stock has none
(read from the bytes of every boat `.val` of the three sets, 2026-12-15). Each has three
bitmaps: `Life` 12 (± 1), `Rate` 150 with a pulsing rate curve (1, 0.1, 1, 0.1, 1 and 1, 0.5,
0.5, 0.1, 1), `Size` 0.12 (curve 7, 10, 10, 14, 17), `SpeedDirection` (±0.1…0.35, 1,
−0.8…−1.0), `Velocity` 0.55–0.65, `Weight` 0.15–0.25 (curve 1, 1, −0.04, −0.4, −0.4),
`Opacity` 0.1, colours grey `999999` to `D8D8D8` to white, colour-key opacity 0, 0.7, 1, 0.3,
0, `LocalMovement` false; the generator `EmissionArea` (0.075, 7), `LifeTime` 20,
`GlobalScale` life, density, velocity, weight, opacity 0.5, size 0.3, `GlobalWind` ±0.01;
height window −0.135…2.0, speed window 0…1.0 (`MinParameters` 0.1, opacity 0.25). Reading
(*Likely*): the diesels' exhaust, a pale grey haze trailing from the casing aft. OpenSH shows
it while the diesels run (`documentation/rendering/effects/particles.md`, "Hull spray").
