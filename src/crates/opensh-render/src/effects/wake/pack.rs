use super::*;

/// What the wakes draw beyond their foam (the effects and graphics settings).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct WakeLook {
    /// The Kelvin wave pattern (`EffectsSettings::kelvin_waves`).
    pub kelvin: bool,
    /// The calm band behind the surface hulls ([`CalmBand`]) in a wind of this many m/s;
    /// `None`: not drawn (`GraphicsSettings::lingering_foam` off).
    pub calm_wind: Option<f32>,
}

/// Trail points kept free per wake still to be packed when a nearer one would take more
/// for its calm band ([`pack`]): about a straight trail's foam (17 points) and a margin.
const FOAM_ROOM: usize = 24;

/// Whether wake `w`'s band widens where its after body sweeps across in a turn (a hull's,
/// surfaced or submerged; not a torpedo's).
fn sweeps(w: &OwnedWake) -> bool {
    !matches!(w.kind, WakeKind::Bubbles { .. })
}

/// Intensity of a torpedo's surface strip at age `a` (s) where the torpedo ran at `speed`
/// (m/s): white at the tail, fading like a hull's white strip ([`trail_intensity`]) to
/// nothing at the strip's time; faded in with speed between the data's opacity speeds
/// (`GlobalTransparency` Min 0.2, Full 5.0 in 10 m/s units in every set: a torpedo at 30
/// to 44 kn lays a third to half of full white, a faint line), so a spent torpedo, stopped,
/// lays none. Without them full from 5 m/s.
pub(super) fn strip_intensity(strip: &WakeStrip, a: f32, speed: f32) -> f32 {
    let [lo, full] = strip
        .opacity
        .filter(|[lo, full]| full > lo)
        .unwrap_or([0.0, 5.0]);
    let laid = ((speed - lo) / (full - lo)).clamp(0.0, 1.0);
    laid * (1.0 - a.max(0.0) / strip.time.max(0.1)).max(0.0).powf(1.3)
}

/// The part of a trail curve a surface strip covers: the points younger than its time and
/// the first older one (where it has faded to nothing).
fn strip_points(trail: &[CurvePoint], strip: &WakeStrip) -> usize {
    trail
        .iter()
        .position(|c| c.age >= strip.time)
        .map_or(trail.len(), |k| k + 1)
}

/// The foam's texture drift at a trail point of `w` laid `age` seconds ago at `speed` (m/s):
/// seconds of drift at the full scroll, the age times the share of the scroll its strip's
/// `Speed[]` table gives at that speed ([`StripFoam::scroll_share`]; a strip without the
/// table and the other kinds the full scroll). The foam was laid still and has drifted on
/// the water since, at the rate the ship's speed set, so a stopped ship's new foam stays
/// put and the old trail keeps its drift; along the trail the drift grows smoothly with
/// the age (no seam).
pub(super) fn drift_at(w: &OwnedWake, age: f32, speed: f32) -> f32 {
    let share = match (w.kind, w.hull_strip) {
        (WakeKind::Hull, Some(strip)) => strip.foam.scroll_share(speed),
        _ => 1.0,
    };
    (share * age.max(0.0)).min(DRIFT_MAX)
}

/// Longest drift passed to the shader (s; an hour, the foam clock's wrap: whole tiles).
const DRIFT_MAX: f32 = 3600.0;

/// The foam layers wake `w` draws, as the shader's bit mask (its strip's `DisplayLayerN`;
/// all four without a strip).
fn layer_mask(w: &OwnedWake) -> f32 {
    let foam = match (w.kind, w.hull_strip) {
        (WakeKind::Hull, Some(strip)) => strip.foam,
        _ => StripFoam::default(),
    };
    foam.mask() as f32
}

/// The foam animation's clock (s): the effects time wrapped every hour (the layers' frame
/// rates and drifts fit whole loops and tiles into an hour, `ocean.wgsl`, so the wrap does
/// not show).
pub(crate) fn foam_clock(time: f64) -> f32 {
    time.rem_euclid(3600.0) as f32
}

/// Packs the wakes for the shader, relative to `camera` (render frame) at simulation `time`.
/// Wakes are taken nearest first until [`MAX_WAKES`] or the point budget is used. `look`
/// switches the wave pattern and the calm band. Returns the uniforms and the number of wakes
/// packed.
pub(crate) fn pack(
    wakes: &[OwnedWake],
    camera: Vec3,
    time: f64,
    look: WakeLook,
    scratch: &mut TrailScratch,
) -> (WakeUniforms, u32) {
    let kelvin = look.kelvin;
    let calm = look.calm_wind.map(CalmBand::in_wind);
    let mut u = WakeUniforms::default();
    let cam = Vec2::new(camera.x, camera.z);
    let mut order = std::mem::take(&mut scratch.order);
    order.clear();
    order.extend(
        wakes
            .iter()
            .enumerate()
            .map(|(i, w)| (Vec2::new(w.position.x, w.position.z).distance(cam), i)),
    );
    order.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let mut track = std::mem::take(&mut scratch.track);
    let mut count = 0usize;
    let mut used = 0usize;
    let mut chunks = 0usize;
    for &(_, i) in &order {
        if count == MAX_WAKES {
            break;
        }
        let w = &wakes[i];
        let foam_life = lifetime(w);
        let mut calm_here = calm.filter(|c| c.kept(w) > foam_life);
        let keep = calm_here.map_or(foam_life, |c| c.kept(w));
        stern_trail_into(w, keep, &mut track);
        let foam_end = if calm_here.is_some() {
            foam_life
        } else {
            f32::INFINITY
        };
        curve_trail_into(&track, (w.length, foam_end), MAX_POINTS_PER_WAKE, scratch);
        // The band yields to the foam: without room left for the foam of the wakes still to
        // come (nearer first), this one's trail is packed without it.
        let after = order.len().min(MAX_WAKES).saturating_sub(count + 1);
        if calm_here.is_some() && used + scratch.curve.len() + after * FOAM_ROOM > MAX_WAKE_POINTS {
            calm_here = None;
            stern_trail_into(w, foam_life, &mut track);
            let foam_only = (w.length, f32::INFINITY);
            curve_trail_into(&track, foam_only, MAX_POINTS_PER_WAKE, scratch);
        }
        let trail = &scratch.curve;
        if used + trail.len() > MAX_WAKE_POINTS {
            break;
        }
        let forward = heading_forward(w.heading);
        let bow = Vec2::new(w.position.x, w.position.z) + forward * (0.5 * w.length) - cam;
        let (amp, range) = if kelvin {
            kelvin_amplitude(w)
        } else {
            (0.0, 0.0)
        };
        // Bounding circle of everything the wake draws (pattern, bow wave, trail); the
        // hull's own terms (Kelvin waves, hull foam) within the circle round its square
        // about the bow.
        let hull_half = if amp > 0.0 {
            range.max(w.length * 1.5)
        } else {
            w.length * 1.5 + w.beam * 3.0
        };
        let run = run_coordinate(w.run);
        let flow = [run + 0.5 * w.length, bow_sweep(w)];
        let stern_run = run - 0.5 * w.length;
        let bounds = (bow - Vec2::splat(hull_half), bow + Vec2::splat(hull_half));
        let (lo, hi) = write_trail(
            &mut u,
            (w, trail, calm_here),
            (cam, used, stern_run),
            bounds,
        );
        u.kelvin[count] = [
            kelvin_bend(w, trail),
            kelvin_arm(w.speed, w.length),
            0.0,
            0.0,
        ];
        let mut at = Packed {
            count,
            used,
            chunks,
        };
        write_entry(
            &mut u,
            &mut at,
            (w, trail.len()),
            (bow, forward, flow),
            (amp, range, hull_half, (lo, hi)),
        );
        (count, used, chunks) = (at.count, at.used, at.chunks);
        // A torpedo's surface strip: its own entry (kind 3) along the young part of the
        // same curve, a thin white line over the bubbles.
        if let WakeKind::Bubbles {
            strip: Some(strip), ..
        } = w.kind
        {
            pack_strip(
                &mut u,
                &mut at,
                (w, trail, strip),
                (cam, bow, forward, flow),
                stern_run,
            );
            (count, used, chunks) = (at.count, at.used, at.chunks);
        }
    }
    u.params = [
        count as f32,
        if kelvin { 1.0 } else { 0.0 },
        0.0,
        foam_clock(time),
    ];
    scratch.order = order;
    scratch.track = track;
    (u, count as u32)
}

/// Writes the trail points of wake `w` (curve `trail`) from point `used` on: position,
/// half width and intensity, the foam's coordinate along the track, its drift and the calm
/// band's damping (`calm`: drawn). In a turn the band reaches inside the stern's path by
/// the width the after body sweeps there ([`CurvePoint::swept`]): its centre moves in by
/// half of it and its half width grows by as much, so its edge outside the stern's path
/// stays where it is (seen from the hull's own track the band is wider on the outside of
/// the turn only). Returns `bounds` grown to hold the trail.
fn write_trail(
    u: &mut WakeUniforms,
    (w, trail, calm): (&OwnedWake, &[CurvePoint], Option<CalmBand>),
    (cam, used, stern_run): (Vec2, usize, f32),
    (mut lo, mut hi): (Vec2, Vec2),
) -> (Vec2, Vec2) {
    // The foam's coordinate along the track: the bow's for the band along the hull,
    // the stern's less the distance along the curve for the trail (one frame for both,
    // fixed to the water).
    let n = trail.len();
    for (k, c) in trail.iter().enumerate() {
        let mut rel = c.pos - cam;
        let mut hw = trail_half_width(w, c.age, c.dist, c.speed);
        // (Grown in over the first quarter length behind the stern: the water the after
        // body sweeps now lies under the hull's own band, and the trail's round cap at the
        // stern, widened, bulged beside the quarter.)
        let [left, right] = c
            .swept
            .map(|v| v * smoothstep(0.0, 0.25 * w.length, c.dist));
        if sweeps(w) && left + right > 0.0 {
            let along = trail[(k + 1).min(n - 1)].pos - trail[k.saturating_sub(1)].pos;
            rel += along.normalize_or_zero().perp() * (0.5 * (left - right));
            hw += 0.5 * (left + right);
        }
        lo = lo.min(rel - Vec2::splat(2.0 * hw));
        hi = hi.max(rel + Vec2::splat(2.0 * hw));
        u.points[used + k] = [
            rel.x,
            rel.y,
            hw,
            trail_intensity(w, c.age, c.speed, c.curl.abs()),
        ];
        let j = used + k;
        u.along[j / 4][j % 4] = stern_run - c.dist;
        u.drift[j / 4][j % 4] = drift_at(w, c.age, c.speed);
        u.calm[j / 4][j % 4] = calm.map_or(0.0, |b| b.at(w, c.age, c.speed));
    }
    (lo, hi)
}

/// Signed curvature (1/m) of the path behind wake `w`'s bow, for bending its Kelvin pattern
/// onto the turn (`ocean.wgsl`, `kelvin_frame`): positive towards the shader's `side`
/// (`(−forward.z, forward.x)`), the trail's curvature at the stern ([`CurvePoint::curl`],
/// which counts the other way: it runs from the stern back). None for torpedoes.
pub(super) fn kelvin_bend(w: &OwnedWake, trail: &[CurvePoint]) -> f32 {
    match (w.kind, trail.first()) {
        (WakeKind::Bubbles { .. }, _) | (_, None) => 0.0,
        (_, Some(c)) => -c.curl,
    }
}

/// Tangent of the half angle of the brightest arms of a Kelvin pattern at `speed` (m/s) of a
/// hull of `length` (m): the Kelvin wedge's `1/√8` (19.47°) up to the length Froude number
/// `Fr_c = √(3/4π) ≈ 0.49`, above it Rabaud and Moisy's `tan α = √(2πFr² − 1) / (4πFr² −
/// 1)`, about `1/(2√(2π) Fr)` beyond `Fr` 1 (the amplitude's peak moves in, faint waves
/// stay out to the wedge's edge: Darmon, Benzaquen and Raphaël 2014;
/// `documentation/rendering/effects/wake-physics.md`, section 1 and "What this means for
/// OpenSH", 6). For our ships it is barely narrower (a 100 m escort at 35 kn 18.2°).
pub(crate) fn kelvin_arm(speed: f32, length: f32) -> f32 {
    let f2 = speed * speed / (G * length.max(0.1));
    let tau = std::f32::consts::TAU;
    if tau * f2 <= 1.5 {
        return KELVIN_TAN;
    }
    ((tau * f2 - 1.0).sqrt() / (2.0 * tau * f2 - 1.0)).min(KELVIN_TAN)
}

/// Tangent of the Kelvin wedge's half angle, `1/√8` (19.47°).
pub(crate) const KELVIN_TAN: f32 = 0.353_553_4;

/// Writes wake `w`'s own entry (its `trail_len` points were written at `at.used`) and
/// advances the counters. `(bow, forward, flow)`: the bow relative to the camera, the
/// heading and the flow offset; `(amp, range, hull_half, (lo, hi))`: the Kelvin pattern,
/// the hull's bounding half size and the bounds of everything the wake draws.
fn write_entry(
    u: &mut WakeUniforms,
    at: &mut Packed,
    (w, trail_len): (&OwnedWake, usize),
    (bow, forward, flow): (Vec2, Vec2, [f32; 2]),
    (amp, range, hull_half, (lo, hi)): (f32, f32, f32, (Vec2, Vec2)),
) {
    let Packed {
        count,
        used,
        chunks,
    } = *at;
    let centre = 0.5 * (lo + hi);
    let radius = 0.5 * (hi - lo).length();
    let kind = match w.kind {
        WakeKind::Hull => 0.0,
        WakeKind::Submerged { .. } => 1.0,
        WakeKind::Bubbles { .. } => 2.0,
    };
    let base = 4 * count;
    set_flow(u, count, flow);
    if w.kind == WakeKind::Hull {
        u.skirt[count / 4][count % 4] = strip_half_width(w, w.speed);
    }
    u.wakes[base] = [bow.x, bow.y, forward.x, forward.y];
    u.wakes[base + 1] = [w.speed, w.length, w.beam, kind];
    u.wakes[base + 2] = [amp, range, bow_strength(w), trail_len as f32];
    u.wakes[base + 3] = [used as f32, centre.x, centre.y, radius];
    let n = write_chunks(u, used, trail_len, chunks);
    u.reach[count] = [
        hull_half * std::f32::consts::SQRT_2,
        chunks as f32,
        n as f32,
        layer_mask(w),
    ];
    *at = Packed {
        count: count + 1,
        used: used + trail_len,
        chunks: chunks + n,
    };
}

/// The packing's counters: wakes, trail points and chunks written so far.
struct Packed {
    count: usize,
    used: usize,
    chunks: usize,
}

/// A torpedo's surface strip: its own entry (kind 3) along the young part of the curve
/// `trail` of wake `w`, a thin white line over the bubbles. `(cam, bow, forward, flow)`:
/// the camera, the bow relative to it, the heading and the flow offset of the wake;
/// `stern_run`: the stern's coordinate along the track.
fn pack_strip(
    u: &mut WakeUniforms,
    at: &mut Packed,
    (w, trail, strip): (&OwnedWake, &[CurvePoint], WakeStrip),
    (cam, bow, forward, flow): (Vec2, Vec2, Vec2, [f32; 2]),
    stern_run: f32,
) {
    let Packed {
        mut count,
        mut used,
        mut chunks,
    } = *at;
    let n = strip_points(trail, &strip);
    if count == MAX_WAKES || n < 2 || used + n > MAX_WAKE_POINTS {
        return;
    }
    let mut lo = bow;
    let mut hi = bow;
    for (k, c) in trail[..n].iter().enumerate() {
        let rel = c.pos - cam;
        lo = lo.min(rel - Vec2::splat(4.0 * strip.half_width));
        hi = hi.max(rel + Vec2::splat(4.0 * strip.half_width));
        u.points[used + k] = [
            rel.x,
            rel.y,
            strip.half_width,
            strip_intensity(&strip, c.age, c.speed),
        ];
        let j = used + k;
        u.along[j / 4][j % 4] = stern_run - c.dist;
        u.drift[j / 4][j % 4] = drift_at(w, c.age, c.speed);
    }
    // (Slack for the shader's widening of a line thinner than a pixel.)
    let radius = 0.5 * (hi - lo).length() + 4.0;
    let centre = 0.5 * (lo + hi);
    let base = 4 * count;
    set_flow(u, count, flow);
    u.wakes[base] = [bow.x, bow.y, forward.x, forward.y];
    u.wakes[base + 1] = [w.speed, w.length, w.beam, 3.0];
    u.wakes[base + 2] = [0.0, 0.0, 0.0, n as f32];
    u.wakes[base + 3] = [used as f32, centre.x, centre.y, radius];
    // (No hull terms: the strip is only its trail.)
    let k = write_chunks(u, used, n, chunks);
    u.reach[count] = [0.0, chunks as f32, k as f32, layer_mask(w)];
    chunks += k;
    used += n;
    count += 1;

    *at = Packed {
        count,
        used,
        chunks,
    };
}

/// Writes the chunks of the trail points `first..first + n` from chunk `at` on: per
/// [`CHUNK_SEGMENTS`] segments the bounding circle of their points (a little slack for the
/// shader's rounding) and their largest half width, negated where none of them has foam.
/// Returns the number of chunks.
fn write_chunks(u: &mut WakeUniforms, first: usize, n: usize, at: usize) -> usize {
    let segments = n.saturating_sub(1);
    let count = segments.div_ceil(CHUNK_SEGMENTS);
    for k in 0..count {
        let a = first + k * CHUNK_SEGMENTS;
        let b = (a + CHUNK_SEGMENTS).min(first + n - 1);
        let pts = &u.points[a..=b];
        let (mut lo, mut hi) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
        let mut hw = 0.0f32;
        let mut foam = false;
        for p in pts {
            let q = Vec2::new(p[0], p[1]);
            lo = lo.min(q);
            hi = hi.max(q);
            hw = hw.max(p[2]);
            foam |= p[3] > 0.0;
        }
        let centre = 0.5 * (lo + hi);
        let radius = pts
            .iter()
            .map(|p| Vec2::new(p[0], p[1]).distance(centre))
            .fold(0.0f32, f32::max);
        // (A chunk without foam, the calm band's alone, carries its half width negated: the
        // lingering foam's sources skip it.)
        let hw = if foam { hw } else { -hw };
        u.chunks[at + k] = [centre.x, centre.y, radius * 1.001 + 0.01, hw];
    }
    count
}

/// Stores wake `index`'s flow offset (the bow's [`run_coordinate`] along, 0 across).
fn set_flow(u: &mut WakeUniforms, index: usize, flow: [f32; 2]) {
    let slot = &mut u.flow[index / 2];
    slot[2 * (index % 2)] = flow[0];
    slot[2 * (index % 2) + 1] = flow[1];
}

/// Writes the sea-surface patches of sinking ships (`sinking::derive`, at most
/// [`MAX_PATCHES`]) relative to `camera`: per patch the centre and long axis, then half
/// length, half width, kind and strength (`ocean.wgsl`, `sample_patches`).
pub(crate) fn pack_patches(u: &mut WakeUniforms, patches: &[Patch], camera: Vec3) {
    let cam = Vec2::new(camera.x, camera.z);
    let n = patches.len().min(MAX_PATCHES);
    for (i, p) in patches.iter().take(n).enumerate() {
        let c = p.centre - cam;
        u.patches[2 * i] = [c.x, c.y, p.axis.x, p.axis.y];
        u.patches[2 * i + 1] = [
            p.half_length,
            p.half_width,
            p.kind as u32 as f32,
            p.strength,
        ];
    }
    u.params[2] = n as f32;
}
