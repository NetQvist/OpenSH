# Rendering: ocean shading

Part of `rendering/ocean/README.md`.

- **Twilight and night**. Under a data sky the near sea gains up to 1.65 times
  its light as the sun drops from the horizon to 6° below it. The extra light
  falls by half at the radiance equivalent to 0.014 linear display grey and
  rolls off with squared relative luminance. Black stays black. Distance fades
  the adjustment between 100 and 600 m, before fog and the horizon. None in rain
  (`storm.md`).
- **Distant ripples**. Between 80 and 350 m the broad, world-anchored ripple
  blend also varies unresolved slope variance by up to ±55 % about its mean.
  This changes reflection spread and glitter together. The variation eases in
  with wave height, fades on slicks and disappears as the longest pixel
  footprint spans 0.5 to 1.5 noise cells.

- **Shading** (per pixel, all in the renderer's linear units, consistent with the sky):
  - normal `normalize(T_z × T_x)` and the Jacobian from the filtered grids (Tessendorf,
    "Simulating Ocean Water", 2001);
  - shading normal from the grids read one mip level coarser than the pixel footprint
    (`NORMAL_BIAS`; the slopes it drops count as unresolved), the smallest cascade's slopes
    at weight 0.55 and the middle one's at 0.7 (`ocean::DETAIL_WEIGHT`, `MID_WEIGHT`; the
    rest of their variance widens the glint). The smallest cascade is read twice, the second
    copy turned by 1.1 rad and scaled by 0.77, blended by 50 m value noise plus a
    finer world-anchored variation (128 cells per large patch, amplitude 0.4,
    filtered to zero with distance). The blend uses weights
    `a² + b² = 1` (slope statistics kept), so its 37.5 m patch does not repeat visibly.
    Together these replace the fine, high-contrast pattern of dashes and the bright/dark
    pixel speckle the full-resolution slopes drew at mid distance with soft, broad waves;
  - sky reflection by the water look's curve `bias + intensity · rise`, the bias (the data's
    `ReflBias`, scaled) added at every angle, not a floor, the intensity the wind band's
    `ReflIntensity`, at most 1. The rise is
    the larger of `(1 − cos θ)^p` and the low angles' curve `1 / (1 + (e / 10°)^2.5)` of the
    view's elevation `e` over the facet (`REFLECTION_MOSTLY_DEG` 10: the sea mostly reflected
    sky from about 10° above the horizon down, fully at grazing; no data key;
    `REFLECTION_TAIL` 2.5, *ours*: water's own reflectance from 17° up, with no end:
    `rendering/under-water/shafts-and-checks.md` "Circles round the camera"),
    with the exponent widened by the unresolved slopes (`p·e^{−2.69σ}`, the exponent of
    Bruneton et al. 2010, eq. 15) and the rise damped by `1 / (1 + 60 σ^1.5)` (their damping
    has 22.7; 60 is *our fit*: the far sea
    reflects about 0.4–0.6 of the sky, so the clear sea stays dark teal up to a crisp
    horizon, the sea 30 px under the horizon at 0.37–0.40 of the sky's linear brightness
    against the target 0.39–0.45, 0.91 before; σ is the slope s.d. of the unresolved
    slopes along the view, so the near, resolved water keeps the look's full rise), times the sky radiance along the reflected ray from the atmosphere
    model (`atmosphere.wgsl`, 8 steps) with its elevation scaled by 0.5
    (`REFLECTION_FLATTEN`, *our fit*): the sea carries its pale horizon colour, not the
    deep blue of the upper sky. With the data's sky
    the reflected sky is instead the dome's reflection picture (`reflex_*`) along the same
    flattened ray (`rendering/sky.md`, "Sky from the data"). Hulls, buildings and the coast replace it where the
    reflection pass's picture shows them (`rendering/reflections.md`);
  - the reflected sky is averaged over a cone around the reflected ray, half-angle
    `√2·α` (`REFLECTION_CONE`: slope s.d. `α/√2` of the glint's roughness, doubled by the
    reflection) plus twice the turn of the shading normal across the pixel (its screen
    derivatives): the cloud deck is read at the mip of the cone's footprint on the deck,
    and the broken clouds' edge is widened by the density's spread inside that footprint
    (`wx_cloud_level_filtered`: edge `√(0.3² + (2.5σ)²)`, σ from the map's R² channel),
    so the result is the share of the footprint under cloud, not a threshold of its mean.
    The reflected sky also passes the weather's fog out to 200 km as the sky pass draws
    it, so rays near the horizon carry the visible horizon's colour. Through twilight
    (the weather's `twilight_sky_gain` above 1) the reflection instead sees the sky over
    the dark haze band, by `(gain − 1) / 4` (`TWILIGHT_REFLECTION_CLEAR`), and the glow's
    luminance, grey, once more per unit of the extra gain (`TWILIGHT_REFLECTION_EXTRA`: 9 ×
    the glow at the full gain where the dome takes 5 ×), tinted warm
    (`TWILIGHT_REFLECTION_TINT` 1.25, 1, 0.92 linear). *Our fit* at 21:00: the target far sea
    (76, 82, 89) is twice as bright as its horizon band, about 0.6 of the sky over it, and a
    warm grey; ours reflected the band (28, 41, 51), then a blue 70, 81, 90, now 76, 81, 89. Before (under broken cloud): one sharp ray per pixel through the
    rippled normals turned the sea into a pixel-sharp mask of flat grey (cloud) and dark
    navy (gap) blotches at every distance, and dotted white lines at grazing views; the
    unfogged far deck behind the horizon drew thin dark lines on wave faces turned away
    from a low eye. Stills before/after in `tools/local/game/water/`
    (`before_*`/`after_*`, viewer `--demo --ocean --weather partly|overcast|storm`);
    `gpu_render_ocean_cloud_reflection_has_no_hard_split` (640×360, broken cloud, 5/8/12
    m/s, looking 30° down from 12 m and 3° down from 3 m: neighbours jumping by more than
    8 sRGB levels were 4.4–8.2 % of the sea before, 0–0.3 % after; limit 1.5 %);
  - **Sunlight on waves** (`solar_glitter`). With a reflection picture, the painted
    sky supplies the broad glow. The direct reflection also uses the resolved slopes
    of the two shorter wave bands at full strength, reduced in the hull's slick.
    A Gaussian distribution of slopes about the local facet normal gives the density
    of facets aligned with the half vector between eye and sun. Water Fresnel and
    Smith masking weight their contribution. In addition to unresolved slope variance
    the width includes the sun disc, normal variation across a pixel and the core
    of the sub-grid distribution. That core widens with wave height and rain.
    The shader limits peak brightness relative to the horizon before applying
    `SunReflectColor` relative to clear weather, local sun visibility, reflected
    object coverage, overcast, precipitation and fog. A zero table value leaves
    the painted glow. Foam covers the light and oil dulls it. The direct reflection
    disappears as the sun sets. See `gpu_data_sky_wave_glitter_follows_the_sun`.
  - **Atmosphere model without a reflection picture**.
    GGX with `α²` = unresolved slope variance of the pixel footprint (table above,
    by the footprint's mip level per cascade) + sub-grid ripples (Cox & Munk 1954 total
    `0.003 + 5.12·10⁻³ U` minus what the grids hold, at least 0.002) + the sun disc. Distant
    and small-scale waves therefore widen the glitter path instead of flickering (after
    Bruneton, Neyret & Holzschuch, "Real-time Realistic Ocean Lighting using Seamless
    Transitions from Geometry to BRDF", 2010), plus a broad, faint lobe (`α² + 0.03`, weight
    0.35: the sheen round the glitter). The sum is softly capped
    at 2 × the luminance of the sky just above the horizon, falling towards steeper views as
    `(1 − sin depression)^8` (`g·C/(C + g)`, `GLINT_OVER_HORIZON`, `GLINT_CAP_VIEW_POWER`: the
    intended glitter is brightest just under the horizon and a dim sheen near the camera,
    sRGB 72–104 about 12° down at every sun height from 9.5° to 35°, where ours stayed at the
    cap down to the sun's mirror point, 148 at 08:00 and 205 at 18:00, now 94 and 115;
    the horizon luminance comes from the CPU in
    `frame.weather.night_sky.w`, clouds and the night and twilight glow included) and made
    half grey (`GLINT_NEUTRAL`: the stock tables' `SunReflectColor` is grey from 15° up).
    *Our fit*: the
    intended glitter is a broad silver sheen, never clipped; ours was a clipped white
    column at a low sun with the hull a black cut-out in it (the meter exposed for it). In
    fog (level 1 and up, × the fog share `thin.y`) the sun's glint is dimmed by the fog
    layer's transmittance along the sun's direction from the eye (*our fit*: no
    glitter in GWX heavy fog with the sun 6.8° up). Fires' glints are not capped;
  - moon glint (the moon's glitter path; only with a moonlit scene, i.e. where the set has its
    own moonlight, OAE: stock and GWX draw none, `rendering/weather.md` "Night"): the same GGX lobe for the moon's light (dimmed by
    the deck), softly capped on its own at 0.5 × the moonlight's illuminance (luminance of
    `frame.weather.moon_light`, `MOON_GLINT_OVER_LIGHT`, no fall towards steeper views) and
    made half grey: a silver column with the swell in it from the horizon to below the
    moon, a ship in it a dark cut-out. Under the sun's cap (2 × the night horizon, which is
    near black) the path was gone: full moon 21° up, 6 m/s, clear, the path 34 against the
    sea's 22 sRGB just under the horizon, now 56 against 25 with a boat at 700 m in it at
    2–3. *Our choice*:
    a clearly visible path that never clips; a low moon's path stays grey, not orange;
  - water body: mostly the water look's light colour, its dark colour mixed in looking
    straight down (mixed by `1 − 0.35 (n·v)²`, `STEEP_DARK`: the intended sea right below
    the camera is grey-teal, not dark), times 0.7–1.3 by the wave faces turned to or from
    the sun (`1 + 2(n·l − l_y)`: soft broad swells), as diffuse reflectance of sun + sky
    irradiance, times 1.6 (`BODY_GAIN`: the light the water scatters back up, the
    subsurface term of the Sea of Thieves talk, Ang, SIGGRAPH 2018, lumped into the body),
    times (1 − F). The look's colours are the colours seen, so the body is lit 80 % by the
    irradiance's luminance and 20 % by its tint (`BODY_NEUTRAL_LIGHT`): lit by the bluish
    overcast sky it turned navy instead of grey-teal. *Tuning*: under overcast the near
    water about 0.15 of the horizon sky's linear brightness, R:G:B about 0.65:0.9:1;
    checked in clear weather, at a low sun and at night (the sea stays
    teal to dusky blue under an orange sun). At night the body's light takes half the
    outdoor fill's hue (`frame.weather.fill_tint`, the tables' `AmbientLightColor`, blue at
    night; `BODY_NIGHT_HUE` 0.5, blended in as the sun sinks to 12° below): the target
    night sea is navy (10, 18, 24), the data's teal body colours alone left ours
    green-black (7, 16, 19; now 5, 16, 23; *our fit*); light through thin wave crests (green, 0.3 of
    the earlier guess, stronger above the mean height and looking towards the sun);
  - <a id="whitecaps"></a>**whitecaps** where the Jacobian of all but the smallest cascade is
    below the threshold, the Jacobian read no finer than 4 m texels (`WHITECAP_TEXEL`:
    whitecaps break on the larger waves' crests; read at full resolution they sat in rows
    on every 8–15 m wave's crest). The fold is also read 1.5 mip levels coarser at the same
    point, at weight 0.5 (`WHITECAP_HALO_BIAS`, `WHITECAP_HALO_WEIGHT`), so a breaking
    crest's foam lies in a soft halo round it (read 6 m either side along the waves, a thin
    crest drew two or three parallel dashes from above). The whitecap pattern below moves
    the cover's edge by up to 0.4 of a ramp (`WHITECAP_EDGE_NOISE` 0.8 × (pattern − ½)): the
    edge of a threshold on bilinearly read 4 m texels runs straight across each texel, and
    seen from above at 8 m/s the whitecaps drew as flat white triangles and diamonds. Inside,
    the cover ramps in softly with the fold. The normalised crest height shifts
    intermediate folds toward more cover at the lip and less in troughs, leaving
    zero and full folds unchanged (`smoothstep(0.25, 0.95)`, *our fit*: small soft
    patches on the crests) and is mottled by value noise in cells of about 4.2, 1.6 and
    0.8 m (weights 0.3, 0.3, 0.4). The turned middle octave offsets the finest by up
    to half a metre along the wave axis. Thin gaps retain 12% of the cover even in
    a dense fold. The data's `EnvSim.SeaFoam` (`opensh_world::SeaFoam`, handed over by
    `opensh_app::foam::whitecap` as `WhitecapFoam`, `Renderer::set_whitecap_foam`) shapes
    them: with `UseSlope` the cover is multiplied by a smoothstep of the face's slope angle
    (arc cosine of the normal's y, before the grazing correction) from `IncreaseAngleMin`
    to `IncreaseAngleMax` (radians, Likely), so gentle faces keep none; the data's foam
    frames (the wake foam's) are mixed into the pattern at 0.4 (`WHITECAP_TEXTURE_WEIGHT`,
    *our choice*), one tile per `TextureScale` metres, advancing `AnimationSpeed` frames
    a second (0 in the mod sets: the first frame stays). Without `SeaFoam` (default
    `WhitecapFoam`) the whitecaps are the folds alone.
    <a id="foam-rise-and-fade"></a>**Foam rise and fade**: `IncreaseSpeed` and
    `DecreaseSpeed` (`WhitecapFoam::rise`, `fall`: foam level gained and lost a second;
    stock 1.2 / 0.4, OAE 2.0 / 0.6, GWX 0.9 / 0.6) drive a foam history round the camera
    (`pass::ocean::foam_history`): 512 × 512 texels of 2 m, world-anchored, recentred in
    whole texels when the camera has moved 64 texels. Once a frame after the main view's
    grids are blended (`OceanPass::record_foam`, on the effects clock), a compute step
    (`ocean.wgsl` `foam_history_step`) moves each texel's level towards the folds' foam there
    (`whitecap_folds`, the fold with its halo, 0 … 1) by at most `rise·dt` up and
    `fall·dt` down; texels new to the map, a first step, a step of more than 2 s or a
    backwards clock take the folds' level (the map's z and w channels hold the lingering
    foam, `lingering-foam.md`). The shader adds the difference (`foam_lag`):
    where foam is still building the cover is lower, where a crest has passed it keeps at
    least the level held (stock: a full whitecap is gone about 2.5 s after its crest).
    The difference fades out over the map's outer tenth; beyond the map the foam is the
    folds' alone. Without rates (default `WhitecapFoam`) no history is kept. The picture
    thus depends on the frames before (a headless frame after a fresh start shows the
    folds alone). Above 10 m/s, foam streaks along
    the wind over the wave faces round the whitecaps. High, steep faces also
    shed foam as compression builds. Steepness uses the displaced normal before
    the grazing correction so looking away cannot trigger a breaker. Rough
    troughs lose up to 25% of surface light as a proxy for sky occlusion,
    fading with distance. Windrows thin in troughs, with a filtered 128-cell
    noise layer on the shortest cascade breaking up nearby foam. Streaks
    reach up to three ramps beyond the fold:
    the smallest cascade's noise averaged over 14 m along the axis, cut at 0.58–0.8,
    strength `ocean::foam_streaks` (0 at 10 m/s to 1 at 17 m/s, *our fit*; Beaufort 7–8:
    foam blown in streaks). Where the waves are filtered away, the average cover instead
    (coverage × (1.2 + 2 × streaks): the halo and the streaks add to it). Lit as a diffuse
    surface (albedo 0.8, mostly by the sky light's brightness, not its tint), at most 50 % opaque (`WHITECAP_OPACITY`: whitecaps
    are translucent grey-white, not solid). Cost: eight texture reads per sea fragment (two
    textures of two cascades, here and blurred) and the streak noise above 10 m/s. The
    thin foam a crest leaves after its whitecap has faded is the lingering foam (ours:
    `lingering-foam.md`, the history map's other two channels); the
    spray off the crests in a storm is drawn
    as particles (`rendering/effects/particles.md`, "Storm spray"). The cover is one function,
    `whitecaps`, drawn from above here and from below by `underside` (`rendering/under-water/surfaces-and-caustics.md`,
    "The surface from below");
  - <a id="gale-sea"></a>**Gale sea** (`gale_share`, *our choice*): under a full overcast deck by day, by the
    foam streaks' share of the wind or 0.6 × the rain's strength, whichever is more, the water
    body falls to half its light and loses half its tint (`GALE_BODY`, `GALE_GREY`) and the
    whitecaps grow to 90 % opaque, at least 1.45 × as bright as the haze
    (`WHITECAP_GALE_OPACITY`, `GALE_FOAM_OVER_HAZE`): slate water between white crests. Near
    the eye (pixels up to 0.25 m) a second reading of the data's foam frames, 2.5 times finer and
    turned, tears the foam into a lace. Two more texture reads there, only with foam streaks;
  - sun shadows from the cascades (`sun_shadow`), on the sun glint, the body and the foam;
    the water body keeps 60 % of the sun's light under a hull's shadow (`BODY_SHADOW_LIGHT`,
    *our choice*: light entering the water round a shadow scatters under it, so a shadow on
    deep water only greys it; fully dark, a tower's shadow read as a black blot beside the
    hull at a low sun);
  - aerial perspective: the sky model integrated along the view ray to the surface (8 steps),
    so the sea fades into the horizon haze of the same sky.
