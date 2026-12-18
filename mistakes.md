# Mistakes log

Record every mistake made while working on OpenSH: what happened, why, and how it was fixed.
When a pattern is clear, turn it into a rule in the relevant `instructions/*.md` file and
remove the entry here (note the migration in the commit message). Keep this file short.
Don't keep a history of migrated or removed entries here (no "migrated on …" remarks): git
has the history. With no open entries, the section just says _None._

## Format

```
### YYYY-MM-DD — short title
- What happened:
- Cause:
- Fix:
- Prevention / migrated to:
```

## Open entries

### 2026-12-17 — stars drawn as huge bloom discs
- What happened: after the star field became the real 500-star catalogue, the night sky showed soft white discs up to a quarter of the screen wide beside a few point stars.
- Cause: each star is a one-pixel Gaussian whose peak radiance is flux / (2 pi sigma^2), about 10^6 times its flux; the catalogue's brightest stars (magnitude -1.4 to 1) at the night exposure sent single pixels orders of magnitude over display white, and the bloom mip chain (no threshold) spread that into discs. The old procedural field had almost no stars that bright.
- Fix: every star's peak radiance is softly capped (`SKY_STAR_PEAK` in `sky_stars.wgsl` `sky_star_field`), the brightest stars kept brighter by a slightly wider core and a faint glow, and the magnitudes compressed (`SKY_STAR_GAMMA`).
- Prevention: an emitter of a point size must have its peak radiance bounded before it reaches HDR post-processing; check a changed star, light or sun source at the night exposure in a still.

### 2026-12-18 — circles round the camera in the sea, from below and from above
- What happened: looking up from 50 m the surface showed a dark disc with a ragged rim centred on the camera, in a lighter, textured surface; from above, a calm sea showed a dark disc under the camera with the pale reflected sky beginning at its edge. Both followed the camera and grew with its depth or height.
- Cause: two terms that switch at a fixed angle from the vertical, each fitted alone. Below: the window's light had been dimmed with the way down (`exp(-K_d d)`, to stop a blown-out window) but not the mirror round it, which kept the glow of the water just under the surface; the data's view extinction is a ninth of the daylight's falloff, so from some 15 m down the mirror outshone the window. Above: the low angles' reflection was `1 - smoothstep(0, 20 deg, e)`, which is 0 from 20 degrees over the facet, and the stock look's bias is 0.
- Fix: `ocean.wgsl` `underside` dims the mirror's glow with the way down as the window's light is (`exp(-K reach)`, `reach` capped at the window's longest slant to the eye's depth), the foam's own light kept; `fresnel_look`'s low-angle curve is `1 / (1 + (e / 10 deg)^2.5)`, water's own reflectance from 17 degrees up, with no end (`documentation/rendering/under-water.md`, "Circles round the camera"). A foam test that compared sub-level differences in a near-black frame (`gpu_wake_foam_from_below_fogs_with_distance`, 18 of 255) now renders at the under-water exposure.
- Prevention: a fitted factor on one side of an angular boundary (Snell's window, a reflection ramp) is applied to the other side too, or the boundary shows; a falloff by view angle has no finite end. Check a changed sea term looking straight up from 5, 15 and 50 m and straight down on a calm sea (`--wind 1`) from 50 m; a test of an image difference must expose the frame so the difference is several 8-bit levels.

### 2026-12-18 — a script edit cut a module's code far from its target
- What happened: while replacing a save macro block in `opensh-sim/src/air.rs` with derives, a scripted edit removed a large block of unrelated code.
- Cause: the edit searched for the block's end as the bare text `});`, which matched much further down the file than the macro's own end.
- Fix: the file was taken again from the last commit (read only, `git show HEAD:<path>`) and the block removed by its exact text.
- Prevention: a scripted edit that cuts between two markers must anchor both ends on text unique to the block (or on the parsed item), and compare the line count removed with the block's size.
