//! Torpedo launches and running torpedoes seen under water
//! (`documentation/rendering/moving-parts.md`, "Torpedo launches"): the cloud of bubbles the
//! tube blows out at the mouth, the torpedo leaving slanted a little upward, and the trail of
//! fine bubbles every running torpedo leaves from its screws.
//!
//! Engine-neutral and stateless like [`crate::screws`]: the caller (the game) describes each
//! launch of the last seconds and each running torpedo in plain values
//! ([`crate::Renderer::set_launches`]); every bubble is a closed-form function of the
//! launch's age or of the simulation time and seeded random numbers.
//!
//! The bubbles are the data's generators where the game names them (registered with
//! [`crate::Renderer::set_data_effects`]): the boat's eject effect
//! (`wpn_SubTorpedoSys.eject_effect`, `@torpedo_eject`) at the mouth
//! ([`LaunchVisual::eject`]) and each torpedo's own trail generator (the `…_trail` node of its
//! model) along the path its screws took ([`TrailVisual`]). Without them OpenSH's own patch,
//! burst and stream are drawn: *our fit* to the launch observed in the original stock game
//! (an agent playing it, 2026-12-13, `notes/observed/combat/torpedo-camera.md`: at 0 s a small
//! bright patch at the mouth, at 0.25 s a puff, at 0.5 s a burst; at 0.75 s the nose pushes
//! out, slanted upward; at 1.0–1.25 s the whole torpedo is out with a white stream from its
//! tail back to the mouth).

use std::f32::consts::TAU;

use glam::{Quat, Vec3};

use crate::effects::data_effect::{self, DataBitmap, DataEffectId, DataEffects, curve_at};
use crate::effects::particles::{G, Particle, random_dir, scaled, smoothstep};
use crate::effects::rand3;
use crate::effects::sprites::SpriteLayer;
use crate::refill;

/// Seconds after the shot when the torpedo's nose reaches the mouth (observed: it shows
/// at 0.75 s).
pub const EJECT_DELAY: f32 = 0.65;
/// Seconds the torpedo takes from rest in the tube to its running speed (*our fit*: the
/// whole 7 m torpedo out by 1.0–1.25 s, past a camera a few metres off by 1.5 s, so it is
/// at speed almost as soon as it shows).
pub const EJECT_ACCEL: f32 = 0.3;
/// The torpedo leaves this much above the tube's axis (rad, 6°; *our fit*: "slanted
/// upward").
pub const LAUNCH_RISE: f32 = 0.105;
/// Seconds after the shot a launch is drawn at all (its bubbles have faded by then).
pub const LAUNCH_LIFE: f32 = 9.0;
/// Seconds after the shot the torpedo's tail stops feeding the launch's stream (the
/// torpedo is clear of the boat; its own track takes over).
const STREAM_END: f32 = 2.2;
/// Bubbles per second along the stream (*guess*).
const STREAM_RATE: f32 = 45.0;
/// Rise speed of the small bubbles (m/s, as the propeller wash's).
const RISE: f32 = 0.3;

/// Metres the torpedo's nose has gone beyond the tube mouth `age` seconds after the shot
/// at running speed `speed` (m/s): nothing until [`EJECT_DELAY`], then it gathers way over
/// [`EJECT_ACCEL`] seconds and runs on at `speed`. The game draws the torpedo along this
/// path while it leaves.
pub fn travel(age: f32, speed: f32) -> f32 {
    let t = (age - EJECT_DELAY).max(0.0);
    if t < EJECT_ACCEL {
        0.5 * speed * t * t / EJECT_ACCEL
    } else {
        speed * (t - 0.5 * EJECT_ACCEL)
    }
}

/// The way a torpedo leaves a tube whose axis is `axis` (unit, render frame): raised by
/// [`LAUNCH_RISE`] towards the vertical.
pub fn launch_direction(axis: Vec3) -> Vec3 {
    let flat = Vec3::new(axis.x, 0.0, axis.z).normalize_or(Vec3::NEG_Z);
    let (s, c) = LAUNCH_RISE.sin_cos();
    (flat * c + Vec3::Y * s).normalize()
}

/// One torpedo launch.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LaunchVisual {
    /// The tube mouth now (render frame, metres).
    pub mouth: Vec3,
    /// The way the torpedo leaves (unit; [`launch_direction`] of the tube's axis).
    pub direction: Vec3,
    /// Seconds since the shot.
    pub age: f32,
    /// The boat's velocity (m/s): the bubbles stay where the water was.
    pub velocity: Vec3,
    /// The torpedo's running speed (m/s).
    pub speed: f32,
    /// The torpedo's length (m): the stream starts at its tail.
    pub length: f32,
    /// The sea level above (render frame y): bubbles burst there. `None`: no sea.
    pub surface: Option<f32>,
    /// Picks the random variation; keep it fixed for the launch.
    pub seed: u32,
    /// The data's eject effect of the shooter's tubes (`None`: OpenSH's own patch, burst
    /// and stream). Played at the mouth as it was at the shot (the bubbles stay where the
    /// water was), its forward (−Z) along [`Self::direction`].
    pub eject: Option<DataEffectId>,
}

/// A running torpedo's bubble trail: the data's trail generator emitting continuously at its
/// screws since `start`, each bubble born where the screws were then
/// ([`LaunchFrame::track`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrailVisual {
    /// The torpedo's trail generator (registered with the data effects).
    pub effect: DataEffectId,
    /// Simulation seconds now and when the screws started to emit (left the tube, or the
    /// torpedo was first seen): the births lie on a lattice of the simulation time, so
    /// they stay put from frame to frame.
    pub now: f64,
    pub start: f64,
    /// Its path in [`LaunchFrame::track`]: `track[first .. first + count]`.
    pub first: u32,
    pub count: u32,
    /// The sea level above (render frame y): bubbles fade out there. `None`: no sea.
    pub surface: Option<f32>,
    /// Picks the random variation; keep it fixed for the torpedo.
    pub seed: u32,
}

/// Where a torpedo's screws were `ago` seconds before now (render frame).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrackPoint {
    pub ago: f32,
    pub position: Vec3,
}

/// The launches and running torpedoes of one frame ([`crate::Renderer::set_launches`]).
#[derive(Debug, Clone, Copy, Default)]
pub struct LaunchFrame<'a> {
    /// The launches of the last [`LAUNCH_LIFE`] seconds.
    pub launches: &'a [LaunchVisual],
    /// The running torpedoes' bubble trails.
    pub trails: &'a [TrailVisual],
    /// The trails' paths, each newest first (`ago` rising from 0).
    pub track: &'a [TrackPoint],
}

/// Most running torpedoes whose trails are drawn (the game passes the nearest).
pub const MAX_TRAILS: usize = 16;
/// Most path points of one trail.
const MAX_TRACK: u32 = 256;

/// The launches kept between frames.
#[derive(Debug, Clone, Default)]
pub(crate) struct LaunchState {
    pub launches: Vec<LaunchVisual>,
    pub trails: Vec<TrailVisual>,
    pub track: Vec<TrackPoint>,
}

impl LaunchState {
    /// Replaces this copy with `frame` (`None`: no launches), dropping launches out of
    /// their life or with non-finite values and trails whose path is not in the frame;
    /// the buffers are reused.
    pub fn refill(&mut self, frame: Option<&LaunchFrame<'_>>) {
        let launches = frame.map_or(&[][..], |f| f.launches);
        refill::copy_filtered(&mut self.launches, launches, |l| {
            (0.0..LAUNCH_LIFE).contains(&l.age)
                && l.mouth.is_finite()
                && l.direction.is_finite()
                && l.velocity.is_finite()
                && l.speed.is_finite()
        });
        let track = frame.map_or(&[][..], |f| f.track);
        refill::copy_filtered(&mut self.track, track, |p| {
            p.ago.is_finite() && p.position.is_finite()
        });
        // A non-finite point dropped shifts the indices: keep trails only over a clean
        // path.
        let clean = self.track.len() == track.len();
        let trails = frame.map_or(&[][..], |f| f.trails);
        refill::copy_filtered(&mut self.trails, trails, |t| {
            clean
                && t.now.is_finite()
                && t.start.is_finite()
                && t.count > 0
                && t.count <= MAX_TRACK
                && (t.first as usize + t.count as usize) <= track.len()
        });
        self.trails.truncate(MAX_TRAILS);
    }

    pub fn is_empty(&self) -> bool {
        self.launches.is_empty() && self.trails.is_empty()
    }
}

/// The particle groups of the launches and trails (one group per launch and per trail);
/// `data` holds the registered data effects the launches and trails name.
pub(crate) fn particles(
    state: &LaunchState,
    data: &DataEffects,
    density: f32,
) -> Vec<Vec<Particle>> {
    let launches = state.launches.iter().map(|l| {
        let mut group = Vec::new();
        match l.eject.and_then(|id| data.get(id)) {
            Some(effect) => eject(l, data, effect, density, &mut group),
            None => launch(l, density, &mut group),
        }
        group
    });
    let trails = state.trails.iter().map(|t| {
        let mut group = Vec::new();
        let path = &state.track[t.first as usize..(t.first + t.count) as usize];
        trail(t, path, data, density, &mut group);
        group
    });
    launches.chain(trails).filter(|g| !g.is_empty()).collect()
}

/// The data's eject effect of launch `l`: played from the mouth as it was at the shot
/// (left in the water), turned so its forward (−Z) runs along the launch.
fn eject(
    l: &LaunchVisual,
    data: &DataEffects,
    effect: &data_effect::DataEffect,
    density: f32,
    out: &mut Vec<Particle>,
) {
    let rotation = Quat::from_rotation_arc(Vec3::NEG_Z, l.direction.normalize_or(Vec3::NEG_Z));
    let start = out.len();
    data_effect::emit(
        data,
        effect,
        data_effect::DataEmit {
            origin: left_behind(l.mouth, l.velocity, l.age),
            age: l.age,
            scale: 1.0,
            rotation,
            seed: l.seed ^ 0x656a_6563,
            density,
            wind: Vec3::ZERO,
            ceiling: l.surface,
        },
        out,
    );
    // Under water no silver lining towards the sun (*our choice*: the observed cloud shows
    // none, `notes/observed/combat/torpedo-camera.md`, 2026-12-15).
    for p in &mut out[start..] {
        p.forward = 0.0;
    }
}

/// The mean of `keys` over `[0, t]` (8 steps; 1 without keys): what a speed or weight
/// curve has done to a bubble by share `t` of its life.
fn curve_mean(keys: &[[f32; 2]], t: f32) -> f32 {
    if keys.is_empty() || t <= 0.0 {
        return curve_at(keys, 0.0);
    }
    (0..8)
        .map(|k| curve_at(keys, t * (k as f32 + 0.5) / 8.0))
        .sum::<f32>()
        / 8.0
}

/// Where `path` (newest first) was `ago` seconds before now: between its points, beyond
/// its end along its last stretch.
fn path_at(path: &[TrackPoint], ago: f32) -> Vec3 {
    let Some(first) = path.first() else {
        return Vec3::ZERO;
    };
    if ago <= first.ago || path.len() == 1 {
        return first.position;
    }
    for w in path.windows(2) {
        if ago <= w[1].ago {
            let s = (ago - w[0].ago) / (w[1].ago - w[0].ago).max(1e-4);
            return w[0].position.lerp(w[1].position, s);
        }
    }
    let n = path.len();
    let (a, b) = (path[n - 2], path[n - 1]);
    let s = (ago - a.ago) / (b.ago - a.ago).max(1e-4);
    a.position.lerp(b.position, s)
}

/// The sprite layer of a data bitmap (its texture's, else the bubble sprite).
fn layer_of(data: &DataEffects, b: &DataBitmap) -> SpriteLayer {
    b.sprite
        .and_then(|s| data.layers.get(usize::from(s)).copied())
        .unwrap_or(SpriteLayer::Bubble)
}

/// Bubbles of a torpedo trail drawn per data particle ([`trail`]): each is split into this
/// many sprites born as often at this share of its opacity (*our choice*, as the propeller
/// wash's `WASH_SPLIT`: one sprite each leaves the cluster textures legible as single
/// rings and swirls; split, the trail reads as a soft, grainy cloud of fine bubbles).
const TRAIL_SPLIT: u32 = 3;
/// How far a trail bubble drifts across the track (m per √s; *our fit*: the observed trail
/// widens from the torpedo's diameter at the screws to 3–4 diameters about ten torpedo
/// lengths behind, `notes/observed/combat/torpedo-camera.md`).
const TRAIL_SPREAD: f32 = 0.35;

/// The bubbles of a running torpedo's trail: each bitmap of its generator emits at its rate
/// (at most `MaxParticles` alive) on a lattice of the simulation time from `start`, each
/// bubble born where the screws were, rising by its speed and weight, growing and fading
/// over its life by the data's curves.
fn trail(
    t: &TrailVisual,
    path: &[TrackPoint],
    data: &DataEffects,
    density: f32,
    out: &mut Vec<Particle>,
) {
    let Some(effect) = data.get(t.effect) else {
        return;
    };
    let keep = density.clamp(0.0, 1.0);
    if keep <= 0.0 {
        return;
    }
    for (gi, g) in effect.emitters.iter().enumerate() {
        for (bi, b) in g.bitmaps.iter().enumerate() {
            let life_max = b.life + b.life_variation.abs();
            // `MaxParticles` caps the bubbles alive: emitted evenly at most that many a life.
            let cap = if b.max > 0 {
                b.max as f32 / b.life.max(1e-3)
            } else {
                f32::INFINITY
            };
            let rate = b.rate.min(cap) * TRAIL_SPLIT as f32;
            if !(rate > 0.0 && rate.is_finite()) {
                continue;
            }
            let key = t.seed ^ ((gi as u32) << 20) ^ ((bi as u32) << 12) ^ 0x7472_6c00;
            let layer = layer_of(data, b);
            let newest = (t.now * f64::from(rate)).floor() as i64;
            let oldest =
                ((t.now - f64::from(life_max)).max(t.start) * f64::from(rate)).ceil() as i64;
            let wanted = (newest - oldest + 1).clamp(0, 4096);
            for k in (newest - wanted + 1..=newest).rev() {
                let born = k as f64 / f64::from(rate);
                let a = (t.now - born) as f32;
                let i = k as u32;
                let r = |n: u32| rand3(key, i, n);
                // The density setting thins the births evenly; the lattice stays put.
                if r(0) > keep {
                    continue;
                }
                let life = (b.life + b.life_variation * (2.0 * r(1) - 1.0)).max(0.05);
                if !(0.0..life).contains(&a) {
                    continue;
                }
                let s = a / life;
                let base = path_at(path, a);
                let speed = (b.speed + b.speed_variation * (2.0 * r(2) - 1.0)).max(0.0);
                let rise =
                    b.direction.normalize_or(Vec3::Y) * (speed * a * curve_mean(&b.speed_curve, s));
                let wvar = if b.weight_variation.is_finite() {
                    b.weight_variation
                } else {
                    0.0
                };
                let weight = b.weight + wvar * (2.0 * r(3) - 1.0);
                let fall = 0.5 * G * weight * curve_mean(&b.weight_curve, s) * a * a;
                let drift = random_dir(key, i, 4) * (TRAIL_SPREAD * a.sqrt() * r(5));
                let mut pos = base + rise - Vec3::Y * fall + drift;
                let size = (b.size + b.size_variation * (2.0 * r(6) - 1.0)).max(0.0)
                    * curve_at(&b.size_curve, s).max(0.0);
                let fade = at_surface(&mut pos, size, t.surface);
                let opacity = ((b.opacity + b.opacity_variation * (2.0 * r(7) - 1.0))
                    * curve_at(&b.opacity_curve, s)
                    / TRAIL_SPLIT as f32
                    * fade)
                    .clamp(0.0, 1.0);
                if size <= 0.0 || opacity <= 1e-3 {
                    continue;
                }
                let mut p = Particle::new(pos, size, layer);
                p.rotation = b.spin_variation * (2.0 * r(8) - 1.0);
                p.albedo = b.colour_at(s);
                p.opacity = opacity;
                // No silver lining under water (as the eject cloud, [`eject`]).
                p.forward = 0.0;
                p.extinction = 0.3;
                out.push(p);
            }
        }
    }
}

/// Where the water at `p` (render frame) was `a` seconds ago relative to the boat now:
/// the boat moved on, the bubble stayed.
fn left_behind(p: Vec3, velocity: Vec3, a: f32) -> Vec3 {
    p - velocity * a
}

/// Fades a bubble near the sea surface and keeps it below it.
fn at_surface(pos: &mut Vec3, size: f32, surface: Option<f32>) -> f32 {
    let Some(s) = surface else { return 1.0 };
    let top = s - 0.5 * size;
    let fade = 1.0 - smoothstep(top - 1.0, top, pos.y);
    pos.y = pos.y.min(top);
    fade
}

/// The particles of one launch.
fn launch(l: &LaunchVisual, density: f32, out: &mut Vec<Particle>) {
    let age = l.age;
    let seed = l.seed;
    let dir = l.direction;
    // The bright patch at the mouth: compressed air meeting the sea as the tube opens to
    // fire, a small white spot that swells into the puff.
    if age < 0.45 {
        let grow = 0.35 + 1.6 * smoothstep(0.0, 0.4, age);
        let mut p = Particle::new(l.mouth + dir * 0.2, 0.7 * grow, SpriteLayer::Bubble);
        p.albedo = Vec3::splat(0.95);
        p.emissive = Vec3::splat(0.35) * (1.0 - smoothstep(0.1, 0.45, age));
        p.opacity = 0.95 * (1.0 - smoothstep(0.3, 0.45, age));
        p.forward = 0.4;
        p.extinction = 0.1;
        p.occlusion = 0.5;
        out.push(p);
    }
    // The puff and the burst: bubbles blown out of the mouth along the tube and to all
    // sides, slowing in the water, then rising and spreading as they fade.
    for j in 0..scaled(56, density) {
        let r = |k| rand3(seed ^ 0x7075_6666, j, k);
        let born = 0.06 + 0.5 * r(0) * r(0);
        let a = age - born;
        if a <= 0.0 {
            continue;
        }
        let side = random_dir(seed ^ 0x7075_6666, j, 1);
        let out_dir = (dir * (0.8 + 0.8 * r(3)) + side * (0.5 + 0.4 * r(4))).normalize_or(dir);
        let v0 = 1.2 + 2.0 * r(5);
        // Drag: the throw stops within about half a second.
        let tau = 0.35;
        let thrown = out_dir * v0 * tau * (1.0 - (-a / tau).exp());
        let rise = Vec3::Y * (RISE * (0.6 + 0.8 * r(6)) * a);
        let start = left_behind(l.mouth, l.velocity, a);
        let mut pos = start + thrown + rise + side * (0.12 * a);
        let size = (0.25 + 0.3 * r(7)) * (1.0 + 0.9 * smoothstep(0.0, 0.8, a) + 0.15 * a);
        let life = 3.5 + 2.5 * r(8);
        let fade = at_surface(&mut pos, size, l.surface);
        let mut p = Particle::new(pos, size, SpriteLayer::Bubble);
        p.albedo = Vec3::splat(0.92);
        p.opacity =
            0.75 * smoothstep(0.0, 0.08, a) * (1.0 - smoothstep(0.4 * life, life, a)) * fade;
        p.forward = 0.4;
        p.extinction = 0.08;
        p.rotation = TAU * r(9);
        out.push(p);
    }
    // The stream: bubbles shed at the torpedo's tail as it leaves (at the mouth while the
    // tail is still in the tube), left where the water was, rising and thinning.
    let first = EJECT_DELAY;
    let last = age.min(STREAM_END);
    if last <= first {
        return;
    }
    let step = 1.0 / (STREAM_RATE * density.max(0.05));
    let count = (((last - first) / step).ceil() as u32).min(240);
    for k in 0..count {
        let emitted = first + k as f32 * step;
        let a = age - emitted;
        if a < 0.0 {
            continue;
        }
        let r = |n| rand3(seed ^ 0x7374_7265, k, n);
        let tail = (travel(emitted, l.speed) - l.length).max(0.0);
        let jitter = random_dir(seed ^ 0x7374_7265, k, 1) * (0.15 + 0.1 * a);
        let start = left_behind(l.mouth + dir * tail, l.velocity, a);
        let mut pos = start + jitter + Vec3::Y * (RISE * (0.7 + 0.6 * r(2)) * a);
        let size = (0.3 + 0.3 * r(3)) * (1.0 + 0.35 * a);
        let life = 5.0 + 2.0 * r(4);
        let fade = at_surface(&mut pos, size, l.surface);
        let mut p = Particle::new(pos, size, SpriteLayer::Bubble);
        p.albedo = Vec3::splat(0.9);
        p.opacity = 0.6 * smoothstep(0.0, 0.1, a) * (1.0 - smoothstep(0.3 * life, life, a)) * fade;
        p.forward = 0.4;
        p.extinction = 0.06;
        p.rotation = TAU * r(5);
        out.push(p);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn launch_at(age: f32) -> LaunchVisual {
        LaunchVisual {
            mouth: Vec3::new(0.5, -2.0, -30.0),
            direction: launch_direction(Vec3::NEG_Z),
            age,
            velocity: Vec3::ZERO,
            speed: 15.4,
            length: 7.0,
            surface: Some(0.0),
            seed: 7,
            eject: None,
        }
    }

    fn group(age: f32) -> Vec<Particle> {
        let mut out = Vec::new();
        launch(&launch_at(age), 1.0, &mut out);
        out
    }

    /// A trail generator like the stock data's (one bitmap, life 2 s, rising) and a straight
    /// path along −z at 15 m/s, every 0.1 s.
    fn trail_at(now: f64) -> (DataEffects, LaunchState) {
        let bitmap = DataBitmap {
            max: 160,
            life: 2.0,
            rate: 50.0,
            size: 0.4,
            direction: Vec3::Y,
            speed: 0.2,
            weight: -0.1,
            opacity: 0.5,
            ..DataBitmap::default()
        };
        let effect = data_effect::DataEffect {
            emitters: vec![data_effect::DataEmitter {
                life: 0.0,
                bitmaps: vec![bitmap],
                ..data_effect::DataEmitter::default()
            }],
            under_water: true,
        };
        let data = DataEffects {
            effects: vec![effect],
            ..DataEffects::default()
        };
        let track: Vec<TrackPoint> = (0..60)
            .map(|k| TrackPoint {
                ago: k as f32 * 0.1,
                position: Vec3::new(0.0, -10.0, -15.0 * (10.0 - k as f32 * 0.1)),
            })
            .collect();
        let trails = [TrailVisual {
            effect: DataEffectId(0),
            now,
            start: 10.0,
            first: 0,
            count: track.len() as u32,
            surface: Some(0.0),
            seed: 3,
        }];
        let mut state = LaunchState::default();
        state.refill(Some(&LaunchFrame {
            launches: &[],
            trails: &trails,
            track: &track,
        }));
        (data, state)
    }

    #[test]
    fn a_trail_lies_behind_the_screws_rises_and_stays_put() {
        let run = |now: f64| {
            let (data, state) = trail_at(now);
            particles(&state, &data, 1.0).concat()
        };
        // Nothing before the screws leave the tube.
        assert!(run(9.9).is_empty());
        let g = run(14.0);
        // The cap: at most 160 alive (× the split), about rate × life.
        let n = g.len() as u32;
        assert!(n > 200 && n <= 160 * TRAIL_SPLIT, "{n}");
        // Behind the screws (they are at z = −150 now), within the life's run, rising.
        assert!(
            g.iter()
                .all(|p| p.pos.z > -151.0 && p.pos.z < -150.0 + 15.0 * 2.1)
        );
        assert!(g.iter().all(|p| p.pos.y > -10.5 && p.pos.y < 0.0));
        let old: Vec<_> = g.iter().filter(|p| p.pos.z > -130.0).collect();
        assert!(old.iter().map(|p| p.pos.y).sum::<f32>() / old.len() as f32 > -9.9);
        // The same moment gives the same bubbles; half the density about half of them.
        let again = run(14.0);
        assert!(
            g.iter()
                .zip(&again)
                .all(|(a, b)| a.pos == b.pos && a.opacity == b.opacity)
        );
        let (data, state) = trail_at(14.0);
        let half = particles(&state, &data, 0.5).concat().len() as f32 / g.len() as f32;
        assert!((0.4..0.6).contains(&half), "{half}");
    }

    #[test]
    fn the_torpedo_waits_then_gathers_way() {
        assert_eq!(travel(0.0, 15.0), 0.0);
        assert_eq!(travel(EJECT_DELAY, 15.0), 0.0);
        let out = travel(EJECT_DELAY + EJECT_ACCEL, 15.0);
        assert!((out - 0.5 * 15.0 * EJECT_ACCEL).abs() < 1e-4);
        // Then the running speed, continuously.
        let later = travel(EJECT_DELAY + EJECT_ACCEL + 1.0, 15.0);
        assert!((later - out - 15.0).abs() < 1e-3);
        // Observed: the whole torpedo (7 m) out by about 1.25 s.
        let at = travel(1.25, 15.4);
        assert!((5.0..12.0).contains(&at), "{at}");
        // Slanted upward, still forward.
        let d = launch_direction(Vec3::NEG_Z);
        assert!(d.y > 0.05 && d.z < -0.99, "{d}");
    }

    #[test]
    fn a_patch_grows_into_a_burst_and_a_stream_follows() {
        let spread = |g: &[Particle]| {
            let m = launch_at(0.0).mouth;
            g.iter().map(|p| p.pos.distance(m)).fold(0.0, f32::max)
        };
        let g0 = group(0.02);
        assert!(
            !g0.is_empty() && g0.len() < 10,
            "a small patch: {}",
            g0.len()
        );
        let (g1, g2) = (group(0.25), group(0.5));
        assert!(g1.len() > g0.len() && g2.len() > g1.len());
        assert!(spread(&g2) > spread(&g1), "the burst spreads");
        // By 2 s a stream reaches well ahead of the mouth, rising.
        let g = group(2.0);
        let ahead = g
            .iter()
            .map(|p| launch_at(0.0).mouth.z - p.pos.z)
            .fold(0.0, f32::max);
        assert!(ahead > 8.0, "{ahead}");
        // Nothing above the sea; everything gone at the end.
        assert!(g.iter().all(|p| p.pos.y <= 0.0));
        assert!(group(LAUNCH_LIFE).iter().all(|p| p.opacity < 1e-3));
        // Deterministic.
        let (a, b) = (group(1.3), group(1.3));
        assert_eq!(a.len(), b.len());
        assert!(a.iter().zip(&b).all(|(x, y)| x.pos == y.pos));
    }
}
