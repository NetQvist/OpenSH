use super::*;

/// Seconds a bow burst's droplets live at most for a hull without bow spray generators in
/// its data (theirs: [`super::BowSpray::life`], 0.75–4 s; 2 s for the boats, the battleships and
/// the small merchants, 1 s for the destroyers, escorts and light cruisers); most fall back
/// to the sea sooner.
pub(super) const BURST_LIFE: f32 = 2.0;
/// Particles a second the bow generators throw for which a burst emits 500 a second at
/// full density: the Type VII's pair (500 each), on which the bursts' look was fitted. A
/// hull's data scales its bursts' rate by its own over this.
pub(super) const BURST_RATE_REF: f32 = 1000.0;
/// Rise of the sea at the stem above the hull's mean waterline (m) at which the bow
/// starts throwing spray, and where the burst is full. *Guess*, fitted to the observer's
/// screenshots (2026-12-13): bursts as the bow meets a crest in a light to moderate sea.
const BURST_RISE: (f32, f32) = (0.0, 0.4);
/// Speed (m/s) at which the water climbs the stem (the hull's speed times the slope of the
/// sea ahead of it) where the bow starts to slam, and where the slam is full. *Guess*.
const BURST_SLAM: (f32, f32) = (0.25, 1.2);
/// Share of a burst's particles that are fans of water (wide sheets), and of thin veil;
/// the rest are streaks of droplets. *Our choice*: the data's bow spray is many small
/// particles (`Size` 0.2–0.3 m, rates 500–2000 a second, white, opaque early in life).
const BURST_FANS: f32 = 0.18;
const BURST_VEIL: f32 = 0.06;
/// Least share of the burst's life a thrown particle has (each its own, up to all of it).
/// *Our fit*: the burst thins out drop by drop.
const BURST_OWN_LIFE: f32 = 0.4;
/// How much wider a thrown particle is at its end than when thrown (it thins by as much:
/// water breaking into drops and mist). *Our fit*.
const BURST_SPREAD: f32 = 0.85;
/// Spacing (m) of the sea's heights read along the stem's track for the bursts' gate,
/// linearly interpolated in between ([`SeaTrack`]): the slots are a centimetre or two apart
/// along the track, and the sea's finest waves bend it over decimetres (interpolating over
/// 0.1 m moves the gate by well under 1 %, and reads the sea 10–20 times less often).
pub(super) const TRACK_STEP: f32 = 0.1;
/// Half the base (m) of the sea's slope ahead of the stem in the bursts' gate.
pub(super) const SLOPE_BASE: f32 = 1.5;

/// The sea's height along a line (a stem's track), read every `step` metres and linearly
/// interpolated in between; kept between frames.
#[derive(Debug, Default)]
pub(crate) struct SeaTrack {
    heights: Vec<f32>,
    /// Distance behind the start of the first height, and the spacing (m).
    from: f32,
    step: f32,
}

impl SeaTrack {
    /// Reads `surface` along `start − dir · d` for `d` from `from` to at least `to`.
    pub(super) fn fill(
        &mut self,
        surface: &dyn Fn(f32, f32) -> f32,
        start: Vec2,
        dir: Vec2,
        (from, to): (f32, f32),
        step: f32,
    ) {
        let points = ((to - from) / step).ceil() as usize + 2;
        self.from = from;
        self.step = step;
        self.heights.clear();
        self.heights.extend((0..points).map(|n| {
            let p = start - dir * (n as f32 * step + from);
            surface(p.x, p.y)
        }));
    }

    /// The height `d` m along the line (clamped to the part read).
    pub(super) fn at(&self, d: f32) -> f32 {
        let h = &self.heights;
        let u = ((d - self.from) / self.step).clamp(0.0, (h.len() - 1) as f32);
        let n = (u.floor() as usize).min(h.len() - 2);
        h[n] + (h[n + 1] - h[n]) * (u - n as f32)
    }
}

/// Bursts of spray at the stem as the bow slams into a wave crest (observed: the observer,
/// 2026-12-13, screenshots at flank in a light to moderate sea: white spray thrown up
/// round the stem, wider than the hull, 2 to 4 m above the deck, drifting back, briefly).
/// The water is thrown up and outward as a fast sheet breaking into streaks of droplets:
/// each particle flies ballistically (thrown up at 4–8 m/s and out at 1.5–4.5 m/s, a
/// little forward with the bow) and is drawn stretched along its velocity, with opaque
/// white cores and fine droplet edges ([`SpriteLayer::Droplets`]); it falls back under
/// gravity within about 1–2 s and ends where it meets the sea; a thin veil of mist fades
/// within a second. No round puffs (a cloud of soft round puffs read as cotton balls over
/// the casing, the observer on our build). The data gives each boat bow spray generators
/// that emit only while the stem is within a height window of the sea
/// (`FastGenHeightControl`, `notes/formats/val.md`). Stateless: each particle is gated by
/// the slam where the stem was when it was thrown, read from the sea now (a crest moves
/// little in its life): the water climbing the stem (`U ×` the slope of the sea ahead of
/// it) and the sea's rise there above the hull's mean waterline, so bursts come with the
/// sea, not on a timer, and never pop.
/// `rate` is the frame's particle density (at least 0.1), `strength` the hull wash's.
pub(super) fn bow_bursts(
    w: &OwnedWake,
    seed: u32,
    frame: WashFrame<'_>,
    rate: f32,
    strength: f32,
    track: &mut SeaTrack,
    emit: &mut dyn FnMut(u64, Particle),
) {
    let WashFrame { time, surface, .. } = frame;
    let v = w.speed;
    let l = w.length;
    if v < 0.5 {
        return;
    }
    let fwd = heading_forward(w.heading);
    let side = Vec2::new(-fwd.y, fwd.x);
    let centre = Vec2::new(w.position.x, w.position.z);
    let bow = centre + fwd * stem_ahead(w);
    // The data's speed window: none below it, the low end's scales of opacity, life and
    // size growing to full at its top (`FastGenSpeedControl`); without it our ramp.
    let (drive, [life_scale, size_scale]) =
        match w.bow_spray.and_then(|b| b.speeds.map(|s| (s, b.low))) {
            Some(([lo, hi], low)) => {
                if v < lo {
                    return;
                }
                let f = ((v - lo) / (hi - lo).max(0.01)).clamp(0.0, 1.0);
                let at = |k: f32| k + (1.0 - k) * f;
                (at(low[0]), [at(low[1]), at(low[2])])
            }
            None => (smoothstep(2.0, 7.0, v), [1.0, 1.0]),
        };
    let life = w.bow_spray.map_or(BURST_LIFE, |b| b.life) * life_scale.max(0.05);
    let rate = rate
        * w.bow_spray
            .map_or(1.0, |b| (b.rate / BURST_RATE_REF).clamp(0.1, 4.0));
    // The hull's mean waterline: the sea along its middle half.
    let mean = [-0.25f32, 0.0, 0.25]
        .iter()
        .map(|f| {
            let p = centre + fwd * (f * l);
            surface(p.x, p.y)
        })
        .sum::<f32>()
        / 3.0;
    // The faster the hull, the harder it meets the crest.
    let drive = drive * strength;
    let (interval, count) = (0.002 / rate, (life * rate / 0.002).ceil() as u32 + 1);
    let width = w.beam.min(9.0);
    let scale = (width / 6.0).clamp(0.6, 1.5) * size_scale;
    // The sea along the stem's track, from the slope's base ahead of the stem to behind
    // where the oldest particle was thrown.
    // Distance along the track is measured in metres of headway. Include
    // the lateral sweep in both the sampled slope and the launch position.
    let stem_motion = fwd + side * bow_sweep(w);
    track.fill(
        surface,
        bow,
        stem_motion,
        (-SLOPE_BASE, v * life + SLOPE_BASE),
        TRACK_STEP,
    );
    let ctx = BowBurst {
        w,
        seed,
        frame,
        stem_motion,
        fwd,
        side,
        bow,
        mean,
        drive,
        life,
        width,
        scale,
    };
    for (k, a) in emitted(time, interval, life, count) {
        if let Some(p) = burst_particle(&ctx, track, k, a) {
            emit(6 << 32 | u64::from(k), p);
        }
    }
}

/// What the particles of one hull's bow bursts share.
struct BowBurst<'a> {
    w: &'a OwnedWake,
    seed: u32,
    frame: WashFrame<'a>,
    stem_motion: Vec2,
    fwd: Vec2,
    side: Vec2,
    /// The stem.
    bow: Vec2,
    /// The hull's mean waterline.
    mean: f32,
    /// How hard the hull meets the crest (speed ramp times the wash's strength).
    drive: f32,
    life: f32,
    width: f32,
    scale: f32,
}

/// The bow burst particle in slot `k` at age `a`, or `None` when the sea gives no slam there,
/// it has fallen back into the sea or it is gone.
fn burst_particle(c: &BowBurst<'_>, track: &SeaTrack, k: u32, a: f32) -> Option<Particle> {
    let BowBurst {
        w,
        seed,
        frame,
        stem_motion,
        fwd,
        side,
        bow,
        mean,
        drive,
        life,
        width,
        scale,
    } = *c;
    let WashFrame { tint, surface, .. } = frame;
    let (v, l) = (w.speed, w.length);
    let r = |j| rand3(seed ^ 0x6275_7273, k, j);
    // Where the stem was when this particle was thrown.
    let thrown = bow - stem_motion * (v * a);
    let here = track.at(v * a);
    let rise = here - mean;
    let slope = (track.at(v * a - SLOPE_BASE) - track.at(v * a + SLOPE_BASE)) / (2.0 * SLOPE_BASE);
    // The advancing cheek meets the water harder than the retreating one.
    let sign = if r(0) < 0.5 { 1.0 } else { -1.0 };
    let load = 1.0 + sign * stem_motion.dot(side);
    let slam = smoothstep(BURST_SLAM.0, BURST_SLAM.1, v * slope * load);
    let gate = slam * smoothstep(BURST_RISE.0, BURST_RISE.1, rise) * drive;
    if gate <= 0.01 {
        return None;
    }
    let kind = r(6);
    let t = a / life;
    let wind = Vec2::new(frame.wind.x, frame.wind.z);
    if kind < BURST_VEIL {
        // A thin veil of mist, gone within a second.
        if a > 0.9 {
            return None;
        }
        // Fine mist takes up the wind faster than the solid sheets.
        let out = sign * r(7) * width * (0.22 + 0.45 * a);
        let drift = a - (1.0 - (-3.0 * a).exp()) / 3.0;
        let xz = thrown + side * out - fwd * (0.03 * l * r(2)) + wind * drift;
        let mut p = Particle::new(
            Vec3::new(xz.x, here + 0.8 + 1.5 * a * r(1), xz.y),
            (0.6 + 0.5 * r(3)) * (1.0 + a) * scale,
            SpriteLayer::Puff,
        );
        p.albedo = 0.95 * tint;
        p.opacity = 0.12 * gate * smoothstep(0.0, 0.1, a) * (1.0 - smoothstep(0.3, 0.9, a));
        p.forward = 0.6;
        p.extinction = 0.02;
        p.rotation = TAU * r(5);
        return Some(p);
    }
    // Thrown up and out from either side of the stem (harder in a harder slam), a
    // little forward with the bow.
    let hard = 0.6 + 0.5 * slam;
    // Each has its own share of the life (a burst thins out drop by drop: with one life
    // for all, its last drops hung over the deck as a row of like streaks at one height).
    let t = t / (BURST_OWN_LIFE + (1.0 - BURST_OWN_LIFE) * r(8));
    if t >= 1.0 {
        return None;
    }
    let up = (3.5 + 5.5 * r(1)) * hard;
    let out = (1.5 + 3.0 * r(3)) * hard * load;
    let ahead = 0.25 * v * r(4);
    let fan = kind < BURST_VEIL + BURST_FANS;
    // Integrate horizontal drag relative to moving air. The heavier sheet
    // resists the wind. Use the same velocity for the visible streak.
    let rate = if fan {
        0.35
    } else {
        0.75 + 0.65 * (1.0 - r(2))
    };
    let damp = (-rate * a).exp();
    let travel = (1.0 - damp) / rate;
    let launch = side * (sign * out) + stem_motion * ahead;
    let start = thrown + side * (sign * (0.15 + 0.35 * r(7)) * width * 0.5);
    let xz = start + launch * travel + wind * (a - travel);
    let lift = (-0.6 * a).exp();
    let y = up * (1.0 - lift) / 0.6 - 0.5 * G * a * a;
    let pos = Vec3::new(xz.x, here + 0.2 + y, xz.y);
    // Falls back into the sea: gone where it meets it.
    let sea = surface(xz.x, xz.y);
    if pos.y < sea - 0.1 && a > 0.1 {
        return None;
    }
    let vel2 = launch * damp + wind * (1.0 - damp);
    let vel = Vec3::new(vel2.x, up * lift - G * a, vel2.y);
    let land = smoothstep(-0.1, 0.4, pos.y - sea);
    // The water spreads as it flies, into drops and then mist: wider, thinner, and less
    // of a streak; what falls back thins out faster still.
    let spread = 1.0 + BURST_SPREAD * t;
    let falling = 1.0 - 0.6 * smoothstep(0.0, 5.0, -vel.y);
    let mut p = if fan {
        // A fan of water: a wide streak, breaking up as it flies.
        let mut p = Particle::new(
            pos,
            (0.42 + 0.4 * r(2)) * scale * spread,
            SpriteLayer::Spray,
        );
        p.streak = vel * 0.12 * (1.0 - 0.5 * t);
        p.opacity = 0.75 * gate * (1.0 - smoothstep(0.2, 1.0, t));
        p
    } else {
        // A streak of droplets: the data's 0.2–0.3 m particles, stretched along their
        // flight.
        let mut p = Particle::new(
            pos,
            (0.16 + 0.22 * r(2)) * scale * spread,
            SpriteLayer::Droplets,
        );
        p.streak = vel * 0.07 * (1.0 - 0.6 * t);
        p.opacity = 0.95 * gate * (1.0 - smoothstep(0.3, 1.0, t));
        p
    };
    p.opacity *= smoothstep(0.0, 0.04, a) * land * falling / spread;
    p.albedo = tint;
    p.forward = 0.3;
    // White water scatters light on rather than absorbing it: hardly any shadow on
    // the rest of the burst.
    p.extinction = 0.02;
    p.edge_fade = 0.0;
    Some(p)
}
