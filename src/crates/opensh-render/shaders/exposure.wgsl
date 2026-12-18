// Auto-exposure (documentation/rendering/lighting.md, "Exposure"): a luminance histogram of the
// resolved HDR image (centre-weighted, the sky weighted down, each pixel clipped a few EV
// over the exposure so far), then one workgroup that meters it (trimmed average of log2
// luminance, the expected outdoor level mixed in), picks the target exposure and adapts
// towards it (held while a flash fills the view). The tonemap pass reads the state
// buffer. CPU copies of the math: src/exposure.rs and src/exposure/scene.rs (keep them
// in step).
//
// Determinism: integer atomics only (the counts do not depend on the order of the adds)
// and a fixed-order serial walk over the bins, so the result is identical run to run.

const BINS: u32 = 256u;
const MIN_LOG2: f32 = -20.0;
const RANGE_LOG2: f32 = 36.0;
const LUMA = vec3<f32>(0.2126, 0.7152, 0.0722);

struct Params {
    // x: low percentile, y: high percentile, z: log2(KEY),
    // w: frame delta time in seconds (< 0: snap to the target).
    meter: vec4<f32>,
    // x: min EV, y: max EV, z: brighten speed, w: darken speed (1/s).
    limits: vec4<f32>,
    // x: centre weight (extra weight of the image centre, 0 = flat average),
    // y: adaptation strength (0–1), z: compensation (EV), w: ceiling of the metered log2
    // luminance (the glitter into the sun; src/exposure.rs `meter_ceiling_log2`).
    metering: vec4<f32>,
    // The camera for the sky weighting (src/exposure/scene.rs `MeterView`): x: forward y,
    // y: tan_x × right y, z: tan_y × up y, w: sky weight (0–1).
    view: vec4<f32>,
    // x: tan_x, y: tan_y, z: the flash clip (EV over mid-grey at the exposure so far;
    // below −100: none), w: the adaptation held (0–1).
    view2: vec4<f32>,
    // x: the anchor's log2 luminance, y: its share (0 = none); z: how many EV brighter
    // this frame is stored than the last metered one for the same scene (the lift of a dim
    // water's glow in an under-water frame, changing at the surface and with the light;
    // src/exposure.rs `ExposureReading::rebased`): the state is carried over to it first.
    anchor: vec4<f32>,
};

// Sine of the elevation over which a ray goes from sea to sky (src/exposure.rs
// `SKY_FADE_SIN`).
const SKY_FADE_SIN: f32 = 0.035;

@group(0) @binding(0) var hdr: texture_2d<f32>;
@group(0) @binding(1) var<storage, read_write> histogram: array<atomic<u32>, 256>;
@group(0) @binding(2) var<uniform> params: Params;
// x: exposure applied (EV), y: metered log2 luminance, z: target EV, w: 1 once valid.
@group(0) @binding(3) var<storage, read_write> state: vec4<f32>;

var<workgroup> local_bins: array<atomic<u32>, 256>;
var<workgroup> counts: array<u32, 256>;

fn histogram_bin(l: f32) -> u32 {
    // `!(a > b)` also catches NaN.
    if !(l > exp2(MIN_LOG2)) {
        return 0u;
    }
    let t = (log2(l) - MIN_LOG2) / RANGE_LOG2;
    let steps = f32(BINS - 1u);
    return 1u + u32(clamp(floor(t * steps), 0.0, steps - 1.0));
}

fn bin_log2(bin: u32) -> f32 {
    if bin == 0u {
        return MIN_LOG2;
    }
    return MIN_LOG2 + (f32(bin) - 0.5) / f32(BINS - 1u) * RANGE_LOG2;
}

// How far the pixel's ray looks above the horizon, 0–1 (src/exposure/scene.rs
// `MeterView::sky_share`); `d` in normalised device coordinates, y down here.
fn sky_share(d: vec2<f32>) -> f32 {
    let x = d.x;
    let y = -d.y;
    let up = params.view.x + x * params.view.y + y * params.view.z;
    let px = x * params.view2.x;
    let py = y * params.view2.y;
    let s = up / sqrt(1.0 + px * px + py * py);
    return smoothstep(0.0, SKY_FADE_SIN, s);
}

// Centre-weighted metering in whole half steps (integers keep the sums exact): 2 at the
// edge of the ellipse inscribed in the image and outside it, up to 2 + 2 × weight at the
// centre, times the sky weight as far as the pixel looks above the horizon, at least 1
// (weight ≤ 3, so even 16384² pixels stay below 2^32; src/exposure.rs `pixel_weight`).
fn pixel_weight(p: vec2<u32>, size: vec2<u32>) -> u32 {
    let d = (vec2<f32>(p) + 0.5) / vec2<f32>(size) * 2.0 - 1.0;
    let falloff = max(1.0 - dot(d, d), 0.0);
    let base = 2.0 + round(2.0 * params.metering.x * falloff);
    let sky = sky_share(d);
    return u32(max(round(base * (1.0 - sky * (1.0 - params.view.w))), 1.0));
}

@compute @workgroup_size(16, 16)
fn histogram_main(
    @builtin(global_invocation_id) gid: vec3<u32>,
    @builtin(local_invocation_index) li: u32,
) {
    atomicStore(&local_bins[li], 0u);
    workgroupBarrier();
    let size = textureDimensions(hdr);
    if gid.x < size.x && gid.y < size.y {
        let c = textureLoad(hdr, vec2<i32>(gid.xy), 0).rgb;
        var l = dot(max(c, vec3<f32>(0.0)), LUMA);
        // A pixel counts no brighter than the clip over the exposure so far
        // (src/exposure.rs `clip_luminance`): a flash pulls no more than a white wall.
        let prev = state;
        if prev.w > 0.5 && params.view2.z > -100.0 {
            l = min(l, exp2(params.meter.z - (prev.x - params.anchor.z) + params.view2.z));
        }
        let bin = histogram_bin(l);
        atomicAdd(&local_bins[bin], pixel_weight(gid.xy, size));
    }
    workgroupBarrier();
    let n = atomicLoad(&local_bins[li]);
    if n > 0u {
        atomicAdd(&histogram[li], n);
    }
}

@compute @workgroup_size(256)
fn reduce_main(@builtin(local_invocation_index) li: u32) {
    counts[li] = atomicLoad(&histogram[li]);
    workgroupBarrier();
    if li != 0u {
        return;
    }
    // Trimmed mean, in bin order (src/exposure.rs `trimmed_mean_log2`).
    var total = 0.0;
    for (var i = 0u; i < BINS; i++) {
        total += f32(counts[i]);
    }
    let lo = total * params.meter.x;
    let hi = total * params.meter.y;
    var acc = 0.0;
    var sum = 0.0;
    var weight = 0.0;
    for (var i = 0u; i < BINS; i++) {
        let start = acc;
        acc += f32(counts[i]);
        let take = max(min(acc, hi) - max(start, lo), 0.0);
        sum += take * bin_log2(i);
        weight += take;
    }
    // The state carried over to this frame's pre-exposure.
    let prev = vec4<f32>(state.x - params.anchor.z, state.y + params.anchor.z, state.z, state.w);
    var metered = prev.y;
    if weight > 0.0 {
        // The expected outdoor level mixed in (src/exposure.rs `anchored`), then the
        // ceiling into the sun.
        let mean = sum / weight;
        metered = min(mean + (params.anchor.x - mean) * params.anchor.y, params.metering.w);
    }
    // `target_ev` and `adapt`.
    let target_ev = clamp(
        params.metering.y * (params.meter.z - metered) + params.metering.z,
        params.limits.x,
        params.limits.y,
    );
    // A flash filling the view holds the adaptation (src/exposure/scene.rs `MeterFrame`).
    var dt = params.meter.w;
    if dt >= 0.0 {
        dt *= 1.0 - params.view2.w;
    }
    var ev = target_ev;
    if dt >= 0.0 && prev.w > 0.5 {
        let speed = select(params.limits.w, params.limits.z, target_ev > prev.x);
        ev = prev.x + (target_ev - prev.x) * (1.0 - exp(-dt * speed));
    }
    state = vec4<f32>(ev, metered, target_ev, 1.0);
}
