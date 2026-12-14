// Auto-exposure (documentation/rendering/lighting.md, "Exposure"): a luminance histogram of the
// resolved HDR image, then one workgroup that meters it (trimmed average of log2
// luminance), picks the target exposure and adapts towards it. The tonemap pass reads the
// state buffer. CPU copies of the math: src/exposure.rs (keep both in step).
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
};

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

// Centre-weighted metering in whole half steps (integers keep the sums exact): 2 at the
// edge of the ellipse inscribed in the image and outside it, up to 2 + 2 × weight at the
// centre (weight ≤ 3, so even 16384² pixels stay below 2^32; src/exposure.rs
// `pixel_weight`).
fn pixel_weight(p: vec2<u32>, size: vec2<u32>) -> u32 {
    let d = (vec2<f32>(p) + 0.5) / vec2<f32>(size) * 2.0 - 1.0;
    let falloff = max(1.0 - dot(d, d), 0.0);
    return 2u + u32(round(2.0 * params.metering.x * falloff));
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
        let bin = histogram_bin(dot(max(c, vec3<f32>(0.0)), LUMA));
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
    let prev = state;
    var metered = prev.y;
    if weight > 0.0 {
        metered = min(sum / weight, params.metering.w);
    }
    // `target_ev` and `adapt`.
    let target_ev = clamp(
        params.metering.y * (params.meter.z - metered) + params.metering.z,
        params.limits.x,
        params.limits.y,
    );
    let dt = params.meter.w;
    var ev = target_ev;
    if dt >= 0.0 && prev.w > 0.5 {
        let speed = select(params.limits.w, params.limits.z, target_ev > prev.x);
        ev = prev.x + (target_ev - prev.x) * (1.0 - exp(-dt * speed));
    }
    state = vec4<f32>(ev, metered, target_ev, 1.0);
}
