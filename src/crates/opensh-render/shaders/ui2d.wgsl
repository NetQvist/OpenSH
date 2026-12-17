// 2D interface layer (documentation/rendering/ui-backend.md, "2D interface"; src/ui2d.rs).
//
// The layer is premultiplied RGBA16F at screen resolution holding sRGB-encoded (gamma)
// values: quads blend over each other and over the frame in gamma space, as the original's
// 2D interface did (documentation/rendering/ui-backend.md, "Blending"); the tonemap or
// compose pass composites it. Sampling mirrors the CPU reference (opensh_ui::raster):
// texels are fetched with textureLoad, premultiplied in linear light, clamped to the quad's
// source window at every level; Catmull-Rom bicubic on level 0 when magnifying, trilinear
// over the mip chain when minifying; the filtered sample is then encoded, tinted (tints and
// fills are encoded values) and blended; edges get the pixel's area coverage. Rotated quads (mode 2) are turned here: each pixel centre is turned back into
// the quad's own frame about the pivot and sampled there (no CPU-rotated sprites).
// Graphics options (documentation/rendering/ui-scaling.md): the magnifying filter
// (Catmull-Rom, edge-directed after FSR 1 EASU, or sharp bilinear) and crisp text (mode 3:
// glyphs of a text atlas get their coverage re-cut at one half with a one-pixel ramp).
// Shape fields (with crisp text on): a texture may carry multi-channel signed distance
// fields of its outlines (glyphs, needles; opensh_ui::field) in an atlas with a table of
// source rectangles; a magnified quad whose source is one of them takes its coverage from
// the field's median with a one-pixel ramp, its colour still from the texture (flag 16 on
// the mode, the field's atlas position in `field_at`). Art drawn soft (shadows, fading
// tails, faint rims) also has a layers block in the atlas (`layers_at`): the alpha inside
// and outside the outline, each side coloured from the texels on its side. Mirrored by
// opensh_ui::field::FieldView::shade (CPU).

struct Screen {
    // x, y: layer size in pixels; z: magnifying filter (0 Catmull-Rom, 1 edge-directed,
    // 2 sharp bilinear); w: 1 = crisp text.
    size: vec4<f32>,
};
@group(0) @binding(0) var<uniform> screen: Screen;
@group(1) @binding(0) var tex: texture_2d<f32>;
// The texture's shape fields (a 1x1 atlas and no rectangles when it has none).
@group(1) @binding(1) var field: texture_2d<f32>;
struct FieldTable {
    // x: rectangles, y: field texels per texel of `tex`, z: texels of `tex` from the
    // outline (0.5) to either end of a channel.
    head: vec4<f32>,
    // Per rectangle: its source window (x, y, w, h in level-0 texels), then its field's
    // top-left texel in the atlas (x, y) and its layers block's (z, w; -1 for none). 256
    // rectangles (MAX_UI_FIELD_RECTS).
    rows: array<vec4<f32>, 512>,
};
@group(1) @binding(2) var<uniform> field_table: FieldTable;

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
    // With flag 16: the field's top-left texel in the atlas.
    @location(6) @interpolate(flat) field_at: vec2<f32>,
    // With flag 16: the layers block's top-left texel (x < 0: none).
    @location(7) @interpolate(flat) layers_at: vec2<f32>,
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
    out.field_at = vec2<f32>(0.0);
    out.layers_at = vec2<f32>(-1.0);
    if q.mode != 1u {
        let window = vec4<f32>(min(q.src.xy, q.src.xy + q.src.zw), abs(q.src.zw));
        let n = min(u32(field_table.head.x), 256u);
        for (var k = 0u; k < n; k++) {
            let r = field_table.rows[2u * k];
            if all(abs(r - window) < vec4<f32>(0.02)) {
                out.mode = q.mode | 16u;
                out.field_at = field_table.rows[2u * k + 1u].xy;
                out.layers_at = field_table.rows[2u * k + 1u].zw;
                break;
            }
        }
    }
    return out;
}

// The field's three channels, bilinear at atlas coordinates (texel centres at +0.5),
// clamped to the rectangle's field `w` (x0, y0, x1, y1, inclusive).
fn field_bilinear(w: vec4<i32>, p: vec2<f32>) -> vec3<f32> {
    let f = p - 0.5;
    let b = floor(f);
    let t = f - b;
    let x = i32(b.x);
    let y = i32(b.y);
    let a = textureLoad(field, vec2<i32>(clamp(x, w.x, w.z), clamp(y, w.y, w.w)), 0).rgb;
    let c = textureLoad(field, vec2<i32>(clamp(x + 1, w.x, w.z), clamp(y, w.y, w.w)), 0).rgb;
    let d = textureLoad(field, vec2<i32>(clamp(x, w.x, w.z), clamp(y + 1, w.y, w.w)), 0).rgb;
    let e = textureLoad(field, vec2<i32>(clamp(x + 1, w.x, w.z), clamp(y + 1, w.y, w.w)), 0).rgb;
    return mix(mix(a, c, t.x), mix(d, e, t.x), t.y);
}

// Straight (not premultiplied) colour of level 0, bilinear: the colour at outline points
// the texels barely cover (the field's sharp corners; empty texels of a field's rectangle
// carry their neighbours' colour, opensh_ui::field).
fn straight_bilinear(w: vec4<i32>, uv: vec2<f32>) -> vec3<f32> {
    let f = uv - 0.5;
    let b = floor(f);
    let t = f - b;
    let x = i32(b.x);
    let y = i32(b.y);
    let a = textureLoad(tex, vec2<i32>(clamp(x, w.x, w.z), clamp(y, w.y, w.w)), 0).rgb;
    let c = textureLoad(tex, vec2<i32>(clamp(x + 1, w.x, w.z), clamp(y, w.y, w.w)), 0).rgb;
    let d = textureLoad(tex, vec2<i32>(clamp(x, w.x, w.z), clamp(y + 1, w.y, w.w)), 0).rgb;
    let e = textureLoad(tex, vec2<i32>(clamp(x + 1, w.x, w.z), clamp(y + 1, w.y, w.w)), 0).rgb;
    return mix(mix(a, c, t.x), mix(d, e, t.x), t.y);
}

// Straight colour of level 0 over the 2x2 texels round `uv` on one side of the outline
// (`inner`: alpha above one half), bilinear-weighted (outside also by alpha); `filtered`
// if all four are on that side, `fallback` if none weighs anything.
fn side_colour(w: vec4<i32>, uv: vec2<f32>, inner: bool, filtered: vec3<f32>, have: bool, fallback: vec3<f32>) -> vec3<f32> {
    let f = uv - 0.5;
    let b = floor(f);
    let t = f - b;
    let x = i32(b.x);
    let y = i32(b.y);
    var acc = vec3<f32>(0.0);
    var ws = 0.0;
    var all_on = true;
    for (var j = 0; j < 2; j++) {
        for (var i = 0; i < 2; i++) {
            let c = textureLoad(tex, vec2<i32>(clamp(x + i, w.x, w.z), clamp(y + j, w.y, w.w)), 0);
            let bw = select(1.0 - t.x, t.x, i == 1) * select(1.0 - t.y, t.y, j == 1);
            let on = (c.a > 0.5) == inner;
            all_on = all_on && on;
            let k = select(0.0, bw * select(c.a, 1.0, inner), on);
            acc += c.rgb * k;
            ws += k;
        }
    }
    if all_on && have {
        return filtered;
    }
    if ws <= 1e-5 {
        return fallback;
    }
    return acc / ws;
}

// A magnified sample `s` (premultiplied, linear) with its coverage from the shape field:
// the median distance in screen pixels through a one-pixel ramp. Crisp art: the colour
// from `s` where it has coverage, else from the straight texels. Soft art (`lat.x >= 0`):
// the inner layer inside the outline, the outer layer outside, each coloured from its side.
fn shaped(s: vec4<f32>, window: vec4<f32>, uv: vec2<f32>, footprint: f32, at: vec2<f32>, lat: vec2<f32>) -> vec4<f32> {
    let k = field_table.head.y;
    let size = max(vec2<i32>(round(window.zw * k)), vec2<i32>(1));
    let w = vec4<i32>(vec2<i32>(at), vec2<i32>(at) + size - 1);
    let c = field_bilinear(w, at + (uv - window.xy) * k);
    let m = max(min(c.r, c.g), min(max(c.r, c.g), c.b));
    let d = (m - 0.5) * 2.0 * field_table.head.z / footprint;
    let a = clamp(d + 0.5, 0.0, 1.0);
    let tw = window_at(0, window, 1.0);
    let straight = straight_bilinear(tw, uv);
    let filtered = s.rgb / max(s.a, 1e-4);
    if lat.x < 0.0 {
        let col = mix(straight, filtered, clamp(s.a * 4.0, 0.0, 1.0));
        return vec4<f32>(col * a, a);
    }
    let lw = vec4<i32>(vec2<i32>(lat), vec2<i32>(lat) + size - 1);
    let lay = field_bilinear(lw, lat + (uv - window.xy) * k).rg;
    let have = s.a > 1e-4;
    let ci = side_colour(tw, uv, true, filtered, have, straight);
    let co = side_colour(tw, uv, false, filtered, have, ci);
    let pin = lay.x * a;
    let pout = lay.y * (1.0 - a);
    return vec4<f32>(ci * pin + co * pout, pin + pout);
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

// Sharp bilinear: nearest inside a texel, a one-pixel bilinear blend at its edges (the
// texel's flat middle widened to `scale - 1` pixels).
fn sharp_bilinear(w: vec4<i32>, uv: vec2<f32>, scale: f32) -> vec4<f32> {
    let c = uv - 0.5;
    let b = floor(c);
    let region = 0.5 - 0.5 / max(scale, 1.0);
    let g = clamp((c - b - region) / max(1.0 - 2.0 * region, 1e-4), vec2<f32>(0.0), vec2<f32>(1.0));
    return bilinear(0, w, b + g + 0.5);
}

// Perceptual luma of a premultiplied linear texel over mid grey (so edges of alpha count
// as well as edges of colour); sqrt stands in for the display encoding.
fn edge_luma(c: vec4<f32>) -> f32 {
    let g = c.rgb + 0.214 * (1.0 - c.a);
    return dot(sqrt(max(g, vec3<f32>(0.0))), vec3<f32>(0.299, 0.587, 0.114));
}

// One cross of the edge analysis (FSR 1 EASU's direction and length), weighted `w`:
// a up, b left, c centre, d right, e down.
fn edge_cross(w: f32, a: f32, b: f32, c: f32, d: f32, e: f32) -> vec3<f32> {
    let dir_x = d - b;
    let len_x = clamp(abs(dir_x) / max(max(abs(d - c), abs(c - b)), 1e-5), 0.0, 1.0);
    let dir_y = e - a;
    let len_y = clamp(abs(dir_y) / max(max(abs(e - c), abs(c - a)), 1e-5), 0.0, 1.0);
    return vec3<f32>(dir_x * w, dir_y * w, (len_x * len_x + len_y * len_y) * w);
}

// Edge-directed magnification after AMD FidelityFX FSR 1 EASU (MIT; credits in
// documentation/rendering/ui-scaling.md): 12 taps round the 2x2 footprint, the local edge's
// direction and strength from four bilinear-weighted crosses, an anisotropic
// Lanczos-2-like kernel stretched along the edge, the result clamped to the 2x2 texels'
// range (no ringing). Mirrored by examples/ui_scaling.rs in opensh-ui (CPU).
fn edge_directed(w: vec4<i32>, uv: vec2<f32>) -> vec4<f32> {
    let pp = uv - 0.5;
    let fp = floor(pp);
    let t = pp - fp;
    let x = i32(fp.x);
    let y = i32(fp.y);
    // Taps (named variables, no arrays: dynamically indexed local arrays spill to slow
    // memory on some GPUs):
    //      b c
    //    e f g h
    //    i j k l
    //      n o
    let b = texel(0, w, x, y - 1);
    let c = texel(0, w, x + 1, y - 1);
    let e = texel(0, w, x - 1, y);
    let f = texel(0, w, x, y);
    let g = texel(0, w, x + 1, y);
    let h = texel(0, w, x + 2, y);
    let i = texel(0, w, x - 1, y + 1);
    let j = texel(0, w, x, y + 1);
    let k = texel(0, w, x + 1, y + 1);
    let l = texel(0, w, x + 2, y + 1);
    let n = texel(0, w, x, y + 2);
    let o = texel(0, w, x + 1, y + 2);
    let lb = edge_luma(b);
    let lc = edge_luma(c);
    let le = edge_luma(e);
    let lf = edge_luma(f);
    let lg = edge_luma(g);
    let lh = edge_luma(h);
    let li = edge_luma(i);
    let lj = edge_luma(j);
    let lk = edge_luma(k);
    let ll = edge_luma(l);
    let ln = edge_luma(n);
    let lo = edge_luma(o);
    var acc = edge_cross((1.0 - t.x) * (1.0 - t.y), lb, le, lf, lg, lj);
    acc += edge_cross(t.x * (1.0 - t.y), lc, lf, lg, lh, lk);
    acc += edge_cross((1.0 - t.x) * t.y, lf, li, lj, lk, ln);
    acc += edge_cross(t.x * t.y, lg, lj, lk, ll, lo);
    var dir = acc.xy;
    let d2 = dot(dir, dir);
    if d2 < 1.0 / 32768.0 {
        dir = vec2<f32>(1.0, 0.0);
    } else {
        dir *= inverseSqrt(d2);
    }
    let len = (acc.z * 0.5) * (acc.z * 0.5);
    let stretch = dot(dir, dir) / max(abs(dir.x), abs(dir.y));
    let len2 = vec2<f32>(1.0 + (stretch - 1.0) * len, 1.0 - 0.5 * len);
    let lob = 0.5 + ((1.0 / 4.0 - 0.04) - 0.5) * len;
    let k2 = EdgeKernel(dir, len2, lob, 1.0 / lob);
    var sum = vec4<f32>(0.0);
    var ws = 0.0;
    var wt: f32;
    wt = edge_weight(vec2<f32>(0.0, -1.0) - t, k2);
    sum += b * wt;
    ws += wt;
    wt = edge_weight(vec2<f32>(1.0, -1.0) - t, k2);
    sum += c * wt;
    ws += wt;
    wt = edge_weight(vec2<f32>(-1.0, 0.0) - t, k2);
    sum += e * wt;
    ws += wt;
    wt = edge_weight(vec2<f32>(0.0, 0.0) - t, k2);
    sum += f * wt;
    ws += wt;
    wt = edge_weight(vec2<f32>(1.0, 0.0) - t, k2);
    sum += g * wt;
    ws += wt;
    wt = edge_weight(vec2<f32>(2.0, 0.0) - t, k2);
    sum += h * wt;
    ws += wt;
    wt = edge_weight(vec2<f32>(-1.0, 1.0) - t, k2);
    sum += i * wt;
    ws += wt;
    wt = edge_weight(vec2<f32>(0.0, 1.0) - t, k2);
    sum += j * wt;
    ws += wt;
    wt = edge_weight(vec2<f32>(1.0, 1.0) - t, k2);
    sum += k * wt;
    ws += wt;
    wt = edge_weight(vec2<f32>(2.0, 1.0) - t, k2);
    sum += l * wt;
    ws += wt;
    wt = edge_weight(vec2<f32>(0.0, 2.0) - t, k2);
    sum += n * wt;
    ws += wt;
    wt = edge_weight(vec2<f32>(1.0, 2.0) - t, k2);
    sum += o * wt;
    ws += wt;
    let lo4 = min(min(f, g), min(j, k));
    let hi4 = max(max(f, g), max(j, k));
    return clamp(sum / ws, lo4, hi4);
}

// The edge kernel's frame: direction, stretch along and across it, lobe and clip.
struct EdgeKernel {
    dir: vec2<f32>,
    len2: vec2<f32>,
    lob: f32,
    clp: f32,
};

// Weight of a tap at `off` (texels from the sample point) under the edge kernel.
fn edge_weight(off: vec2<f32>, k: EdgeKernel) -> f32 {
    let v = vec2<f32>(dot(off, k.dir), dot(off, vec2<f32>(-k.dir.y, k.dir.x))) * k.len2;
    let dd = min(dot(v, v), k.clp);
    var wb = 2.0 / 5.0 * dd - 1.0;
    var wa = k.lob * dd - 1.0;
    wb *= wb;
    wa *= wa;
    wb = 25.0 / 16.0 * wb - (25.0 / 16.0 - 1.0);
    return wb * wa;
}



// Crisp text: the sampled coverage re-cut at one half with a ramp one screen pixel wide
// (anti-aliased glyph coverage changes by about 1 per texel, so (a - 1/2) times the
// magnification is about the distance to the outline in pixels: an implicit distance
// field); colour kept. Minified text is left as sampled.
fn crisp_coverage(s: vec4<f32>, scale: f32) -> vec4<f32> {
    let k = max(scale, 1.0);
    let a = clamp((s.a - 0.5) * k + 0.5, 0.0, 1.0);
    if s.a <= 1e-4 {
        return vec4<f32>(0.0);
    }
    return s * (a / s.a);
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
    let mode = v.mode & 15u;
    if mode == 1u {
        return v.color * cov;
    }
    // The pixel centre in the quad's own (unturned) frame.
    var p = vec2<f32>(fx, fy) + 0.5;
    if mode == 2u {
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
    let mag = u32(screen.size.z + 0.5);
    if footprint <= 1.0 && mag == 1u {
        s = edge_directed(window_at(0, window, 1.0), uv);
    } else if footprint <= 1.0 && mag == 2u {
        s = sharp_bilinear(window_at(0, window, 1.0), uv, 1.0 / footprint);
    } else if footprint <= 1.0 {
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
    if (v.mode & 16u) != 0u && screen.size.w > 0.5 && footprint < 0.999 {
        s = shaped(s, window, uv, footprint, v.field_at, v.layers_at);
    } else if mode == 3u && screen.size.w > 0.5 {
        s = crisp_coverage(s, 1.0 / footprint);
    }
    let t = v.color;
    // Filtered in linear light, blended in gamma space.
    let g = select(vec3<f32>(0.0), linear_to_srgb_clamped(s.rgb / max(s.a, 1e-6)) * s.a, s.a > 0.0);
    return vec4<f32>(g * t.rgb * t.a, s.a * t.a) * cov;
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
