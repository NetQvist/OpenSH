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

    // Night: the glow of the night sky, the moonlit air, stars and moon seen through it.
    let w = frame.weather;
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
