// Sky pass: the physically based atmosphere (single scattering raymarched, multiple
// scattering and transmittance from look-up tables) as the background (documentation/rendering/sky.md,
// "Sky"). Drawn inside the forward pass after opaque and masked geometry, as a full-screen
// triangle at the far plane (reverse-Z depth 0) with depth test GreaterEqual, so only
// pixels no geometry covered are shaded.
//
// Group 0 (`frame`) comes from frame.wgsl, the weather from weather.wgsl and the
// atmosphere model from atmosphere.wgsl, all prepended by the renderer.
//
// Weather and night (weather.wgsl, sky_stars.wgsl): the moonlit atmosphere (the same model
// lit by the moon), the night sky's glow, airglow, twilight arch, Milky Way, stars and the
// moon's disc behind the cloud deck, then the fog along the ray.

const VIEW_STEPS: u32 = 24u;
// Steps of the moonlit atmosphere (dim: fewer suffice).
const MOON_STEPS: u32 = 8u;
// Sun disc radiance cap (half-float range; the disc size comes from frame.sun_disc).
const SUN_DISC_MAX: f32 = 30000.0;

// The volumetric clouds' picture (src/pass/clouds.rs, clouds.wgsl; documentation/rendering/
// clouds.md): x 1 = drawn (the main view with volumetric clouds; else the flat deck), yz 1 /
// the frame's size in pixels. Colour: rgb the clouds' light, a their transmittance; aux: r
// the hidden share weighted by the air in front, g their mean distance (km).
struct SkyClouds {
    on: vec4<f32>,
};
@group(1) @binding(0) var<uniform> sky_clouds: SkyClouds;
@group(1) @binding(1) var sky_cloud_color: texture_2d<f32>;
@group(1) @binding(2) var sky_cloud_aux: texture_2d<f32>;
@group(1) @binding(3) var sky_cloud_samp: sampler;

// How much of the volumetric clouds' shading the rain's veil over them keeps, and the range
// of that shading against the veil's own colour. *Our fit*.
const SKY_VEIL_SHADE: f32 = 0.6;
const SKY_VEIL_RANGE: vec2<f32> = vec2<f32>(0.55, 1.25);

// True when the sky draws clouds: the volumetric picture or the flat deck in front.
fn sky_has_clouds(deck: vec3<f32>) -> bool {
    return frame.weather.cloud_map.w > 0.5 && (sky_clouds.on.x > 0.5 || deck.z > 0.0);
}

// `behind` (the sky) with the clouds in front at pixel `frag`: the volumetric picture
// (upsampled; the air in front fades the clouds into the hazed sky as `wx_over_sky` does)
// or the flat deck at `deck` with its screen derivatives.
fn sky_clouded(behind: vec3<f32>, view: vec3<f32>, deck: vec3<f32>, deck_dx: vec2<f32>, deck_dy: vec2<f32>, frag: vec2<f32>) -> vec3<f32> {
    if sky_clouds.on.x > 0.5 {
        let uv = frag * sky_clouds.on.yz;
        let c = textureSampleLevel(sky_cloud_color, sky_cloud_samp, uv, 0.0);
        let hidden_air = textureSampleLevel(sky_cloud_aux, sky_cloud_samp, uv, 0.0).r;
        let grey = vec3<f32>(luminance(behind));
        let hazed = mix(behind, grey, 0.75) * frame.weather.cloud_map2.z;
        let t = clamp(c.a, 0.0, 1.0);
        return behind * t + c.rgb + hazed * max(1.0 - t - hidden_air, 0.0);
    }
    let c = wx_cloud_shade(view, wx_cloud_grad(deck.xy, deck_dx, deck_dy));
    return wx_over_sky(behind, c, deck.z);
}

// The volumetric clouds' opacity at pixel `frag` (0 without the picture).
fn sky_cloud_opacity(frag: vec2<f32>) -> f32 {
    if sky_clouds.on.x < 0.5 {
        return 0.0;
    }
    let c = textureSampleLevel(sky_cloud_color, sky_cloud_samp, frag * sky_clouds.on.yz, 0.0);
    return 1.0 - clamp(c.a, 0.0, 1.0);
}

// The data's cloud banks' picture (src/pass/sky_banks.rs, sky_banks.wgsl; documentation/
// rendering/sky-banks.md): x 1 = drawn, yz 1 / the frame's size in pixels; rgb the puffs'
// opacity-weighted colour, a their summed opacity.
struct SkyBanksOn {
    on: vec4<f32>,
};
@group(2) @binding(0) var<uniform> sky_banks: SkyBanksOn;
@group(2) @binding(1) var sky_bank_tex: texture_2d<f32>;
@group(2) @binding(2) var sky_bank_samp: sampler;

// `behind` with the data's cloud banks in front at pixel `frag` (weather.wgsl
// `wx_banks_over`: lit as the deck, faded by the air out to the deck's distance
// `deck_dist` along the view).
fn sky_banked(behind: vec3<f32>, view: vec3<f32>, deck_dist: f32, frag: vec2<f32>) -> vec3<f32> {
    if sky_banks.on.x < 0.5 {
        return behind;
    }
    let b = textureSampleLevel(sky_bank_tex, sky_bank_samp, frag * sky_banks.on.yz, 0.0);
    return wx_banks_over(behind, b, view, deck_dist);
}

// A filtered photosphere inside the data's bright spot. Use a chord for
// sub-degree angles (acos loses precision in a magnified view).
fn ds_sun(view: vec3<f32>, pixel: f32) -> vec3<f32> {
    let ds = frame.data_sky;
    let sun = frame.sun_dir.xyz;
    let radius = ds.sun.x;
    let theta = distance(view, sun);
    if radius <= 0.0 || theta > 0.5 || sun.y < -radius {
        return vec3<f32>(0.0);
    }
    var side = cross(sun, vec3<f32>(0.0, 1.0, 0.0));
    if dot(side, side) < 1e-6 {
        side = vec3<f32>(1.0, 0.0, 0.0);
    }
    let e1 = normalize(side);
    let e2 = cross(e1, sun);
    let edge = 0.68 * pixel;
    var disc = 0.0;
    if theta < radius + edge {
        let p = vec2<f32>(dot(view, e1), dot(view, e2)) / radius;
        let a = ds_tile(ds.band_color.w, 0.0, p * (0.36 / max(1.0, length(p))) + 0.5).a;
        let limb = 0.55 + 0.45 * sqrt(max(1.0 - dot(p, p), 0.0));
        disc = a * limb * (1.0 - smoothstep(radius - edge, radius + edge, theta));
    }
    // The solar beam reddens over the long path at dawn and dusk.
    let air = transmittance(EARTH_RADIUS + MIE_SCALE_HEIGHT, max(sun.y, 0.0));
    let tint = air / max(air.r, 1e-4);
    let warm = mix(tint, vec3<f32>(1.0), 0.18);
    // Keep the bright inner shoulder tight at sunset. At higher elevations
    // a broader scattering lobe joins the glare to the daylight sky.
    let high = smoothstep(0.04, 0.35, sun.y);
    let x = theta / (radius + 0.003);
    let shoulder = mix(0.30, 0.75, high) / (1.0 + x * x);
    let scatter = 0.012 * high / (1.0 + 48.0 * theta * theta);
    let veil = (shoulder + scatter) * (1.0 - smoothstep(0.28, 0.50, theta));
    let beam = 3.2 * disc * warm + veil * tint * smoothstep(-radius, radius, sun.y);
    return min(ds.sun_color.rgb * beam, vec3<f32>(SUN_DISC_MAX));
}

// The moon from the data's phase picture: the quad at the moon's direction at the data's
// size, "up" towards the zenith, the tile of its phase from the 4 x 4 atlas; radiance as the
// moon's disc at full light (`w.moon_light.w`) times the picture, faded in by the sun's
// depression (src/data_sky.rs `moon_opacity`). Zero where there is no moon picture.
fn ds_moon(view: vec3<f32>) -> vec3<f32> {
    let ds = frame.data_sky;
    let w = frame.weather;
    let moon = w.moon_dir.xyz;
    let d = dot(view, moon);
    if ds.moon.x <= 0.0 || ds.moon.z <= 0.0 || w.moon_dir.w <= 0.0 || d <= 0.0 {
        return vec3<f32>(0.0);
    }
    var side = cross(moon, vec3<f32>(0.0, 1.0, 0.0));
    if dot(side, side) < 1e-6 {
        side = vec3<f32>(1.0, 0.0, 0.0);
    }
    let e1 = normalize(side);
    let e2 = cross(e1, moon);
    let p = vec2<f32>(dot(view, e1), dot(view, e2)) / (d * ds.moon.x);
    if abs(p.x) >= 1.0 || abs(p.y) >= 1.0 {
        return vec3<f32>(0.0);
    }
    // Tile `y` of the 4 x 4 atlas (new moon first, row by row), clamped inside the tile.
    let tile = ds.moon.y;
    let cell = vec2<f32>(tile % 4.0, floor(tile / 4.0));
    let uv = clamp(vec2<f32>(p.x, -p.y) * 0.5 + 0.5, vec2<f32>(0.004), vec2<f32>(0.996));
    let at = (cell + uv) / 4.0;
    let layers = max(ds.sun_color.w, 1.0);
    let c = textureSampleLevel(sky_picture, sky_samp, vec2<f32>(at.x, (at.y + ds.moon.w) / layers), 0.0);
    return WX_MOON_TINT * c.rgb * c.a * w.moon_light.w * ds.moon.z;
}

// The moon over the data's sky: its picture, or the model's shaded disc without one.
fn ds_moon_or_disc(view: vec3<f32>, pixel: f32) -> vec3<f32> {
    if frame.data_sky.moon.x > 0.0 {
        return ds_moon(view);
    }
    return wx_moon_disc(view, pixel);
}

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) ndc: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) i: u32) -> VsOut {
    let x = f32((i << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(i & 2u) * 2.0 - 1.0;
    var out: VsOut;
    // Depth 0 = the far plane in reverse-Z.
    out.clip = vec4<f32>(x, y, 0.0, 1.0);
    out.ndc = vec2<f32>(x, y);
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let far = frame.sky_inv_view_proj * vec4<f32>(in.ndc, 1.0, 1.0);
    let view = normalize(far.xyz / far.w);
    // Before any branch (screen derivatives): the pixel's size and where the view ray
    // meets the cloud deck.
    let pixel = max(length(dpdx(view)), length(dpdy(view)));
    let deck = wx_deck_point(view);
    let deck_dx = dpdx(deck.xy);
    let deck_dy = dpdy(deck.xy);
    // The data's cloud layer's UV along the view (weather.wgsl `wx_dome_uv`).
    let layer_uv = wx_dome_uv(frame.camera_pos.xz, view);
    let layer_dx = dpdx(layer_uv);
    let layer_dy = dpdy(layer_uv);
    if eye_underwater(view) {
        // Nothing in the way under water: the far water, what everything fades into.
        return vec4<f32>(water_stored(water_far(view)), 1.0);
    }
    let sun = frame.sun_dir.xyz;
    let sun_e = frame.sun_illuminance.rgb;
    let albedo = frame.ground_albedo.rgb;
    let r = EARTH_RADIUS + clamp(frame.ground_albedo.w, MIN_ALTITUDE, 90000.0);
    var mu = view.y;
    if frame.sun_disc.z > 0.5 {
        // The ocean pass covers the ground; samples at its edge (and gaps between its
        // horizon and this sphere's) see the sky just above the horizon instead.
        let horizon = -sqrt(max(1.0 - (EARTH_RADIUS / r) * (EARTH_RADIUS / r), 0.0));
        mu = max(mu, horizon + 1e-4);
    }
    let mu_s = sun.y;
    let nu = dot(view, sun);
    let ground = hits_ground(r, mu);
    var ray_length: f32;
    if ground {
        ray_length = distance_to_ground(r, mu);
    } else {
        ray_length = distance_to_top(r, mu);
    }
    let scatter = integrate_scattering(r, mu, mu_s, nu, ray_length, VIEW_STEPS);
    let light = scatter.light;
    let through = scatter.through;
    var color = light * sun_e;
    let view_t = through;
    if ground {
        let r_g = sqrt(r * r + 2.0 * r * mu * ray_length + ray_length * ray_length);
        let mu_s_g = clamp((r * mu_s + ray_length * nu) / r_g, -1.0, 1.0);
        let sun_at_ground = sun_e * transmittance(EARTH_RADIUS, mu_s_g) * max(mu_s_g, 0.0);
        color += view_t * albedo / PI * sun_at_ground;
    } else if nu > frame.sun_disc.x {
        // The sun's disc, seen through the air, with simple limb darkening; its total light
        // is the sun illuminance whatever the apparent size.
        let cos_radius = frame.sun_disc.x;
        let edge = clamp((nu - cos_radius) / (1.0 - cos_radius), 0.0, 1.0);
        let limb = 0.6 + 0.4 * sqrt(edge);
        color += min(sun_e * view_t / frame.sun_disc.y * limb, vec3<f32>(SUN_DISC_MAX));
    }

    let w = frame.weather;
    if frame.data_sky.tiles.w > 0.5 && !ground {
        // The data's sky picture replaces the model's sky, its haze band over the horizon
        // in the tables' fog colour, the stars behind the picture's transparent parts; no
        // haze on the sky (the data's sky fog ends lie beyond the far distance), but a fog
        // bank veils it (`wx_sky_fog`, ours), and
        // rain or snow veil it towards the band's colour as stored (the storm
        // sky is the tables' `FogColor`). The data's
        // cloud layer over the sun (`wx_layer_*`; in the main view with volumetric clouds the
        // volume drawn from it, clouds.wgsl).
        let el = degrees(asin(clamp(mu, -1.0, 1.0)));
        let pic = ds_sky(view);
        let air = transmittance(r, mu);
        let ray = vec3<f32>(view.x, mu, view.z);
        var sky = pic.rgb * pic.a + (sky_night(view, mu, pixel, air, false) + ds_moon_or_disc(view, pixel) * air) * (1.0 - pic.a);
        // Put a little of the atmosphere's angular scattering behind broken
        // clouds. Retain the atlas exposure and the data's own horizon band.
        if sky_clouds.on.x > 0.5 && wx_layer_on() {
            let scatter_rgb = light * sun_e;
            let hue = scatter_rgb / max(luminance(scatter_rgb), 1e-8);
            let daylight = smoothstep(0.03, 0.3, mu_s) * (1.0 - w.clouds.w);
            let clear = 1.0 - smoothstep(0.00025, 0.001, w.fog.x);
            let weight = 0.42 * daylight * clear * smoothstep(0.0, 0.08, w.layer.z) * pic.a;
            let gradient = mix(1.65, 0.68, smoothstep(0.0, 0.7, mu));
            sky = mix(sky, hue * luminance(sky) * gradient, weight);
        }
        sky = mix(sky, frame.data_sky.band_color.rgb, ds_band(el));
        sky += ds_low_sun(ray);
        let beam = ds_sun(view, pixel);
        if wx_layer_on() && sky_clouds.on.x < 0.5 {
            sky = wx_layer_over(sky + beam, wx_layer_grad(layer_uv, layer_dx, layer_dy), ray);
        } else if sky_has_clouds(deck) {
            let volume = sky_clouds.on.x > 0.5;
            let behind = select(sky + beam, wx_sky_behind_deck(sky), volume);
            let clouded = sky_clouded(behind, view, deck, deck_dx, deck_dy, in.clip.xy);
            // The clouds fade into the fog towards the horizon (the data's clouds fog
            // ends lie inside the cloud dome), the sky behind them does not: the deck's
            // mean cover, or the volume's own opacity where it is drawn from the data's
            // layer (as the flat layer fogs only its clouds); none where the volume has
            // the data's clouds fog already (clouds.wgsl `cl_layer_fog`, as `wx_layer_over`).
            if !wx_layer_data_fog() {
                var cover = 1.0 - w.cloud_map2.z;
                if wx_layer_on() {
                    cover = sky_cloud_opacity(in.clip.xy);
                }
                sky = mix(clouded, wx_fog_ray(clouded, ray, WX_FAR), cover);
            } else {
                sky = clouded;
            }
            // Only direct transmission preserves the sharp solar image.
            // Including it in the foreground haze paints a white dot on
            // even an opaque bank. Thin cloud diffuses the beam first.
            if volume && any(beam > vec3<f32>(0.0)) {
                let t = 1.0 - sky_cloud_opacity(in.clip.xy);
                sky += beam * t * smoothstep(0.04, 0.68, t);
            }
        } else {
            sky += beam;
        }
        if wx_on() && w.precip.y > 0.0 {
            // The precipitation's own mist (as thick as it falls), not the fog's.
            let mist = wx_layer_depth(w.fog.z, w.fog.w, eye_height(), ray.y, WX_FAR);
            var veil = frame.data_sky.band_color.rgb;
            if sky_clouds.on.x > 0.5 {
                // Under the volumetric clouds the rain is lit through them: its veil keeps
                // a share of the shading of the clouds behind it (darker under the deck's
                // heavier parts), so a storm's sky is not one flat colour.
                let rel = luminance(sky) / max(luminance(veil), 1e-9);
                veil *= mix(1.0, clamp(rel, SKY_VEIL_RANGE.x, SKY_VEIL_RANGE.y), SKY_VEIL_SHADE);
            }
            sky = mix(sky, veil, 1.0 - exp(-mist));
            sky *= wx_air_light(ray, WX_FAR);
        }
        // The data's cloud banks in front of the weather's clouds and the fog (as the
        // original draws them: readable over its overcast sky and in heavy fog).
        sky = sky_banked(sky, view, deck.z, in.clip.xy);
        // A fog bank over all of it.
        sky = wx_sky_fog(sky, ray);
        sky *= 1.0 - w.stars_y.w;
        return vec4<f32>(sky, 1.0);
    }
    // Night: the glow of the night sky, the moonlit air, stars and moon seen through it.
    color += w.night_sky.rgb * (1.0 + w.cloud_map2.w);
    if w.moon_sky.w > 0.0 && w.moon_dir.y > -0.3 {
        let moon = w.moon_dir.xyz;
        let lit = integrate_scattering(r, mu, moon.y, dot(view, moon), ray_length, MOON_STEPS);
        color += lit.light * w.moon_sky.w * WX_MOON_TINT;
    }
    if !ground {
        let air = transmittance(r, mu);
        color += sky_night(view, mu, pixel, air, true) + wx_moon_disc(view, pixel) * air;
        // The clouds in front of all of it.
        if sky_has_clouds(deck) {
            color = sky_clouded(color, view, deck, deck_dx, deck_dy, in.clip.xy);
        }
    }
    if wx_on() {
        var dist = WX_FAR;
        if ground {
            dist = ray_length;
        }
        color = wx_fog_ray(color, vec3<f32>(view.x, mu, view.z), dist);
    }
    if !ground {
        // The data's cloud banks in front of the clouds and of the fog (they stay
        // readable in heavy fog).
        color = sky_banked(color, view, deck.z, in.clip.xy);
    }
    // The overcast sky as seen (src/weather.rs OVERCAST_SKY_SEEN; 1 minus it in stars_y.w).
    color *= 1.0 - w.stars_y.w;
    return vec4<f32>(color, 1.0);
}
