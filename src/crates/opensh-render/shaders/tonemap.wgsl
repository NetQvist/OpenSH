// Tonemap pass: HDR (resolved, linear) → display (documentation/rendering/README.md).
//
// A mild local tone step on the scene (the bloom chain's blur as the neighbourhood's
// level), bloom mixed in (energy-conserving), exposure (manual, times the auto-exposure), then a
// neutral curve for interiors (params.post.y) or else the ACES filmic fit by Stephen Hill (RRT+ODT approximation with the
// sRGB ↔ ACEScg input/output matrices), output linear for an *_srgb target, or encoded to
// sRGB here when the target format is not an sRGB format.

override ENCODE_SRGB: bool = false;

struct Params {
    // x: exposure; y, z: overlay width and height in pixels (0 = no overlay); w: 1 = auto
    // exposure (multiply by 2^exposure_state.x).
    values: vec4<f32>,
    // x: weight of the scene colour, y: weight of the bloom chain (0 = no bloom); z, w: 2D
    // interface layer width and height in pixels (0 = no layer).
    bloom: vec4<f32>,
    // x: blur radius of the scene in pixels (0 = none); y: 1 = the neutral curve (interiors);
    // z: overexposure in stops, w: tangent of half the vertical FOV.
    post: vec4<f32>,
    // HDR output: x: 1 = the extended curve, y: its peak in paper-white units, z: the
    // factor on the written values (paper white / 80 nits for scRGB written here, else 1);
    // w: the screen fade, the share the 3D picture is darkened toward black (0 = none).
    hdr: vec4<f32>,
    // Water drops on the lens (src/storm.rs `lens_params`): x: wetness 0 … 1 (0 = none),
    // y: clock (s), z: the shift through a drop (share of the picture's height), w: run-off
    // speed (picture heights per second).
    lens: vec4<f32>,
    // x: the blur through a drop (a mip level, the data's MaxBlurMipMap), y: the drop
    // texture's repeats over the picture's height. zw: world vertical
    // projected onto the camera's right and up axes.
    lens2: vec4<f32>,
    // Local tone (src/exposure.rs `LocalTone`): x: strength (0 = off), y: the dead zone
    // below the frame's level, z: the dead zone above it, w: the largest change (all EV).
    // Needs the bloom chain (its level 0 holds the sum of its levels: the mean is
    // bloom.y / (1 − bloom.x), the strength over the level count, times 1 / strength).
    local: vec4<f32>,
    // The under-water tint at the picture's top edge ([0]) and bottom edge ([1]): sRGB
    // colour (rgb) and opacity (a; 0 = none). Laid over the displayed picture
    // (documentation/rendering/under-water/exposure-and-tint.md, "Tint").
    water_tint: array<vec4<f32>, 2>,
    // The waterline across the picture (NDC, y up): the tint lies where
    // x * water_cut.x + y * water_cut.y + water_cut.z > 0. w: camera forward y.
    water_cut: vec4<f32>,
};
@group(0) @binding(0) var hdr: texture_2d<f32>;
@group(0) @binding(1) var<uniform> params: Params;
// 2D overlay (sRGB RGBA8, straight alpha, top-left aligned): help text, search box.
@group(0) @binding(2) var overlay: texture_2d<f32>;
// Bloom chain level 0 (half resolution; the sum of all levels after upsampling).
@group(0) @binding(3) var bloom_tex: texture_2d<f32>;
@group(0) @binding(4) var bloom_samp: sampler;
// Auto-exposure state (exposure.wgsl): x = exposure in EV; read only when params.values.w = 1.
@group(0) @binding(5) var<uniform> exposure_state: vec4<f32>;
// 2D interface layer (ui2d.wgsl): sRGB-encoded (gamma) values, premultiplied, top-left
// aligned; not tonemapped. It blends over the frame in gamma space, as the original's 2D
// interface did (documentation/rendering/ui-backend.md, "Blending").
@group(0) @binding(6) var ui_layer: texture_2d<f32>;
// The data's droplet normal map (R, G: the shift through a drop, 0.5 = none; A: where
// there is water) and its repeat sampler.
@group(0) @binding(7) var drop_tex: texture_2d<f32>;
@group(0) @binding(8) var drop_samp: sampler;

// The lens's water (documentation/rendering/storm.md, "Lens droplets"): small beads that sit
// still, and now and then a heavy drop that runs down and wipes them off its way, leaving a
// thin wavering trail. *Our choice*, after an agent playing the original at the periscope
// in rain; the refraction, the run-off speed and the blur are the data's.

// Beads: layers, cells over the picture's height in the first, each next layer's over the
// last's, a bead's life (s), and the share of the cells with one on a fully wet lens.
const BEAD_LAYERS: u32 = 3u;
const BEAD_CELLS: f32 = 13.0;
const BEAD_FINER: f32 = 1.9;
const BEAD_LIFE: f32 = 14.0;
const BEAD_COVER: f32 = 0.62;
// Runners: columns over the picture's height, their speed over a small drop's (the data's
// `WaterSpeed`), how long a trail stays (s) and the longest pause between two (s).
const RUN_COLUMNS: f32 = 5.5;
const RUN_SPEED: f32 = 8.0;
const RUN_TRAIL: f32 = 5.0;
const RUN_PAUSE: f32 = 9.0;
// The refraction of a drop's rim over the data's, and of the film between the drops.
const DROP_BEND: f32 = 1.6;
const FILM_BEND: f32 = 0.08;

fn lens_hash(p: vec3<u32>) -> vec4<f32> {
    var v = p * vec3<u32>(1664525u, 1013904223u, 2654435761u) + vec3<u32>(1013904223u, 1664525u, 374761393u);
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    v ^= v >> vec3<u32>(16u);
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    let w = v.x ^ v.y ^ (v.z >> 7u);
    return vec4<f32>(vec4<u32>(v, w) & vec4<u32>(0xffffffu)) / 16777216.0;
}

// What the lens's water does at a point: xy the shift of the picture behind it (units of
// the data's refraction), z how far a drop covers it, w its shade (-1 dark rim … 1 light).
fn lens_drops(uv: vec2<f32>, aspect: f32) -> vec4<f32> {
    let wet = clamp(params.lens.x, 0.0, 1.0);
    let t = params.lens.y;
    // Fewer, larger drops with the lens's drop scale (src/storm.rs `lens_params`).
    let finer = params.lens2.y / 10.0;
    let at = vec2<f32>(uv.x * aspect, uv.y);
    var out = vec4<f32>(0.0);

    // The runners, one to a column at most; what they leave of the beads.
    var beads = 1.0;
    let qx = at.x * RUN_COLUMNS * finer;
    let col = floor(qx);
    let ci = u32(i32(col) + 65536);
    let h = lens_hash(vec3<u32>(ci, 5u, 71u));
    let speed = max(params.lens.w * RUN_SPEED * (0.7 + 0.6 * h.x), 0.02);
    let period = 1.4 / speed + RUN_TRAIL + RUN_PAUSE * h.y;
    let phase = t / period + h.z;
    let turn = floor(phase);
    let k = lens_hash(vec3<u32>(ci, u32(turn), 131u));
    if k.x < wet * 0.75 {
        let since = (phase - turn) * period;
        // It sticks and slips on its way down.
        let head = -0.12 + speed * since + 0.05 * sin(since * 2.3 + 6.28 * k.y) * min(since, 1.0);
        // Its way wavers with the height, so the trail lies still where it was left.
        let bend = 0.10 * sin(at.y * 9.0 + 6.28 * k.y) + 0.05 * sin(at.y * 23.0 + 6.28 * k.z);
        let x = (qx - col - (0.35 + 0.3 * k.w) - bend) / (RUN_COLUMNS * finer);
        let radius = (0.016 + 0.018 * k.z) / finer;
        let up = head - at.y;
        // The drop: round below, drawn out into the trail above.
        let d = vec2<f32>(x / (radius * (1.0 - 0.45 * clamp(up / (1.7 * radius), 0.0, 1.0))),
            -up / (radius * select(1.0, 1.7, up > 0.0)));
        let r = length(d);
        if r < 1.0 {
            out = vec4<f32>(-d * DROP_BEND * 1.5, 1.0 - smoothstep(0.9, 1.0, r), d.y * r * r);
            return out;
        }
        if up > 0.0 {
            let age = up / speed;
            let left = 1.0 - smoothstep(0.35 * RUN_TRAIL, RUN_TRAIL, age);
            beads = 1.0 - left * (1.0 - smoothstep(0.7 * radius, 1.2 * radius, abs(x)));
            // The trail thins as it drains.
            let half_width = radius * mix(0.12, 0.34, left);
            let across = x / half_width;
            if abs(across) < 1.0 {
                out = vec4<f32>(-across * 0.7, 0.0, (1.0 - across * across) * left, -0.35 * abs(across));
            }
        }
    }

    // The beads.
    var cells = BEAD_CELLS * finer;
    for (var layer = 0u; layer < BEAD_LAYERS; layer++) {
        let q = at * cells + vec2<f32>(0.37, 0.61) * f32(layer);
        let cell = floor(q);
        let c = vec2<u32>(vec2<i32>(cell) + vec2<i32>(65536));
        let hc = lens_hash(vec3<u32>(c, 11u + layer));
        let life = BEAD_LIFE * (0.6 + 0.8 * hc.y);
        let cycle = t / life + hc.x;
        let age = fract(cycle);
        let hk = lens_hash(vec3<u32>(c.x ^ (u32(floor(cycle)) * 7919u), c.y, 23u + layer));
        cells *= BEAD_FINER;
        if hk.x >= wet * BEAD_COVER {
            continue;
        }
        // Small ones are many, large ones few; it lands at once and dries slowly.
        let size = (0.10 + 0.24 * hk.w * hk.w) * smoothstep(0.0, 0.01, age) * (1.0 - 0.7 * smoothstep(0.6, 1.0, age));
        let middle = vec2<f32>(0.35) + 0.3 * hk.yz;
        var d = (q - cell - middle) / max(size, 1e-3);
        // Not round: a little drawn out, each its own way, heavier below.
        d.x += (hc.z - 0.5) * 0.7 * d.y;
        d.y *= select(1.0, 0.8, d.y < 0.0);
        let r = length(d);
        let cover = (1.0 - smoothstep(0.82, 1.0, r)) * beads * (1.0 - smoothstep(0.97, 1.0, age));
        if cover > out.z {
            out = vec4<f32>(-d * DROP_BEND * (0.6 + 0.6 * hk.w), cover, d.y * r * r);
        }
    }
    return out;
}

// The scene seen through the lens's water at `pos`: a drop is a small lens that turns the
// picture over inside it, dark along its upper rim and light along the lower; between the
// drops a film ripples it by the data's drop map.
fn through_drops(pos: vec2<f32>, color: vec3<f32>) -> vec3<f32> {
    let size = vec2<f32>(textureDimensions(hdr));
    let uv = pos / size;
    let aspect = size.x / size.y;
    let d = lens_drops(uv, aspect);
    let bend = params.lens.z * size.y;
    let map = textureSampleLevel(drop_tex, drop_samp, vec2<f32>(uv.x * aspect, uv.y) * 0.35 * params.lens2.y, 0.0);
    let film = (map.rg * 2.0 - 1.0) * map.a * FILM_BEND * clamp(params.lens.x, 0.0, 1.0);
    let maxp = vec2<i32>(size) - vec2<i32>(1);
    let center = pos + mix(film, d.xy, d.z) * bend;
    // The blur of the data's mip level at the picture's height (a 1080-line picture's), a
    // drop's middle being its sharpest: a ring of four round the shifted point.
    let r = 0.12 * exp2(params.lens2.x) * size.y / 1080.0 * d.z;
    var sum = vec3<f32>(0.0);
    for (var k = 0; k < 4; k++) {
        let a = (f32(k) + 0.5) * 1.5707963;
        let o = vec2<f32>(cos(a), sin(a)) * r;
        sum += textureLoad(hdr, clamp(vec2<i32>(center + o), vec2<i32>(0), maxp), 0).rgb;
    }
    return sum * 0.25 * (1.0 + 0.5 * d.w * d.z);
}

@vertex
fn vs_main(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    // Full-screen triangle.
    let x = f32((i << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(i & 2u) * 2.0 - 1.0;
    return vec4<f32>(x, y, 0.0, 1.0);
}

// Column-major forms of the fit's matrices.
const ACES_IN = mat3x3<f32>(
    vec3<f32>(0.59719, 0.07600, 0.02840),
    vec3<f32>(0.35458, 0.90834, 0.13383),
    vec3<f32>(0.04823, 0.01566, 0.83777),
);
const ACES_OUT = mat3x3<f32>(
    vec3<f32>(1.60475, -0.10208, -0.00327),
    vec3<f32>(-0.53108, 1.10813, -0.07276),
    vec3<f32>(-0.07367, -0.00605, 1.07602),
);

// The local tone step (src/exposure.rs `local_tone_ev`): a pixel whose neighbourhood
// (`local`: the exposed luminance of the bloom chain's blur) lies more than the dead zone
// above or below the frame's own level (`level`: the metered average, exposed) is pulled
// back by a share of the excess, at most the limit, so a sunlit sea and a shadowed hull
// both keep their detail while the frame's brightness stays the global exposure's.
fn local_tone(c: vec3<f32>, local: f32, level: f32) -> vec3<f32> {
    let d = log2(max(local, 1e-8)) - log2(max(level, 1e-8));
    let dead = select(params.local.y, params.local.z, d > 0.0);
    let excess = sign(d) * max(abs(d) - dead, 0.0);
    let adj = clamp(-params.local.x * excess, -params.local.w, params.local.w);
    return c * exp2(adj);
}

fn rrt_odt_fit(v: vec3<f32>) -> vec3<f32> {
    // The fit's constant term (−0.000090537) is left out: it cut every input below about
    // 0.0035 to black, so night hulls and the twilight sky vanished; without it the curve
    // starts at 0 with the same shape (within 2 % above 0.05).
    let a = v * (v + 0.0245786);
    let b = v * (0.983729 * v + 0.4329510) + 0.238081;
    return a / b;
}

fn aces_fitted(c: vec3<f32>) -> vec3<f32> {
    return clamp(ACES_OUT * rrt_odt_fit(ACES_IN * c), vec3<f32>(0.0), vec3<f32>(1.0));
}

// HDR output: the same fit up to an input of 0.8 (about half of the standard range's white:
// the shadows and middle tones look as in the standard range), then an exponential
// shoulder with the fit's slope there that rolls off to `peak` (paper-white units) instead
// of to white.
const HDR_KNEE: f32 = 0.8;

fn aces_hdr(c: vec3<f32>, peak: f32) -> vec3<f32> {
    let v = ACES_IN * c;
    let f0 = rrt_odt_fit(vec3<f32>(HDR_KNEE)).x;
    let slope = (rrt_odt_fit(vec3<f32>(HDR_KNEE + 1e-3)).x - f0) * 1e3;
    let room = max(peak - f0, 1e-3);
    let shoulder = f0 + room * (1.0 - exp(-slope * max(v - HDR_KNEE, vec3<f32>(0.0)) / room));
    let f = select(rrt_odt_fit(v), shoulder, v > vec3<f32>(HDR_KNEE));
    return clamp(ACES_OUT * f, vec3<f32>(0.0), vec3<f32>(peak));
}

// The neutral curve (interiors): linear up to a shoulder on the brightest channel, which
// rolls off to 1 and fades towards white above it; hue and saturation stay as lit (no toe:
// dark colours are not crushed or saturated, unlike the filmic fit).
fn neutral(c: vec3<f32>) -> vec3<f32> {
    let start = 0.7;
    let peak = max(c.r, max(c.g, c.b));
    if peak <= start {
        return c;
    }
    let d = 1.0 - start;
    let new_peak = 1.0 - d * d / (peak + d - start);
    let scaled = c * (new_peak / peak);
    let g = 1.0 - 1.0 / (0.15 * (peak - new_peak) + 1.0);
    return mix(scaled, vec3<f32>(new_peak), g);
}

@fragment
fn fs_main(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    var hdr_color = textureLoad(hdr, vec2<i32>(pos.xy), 0).rgb;
    if params.post.x > 0.5 {
        // A cheap blur: the pixel and a ring of eight and a ring of eight at half the radius.
        let size = vec2<i32>(textureDimensions(hdr)) - vec2<i32>(1);
        let r = params.post.x;
        var sum = hdr_color;
        for (var k = 0; k < 16; k++) {
            let a = f32(k) * 0.3926991 + select(0.0, 0.19634955, k >= 8);
            let ring = select(r, r * 0.5, k >= 8);
            let o = vec2<i32>(round(vec2<f32>(cos(a), sin(a)) * ring));
            sum += textureLoad(hdr, clamp(vec2<i32>(pos.xy) + o, vec2<i32>(0), size), 0).rgb;
        }
        hdr_color = sum / 17.0;
    }
    if params.lens.x > 0.0 {
        hdr_color = through_drops(pos.xy, hdr_color);
    }
    var exposure = params.values.x;
    if params.values.w > 0.5 {
        exposure *= exp2(exposure_state.x);
    }
    exposure *= exp2(params.post.z);
    if params.bloom.y > 0.0 {
        let uv = pos.xy / vec2<f32>(textureDimensions(hdr));
        let blur = textureSampleLevel(bloom_tex, bloom_samp, uv, 0.0).rgb;
        // The local tone step on the scene, not on the glare laid over it.
        var scene = hdr_color;
        if params.local.x > 0.0 {
            let local = dot(max(blur, vec3<f32>(0.0)), vec3<f32>(0.2126, 0.7152, 0.0722));
            // The frame's level: the metered average at the exposure applied (mid-grey
            // without a meter).
            var level = 0.18;
            if params.values.w > 0.5 && exposure_state.w > 0.5 {
                level = exp2(exposure_state.y) * exposure;
            }
            let mean = local * params.bloom.y / max(1.0 - params.bloom.x, 1e-6);
            scene = local_tone(scene, mean * exposure, level);
        }
        hdr_color = scene * params.bloom.x + blur * params.bloom.y;
    }
    let exposed = max(hdr_color, vec3<f32>(0.0)) * exposure;
    var c: vec3<f32>;
    if params.post.y > 0.5 {
        c = clamp(neutral(exposed), vec3<f32>(0.0), vec3<f32>(1.0));
    } else if params.hdr.x > 0.5 {
        c = aces_hdr(exposed, params.hdr.y);
    } else {
        c = aces_fitted(exposed);
    }
    let size = vec2<f32>(textureDimensions(hdr));
    let ndc = vec2<f32>(2.0 * pos.x / size.x - 1.0, 1.0 - 2.0 * pos.y / size.y);
    let under = dot(vec3<f32>(ndc, 1.0), params.water_cut.xyz) > 0.0;
    if under && (params.water_tint[0].a > 0.0 || params.water_tint[1].a > 0.0) {
        // The see-through tint over the under-water part of the picture (with the camera
        // crossing the surface, the part below the waterline only), shaded from the top
        // edge's to the bottom edge's in display values (after the exposure, so the meter
        // does not undo it).
        let v = clamp(pos.y / size.y, 0.0, 1.0);
        let t = mix(params.water_tint[0], params.water_tint[1], v);
        // A dark tint blended in display space clips even the sun to a
        // dull grey. Preserve its opacity, blending bright upward rays in
        // linear light. Use the actual ray height so this follows a pan.
        let plane = ndc * vec2<f32>(size.x / size.y, 1.0) * params.post.w;
        let elevation = (params.water_cut.w + dot(plane, params.lens2.zw))
            * inverseSqrt(1.0 + dot(plane, plane));
        let tint = srgb_to_linear(t.rgb);
        let bright = smoothstep(0.0, 0.16, luminance(c - tint));
        let display = srgb_to_linear(mix(linear_to_srgb(c), t.rgb, t.a));
        c = mix(display, mix(c, tint, t.a), bright * smoothstep(0.35, 0.8, elevation));
        // The first SDR target is 8-bit, even when compose follows. Dither
        // the tinted scene here, before the HUD. A fixed sub-step per pixel
        // shared by all channels keeps still water steady and greys neutral.
        if params.hdr.x < 0.5 {
            let noise = lens_hash(vec3<u32>(vec2<u32>(pos.xy), 0u)).w;
            let codes = linear_to_srgb(c) * 255.0;
            let round_up = select(vec3<f32>(0.0), vec3<f32>(1.0), fract(codes) > vec3<f32>(noise));
            c = srgb_to_linear((floor(codes) + round_up) / 255.0);
        }
    }
    // The screen fade (a near blast) darkens the 3D picture, not the interface over it.
    c *= 1.0 - clamp(params.hdr.w, 0.0, 1.0);
    if pos.x < params.bloom.z && pos.y < params.bloom.w {
        let u = textureLoad(ui_layer, vec2<i32>(pos.xy), 0);
        // Where the interface covers anything: blended in gamma space, back to linear.
        if u.a > 0.0 || any(u.rgb > vec3<f32>(0.0)) {
            c = srgb_to_linear(linear_to_srgb(c) * (1.0 - u.a) + u.rgb);
        }
    }
    if pos.x < params.values.y && pos.y < params.values.z {
        let o = textureLoad(overlay, vec2<i32>(pos.xy), 0);
        c = mix(c, o.rgb, o.a);
    }
    if ENCODE_SRGB {
        c = linear_to_srgb(c);
    }
    return vec4<f32>(c * params.hdr.z, 1.0);
}
