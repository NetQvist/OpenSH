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

### 2026-12-18 — the deep water black, or an oval of another hue round the view's centre
- What happened: with GWX the view under water was black at any depth by day; with stock, looking down from 45 m showed a lighter oval with a darker rim round the boat, from some 60 m down a black frame, and a level view from 50 m a white upper half over a black lower half.
- Cause: three things fitted near the surface only. The water's glow falls with the camera's depth by `exp(-K d)`, 1 EV every 6 m, and was written as it is into 16-bit float targets: under 2^-14 a channel is a subnormal the filtered passes do not keep (the oval is where one fell under it), under 2^-24 it is 0, and the meter's range and upper limit ended there too. The under-water fog colour of GWX is 1,2,3 at a high sun and 0,0,0 at night: an albedo of nearly 0, the glow 7 stops under stock's. And the glow of a rising ray grew to the surface's light undimmed, `e^((K-c) depth)` times the level glow.
- Fix: an under-water frame is stored pre-exposed by the daylight's fade to the eye's depth and by what lifts a dim water's glow to a fixed level, taken out again by the tonemap or carried in the meter's state (`frame.wgsl` `water_eye_gain`); the meter keys on the fog colour's own display brightness; a fog colour darker than the stock night's is lifted to it (`UNDERWATER_FOG_FLOOR`); brighter water above the eye counts over 12 m of rise only (`WATER_RISE_DEPTH`) (`documentation/rendering/under-water.md`, "Pre-exposure", "Light from above").
- Prevention: a radiance that falls exponentially with a distance the camera can travel is stored relative to the camera's own level, never as it is (a 16-bit float is normal from 2^-14 only); a value read from the data is checked for its darkest and brightest entry in every set before it scales anything. Check a changed water term from 5, 50 and 130 m, level, straight down and straight up, by day, at dusk and at night, in stock, OAE and GWX.

### 2026-12-18 — a script edit cut a module's code far from its target
- What happened: while replacing a save macro block in `opensh-sim/src/air.rs` with derives, a scripted edit removed a large block of unrelated code.
- Cause: the edit searched for the block's end as the bare text `});`, which matched much further down the file than the macro's own end.
- Fix: the file was taken again from the last commit (read only, `git show HEAD:<path>`) and the block removed by its exact text.
- Prevention: a scripted edit that cuts between two markers must anchor both ends on text unique to the block (or on the parsed item), and compare the line count removed with the block's size.

### 2026-12-18 — a stern plane set to rise drove the bow down
- What happened: with the planes' force built (round 4), an ordered dive pitched the bow up, and a crash dive from flank, once the sign was fixed, pitched past 30° and on to 70°.
- Cause: the planes' angles are kept "+ = rise" for both pairs, but a stern plane rises the boat by pushing her stern down, so its force acts the other way to the bow planes'; the force code took both angles alike. The runaway pitch then came from the buoyancy acting at one point: nothing righted a hull whose stern lifted near the surface while the planes, at 3°/s, came round too late.
- Fix: the stern pair's angle is negated in the force (`vertical_step::motion`); the reserve buoyancy is spread along the hull over the same band as the resistance, so a lifted stern loses its share.
- Prevention: when a sign convention ("+ = rise") names an effect rather than a direction, check each part's force direction by a one-line probe (one plane over, the others level) before fitting anything; and probe a crash dive from flank after any change to the pitch model.

### 2026-12-18 — the buoyancy's force and its spread counted two different bands
- What happened: after round 4 the stock VIIC's crash dives ran 8-10 m behind the records and an ordinary dive took 74 s to periscope depth; the open values (planes' places, inertia) had been fitted around it.
- Cause: the reserve buoyancy's spread along the hull (the righting) used the specification's band between the two draughts, the total force a fixed 1.3 m from the trim (`Vertical::buoyancy`); at full main ballast the force called her neutral with the keel 0.6 m short of the band's end, where the spread still held her level. The band also started at the gauge's datum, 0.27 m above a VIIC's draught, a span with no buoyancy at all.
- Fix: the force is the sections' mean share of the same band (`vertical_step::motion`), the band counted from the surfaced trim (`SubmarineParams::band_keel`); the crash dives now meet the records within 2 m.
- Prevention: when one quantity (here the buoyancy) enters both a force and a moment, compute both from the same per-section terms; check that the sum of a spread equals the total it stands for before fitting other values around it.

### 2026-12-18 — Ursa Major "not there", and every star alike
- What happened: on a bridge still for Ursa Major (47.5 N, 1941-10-15 21:00 UTC, looking 340°) the Dipper's computed places held a star only at Dubhe, and every star looked the same, so no constellation could be recognised.
- Cause: three things. The check projected the computed places with a 50° vertical field, but the bridge camera's field comes from the data (about 60°), so the circles fell off the stars, not the stars off the sky; the sky itself had no precession (the J2000 list drawn for 1941, 0.5-0.8° off); and the magnitude curve (0.75 of the real differences, the peak capped at 2.2 × magnitude 1's, set after the bloom-disc entry above) put magnitude 1 to 5 all at display white at the metered night exposure.
- Fix: `NightSky::at_epoch` precesses the stars to the date (`stars::precession_from_j2000`); the peaks follow 2.512 × per magnitude in units of the night glow, softly capped near white, the brighter stars wider instead (`sky_stars.wgsl`, `documentation/rendering/sky.md` "Stars"); a GPU test aims at named stars' textbook places; `--look-pitch` for first-person stills of high stars.
- Prevention: before calling a sky misplaced, fit the camera (yaw, pitch, field) to the still's stars or take the field from the camera's own data, never assume the default; a star curve is checked by the stars' peaks and light per magnitude class at the game's metered exposure, not at a test's fixed one.
