//! The volumetric clouds on the GPU (`documentation/rendering/clouds.md`): a full overcast or
//! storm deck has no holes and the weather changes without a step; the Beer shadow map holds
//! the transmittance the view's march sees; a cut leaves no ghost and a turning camera little;
//! the clouds reach the sea's reflection and the secondary view; in the data's clouds fog the
//! volume is as opaque as the flat layer. Skip without a GPU adapter.

use crate::common::renderer_manual as renderer;
use glam::{DVec2, Vec3};
use opensh_render::camera::{Camera, DEFAULT_FOV_Y};
use opensh_render::scene::{ColorSpace, TextureData};
use opensh_render::sky::sun_direction;
use opensh_render::weather::{CloudKind, CloudQuality, WeatherSettings};
use opensh_render::{
    CloudMaps, Lighting, OceanCascade, OceanFrame, Renderer, RgbaImage, SceneDesc, SecondaryView,
    SkyDesc, SkyImages, SkyLook, Weather, WeatherPreset,
};

const W: u32 = 320;
const H: u32 = 180;

fn clouds(r: &mut Renderer, q: CloudQuality) {
    r.set_weather_settings(WeatherSettings {
        clouds: q,
        ..WeatherSettings::default()
    });
}

/// The eye 10 m over the sea looking `pitch`° up towards bearing `yaw`° (0 north).
fn eye(yaw: f32, pitch: f32) -> Camera {
    let (y, p) = (yaw.to_radians(), pitch.to_radians());
    let dir = Vec3::new(y.sin() * p.cos(), p.sin(), -y.cos() * p.cos());
    Camera::look_at(
        Vec3::new(0.0, 10.0, 0.0),
        Vec3::new(0.0, 10.0, 0.0) + dir * 1000.0,
        DEFAULT_FOV_Y,
        0.5,
        100_000.0,
    )
}

/// One frame of an empty scene under the sun (bearing 160°, `sun`° up) from `cam`.
fn shot(r: &mut Renderer, cam: Camera, sun: f32) -> RgbaImage {
    shot_sized(r, cam, sun, (W, H))
}

/// [`shot`] at another frame size.
fn shot_sized(r: &mut Renderer, cam: Camera, sun: f32, (w, h): (u32, u32)) -> RgbaImage {
    let scene = r
        .upload_scene(&SceneDesc {
            lighting: Lighting::daylight(sun_direction(160.0, sun), SkyDesc::default()),
            ..Default::default()
        })
        .unwrap();
    let mut f = scene.frame(cam);
    f.lighting.exposure = 2.0;
    let img = r.render_image(&f, w, h).unwrap();
    r.release_scene(scene);
    img
}

fn maps(r: &Renderer) -> CloudMaps {
    r.read_cloud_maps()
        .unwrap()
        .expect("volumetric clouds drawn")
}

/// The main picture's mean opacity and mean luminance.
fn picture_means(m: &CloudMaps) -> (f32, f32) {
    let n = m.picture.len() as f32;
    let opacity = m.picture.iter().map(|p| 1.0 - p[3]).sum::<f32>() / n;
    let light = m
        .picture
        .iter()
        .map(|p| 0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2])
        .sum::<f32>()
        / n;
    (opacity, light)
}

/// The weather of a continuous deck value (0 broken at half cover, 1 overcast, 2 storm).
fn deck(d: f32) -> Weather {
    let (kind, mix) = Weather::deck_of(d);
    let base = |k: CloudKind| k.base_m();
    Weather {
        cloud_cover: (0.5 + 0.5 * d).min(1.0),
        cloud_kind: kind,
        cloud_mix: mix,
        cloud_base_m: base(kind) + (base(kind.heavier()) - base(kind)) * mix,
        ..Weather::preset(WeatherPreset::Partly)
    }
}

#[test]
fn gpu_clouds_overcast_and_storm_have_no_holes() {
    // Looking 50° up (every pixel well over the horizon): a full overcast and a storm deck
    // hide the whole sky, under the deck's map as under an opaque data layer; broken cloud
    // leaves gaps.
    let Some(mut r) = renderer() else { return };
    clouds(&mut r, CloudQuality::Volumetric);
    let up = eye(20.0, 50.0);
    for (name, w) in [("overcast", deck(1.0)), ("storm", deck(2.0))] {
        r.set_weather(Some(&w));
        shot(&mut r, up, 40.0);
        let m = maps(&r);
        let most = m.picture.iter().map(|p| p[3]).fold(0.0f32, f32::max);
        let (opacity, _) = picture_means(&m);
        eprintln!("{name}: mean opacity {opacity:.3}, clearest pixel {most:.3}");
        assert!(most < 0.08, "{name}: a hole of transmittance {most}");
    }
    r.set_weather(Some(&deck(0.0)));
    shot(&mut r, up, 40.0);
    let m = maps(&r);
    let most = m.picture.iter().map(|p| p[3]).fold(0.0f32, f32::max);
    let (opacity, _) = picture_means(&m);
    eprintln!("broken: mean opacity {opacity:.3}");
    assert!(most > 0.9 && opacity > 0.1, "broken: {most} {opacity}");
}

#[test]
fn gpu_clouds_weather_changes_without_a_step() {
    // From broken through overcast to storm in sixteenths of a deck: the picture's cover and
    // light move a little each step, also where the deck's kind changes (1 and 2).
    let Some(mut r) = renderer() else { return };
    clouds(&mut r, CloudQuality::Volumetric);
    let up = eye(20.0, 35.0);
    let mut last: Option<(f32, f32)> = None;
    let mut worst = (0.0f32, 0.0f32);
    for i in 0..=32 {
        let d = i as f32 / 16.0;
        r.set_weather(Some(&deck(d)));
        shot(&mut r, up, 40.0);
        let (opacity, light) = picture_means(&maps(&r));
        if let Some((o, l)) = last {
            let (step_o, step_l) = ((opacity - o).abs(), (light - l).abs() / l.max(light));
            worst = (worst.0.max(step_o), worst.1.max(step_l));
            assert!(
                step_o < 0.15 && step_l < 0.3,
                "deck {d}: opacity {o:.3} -> {opacity:.3}, light {l:.4} -> {light:.4}"
            );
        }
        last = Some((opacity, light));
    }
    eprintln!(
        "largest step of a sixteenth deck: opacity {:.3}, light {:.1} %",
        worst.0,
        worst.1 * 100.0
    );
}

#[test]
fn gpu_clouds_shadow_map_matches_the_march() {
    // The sun overhead, the eye looking straight up through a narrow lens: a view ray and
    // the sun's ray through the same column cross the same cloud, so the shadow a surface
    // under it gets (the map: the transmittance to the power of the shadowing share, 0.6)
    // follows the transmittance the view's march finds.
    let Some(mut r) = renderer() else { return };
    clouds(&mut r, CloudQuality::Volumetric);
    let w = Weather::preset(WeatherPreset::Partly);
    r.set_weather(Some(&w));
    let cam = Camera::look_at(
        Vec3::new(0.0, 10.0, 0.0),
        Vec3::new(0.0, 5000.0, -1.0),
        20.0f32.to_radians(),
        0.5,
        100_000.0,
    );
    let scene = r
        .upload_scene(&SceneDesc {
            lighting: Lighting::daylight(Vec3::Y, SkyDesc::default()),
            ..Default::default()
        })
        .unwrap();
    r.render_image(&scene.frame(cam), 256, 256).unwrap();
    r.release_scene(scene);
    let m = maps(&r);
    assert_eq!(m.shadow.len(), (m.shadow_size * m.shadow_size) as usize);
    let (pw, ph) = m.picture_size;
    let half = (cam.fov_y * 0.5).tan();
    let mid = w.cloud_base_m + 0.5 * w.cloud_kind.thickness_m();
    let (mut sum, mut bias, mut n, mut lit, mut dark) = (0.0f32, 0.0f32, 0, 0, 0);
    for j in (2..ph - 2).step_by(6) {
        for i in (2..pw - 2).step_by(6) {
            let ndc = glam::Vec2::new(
                (i as f32 + 0.5) / pw as f32 * 2.0 - 1.0,
                1.0 - (j as f32 + 0.5) / ph as f32 * 2.0,
            );
            let dir = (cam.rotation * Vec3::new(ndc.x * half, ndc.y * half, -1.0)).normalize();
            // Where the view ray is in the middle of the layer; the sun's ray there is the
            // vertical through it.
            let at = dir * ((mid - 10.0) / dir.y);
            let uv = glam::Vec2::new(at.x, at.z) / m.shadow_extent_m + 0.5;
            let texel = (uv * m.shadow_size as f32).as_uvec2();
            let shadow = m.shadow[(texel.y * m.shadow_size + texel.x) as usize][0];
            let seen = m.picture[(j * pw + i) as usize][3]
                .clamp(0.0, 1.0)
                .powf(0.6);
            sum += (shadow - seen).abs();
            bias += shadow - seen;
            n += 1;
            lit += u32::from(shadow > 0.7);
            dark += u32::from(shadow < 0.3);
        }
    }
    let mean = sum / n as f32;
    eprintln!(
        "shadow map against the march: mean difference {mean:.3} (signed {:.3}) over {n} rays ({lit} lit, {dark} shadowed)",
        bias / n as f32
    );
    assert!(lit > 0 && dark > 0, "{lit} lit, {dark} shadowed of {n}");
    assert!(mean < 0.12, "mean difference {mean}");
    // The shafts' light keeps the mean: about 1 over the map, under and over it in places.
    let g: Vec<f32> = m.shadow.iter().map(|s| s[1]).collect();
    let mean_g = g.iter().sum::<f32>() / g.len() as f32;
    let (lo, hi) = g
        .iter()
        .fold((f32::MAX, 0.0f32), |(lo, hi), &v| (lo.min(v), hi.max(v)));
    eprintln!("shaft light: mean {mean_g:.3}, {lo:.2} … {hi:.2}");
    assert!((mean_g - 1.0).abs() < 0.25 && lo < 0.5 && hi > 1.1);
}

#[test]
fn gpu_clouds_a_cut_leaves_no_ghost() {
    // Frames looking up into an overcast build a history; the next frame looks down at the
    // sea (a cut: more than the cut rule's turn), where no ray meets the layer: its picture
    // is clear at once, nothing of the old view blended in.
    let Some(mut r) = renderer() else { return };
    clouds(&mut r, CloudQuality::Volumetric);
    r.set_weather(Some(&deck(1.0)));
    for i in 0..6 {
        shot(&mut r, eye(20.0 + 0.2 * i as f32, 50.0), 40.0);
    }
    let covered = picture_means(&maps(&r)).0;
    assert!(covered > 0.9, "overcast picture {covered}");
    shot(&mut r, eye(21.0, -60.0), 40.0);
    let m = maps(&r);
    let least = m.picture.iter().map(|p| p[3]).fold(1.0f32, f32::min);
    assert!(
        least > 0.999,
        "a ghost of the old view: transmittance {least}"
    );
}

/// A frame wide enough for the block march (its picture 512 pixels wide).
const BIG: (u32, u32) = (1024, 576);

/// The picture after `frames` frames turning `step`° a frame through broken cloud, against
/// a fresh march of the last view: the mean and the largest difference of the transmittance.
fn turned(r: &mut Renderer, step: f32, frames: u32) -> (f32, f32) {
    r.set_weather(Some(&Weather::preset(WeatherPreset::Partly)));
    clouds(r, CloudQuality::Flat);
    shot_sized(r, eye(0.0, 25.0), 30.0, BIG);
    clouds(r, CloudQuality::Volumetric);
    let mut yaw = 0.0;
    for _ in 0..frames {
        yaw += step;
        shot_sized(r, eye(yaw, 25.0), 30.0, BIG);
    }
    let built = maps(r);
    // The same view marched afresh (the flat frame between drops the history).
    clouds(r, CloudQuality::Flat);
    shot_sized(r, eye(yaw, 25.0), 30.0, BIG);
    clouds(r, CloudQuality::Volumetric);
    shot_sized(r, eye(yaw, 25.0), 30.0, BIG);
    let fresh = maps(r);
    let diffs = built
        .picture
        .iter()
        .zip(&fresh.picture)
        .map(|(a, b)| (a[3] - b[3]).abs());
    let n = built.picture.len() as f32;
    (diffs.clone().sum::<f32>() / n, diffs.fold(0.0f32, f32::max))
}

#[test]
fn gpu_clouds_turning_leaves_little_ghosting() {
    // Sparse cloud and a turning camera: the picture built from blocks and history (a slow
    // pan) and the one marched in full each frame (a fast turn, over the rule's 1° a frame)
    // stay near a fresh march of the same view.
    let Some(mut r) = renderer() else { return };
    for (name, step) in [
        ("still", 0.001f32),
        ("pan 0.3°", 0.3),
        ("pan 0.9°", 0.9),
        ("turn 3°", 3.0),
    ] {
        let (mean, most) = turned(&mut r, step, 24);
        eprintln!("{name} a frame: transmittance off by {mean:.4} on average, {most:.3} at most");
        assert!(mean < 0.03, "{name}: mean {mean}");
    }
}

fn sea(r: &mut Renderer) {
    let state = opensh_ocean::SeaState::wind(3.0, DVec2::new(0.8, -0.6));
    let field =
        opensh_ocean::WaveField::new(opensh_ocean::OceanParams::new(state), 1).expect("field");
    let grids = field.evaluate(30.0, 4);
    let frame = OceanFrame {
        cascades: grids
            .cascades
            .iter()
            .map(|c| OceanCascade {
                patch_size: c.patch_size,
                resolution: c.resolution as u32,
                displacement: &c.displacement,
                derivatives: &c.derivatives,
            })
            .collect(),
        origin: DVec2::ZERO,
        sea_level: 0.0,
        wind_speed: 3.0,
    };
    r.set_ocean(Some(&frame)).unwrap();
}

/// Mean absolute difference of two images over the rows `rows` (0 … 255).
fn difference(a: &RgbaImage, b: &RgbaImage, rows: std::ops::Range<u32>) -> f32 {
    let (mut sum, mut n) = (0.0f32, 0.0f32);
    for y in rows {
        for x in 0..a.width {
            let (p, q) = (a.pixel(x, y), b.pixel(x, y));
            for c in 0..3 {
                sum += (f32::from(p[c]) - f32::from(q[c])).abs();
                n += 1.0;
            }
        }
    }
    sum / n
}

#[test]
fn gpu_clouds_stable_over_still_water() {
    let Some(mut r) = renderer() else { return };
    sea(&mut r);
    r.set_weather(Some(&Weather::preset(WeatherPreset::Partly)));
    clouds(&mut r, CloudQuality::Volumetric);
    // Frozen sea, sky and exposure. A tenth of a millimetre of translation
    // invalidates both caches without visibly moving the reflected scene.
    let mut cam = eye(120.0, 9.0);
    let mut last = shot_sized(&mut r, cam, 30.0, BIG);
    let mut prev = maps(&r);
    let mut delta = [0.0; 4];
    let change = |a: &[[f32; 4]], b: &[[f32; 4]]| {
        a.iter()
            .zip(b)
            .map(|(x, y)| (x[3] - y[3]).abs())
            .sum::<f32>()
            / a.len() as f32
    };
    for i in 0..28 {
        cam.position.x += 0.0001;
        let next = shot_sized(&mut r, cam, 30.0, BIG);
        let m = maps(&r);
        if i >= 12 {
            delta[0] += change(&prev.picture, &m.picture);
            delta[1] += change(&prev.pano, &m.pano);
            delta[2] += difference(&last, &next, 0..260);
            delta[3] += difference(&last, &next, 450..BIG.1);
        }
        prev = m;
        last = next;
    }
    let means = delta.map(|v| v / 16.0);
    eprintln!("frame delta [cloud T, panorama T, sky RGB, sea RGB]: {means:?}");
    assert!(means[0] < 0.0013 && means[1] < 0.001, "{means:?}");
    assert!(means[2] < 0.17 && means[3] < 0.035, "{means:?}");
}

#[test]
fn gpu_clouds_reach_the_reflection_and_the_secondary_view() {
    // With the volumetric clouds the panorama holds cloud and gaps, the sea (looked down
    // at: no sky in view) reflects and is shadowed by them instead of the flat deck, and a
    // secondary view looking up draws the volume too.
    let Some(mut r) = renderer() else { return };
    sea(&mut r);
    r.set_weather(Some(&Weather::preset(WeatherPreset::Partly)));
    let down = eye(0.0, -12.0);
    let view = SecondaryView {
        camera: eye(90.0, 30.0),
        width: 160,
        height: 120,
        world: None,
        blur: 0.0,
    };
    r.set_secondary_view(Some(view)).unwrap();
    let mut pictures = Vec::new();
    for q in [CloudQuality::Flat, CloudQuality::Volumetric] {
        clouds(&mut r, q);
        // (Two frames: the secondary view is drawn before the main frame, whose panorama
        // and shadow map it reads.)
        shot(&mut r, down, 40.0);
        let main = shot(&mut r, down, 40.0);
        pictures.push((main, r.read_secondary_view().unwrap().expect("picture")));
    }
    let m = maps(&r);
    let (clear, cloudy) = m.pano.iter().fold((0, 0), |(c, o), p| {
        (c + u32::from(p[3] > 0.9), o + u32::from(p[3] < 0.3))
    });
    assert!(
        clear > 1000 && cloudy > 1000,
        "panorama: {clear} clear and {cloudy} cloudy texels"
    );
    let sea_diff = difference(&pictures[0].0, &pictures[1].0, H / 4..H);
    let sky_diff = difference(&pictures[0].1, &pictures[1].1, 0..60);
    eprintln!(
        "flat against volumetric: the sea differs by {sea_diff:.2}, the secondary view's sky by {sky_diff:.2}"
    );
    assert!(
        sea_diff > 0.5,
        "the sea's reflection and shadows: {sea_diff}"
    );
    assert!(sky_diff > 2.0, "the secondary view's sky: {sky_diff}");
}

fn flat(w: u32, h: u32, rgba: [u8; 4]) -> TextureData {
    TextureData {
        label: "flat".into(),
        width: w,
        height: h,
        pixels: rgba.repeat((w * h) as usize),
        color_space: ColorSpace::Srgb,
    }
}

#[test]
fn gpu_clouds_fogged_volume_is_as_opaque_as_the_flat_layer() {
    // Where the data's clouds fog is total (stock: the cloud dome beyond every fog end) only
    // the volume's opacity shows: it follows the layer's own opacity without a threshold,
    // as the flat layer draws it, also at a slant; lit (no data fog ends) the same thin
    // layer is cut off by the coverage threshold into cloud and gaps.
    let Some(mut r) = renderer() else { return };
    let sky = SkyImages {
        picture: flat(64, 32, [90, 120, 160, 255]),
        columns: 4,
        rows: 2,
        rings: vec![(-10.0, 0.49), (0.0, 0.467), (90.0, 0.0)],
        azimuth_sign: -1.0,
        band: vec![(0.0, 1.0), (1.0, 0.0)],
        sun: None,
        halo: None,
        moon: None,
        moon_half_angle: 0.0,
        reflection: None,
        cloud_rings: vec![(-10.0, 1.0), (0.0, 0.9), (10.0, 0.4), (90.0, 0.01)],
        cloud_axes: [1.0, 0.0, 0.0, 1.0],
        cloud_depth: vec![(-10.0, 1.0), (90.0, 1.0)],
    };
    r.set_sky_images(Some(&sky)).unwrap();
    let look = SkyLook {
        tiles: (4, 4, 0.0),
        sun_half_angle: 0.05,
        sun_color: Vec3::ONE,
        halo_color: Vec3::ZERO,
        halo: 0.0,
        band_color: Vec3::new(0.65, 0.69, 0.73),
        weather_type: 1.0,
        clouds_color: Vec3::ONE,
        clouds_reflection: 0.0,
        sun_reflect: Vec3::ONE,
        cloud_fog: Some((0.0, 0.0)),
    };
    r.set_sky_look(Some(look));
    r.set_weather(Some(&Weather::preset(WeatherPreset::Partly)));
    clouds(&mut r, CloudQuality::Volumetric);
    for pitch in [35.0f32, 70.0] {
        let mut last = 0.0;
        for alpha in [51u8, 128, 204] {
            let layer = flat(16, 16, [235, 235, 235, alpha]);
            r.set_cloud_layers(&[Some(&layer), Some(&layer), Some(&layer)])
                .unwrap();
            shot(&mut r, eye(20.0, pitch), 40.0);
            let m = maps(&r);
            let (opacity, _) = picture_means(&m);
            if alpha == 204 {
                // Remove opacity from the premultiplied light. Even in total fog a
                // uniformly coloured layer should show diffuse relief in its banks.
                let mut shade: Vec<_> = m
                    .picture
                    .iter()
                    .filter(|p| p[3] < 0.9)
                    .map(|p| p[1] / (1.0 - p[3]))
                    .collect();
                shade.sort_unstable_by(f32::total_cmp);
                let n = shade.len();
                assert!(n > m.picture.len() / 2);
                assert!(
                    shade[9 * n / 10] > 1.04 * shade[n / 10],
                    "flat fog at {pitch}°"
                );
            }
            let want = f32::from(alpha) / 255.0;
            eprintln!("fogged, {pitch}° up, layer opacity {want:.2}: volume {opacity:.3}");
            assert!(
                (opacity - want).abs() < 0.12 && opacity > last,
                "{pitch}° up, layer {want}: volume {opacity}"
            );
            last = opacity;
        }
    }
}
