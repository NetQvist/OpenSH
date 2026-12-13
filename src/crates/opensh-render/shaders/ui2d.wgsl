// 2D interface layer (documentation/rendering/ui-backend.md, "2D interface"; src/ui2d.rs).
//
// The layer is linear-light, premultiplied RGBA16F at screen resolution; the tonemap pass
// composites it over the tonemapped frame. Sampling mirrors the CPU reference
// (opensh_ui::raster): texels are fetched with textureLoad, premultiplied in linear light,
// clamped to the quad's source window at every level; Catmull-Rom bicubic on level 0 when
// magnifying, trilinear over the mip chain when minifying; edges get the pixel's area
// coverage. Rotated quads (mode 2) are turned here: each pixel centre is turned back into
// the quad's own frame about the pivot and sampled there (no CPU-rotated sprites).

struct Screen {
    // x, y: layer size in pixels.
    size: vec4<f32>,
};
@group(0) @binding(0) var<uniform> screen: Screen;
@group(1) @binding(0) var tex: texture_2d<f32>;

struct Quad {
    @location(0) area: vec4<f32>,
    @location(1) dst: vec4<f32>,
    @location(2) src: vec4<f32>,
    @location(3) color: vec4<f32>,
    // Mode 2: cos, sin of the clockwise turn, pivot x, y.
    @location(4) rot: vec4<f32>,
    @location(5) mode: u32,
};

struct QuadOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) @interpolate(flat) area: vec4<f32>,
    @location(1) @interpolate(flat) dst: vec4<f32>,
    @location(2) @interpolate(flat) src: vec4<f32>,
    @location(3) @interpolate(flat) color: vec4<f32>,
    @location(4) @interpolate(flat) rot: vec4<f32>,
    @location(5) @interpolate(flat) mode: u32,
};

@vertex
fn vs_quad(@builtin(vertex_index) vi: u32, q: Quad) -> QuadOut {
    // Triangle strip over the whole pixels the area touches.
    let corner = vec2<f32>(f32(vi & 1u), f32((vi >> 1u) & 1u));
    let p = mix(floor(q.area.xy), ceil(q.area.zw), corner);
    var out: QuadOut;
    out.pos = vec4<f32>(p.x / screen.size.x * 2.0 - 1.0, 1.0 - p.y / screen.size.y * 2.0, 0.0, 1.0);
    out.area = q.area;
    out.dst = q.dst;
    out.src = q.src;
    out.color = q.color;
    out.rot = q.rot;
    out.mode = q.mode;
    return out;
}

// Texel window (x0, y0, x1, y1, inclusive) of a level-0 source window at mip `level`.
fn window_at(level: i32, window: vec4<f32>, div: f32) -> vec4<i32> {
    let m = vec2<i32>(textureDimensions(tex, level)) - 1;
    let x0 = clamp(i32(floor(window.x / div)), 0, m.x);
    let y0 = clamp(i32(floor(window.y / div)), 0, m.y);
    let x1 = clamp(i32(ceil((window.x + window.z) / div)) - 1, x0, m.x);
    let y1 = clamp(i32(ceil((window.y + window.w) / div)) - 1, y0, m.y);
    return vec4<i32>(x0, y0, x1, y1);
}

fn texel(level: i32, w: vec4<i32>, x: i32, y: i32) -> vec4<f32> {
    let c = textureLoad(tex, vec2<i32>(clamp(x, w.x, w.z), clamp(y, w.y, w.w)), level);
    return vec4<f32>(c.rgb * c.a, c.a);
}

// Bilinear at continuous texel coordinates (texel centres at +0.5).
fn bilinear(level: i32, w: vec4<i32>, uv: vec2<f32>) -> vec4<f32> {
    let f = uv - 0.5;
    let b = floor(f);
    let t = f - b;
    let x = i32(b.x);
    let y = i32(b.y);
    let top = mix(texel(level, w, x, y), texel(level, w, x + 1, y), t.x);
    let bottom = mix(texel(level, w, x, y + 1), texel(level, w, x + 1, y + 1), t.x);
    return mix(top, bottom, t.y);
}

fn catmull_rom(t: f32) -> vec4<f32> {
    let t2 = t * t;
    let t3 = t2 * t;
    return 0.5 * vec4<f32>(
        -t3 + 2.0 * t2 - t,
        3.0 * t3 - 5.0 * t2 + 2.0,
        -3.0 * t3 + 4.0 * t2 + t,
        t3 - t2,
    );
}

// Catmull-Rom bicubic on level 0, clamped to the valid premultiplied range.
fn bicubic(w: vec4<i32>, uv: vec2<f32>) -> vec4<f32> {
    let f = uv - 0.5;
    let b = floor(f);
    let wx = catmull_rom(f.x - b.x);
    let wy = catmull_rom(f.y - b.y);
    let x = i32(b.x);
    let y = i32(b.y);
    var acc = vec4<f32>(0.0);
    for (var j = 0; j < 4; j++) {
        var row = vec4<f32>(0.0);
        for (var i = 0; i < 4; i++) {
            row += texel(0, w, x - 1 + i, y - 1 + j) * wx[i];
        }
        acc += row * wy[j];
    }
    let a = clamp(acc.a, 0.0, 1.0);
    return vec4<f32>(clamp(acc.rgb, vec3<f32>(0.0), vec3<f32>(a)), a);
}

@fragment
fn fs_quad(v: QuadOut) -> @location(0) vec4<f32> {
    let fx = floor(v.pos.x);
    let fy = floor(v.pos.y);
    let cov_x = clamp(min(v.area.z, fx + 1.0) - max(v.area.x, fx), 0.0, 1.0);
    let cov_y = clamp(min(v.area.w, fy + 1.0) - max(v.area.y, fy), 0.0, 1.0);
    var cov = cov_x * cov_y;
    if cov <= 0.0 {
        discard;
    }
    if v.mode == 1u {
        return v.color * cov;
    }
    // The pixel centre in the quad's own (unturned) frame.
    var p = vec2<f32>(fx, fy) + 0.5;
    if v.mode == 2u {
        let d = p - v.rot.zw;
        p = v.rot.zw + vec2<f32>(d.x * v.rot.x + d.y * v.rot.y, d.y * v.rot.x - d.x * v.rot.y);
        // Coverage of a pixel-sized box there by the quad (exact at 0 and 90 degrees).
        let lo = v.dst.xy;
        let hi = v.dst.xy + v.dst.zw;
        let c = clamp(min(p + 0.5, hi) - max(p - 0.5, lo), vec2<f32>(0.0), vec2<f32>(1.0));
        cov *= c.x * c.y;
        if cov <= 0.0 {
            discard;
        }
    }
    let scale = v.src.zw / v.dst.zw;
    let footprint = max(abs(scale.x), abs(scale.y));
    let uv = v.src.xy + (p - v.dst.xy) * scale;
    // The sampling window (mirrored sources have negative sizes).
    let window = vec4<f32>(min(v.src.xy, v.src.xy + v.src.zw), abs(v.src.zw));
    var s: vec4<f32>;
    if footprint <= 1.0 {
        s = bicubic(window_at(0, window, 1.0), uv);
    } else {
        let lod = log2(footprint);
        let last = i32(textureNumLevels(tex)) - 1;
        let l0 = min(i32(floor(lod)), last);
        let l1 = min(l0 + 1, last);
        let f = clamp(lod - f32(l0), 0.0, 1.0);
        let d0 = f32(1u << u32(l0));
        s = bilinear(l0, window_at(l0, window, d0), uv / d0);
        if f > 0.0 && l1 != l0 {
            let d1 = f32(1u << u32(l1));
            let s1 = bilinear(l1, window_at(l1, window, d1), uv / d1);
            s = mix(s, s1, f);
        }
    }
    let t = v.color;
    return vec4<f32>(s.rgb * t.rgb * t.a, s.a * t.a) * cov;
}

// ---- side areas (ExtendEdges) -----------------------------------------------------------

struct Edges {
    // Content pixels x0, y0, x1, y1 (half-open).
    content: vec4<i32>,
    // Layer width, height, blur radius, band width.
    size: vec4<i32>,
};
@group(0) @binding(1) var<uniform> edges: Edges;
// Band pass: the layer; blur pass: the band averages; sides pass: the blurred averages.
// Edge textures hold one row per side: 0 left, 1 right, 2 top, 3 bottom.
@group(0) @binding(2) var source: texture_2d<f32>;

@vertex
fn vs_full(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let x = f32((i << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(i & 2u) * 2.0 - 1.0;
    return vec4<f32>(x, y, 0.0, 1.0);
}

// Entries in a side's row: rows for left/right, columns for top/bottom.
fn side_len(side: i32) -> i32 {
    let c = edges.content;
    return select(c.z - c.x, c.w - c.y, side < 2);
}

@fragment
fn fs_band(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let k = i32(pos.x);
    let side = i32(pos.y);
    if k >= side_len(side) {
        return vec4<f32>(0.0);
    }
    let c = edges.content;
    let band = edges.size.w;
    var from_: i32;
    var to: i32;
    switch side {
        case 0: { from_ = c.x; to = min(c.x + band, c.z); }
        case 1: { from_ = max(c.z - band, c.x); to = c.z; }
        case 2: { from_ = c.y; to = min(c.y + band, c.w); }
        default: { from_ = max(c.w - band, c.y); to = c.w; }
    }
    var acc = vec4<f32>(0.0);
    for (var b = from_; b < to; b++) {
        let p = select(vec2<i32>(c.x + k, b), vec2<i32>(b, c.y + k), side < 2);
        acc += textureLoad(source, p, 0);
    }
    return acc / f32(max(to - from_, 1));
}

@fragment
fn fs_blur(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let i = i32(pos.x);
    let side = i32(pos.y);
    let n = side_len(side);
    if i >= n {
        return vec4<f32>(0.0);
    }
    let r = edges.size.z;
    let a = max(i - r, 0);
    let b = min(i + r + 1, n);
    var acc = vec4<f32>(0.0);
    for (var j = a; j < b; j++) {
        acc += textureLoad(source, vec2<i32>(j, side), 0);
    }
    return acc / f32(b - a);
}

fn fade(d: f32, span: f32) -> f32 {
    return 0.45 - 0.35 * sqrt(clamp(d / max(span, 1.0), 0.0, 1.0));
}

@fragment
fn fs_sides(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let x = i32(pos.x);
    let y = i32(pos.y);
    let c = edges.content;
    let w = edges.size.x;
    let h = edges.size.y;
    var p: vec4<f32>;
    var k: f32;
    if x < c.x {
        p = textureLoad(source, vec2<i32>(clamp(y, c.y, c.w - 1) - c.y, 0), 0);
        k = fade(f32(c.x - x), f32(c.x));
    } else if x >= c.z {
        p = textureLoad(source, vec2<i32>(clamp(y, c.y, c.w - 1) - c.y, 1), 0);
        k = fade(f32(x - c.z + 1), f32(w - c.z));
    } else if y < c.y {
        p = textureLoad(source, vec2<i32>(x - c.x, 2), 0);
        k = fade(f32(c.y - y), f32(c.y));
    } else if y >= c.w {
        p = textureLoad(source, vec2<i32>(x - c.x, 3), 0);
        k = fade(f32(y - c.w + 1), f32(h - c.w));
    } else {
        discard;
    }
    // Opaque, darkened version of the premultiplied average.
    if p.a <= 0.0 {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    return vec4<f32>(p.rgb / p.a * k, 1.0);
}
