use super::*;

/// Hulls whose stem spray is drawn as particles (the nearest).
const MAX_WASH_HULLS: usize = 8;
/// No stem spray beyond this distance from the camera (m): a 2 m puff is about a pixel
/// there at 1080 lines.
const WASH_RANGE: f32 = 1500.0;

/// Waterline length (m) below which a wake's body is a surface-piercing post (a mast's
/// feather, `opensh_present`'s 2 m feathers; the shortest hull is tens of metres): its
/// spray rises to the speed head ([`hull_wash`]).
const POST_LENGTH: f32 = 5.0;

/// The working lists of [`wash`], kept between frames.
#[derive(Debug, Default)]
pub(crate) struct WashScratch {
    /// Hulls under way in range: index, distance.
    near: Vec<(usize, f32)>,
    /// The sea along a stem's track ([`bow_bursts`]).
    track: SeaTrack,
}

/// What the wash of every hull shares in one frame ([`wash`]).
#[derive(Clone, Copy)]
pub(crate) struct WashFrame<'a> {
    /// Effects time (s).
    pub(crate) time: f64,
    /// Particle density (the graphics setting).
    pub(crate) density: f32,
    /// Air velocity in world space (m/s).
    pub(crate) wind: Vec3,
    /// The spray's tint (the wake's colour, at most white).
    pub(crate) tint: Vec3,
    /// The sea surface height at (x, z).
    pub(crate) surface: &'a dyn Fn(f32, f32) -> f32,
}

/// The spray at the stems of the surface hulls under way as particle groups added to `out`,
/// one per hull (the nearest [`MAX_WASH_HULLS`] within [`WASH_RANGE`]; see [`hull_wash`]),
/// tinted by the frame's `tint`.
pub(crate) fn wash(
    wakes: &[OwnedWake],
    frame: WashFrame<'_>,
    camera: Vec3,
    out: &mut ParticleGroups,
    scratch: &mut WashScratch,
) {
    let near = &mut scratch.near;
    near.clear();
    near.extend(
        wakes
            .iter()
            .enumerate()
            .filter(|(_, w)| matches!(w.kind, WakeKind::Hull) && w.speed > 1.0)
            .map(|(i, w)| {
                let d = Vec2::new(w.position.x - camera.x, w.position.z - camera.z).length();
                // Distance to the nearest point of the hull, roughly.
                (
                    i,
                    (d - 0.5 * w.length).max(0.0).hypot(camera.y - w.position.y),
                )
            })
            .filter(|(_, d)| *d < WASH_RANGE),
    );
    near.sort_unstable_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
    near.truncate(MAX_WASH_HULLS);
    for &(i, _) in near.iter() {
        let group = out.start();
        hull_wash(&wakes[i], i as u32, frame, group, &mut scratch.track, None);
        out.finish();
    }
}

/// [`wash`] into groups of its own (tests).
#[cfg(test)]
pub(super) fn wash_groups(
    wakes: &[OwnedWake],
    time: f64,
    density: f32,
    camera: Vec3,
    surface: &dyn Fn(f32, f32) -> f32,
) -> Vec<Vec<Particle>> {
    let mut out = ParticleGroups::default();
    let frame = WashFrame {
        time,
        density,
        wind: Vec3::ZERO,
        tint: Vec3::ONE,
        surface,
    };
    wash(wakes, frame, camera, &mut out, &mut WashScratch::default());
    out.as_slice().to_vec()
}

/// Waterline half breadth `x` metres behind the stem (as the ocean shader's side wash).
/// How far (m) the stem's spray starts ahead of the hull's centre: its class's bow spray
/// generators ([`super::BowSpray::forward`], at most half the length), else half the length.
pub(super) fn stem_ahead(w: &OwnedWake) -> f32 {
    let half = 0.5 * w.length;
    w.bow_spray.map_or(half, |b| b.forward.clamp(0.0, half))
}

fn half_breadth(w: &OwnedWake, x: f32) -> f32 {
    let l = w.length;
    0.5 * w.beam
        * (x.max(0.0) / (0.15 * l)).clamp(0.0, 1.0).sqrt()
        * (1.0 - 0.35 * smoothstep(0.85 * l, l, x))
}

/// The spray a surface hull throws up at its stem (`documentation/rendering/effects/wakes.md`,
/// "Wakes", "Hull wash"): drops thrown up and out at the stem rising with speed (`0.3` of
/// `1.2 U²/2g`, at most half the beam; a mast's feather to `U²/2g`) and the bow bursts when the stem meets a crest. The
/// white water along the hull is the sea's own foam and the raised water of the hull map,
/// laid on the surface, not particles. Stateless (emission slots).
pub(super) fn hull_wash(
    w: &OwnedWake,
    index: u32,
    frame: WashFrame<'_>,
    out: &mut Vec<Particle>,
    track: &mut SeaTrack,
    mut keys: Option<&mut Vec<u64>>,
) {
    let WashFrame {
        time,
        density,
        tint,
        surface,
        ..
    } = frame;
    // Each puff's identity (kind, slot), for following it from frame to frame (tests).
    let mut emit = |key: u64, p: Particle| {
        out.push(p);
        if let Some(k) = keys.as_deref_mut() {
            k.push(key);
        }
    };
    let v = w.speed;
    let strength = hull_opacity(w, v).min(1.0);
    if strength < 0.02 {
        return;
    }
    let l = w.length;
    let fwd = heading_forward(w.heading);
    let side = Vec2::new(-fwd.y, fwd.x);
    let stem = stem_ahead(w);
    let bow = Vec2::new(w.position.x, w.position.z) + fwd * stem;
    // A mast's feather (a body shorter than [`POST_LENGTH`]): the water runs up its face to
    // the stagnation height `U²/2g` and sheds as spray from about 1 m/s (Chaplin and Teigen
    // 2003; Ageorges, Peixinho and Perret 2019; `wake-physics.md`, section 4): its drops
    // rise to that height. A hull's stem: up to 0.3 of `1.2 U²/2g`, at most half the beam.
    let head = v * v / (2.0 * G);
    let post = w.length < POST_LENGTH;
    let height = if post {
        head.min(4.0)
    } else {
        (1.2 * head).min(0.5 * w.beam).min(4.0)
    };
    let seed = hash_triple(w.length.to_bits(), w.beam.to_bits(), index);
    let at = |x: f32, y: f32| bow - fwd * x + side * y;
    let rate = density.max(0.1);
    // Spray at the stem: drops thrown up and out, left behind as the hull runs on (a hull
    // with its class's generators throws theirs instead, `hull_spray`).
    let (interval, life) = (0.06 / rate, 1.0);
    let count = if w.bow_spray.is_some_and(|b| b.spray.is_some()) {
        0
    } else {
        (life / interval).ceil() as u32 + 1
    };
    let up = (2.0 * G * if post { height } else { 0.3 * height }).sqrt();
    for (k, a) in emitted(time, interval, life, count) {
        let r = |j| rand3(seed ^ 0x7370_7279, k, j);
        let sign = if r(0) < 0.5 { 1.0 } else { -1.0 };
        let vy = up * (0.5 + 0.5 * r(1));
        let y = vy * a - 0.5 * G * a * a;
        if y < -0.2 {
            continue;
        }
        // (Small, dense drops: larger, thinner puffs read from above as grey discs.)
        let size = (0.25 + 0.18 * height) * (0.7 + 0.6 * r(4)) * (1.0 + a);
        // Its front edge at the stem at the earliest.
        let x = v * a + 0.03 * l * r(2) + 0.5 * size;
        let off = half_breadth(w, x + 0.5 * l - stem) + 0.3 + (0.5 + 1.5 * r(3)) * a * up;
        let xz = at(x, sign * off);
        let mut p = Particle::new(
            Vec3::new(xz.x, surface(xz.x, xz.y) + y.max(0.0), xz.y),
            size,
            SpriteLayer::Droplets,
        );
        // Stretched along its flight (up and out, falling back).
        p.streak = Vec3::new(0.0, (vy - G * a) * 0.05, 0.0) + {
            let o = side * (sign * (1.5 * up));
            Vec3::new(o.x, 0.0, o.y) * 0.05
        };
        p.albedo = 0.95 * tint;
        p.opacity = 0.6 * strength * smoothstep(0.0, 0.08, a) * (1.0 - smoothstep(0.4, 1.0, a));
        p.forward = 0.6;
        p.extinction = 0.1;
        p.rotation = TAU * r(5);
        emit(5 << 32 | u64::from(k), p);
    }
    bow_bursts(w, seed, frame, rate, strength, track, &mut emit);
}
