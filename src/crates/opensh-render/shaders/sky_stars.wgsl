// The night sky behind the clouds (documentation/rendering/sky.md, "Stars" and "Night sky"):
// the stars, binned by cell (src/weather/stars.rs); the Milky Way, procedural in galactic
// coordinates; the airglow, brighter towards the horizon; the twilight arch over the
// horizon on the sun's side. Prepended to sky.wgsl only (its group 3).
//
// Units: the star brightness `frame.weather.stars_x.w` (src/weather/night.rs STAR_RATIO ×
// the sun's top-of-atmosphere light; 0 = no night sky). `stars_z.w` is how dark the sky is
// for the eye (src/weather/night.rs `dark_sky_visibility`: 1 on a moonless night after
// astronomical twilight, less in moonlight and twilight).

struct SkyStar {
    dir: vec3<f32>,
    // Catalogue index (bits 0-15), (magnitude + 2) x 25 (16-23), (B-V + 0.5) x 100 (24-31).
    packed: u32,
};
@group(3) @binding(0) var<storage, read> sky_stars: array<SkyStar>;
// First entry of each cell in `sky_stars`, and the end.
@group(3) @binding(1) var<storage, read> sky_star_cells: array<u32>;

// Cells along a cube face's edge (src/weather/stars.rs STAR_CELLS_PER_EDGE).
const SKY_STAR_CELLS: u32 = 32u;
// A star's peak radiance, in units of the night sky's glow (luminance(SKY_AIRGLOW) x the
// star brightness), at the faint limit SKY_STAR_LIMIT; brighter stars by SKY_STAR_GAMMA of
// the physical 2.512 x per magnitude (1 = physical). *Our choice*, tuned on night stills: a
// magnitude-6 star just over the sky, magnitude 2-3 near display white at the moonless
// night's metered exposure.
const SKY_STAR_FAINT_PEAK: f32 = 6.0;
const SKY_STAR_GAMMA: f32 = 1.0;
// Soft cap of a star's peak radiance in the same units (near display white at the moonless
// exposure): a brighter star keeps its light by a wider core (its area grows with its
// light over the cap, up to SKY_STAR_GROW_MAX x the width), not by a brighter point; the
// bloom has no threshold, so a point far over white would bloom into a disc (mistakes.md).
const SKY_STAR_PEAK: f32 = 90.0;
const SKY_STAR_GROW_MAX: f32 = 4.0;
// Stars brighter than this get a slightly wider core and a faint glow
// (src/weather/stars.rs GLOW_MAG).
const SKY_STAR_GLOW_MAG: f32 = 1.5;
// Faintest magnitude on a fully dark sky (opensh_core::stars::FAINT_LIMIT_MAG).
const SKY_STAR_LIMIT: f32 = 6.0;
// Radiance of the moonless night sky's glow per unit of the star brightness
// (src/weather/night.rs NIGHT_SKY_RATIO / STAR_RATIO, kept equal by a test), and the dome's
// share of it at the zenith (the sea, ambient and haze keep NIGHT_SKY_RATIO; the model's sky
// never goes below it). *Our choice*: a dark grey-blue, not black, tuned on night stills.
const SKY_AIRGLOW: vec3<f32> = vec3<f32>(35.0, 40.0, 50.0);
const SKY_AIRGLOW_GAIN: f32 = 0.5;
// The Milky Way's brightest parts over the airglow's luminance (*our choice*: on the dome's
// darker zenith glow about 3 x the background at the galactic centre, 1-2 x elsewhere).
const SKY_MILKY_WAY: f32 = 1.8;
// The twilight arch at the sun's azimuth on the horizon, in airglow luminances, with the
// sun 18 degrees down, and its growth per degree higher.
const SKY_TWILIGHT_AT_18: f32 = 0.8;
const SKY_TWILIGHT_PER_DEG: f32 = 1.7;

// Cell of unit `d` (src/weather/stars.rs `star_cell`, the same arithmetic).
fn sky_star_cell(d: vec3<f32>) -> u32 {
    let a = abs(d);
    var face: u32;
    var uv: vec2<f32>;
    if a.x >= a.y && a.x >= a.z {
        face = select(1u, 0u, d.x > 0.0);
        uv = vec2<f32>(d.y, d.z) / a.x;
    } else if a.y >= a.z {
        face = select(3u, 2u, d.y > 0.0);
        uv = vec2<f32>(d.x, d.z) / a.y;
    } else {
        face = select(5u, 4u, d.z > 0.0);
        uv = vec2<f32>(d.x, d.y) / a.z;
    }
    let n = f32(SKY_STAR_CELLS);
    let t = atan(uv) * (4.0 / WX_PI);
    let ij = clamp(floor((t * 0.5 + 0.5) * n), vec2<f32>(0.0), vec2<f32>(n - 1.0));
    return face * SKY_STAR_CELLS * SKY_STAR_CELLS + u32(ij.y) * SKY_STAR_CELLS + u32(ij.x);
}

// The eye's subtle star colour by B-V (luminance 1): blue-white, white, yellowish, orange,
// red-orange; the colour shows on bright stars only (faint light is seen without colour).
fn sky_star_tint(bv: f32, mag: f32) -> vec3<f32> {
    var c: vec3<f32>;
    if bv < 0.3 {
        c = mix(vec3<f32>(0.72, 0.84, 1.0), vec3<f32>(1.0), smoothstep(-0.3, 0.3, bv));
    } else if bv < 1.2 {
        c = mix(vec3<f32>(1.0), vec3<f32>(1.0, 0.80, 0.58), smoothstep(0.3, 1.2, bv));
    } else {
        c = mix(vec3<f32>(1.0, 0.80, 0.58), vec3<f32>(1.0, 0.68, 0.42), smoothstep(1.2, 1.9, bv));
    }
    let sat = 0.75 * (1.0 - smoothstep(1.0, 4.0, mag));
    let t = mix(vec3<f32>(1.0), c, sat);
    return t / luminance(t);
}

// Radiance of the stars along unit `c` (celestial frame) for a pixel of `pixel` radians:
// the stars of `c`'s cell, each a Gaussian about a pixel wide whose peak follows the
// magnitude (SKY_STAR_GAMMA of 2.512 x per magnitude) up to a soft cap, the brighter ones
// wider instead (with a faint glow round the brightest); stars fainter than the sky's limiting magnitude (moonlight, twilight) fade out. Every frame
// each star has a one in five chance of being drawn smaller, at a random 60-100 % of its
// size, so the sky shimmers at the frame rate (twoteam/behaviour_spec_two_team.md 5.4 (A));
// the frame is the animation clock's bits.
fn sky_star_field(c: vec3<f32>, pixel: f32) -> vec3<f32> {
    let w = frame.weather;
    let unit = luminance(SKY_AIRGLOW) * w.stars_x.w;
    let limit = SKY_STAR_LIMIT + 1.25 * log(max(w.stars_z.w, 1e-6)) / log(10.0);
    let sigma0 = max(pixel * 0.55, 1e-6);
    let cap = SKY_STAR_PEAK * unit;
    let glow_r = pixel * 3.0;
    let frame_bits = bitcast<u32>(w.precip.w);
    let cell = sky_star_cell(c);
    let first = sky_star_cells[cell];
    let end = sky_star_cells[cell + 1u];
    var sum = vec3<f32>(0.0);
    for (var k = first; k < end; k++) {
        let s = sky_stars[k];
        let d2 = 2.0 * (1.0 - dot(c, s.dir));
        if d2 > 30.0 * glow_r * glow_r {
            continue;
        }
        let mag = f32((s.packed >> 16u) & 0xffu) / 25.0 - 2.0;
        let seen = 1.0 - smoothstep(limit - 0.8, limit + 0.2, mag);
        if seen <= 0.0 {
            continue;
        }
        let r = wx_hash(vec3<u32>(s.packed & 0xffffu, frame_bits, 0x51a7u));
        let size = select(1.0, 0.6 + 0.4 * r.y, r.x < 0.2);
        // The peak the star's light would give in a core 0.55 pixel wide; over the cap the
        // core widens so its area carries the light the cap holds back.
        let peak0 = SKY_STAR_FAINT_PEAK * unit * pow(10.0, -0.4 * SKY_STAR_GAMMA * (mag - SKY_STAR_LIMIT)) * size * seen;
        let grow = clamp(sqrt(peak0 / cap), 1.0, SKY_STAR_GROW_MAX);
        let sigma = sigma0 * grow;
        let bright = clamp((SKY_STAR_GLOW_MAG - mag) / 3.0, 0.0, 1.0);
        if d2 > 25.0 * sigma * sigma && bright <= 0.0 {
            continue;
        }
        let p = peak0 / (grow * grow);
        let core = exp(-d2 / (2.0 * sigma * sigma));
        // A soft cap with a short knee (84 % of the cap where the light reaches it).
        let x = p * core / cap;
        let peak = cap * x / sqrt(sqrt(1.0 + x * x * x * x));
        // A faint glow round the brightest: 6 % of the drawn core's light, 3 pixels wide.
        let drawn = min(p, cap) * sigma * sigma;
        let glow = 0.06 * bright * drawn * exp(-d2 / (2.0 * glow_r * glow_r)) / (glow_r * glow_r);
        let bv = f32(s.packed >> 24u) / 100.0 - 0.5;
        sum += sky_star_tint(bv, mag) * (peak + glow);
    }
    return sum;
}

// Hash of a lattice point to [0, 1] (PCG).
fn sky_pcg(v: u32) -> u32 {
    let s = v * 747796405u + 2891336453u;
    let x = ((s >> ((s >> 28u) + 4u)) ^ s) * 277803737u;
    return (x >> 22u) ^ x;
}

fn sky_lattice(p: vec3<i32>) -> f32 {
    let u = bitcast<vec3<u32>>(p);
    return f32(sky_pcg(u.x ^ sky_pcg(u.y ^ sky_pcg(u.z))) >> 8u) / 16777215.0;
}

// Value noise in [0, 1].
fn sky_noise(p: vec3<f32>) -> f32 {
    let i = vec3<i32>(floor(p));
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let x00 = mix(sky_lattice(i), sky_lattice(i + vec3<i32>(1, 0, 0)), u.x);
    let x10 = mix(sky_lattice(i + vec3<i32>(0, 1, 0)), sky_lattice(i + vec3<i32>(1, 1, 0)), u.x);
    let x01 = mix(sky_lattice(i + vec3<i32>(0, 0, 1)), sky_lattice(i + vec3<i32>(1, 0, 1)), u.x);
    let x11 = mix(sky_lattice(i + vec3<i32>(0, 1, 1)), sky_lattice(i + vec3<i32>(1, 1, 1)), u.x);
    return mix(mix(x00, x10, u.y), mix(x01, x11, u.y), u.z);
}

// Four octaves of value noise, about [0, 1].
fn sky_fbm(p: vec3<f32>) -> f32 {
    var sum = 0.0;
    var amp = 0.5;
    var q = p;
    for (var o = 0; o < 4; o++) {
        sum += amp * sky_noise(q);
        q = q * 2.03 + vec3<f32>(5.2, 1.3, 7.7);
        amp *= 0.5;
    }
    return sum / 0.9375;
}

// The Milky Way's brightness (about 0-1) along unit `c` (celestial frame): a band along the
// galactic plane (opensh_core::stars::EQUATORIAL_TO_GALACTIC), wider and brighter towards
// the galactic centre in Sagittarius with its bulge, brighter again in Cygnus and Aquila,
// faint towards the anticentre; mottled by noise, cut by the Great Rift (Cygnus to
// Ophiuchus, just north of the plane), the Ophiuchus clouds, the Coal Sack and patchy dust.
fn sky_milky_way(c: vec3<f32>) -> f32 {
    let g = vec3<f32>(
        dot(vec3<f32>(-0.0548755, -0.8734371, -0.4838350), c),
        dot(vec3<f32>(0.4941094, -0.4448296, 0.7469822), c),
        dot(vec3<f32>(-0.8676661, -0.1980764, 0.4559838), c),
    );
    let b = asin(clamp(g.z, -1.0, 1.0));
    if abs(b) > 0.6 {
        return 0.0;
    }
    let l = atan2(g.y, g.x);
    let mottle = sky_fbm(g * 6.0);
    let dust = sky_fbm(g * 13.0 + vec3<f32>(17.0, 3.0, 9.0));
    let width = 0.08 + 0.06 * exp(-l * l / 0.5);
    let band = exp(-b * b / (width * width));
    let cyg = (l - 1.35) / 0.35;
    let along = 0.25 + 0.75 * exp(-l * l / 0.8) + 0.3 * exp(-cyg * cyg);
    let bulge = 0.9 * exp(-l * l / 0.05 - (b + 0.04) * (b + 0.04) / 0.018);
    var i = band * along * (0.45 + 0.9 * mottle) + bulge * (0.6 + 0.7 * mottle);
    // The Great Rift.
    let rift_b = 0.03 + 0.025 * sin(l * 2.5);
    let rb = (b - rift_b) / 0.045;
    let rift = exp(-rb * rb) * smoothstep(-0.45, -0.1, l) * (1.0 - smoothstep(1.3, 1.6, l));
    i *= 1.0 - clamp(0.85 * rift * (0.6 + 0.6 * dust), 0.0, 0.9);
    // The Ophiuchus clouds north of the bulge and the Coal Sack.
    i *= 1.0 - 0.6 * exp(-(l - 0.08) * (l - 0.08) / 0.02 - (b - 0.15) * (b - 0.15) / 0.008);
    let cs = vec2<f32>(l + 1.03, b + 0.017);
    i *= 1.0 - 0.7 * exp(-dot(cs, cs) / 0.0025);
    // Patchy dust along the plane.
    i *= 1.0 - 0.55 * smoothstep(0.5, 0.75, dust) * exp(-b * b / 0.015);
    return i;
}

// The airglow seen along a ray of sine elevation `mu`: brighter towards the horizon (the
// glowing layer seen edge-on through more air, about 2.3 x at the horizon).
fn sky_airglow(mu: f32) -> vec3<f32> {
    let m = 1.0 - clamp(mu, 0.0, 1.0);
    return SKY_AIRGLOW * frame.weather.stars_x.w * SKY_AIRGLOW_GAIN * (1.0 + 1.3 * m * m * m * m);
}

// The twilight arch along unit `view`: a glow low over the horizon on the sun's side, from
// a sun 6 degrees down to the end of astronomical twilight (about 19.5 degrees), rising
// higher and growing as the sun comes up, warm at the horizon and blue-grey above.
fn sky_twilight(view: vec3<f32>) -> vec3<f32> {
    let sun = frame.sun_dir.xyz;
    let e = degrees(asin(clamp(sun.y, -1.0, 1.0)));
    let fade = smoothstep(-19.8, -17.6, e) * (1.0 - smoothstep(-6.0, -2.0, e));
    if fade <= 0.0 {
        return vec3<f32>(0.0);
    }
    let sh = sun.xz / max(length(sun.xz), 1e-4);
    let vh = view.xz / max(length(view.xz), 1e-4);
    let az = exp((dot(sh, vh) - 1.0) * 1.6);
    let k = clamp((e + 18.0) / 12.0, 0.0, 1.0);
    let height = exp(-max(view.y, 0.0) / (0.07 + 0.18 * k));
    let level = SKY_TWILIGHT_AT_18 * pow(SKY_TWILIGHT_PER_DEG, e + 18.0) * fade;
    let low = mix(vec3<f32>(0.75, 0.8, 1.0), vec3<f32>(1.0, 0.78, 0.55), k);
    let hue = mix(low, vec3<f32>(0.6, 0.72, 1.0), smoothstep(0.0, 0.2, view.y));
    let glow = luminance(SKY_AIRGLOW) * frame.weather.stars_x.w;
    return hue * (glow * level * az * height);
}

// The night sky behind the clouds along unit `view` (world; `mu` its sine elevation,
// `air` the transmittance along it, `pixel` the pixel's size in radians): airglow,
// twilight arch, Milky Way and stars, the last two dimmed and reddened by the air.
// `model_glow`: the sky already holds the night sky's flat glow (the model's sky), so only
// the airglow's extra is added.
fn sky_night(view: vec3<f32>, mu: f32, pixel: f32, air: vec3<f32>, model_glow: bool) -> vec3<f32> {
    let w = frame.weather;
    let scale = w.stars_x.w;
    if scale <= 0.0 {
        return vec3<f32>(0.0);
    }
    var glow = sky_airglow(mu);
    if model_glow {
        // Never below the flat glow the model's sky holds already.
        glow = max(glow - SKY_AIRGLOW * scale, vec3<f32>(0.0));
    }
    let c = vec3<f32>(dot(w.stars_x.xyz, view), dot(w.stars_y.xyz, view), dot(w.stars_z.xyz, view));
    // The air dims the stars towards the horizon and reddens them a little (the eye sees
    // little colour in faint light), the Milky Way without colour.
    let dim = luminance(air);
    var light = sky_star_field(c, pixel) * mix(vec3<f32>(dim), air, 0.5);
    let dark = w.stars_z.w;
    if dark > 0.01 {
        let mw = sky_milky_way(c) * SKY_MILKY_WAY * dark * luminance(SKY_AIRGLOW) * scale * dim;
        light += vec3<f32>(0.93, 0.95, 1.0) * mw;
    }
    return glow + sky_twilight(view) + light;
}
