use super::*;

/// Extra half width (m) of the band a hull lays where its after body swings sideways
/// (`sweep` = sine of the angle to its path): the after body, [`AFTER_BODY`] of the length,
/// sweeps a band that much wider (rudder hard over, and most where the stern swings across
/// as the rudder is reversed: observed, a broad smeared patch wider than the hull behind
/// the stern; `notes/observed/presentation/wake.md`). None for torpedoes.
fn sweep_width(w: &OwnedWake, sweep: f32) -> f32 {
    match w.kind {
        WakeKind::Bubbles { .. } => 0.0,
        _ => 0.5 * AFTER_BODY * w.length * sweep,
    }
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

/// Packs the wakes for the shader, relative to `camera` (render frame) at simulation `time`. Wakes are taken nearest first until [`MAX_WAKES`] or the
/// point budget is used. `kelvin` switches the wave pattern. Returns the uniforms and the
/// number of wakes packed.
pub(crate) fn pack(
    wakes: &[OwnedWake],
    camera: Vec3,
    time: f64,
    kelvin: bool,
    scratch: &mut TrailScratch,
) -> (WakeUniforms, u32) {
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
        stern_trail_into(w, &mut track);
        curve_trail_into(&track, w.length, MAX_POINTS_PER_WAKE, scratch);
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
        let (lo, hi) = write_trail(&mut u, (w, trail), (cam, used, stern_run), bounds);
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
/// half width and intensity, the foam's coordinate along the track and its drift. Returns
/// `bounds` grown to hold the trail.
fn write_trail(
    u: &mut WakeUniforms,
    (w, trail): (&OwnedWake, &[CurvePoint]),
    (cam, used, stern_run): (Vec2, usize, f32),
    (mut lo, mut hi): (Vec2, Vec2),
) -> (Vec2, Vec2) {
    // The foam's coordinate along the track: the bow's for the band along the hull,
    // the stern's less the distance along the curve for the trail (one frame for both,
    // fixed to the water).
    for (k, c) in trail.iter().enumerate() {
        let mut rel = c.pos - cam;
        let mut hw = trail_half_width(w, c.age, c.dist, c.speed) + sweep_width(w, c.sweep);
        if w.kind == WakeKind::Hull {
            let offset = turn_spread(trail, k, w.beam, hw);
            rel += offset;
            hw += offset.length();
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
    }
    (lo, hi)
}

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
/// shader's rounding) and their largest half width. Returns the number of chunks.
fn write_chunks(u: &mut WakeUniforms, first: usize, n: usize, at: usize) -> usize {
    let segments = n.saturating_sub(1);
    let count = segments.div_ceil(CHUNK_SEGMENTS);
    for k in 0..count {
        let a = first + k * CHUNK_SEGMENTS;
        let b = (a + CHUNK_SEGMENTS).min(first + n - 1);
        let pts = &u.points[a..=b];
        let (mut lo, mut hi) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
        let mut hw = 0.0f32;
        for p in pts {
            let q = Vec2::new(p[0], p[1]);
            lo = lo.min(q);
            hi = hi.max(q);
            hw = hw.max(p[2]);
        }
        let centre = 0.5 * (lo + hi);
        let radius = pts
            .iter()
            .map(|p| Vec2::new(p[0], p[1]).distance(centre))
            .fold(0.0f32, f32::max);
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
