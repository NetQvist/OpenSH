// Screen-space light visibility for nearby opaque and cut-out geometry.
// The depth pass uses this view's projection, including any temporal jitter.
@group(2) @binding(0) var contact_depth: texture_depth_2d;

struct ContactView {
    pixel: vec2<i32>,
    size: vec2<i32>,
    z: f32,
    ray: vec3<f32>,
    dx: vec3<f32>,
    dy: vec3<f32>,
};

// Return the vector from the receiver to a neighbour. Work in differences
// about the eye, so the distance to the render origin costs no precision.
// Inverse projection columns 0 and 1 are independent of subpixel jitter.
fn neighbour(c: ContactView, offset: vec2<i32>) -> vec3<f32> {
    let at = c.pixel + offset;
    if any(at < vec2<i32>(0)) || any(at >= c.size) {
        return vec3<f32>(0.0);
    }
    let depth = textureLoad(contact_depth, at, 0);
    if depth <= 0.0 {
        return vec3<f32>(0.0);
    }
    let inv = frame.sky_inv_view_proj;
    let z = 1.0 / (depth * inv[2].w + inv[3].w);
    let du = c.dx * f32(offset.x) + c.dy * f32(offset.y);
    return du * z + c.ray * (z - c.z);
}

// Estimate the horizon above the local tangent plane in each direction.
// The peak elevation counts once, so sampling a wall more densely doesn't
// make it darker. A smooth radius in metres rejects distant silhouettes.
fn ambient_visibility(c: ContactView, n: vec3<f32>, pixel_m: f32) -> f32 {
    let radius = min(64.0, 0.85 / pixel_m);
    let bias = 0.0015 + 0.24 * pixel_m;
    var blocked = 0.0;
    for (var i = 0; i < 10; i++) {
        let angle = (f32(i) + 0.19) * (2.0 * PI / 10.0);
        let dir = vec2<f32>(cos(angle), sin(angle));
        var peak = 0.0;
        for (var j = 0; j < 5; j++) {
            let t = f32(j) * 0.25;
            let step_px = 1.5 + (radius - 1.5) * t * t * t;
            let delta = neighbour(c, vec2<i32>(round(dir * step_px)));
            let d2 = dot(delta, delta);
            let sine = (dot(delta, n) - bias) * inverseSqrt(max(d2, 1e-8));
            let weight = 1.0 - smoothstep(0.01, 0.85 * 0.85, d2);
            peak = max(peak, (sine - 0.07) * weight);
        }
        blocked += peak;
    }
    return max(0.30, 1.0 - 1.35 * blocked / 10.0);
}

// March the first part of the ray towards the sun. A hit has to be in
// front of the ray, close to it in depth, and above the receiving plane.
// The thin depth interval prevents a railing shadow floating on a far hull.
fn contact_sun(c: ContactView, n: vec3<f32>, pixel_m: f32) -> f32 {
    let sun = frame.sun_dir.xyz;
    let facing = dot(n, sun);
    if facing <= 0.0 || frame.shadow_params.x < 0.5 {
        return 1.0;
    }
    let along = dot(sun, frame.camera_forward.xyz);
    let side = sun - c.ray * along;
    let projected = vec2<f32>(dot(side, c.dx), dot(side, c.dy)) / dot(c.dy, c.dy);
    let reach = min(0.55, c.z * 0.35);
    let bias = 0.002 + 0.55 * pixel_m;
    var hit = 0.0;
    for (var i = 1; i <= 12; i++) {
        let t = f32(i) / 12.0;
        let dist = reach * t * t;
        let offset = vec2<i32>(round(projected * dist / (c.z + along * dist)));
        let delta = neighbour(c, offset);
        let gap = dist * along - dot(delta, frame.camera_forward.xyz);
        let above = smoothstep(bias, 2.0 * bias, dot(delta, n));
        let near = smoothstep(bias, 2.0 * bias, gap) * (1.0 - smoothstep(0.055, 0.15, gap));
        hit = max(hit, above * near * (1.0 - smoothstep(0.55, 1.0, t)));
    }
    return 1.0 - 0.88 * hit * smoothstep(0.0, 0.25, facing);
}

@fragment
fn fs_contact(in: VsOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    var light = vec2<f32>(1.0);
    let size = textureDimensions(contact_depth);
    let z = 1.0 / in.clip.w;
    let range = distance(in.world_pos, frame.camera_pos.xyz);
    if ALPHA_MODE != 2u && size.x > 1u && range < 75.0 {
        let inv = frame.sky_inv_view_proj;
        let dx = inv[0].xyz * (2.0 / f32(size.x));
        let dy = inv[1].xyz * (-2.0 / f32(size.y));
        let ray = (in.world_pos - frame.camera_pos.xyz) / z;
        let c = ContactView(vec2<i32>(in.clip.xy), vec2<i32>(size), z, ray, dx, dy);
        let n = normalize(select(-in.normal, in.normal, front));
        let pixel_m = length(dy) * z;
        let weight = (1.0 - smoothstep(45.0, 75.0, range)) * (1.0 - underwater_weight(in.world_pos.y));
        let occ = vec2<f32>(ambient_visibility(c, n, pixel_m), contact_sun(c, n, pixel_m));
        light = mix(light, occ, weight);
    }
    return shade_model(in, front, light);
}
