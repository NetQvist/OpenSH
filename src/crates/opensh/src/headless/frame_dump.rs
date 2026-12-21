//! `--frame-dump`: the buffers behind a still as pictures, and the frame in numbers
//! (`documentation/rendering/frame-capture.md`): what a picture alone cannot show (a NaN
//! under the interface, an empty shadow map, a pass that draws nothing).

use std::path::Path;

use anyhow::{Context, Result};
use glam::{Vec2, Vec3};
use opensh_core::color::{linear_to_srgb, luminance};
use opensh_render::capture::view_distance;
use opensh_render::{
    BufferKind, BufferStats, Camera, CapturedBuffer, GPU_PASSES, GpuTimes, Renderer, RgbaImage,
};
use serde_json::{Map, Value, json};

use super::{Still, save_image};

/// Frames drawn to time the passes; the fastest counts (another program may share the GPU).
const TIMED_FRAMES: u32 = 12;
/// Radiance range of the false-colour pictures (log2): the same in every dump, so two
/// dumps compare by eye.
const EV_RANGE: (f32, f32) = (-14.0, 6.0);
/// Distance range of the depth picture (m), on a log scale.
const DEPTH_RANGE: (f32, f32) = (0.5, 40_000.0);
/// A NaN, an infinity and a wrongly negative value in the pictures.
const FAULT_COLORS: [[u8; 3]; 3] = [[255, 0, 255], [0, 255, 255], [255, 0, 0]];
/// Motion (pixels) that takes a channel of the motion picture from grey to full.
const MOTION_FULL_PX: f32 = 32.0;
/// Radiance at which the scene's half floats end.
const HALF_MAX: f32 = 65504.0;

/// Writes the buffers behind the frame just drawn, the picture without debug overlays and
/// `frame.json` into `dir`; returns what is wrong with the frame, a line each. Draws the
/// frame [`TIMED_FRAMES`] times more for the passes' GPU times.
pub(super) fn write(
    renderer: &mut Renderer,
    still: &Still,
    picture: &RgbaImage,
    dir: &Path,
) -> Result<Vec<String>> {
    let capture = renderer.capture_frame()?;
    let stats = renderer.last_frame_stats();
    let exposure = renderer.read_exposure()?;
    let ev = exposure.map_or(0.0, |e| e.exposure_ev);
    save_image(&dir.join("picture.png"), picture)?;
    let mut faults = Vec::new();
    let mut buffers = Vec::new();
    for b in &capture.buffers {
        let s = BufferStats::of(b);
        faults.extend(faults_of(b, &s));
        buffers.push(buffer_json(b, &s));
        for (suffix, image) in pictures(b, &still.camera, ev) {
            save_image(&dir.join(format!("{}{suffix}.png", b.name)), &image)?;
        }
    }
    let times = time_passes(renderer, still, picture)?;
    let errors = renderer.gpu_errors();
    let c = &still.camera;
    let light = &still.lighting;
    let frame = json!({
        "adapter": renderer.adapter_summary().to_string(),
        "gpu_errors": errors,
        "faults": faults,
        "picture": picture_json(picture),
        "camera": {
            "position": c.position.to_array(),
            "forward": (c.rotation * Vec3::NEG_Z).to_array(),
            "fov_y_deg": c.fov_y.to_degrees(),
            "near": c.near,
            "far": c.far,
        },
        "light": {
            "to_sun": light.direction_to_sun.to_array(),
            "sun": light.sun_color.to_array(),
            "exposure": light.exposure,
        },
        "exposure": exposure.map(|e| json!({
            "ev": e.exposure_ev, "metered_log2": e.metered_log2, "target_ev": e.target_ev,
        })),
        "settings": {
            "msaa": renderer.msaa_samples(),
            "graphics": format!("{:?}", renderer.graphics()),
            "shadows": format!("{:?}", renderer.shadow_settings()),
            "bloom": format!("{:?}", renderer.bloom_settings()),
            "weather": format!("{:?}", renderer.weather_settings()),
            "effects": format!("{:?}", renderer.effects_settings()),
        },
        "drawn": {
            "draw_calls": stats.draw_calls,
            "instances": stats.instances,
            "culled_instances": stats.culled_instances,
            "triangles": stats.triangles,
            "ocean_triangles": stats.ocean_triangles,
            "terrain_tiles": stats.terrain_tiles,
            "terrain_triangles": stats.terrain_triangles,
            "shadow_cascades": stats.shadow_cascades,
            "shadow_draw_calls": stats.shadow_draw_calls,
            "shadow_instances": stats.shadow_instances,
            "reflection_draw_calls": stats.reflection_draw_calls,
            "effect_particles": stats.effect_particles,
            "precipitation_particles": stats.precipitation_particles,
            "wakes": stats.wakes,
            "ui_draw_calls": stats.ui_draw_calls,
        },
        "gpu_ms": times.map(times_json),
        "buffers": buffers,
    });
    let path = dir.join("frame.json");
    std::fs::write(&path, format!("{frame:#}\n"))
        .with_context(|| format!("writing {}", path.display()))?;
    println!(
        "wrote {} ({} buffers)",
        dir.display(),
        capture.buffers.len()
    );
    Ok(faults)
}

/// The fastest of some more frames, per pass; `None` without timestamp queries.
fn time_passes(
    renderer: &mut Renderer,
    still: &Still,
    picture: &RgbaImage,
) -> Result<Option<GpuTimes>> {
    if !renderer.set_gpu_timing(true) {
        return Ok(None);
    }
    let mut best: Option<GpuTimes> = None;
    for _ in 0..TIMED_FRAMES {
        let desc = still.desc(still.instances.len());
        renderer.render_image(&desc, picture.width, picture.height)?;
        if let Some(t) = renderer.gpu_times()
            && best.is_none_or(|b| t.total < b.total)
        {
            best = Some(t);
        }
    }
    renderer.set_gpu_timing(false);
    Ok(best)
}

fn times_json(t: GpuTimes) -> Value {
    let mut m = Map::new();
    for (name, ms) in GPU_PASSES.iter().zip(t.passes) {
        m.insert((*name).into(), json!(ms));
    }
    m.insert("total".into(), json!(t.total));
    Value::Object(m)
}

/// What no correct frame has in `b`.
fn faults_of(b: &CapturedBuffer, s: &BufferStats) -> Vec<String> {
    let at = s.first_bad.unwrap_or_default();
    let mut out = Vec::new();
    for (n, what) in [
        (s.nan, "NaN"),
        (s.infinite, "infinite"),
        (s.negative, "negative"),
    ] {
        if n > 0 {
            out.push(format!(
                "{}: {n} {what} texels (the first fault at {},{})",
                b.name, at.0, at.1
            ));
        }
    }
    if b.kind == BufferKind::Radiance && s.channels.iter().any(|c| c.max >= HALF_MAX) {
        out.push(format!("{}: radiance at the half float's end", b.name));
    }
    out
}

fn buffer_json(b: &CapturedBuffer, s: &BufferStats) -> Value {
    let mut channels = Map::new();
    for (name, c) in b.kind.channels().iter().zip(&s.channels) {
        channels.insert(
            (*name).into(),
            json!({
                "min": c.min, "p1": c.p1, "p50": c.p50, "mean": c.mean, "p99": c.p99,
                "max": c.max,
            }),
        );
    }
    json!({
        "name": b.name, "kind": format!("{:?}", b.kind), "size": [b.width, b.height],
        "channels": channels, "nan": s.nan, "infinite": s.infinite, "negative": s.negative,
        "first_bad": s.first_bad.map(|(x, y)| [x, y]),
    })
}

/// The picture's levels: mean luma (0..255) and the shares at the ends of the range.
fn picture_json(p: &RgbaImage) -> Value {
    let n = (p.pixels.len() / 4).max(1) as f64;
    let share = |f: &dyn Fn(&[u8]) -> bool| {
        p.pixels.chunks_exact(4).filter(|t| f(&t[..3])).count() as f64 / n
    };
    let luma: f64 = p
        .pixels
        .chunks_exact(4)
        .map(|t| f64::from(t[0]) * 0.2126 + f64::from(t[1]) * 0.7152 + f64::from(t[2]) * 0.0722)
        .sum();
    json!({
        "size": [p.width, p.height],
        "mean_luma": luma / n,
        "black_share": share(&|t| t.iter().all(|&v| v <= 2)),
        "white_share": share(&|t| t.iter().all(|&v| v >= 253)),
    })
}

/// The pictures of a buffer, with what each adds to its file name.
fn pictures(b: &CapturedBuffer, camera: &Camera, ev: f32) -> Vec<(&'static str, RgbaImage)> {
    match b.kind {
        BufferKind::Radiance => vec![
            ("", image(b, |t| exposed(t, ev))),
            ("-ev", image(b, false_color)),
        ],
        BufferKind::ViewDepth => vec![
            ("", image(b, |t| depth_color(camera, t[0]))),
            ("-normals", normals(b, camera)),
        ],
        BufferKind::SunDepth => {
            // From the nearest caster (white) to the farthest (dark); nothing: black.
            let cast = |v: f32| v < 1.0;
            let (lo, hi) = b
                .texels
                .iter()
                .map(|t| t[0])
                .filter(|&v| cast(v))
                .fold((1.0f32, 0.0f32), |(lo, hi), v| (lo.min(v), hi.max(v)));
            let span = (hi - lo).max(1e-6);
            vec![(
                "",
                image(b, |t| {
                    if cast(t[0]) {
                        [(255.0 - 191.0 * (t[0] - lo) / span) as u8; 3]
                    } else {
                        [0; 3]
                    }
                }),
            )]
        }
        BufferKind::Motion => {
            let px = Vec2::new(b.width as f32, b.height as f32) / (2.0 * MOTION_FULL_PX);
            let c = |v: f32| ((0.5 + v).clamp(0.0, 1.0) * 255.0).round() as u8;
            vec![(
                "",
                image(b, |t| {
                    [c(t[0] * px.x), c(t[1] * px.y), (t[3] * 255.0) as u8]
                }),
            )]
        }
        BufferKind::Mask => vec![(
            "",
            image(b, |t| [(t[0] * 255.0) as u8, (t[1] * 255.0) as u8, 0]),
        )],
    }
}

fn image(b: &CapturedBuffer, color: impl Fn(&[f32; 4]) -> [u8; 3]) -> RgbaImage {
    RgbaImage {
        width: b.width,
        height: b.height,
        pixels: b
            .texels
            .iter()
            .flat_map(|t| {
                let [r, g, b] = color(t);
                [r, g, b, 255]
            })
            .collect(),
    }
}

/// The fault colour of a radiance texel, if it is one.
fn fault_color(t: &[f32; 4]) -> Option<[u8; 3]> {
    let rgb = &t[..3];
    if rgb.iter().any(|v| v.is_nan()) {
        Some(FAULT_COLORS[0])
    } else if rgb.iter().any(|v| v.is_infinite()) {
        Some(FAULT_COLORS[1])
    } else {
        rgb.iter().any(|&v| v < 0.0).then_some(FAULT_COLORS[2])
    }
}

/// Radiance at exposure `ev`, clipped (no tone curve, bloom or grading).
fn exposed(t: &[f32; 4], ev: f32) -> [u8; 3] {
    let gain = ev.exp2();
    fault_color(t).unwrap_or_else(|| {
        [t[0], t[1], t[2]]
            .map(|v| (linear_to_srgb((v * gain).clamp(0.0, 1.0)) * 255.0).round() as u8)
    })
}

/// The luminance's log2 over [`EV_RANGE`] in false colour (dark blue low, red high).
fn false_color(t: &[f32; 4]) -> [u8; 3] {
    fault_color(t).unwrap_or_else(|| {
        let l = luminance(Vec3::new(t[0], t[1], t[2]));
        if l <= 0.0 {
            return [0; 3];
        }
        turbo((l.log2() - EV_RANGE.0) / (EV_RANGE.1 - EV_RANGE.0))
    })
}

/// The distance over [`DEPTH_RANGE`] in false colour (red near, blue far); the sky black.
fn depth_color(camera: &Camera, depth: f32) -> [u8; 3] {
    let Some(d) = view_distance(camera, depth) else {
        return [0; 3];
    };
    turbo(1.0 - (d / DEPTH_RANGE.0).ln() / (DEPTH_RANGE.1 / DEPTH_RANGE.0).ln())
}

/// The surfaces' normals in the world from the depth buffer (x, y, z as red, green, blue,
/// 128 = 0: level water is green); the sky black.
fn normals(b: &CapturedBuffer, camera: &Camera) -> RgbaImage {
    let (w, h) = (b.width as usize, b.height as usize);
    let half = (camera.fov_y * 0.5).tan();
    let aspect = b.width as f32 / b.height.max(1) as f32;
    let point = |x: usize, y: usize| {
        let d = view_distance(camera, b.texels[y * w + x][0])?;
        let nx = (x as f32 + 0.5) / w as f32 * 2.0 - 1.0;
        let ny = 1.0 - (y as f32 + 0.5) / h as f32 * 2.0;
        Some(Vec3::new(nx * half * aspect * d, ny * half * d, -d))
    };
    // The nearer neighbour on each axis, so an edge does not smear over two surfaces.
    let slope = |p: Vec3, before: Option<Vec3>, after: Option<Vec3>| match (before, after) {
        (Some(a), Some(c)) if (p.z - a.z).abs() < (c.z - p.z).abs() => Some(p - a),
        (_, Some(c)) => Some(c - p),
        (Some(a), None) => Some(p - a),
        (None, None) => None,
    };
    let mut pixels = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        for x in 0..w {
            let n = point(x, y).and_then(|p| {
                let right = slope(
                    p,
                    x.checked_sub(1).and_then(|x| point(x, y)),
                    (x + 1 < w).then(|| point(x + 1, y)).flatten(),
                )?;
                let down = slope(
                    p,
                    y.checked_sub(1).and_then(|y| point(x, y)),
                    (y + 1 < h).then(|| point(x, y + 1)).flatten(),
                )?;
                Some(camera.rotation * down.cross(right).normalize_or_zero())
            });
            let [r, g, b] = n.map_or([0; 3], |n| {
                n.to_array()
                    .map(|v| ((v * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8)
            });
            pixels.extend_from_slice(&[r, g, b, 255]);
        }
    }
    RgbaImage {
        width: b.width,
        height: b.height,
        pixels,
    }
}

/// A rainbow of rising lightness then falling, `x` 0 (dark blue) to 1 (dark red):
/// piecewise linear between our own stops.
fn turbo(x: f32) -> [u8; 3] {
    const STOPS: [[f32; 3]; 7] = [
        [35.0, 20.0, 70.0],
        [50.0, 90.0, 220.0],
        [30.0, 190.0, 220.0],
        [80.0, 230.0, 110.0],
        [225.0, 215.0, 50.0],
        [245.0, 115.0, 30.0],
        [135.0, 10.0, 10.0],
    ];
    let at = x.clamp(0.0, 1.0) * (STOPS.len() - 1) as f32;
    let i = (at as usize).min(STOPS.len() - 2);
    let f = at - i as f32;
    std::array::from_fn(|c| (STOPS[i][c] + (STOPS[i + 1][c] - STOPS[i][c]) * f).round() as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn buffer(kind: BufferKind, (width, height): (u32, u32), v: f32) -> CapturedBuffer {
        CapturedBuffer {
            name: "b".into(),
            kind,
            width,
            height,
            texels: vec![[v; 4]; (width * height) as usize],
        }
    }

    #[test]
    fn faults_are_named_and_painted() {
        let mut b = buffer(BufferKind::Radiance, (2, 1), 0.5);
        assert!(faults_of(&b, &BufferStats::of(&b)).is_empty());
        b.texels[1][0] = f32::NAN;
        let f = faults_of(&b, &BufferStats::of(&b));
        assert_eq!(f, ["b: 1 NaN texels (the first fault at 1,0)"]);
        assert_eq!(false_color(&b.texels[1]), FAULT_COLORS[0]);
        assert_eq!(exposed(&b.texels[1], 0.0), FAULT_COLORS[0]);
        b.texels[1][0] = HALF_MAX;
        assert_eq!(faults_of(&b, &BufferStats::of(&b)).len(), 1);
    }

    #[test]
    fn a_level_plane_has_the_normal_up() {
        // Looking down at 45 degrees on the plane y = 0 from 10 m.
        let cam = Camera::look_at(
            Vec3::new(0.0, 10.0, 0.0),
            Vec3::new(0.0, 0.0, -10.0),
            0.8,
            0.5,
            1000.0,
        );
        let size = (16, 16);
        let mut b = buffer(BufferKind::ViewDepth, size, 0.0);
        let vp = cam.view_projection(1.0);
        for y in 0..size.1 {
            for x in 0..size.0 {
                let ndc = |i: u32| (i as f32 + 0.5) / 8.0 - 1.0;
                let ray = cam.ray(ndc(x), -ndc(y), 1.0);
                let hit = cam.position + ray * (-cam.position.y / ray.y);
                let clip = vp * hit.extend(1.0);
                b.texels[(y * size.0 + x) as usize][0] = clip.z / clip.w;
            }
        }
        let n = normals(&b, &cam);
        for p in n.pixels.chunks_exact(4) {
            assert!(
                p[1] > 250 && p[0].abs_diff(128) < 6 && p[2].abs_diff(128) < 6,
                "{p:?}"
            );
        }
        // Nothing drawn: black.
        let sky = normals(&buffer(BufferKind::ViewDepth, (2, 2), 0.0), &cam);
        assert_eq!(&sky.pixels[..3], &[0; 3]);
    }
}
