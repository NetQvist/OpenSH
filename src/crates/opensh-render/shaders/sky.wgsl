// Sky pass: the physically based atmosphere (single scattering raymarched, multiple
// scattering and transmittance from look-up tables) as the background (documentation/rendering/sky.md,
// "Sky"). Drawn inside the forward pass after opaque and masked geometry, as a full-screen
// triangle at the far plane (reverse-Z depth 0) with depth test GreaterEqual, so only
// pixels no geometry covered are shaded.
//
// Group 0 (`frame`) comes from frame.wgsl, the weather from weather.wgsl and the
// atmosphere model from atmosphere.wgsl, all prepended by the renderer.
//
// Weather and night (weather.wgsl): the moonlit atmosphere (the same model lit by the
// moon), the night sky's glow, the stars and the moon's disc behind the cloud deck, then
// the fog along the ray.

const VIEW_STEPS: u32 = 24u;
// Steps of the moonlit atmosphere (dim: fewer suffice).
const MOON_STEPS: u32 = 8u;
// Sun disc radiance cap (half-float range; the disc size comes from frame.sun_disc).
const SUN_DISC_MAX: f32 = 30000.0;

// The data's sky (src/data_sky.rs; documentation/rendering/sky.md, "Sky from the data").
fn ds_ring_at(i: u32) -> f32 {
    return frame.data_sky.rings[i / 4u][i % 4u];
}

// Distance from a tile's middle (tile units) at an elevation (degrees): the dome's mapping.
fn ds_ring(el: f32) -> f32 {
    let x = clamp((el + 10.0) / 100.0 * 31.0, 0.0, 31.0);
    let i = u32(floor(x));
    let j = min(i + 1u, 31u);
    return mix(ds_ring_at(i), ds_ring_at(j), x - f32(i));
}

// The haze band's opacity at an elevation (degrees).
fn ds_band(el: f32) -> f32 {
    let top = frame.data_sky.grid.w;
    if top <= 0.0 || el > top {
        return 0.0;
    }
    let x = clamp(el / top * 7.0, 0.0, 7.0);
    let i = u32(floor(x));
    let j = min(i + 1u, 7u);
    let a = frame.data_sky.band[i / 4u][i % 4u];
    let b = frame.data_sky.band[j / 4u][j % 4u];
    return mix(a, b, x - f32(i));
}

fn ds_tile(tile: f32, uv: vec2<f32>) -> vec4<f32> {
    let grid = frame.data_sky.grid.xy;
    let cell = vec2<f32>(tile % grid.x, floor(tile / grid.x));
    let at = (cell + clamp(uv, vec2<f32>(0.004), vec2<f32>(0.996))) / grid;
    return textureSampleLevel(sky_picture, sky_samp, at, 0.0);
}

// The sky picture in a direction (linear colour × the brightness scale; alpha its opacity):
// the two tiles of the sun height blended, turned so the tiles' +u side faces the sun.
fn ds_sky(view: vec3<f32>) -> vec4<f32> {
    let ds = frame.data_sky;
    let el = degrees(asin(clamp(view.y, -1.0, 1.0)));
    let r = ds_ring(el);
    var sun_h = frame.sun_dir.xz;
    if dot(sun_h, sun_h) < 1e-8 {
        sun_h = vec2<f32>(1.0, 0.0);
    }
    sun_h = normalize(sun_h);
    let v_h = view.xz;
    let c = dot(v_h, sun_h);
    let s = sun_h.x * v_h.y - sun_h.y * v_h.x;
    let phi = atan2(s, c) * ds.grid.z;
    let uv = vec2<f32>(0.5) + r * vec2<f32>(cos(phi), sin(phi));
    let pic = mix(ds_tile(ds.tiles.x, uv), ds_tile(ds.tiles.y, uv), ds.tiles.z);
    return vec4<f32>(pic.rgb * ds.sun.z, pic.a);
}

// The sun disc from the data's texture (its alpha) at the data's size by sun height.
fn ds_sun(view: vec3<f32>) -> vec3<f32> {
    let ds = frame.data_sky;
    let sun = frame.sun_dir.xyz;
    let d = dot(view, sun);
    if ds.sun.x <= 0.0 || d <= 0.0 {
        return vec3<f32>(0.0);
    }
    var side = cross(sun, vec3<f32>(0.0, 1.0, 0.0));
    if dot(side, side) < 1e-6 {
        side = vec3<f32>(1.0, 0.0, 0.0);
    }
    let e1 = normalize(side);
    let e2 = cross(e1, sun);
    let p = vec2<f32>(dot(view, e1), dot(view, e2)) / (d * ds.sun.x);
    if abs(p.x) >= 1.0 || abs(p.y) >= 1.0 {
        return vec3<f32>(0.0);
    }
    let a = textureSampleLevel(sky_sun, sky_samp, p * 0.5 + 0.5, 0.0).a;
    return ds.sun_color.rgb * a;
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
    if eye_underwater(view) {
        // Nothing in the way under water: the water's own light, out to infinity.
        let depth = max(frame.water.x - frame.camera_pos.y, 0.0);
        return vec4<f32>(water_inscatter(view, 1e5, depth), 1.0);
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
        // in the tables' fog colour, the stars behind the picture's transparent parts, the
        // sun disc in front; no fog on the sky (the data's sky fog ends lie beyond the far
        // distance) but in rain or snow.
        let el = degrees(asin(clamp(mu, -1.0, 1.0)));
        let pic = ds_sky(view);
        let air = transmittance(r, mu);
        var sky = pic.rgb * pic.a + (wx_stars(view, pixel) + wx_moon_disc(view, pixel)) * air * (1.0 - pic.a);
        sky = mix(sky, frame.data_sky.band_color.rgb, ds_band(el));
        sky += ds_sun(view);
        if w.cloud_map.w > 0.5 && deck.z > 0.0 {
            let c = wx_cloud_shade(view, wx_cloud_grad(deck.xy, deck_dx, deck_dy));
            let clouded = wx_over_sky(sky, c, deck.z);
            // The clouds fade into the fog towards the horizon (the data's clouds fog
            // ends lie inside the cloud dome), the sky behind them does not.
            let cover = 1.0 - w.cloud_map2.z;
            sky = mix(clouded, wx_fog_ray(clouded, vec3<f32>(view.x, mu, view.z), WX_FAR), cover);
        }
        if wx_on() && w.precip.y > 0.0 {
            sky = wx_fog_ray(sky, vec3<f32>(view.x, mu, view.z), WX_FAR);
        }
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
        color += (wx_stars(view, pixel) + wx_moon_disc(view, pixel)) * air;
        // The cloud deck in front of all of it.
        if w.cloud_map.w > 0.5 && deck.z > 0.0 {
            let c = wx_cloud_shade(view, wx_cloud_grad(deck.xy, deck_dx, deck_dy));
            color = wx_over_sky(color, c, deck.z);
        }
    }
    if wx_on() {
        var dist = WX_FAR;
        if ground {
            dist = ray_length;
        }
        color = wx_fog_ray(color, vec3<f32>(view.x, mu, view.z), dist);
    }
    // The overcast sky as seen (src/weather.rs OVERCAST_SKY_SEEN; 1 minus it in stars_y.w).
    color *= 1.0 - w.stars_y.w;
    return vec4<f32>(color, 1.0);
}
