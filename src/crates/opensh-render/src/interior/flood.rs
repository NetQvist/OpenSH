//! Flood water in a room (`documentation/rendering/interiors.md`, "Flood water"): an
//! enhancement beyond the original (ADR 0009), which draws no water indoors. The water
//! comes from the simulation's flooding of the room's compartment, the share the damage
//! screen reports ([`RoomFlood`]), never more: it fills the compartment's section from the
//! bilge up, so a little water stays under the floor plates. Its surface stays level in the
//! world while the room tilts and sloshes after the hull's roll and pitch ([`Slosh`], on a
//! lattice of game time like the hanging items); drops fall from the ceiling while water
//! comes in, and lamps the water reaches flicker and go out. What a frame draws is a
//! [`RoomWater`] for the room-water pass (`pass::room_water`).

use std::collections::VecDeque;

use glam::Vec2;
use opensh_assets::interior::Lamp;

use super::*;

/// Most falling drops a frame draws (the room-water pass's array).
pub const MAX_DRIPS: usize = 6;

/// Share of the compartment's section height below the floor plates (*our choice*,
/// historical: a Type VII's control room deck stands about a quarter of the pressure
/// hull's diameter above its bottom). The section is a circle whose top is the room's
/// ceiling over the first eye.
const FLOOR_SHARE: f32 = 0.25;
/// Height above the water that is wet (m; *our choice*: a splash's reach on the walls).
const WET_BAND: f32 = 0.15;
/// How much of the lag between the hull's attitude and the water the surface shows
/// (*our choice*: a first sloshing mode's tilt, gentler than the whole lag).
const SLOSH_GAIN: f32 = 0.6;
/// Damping ratio of the slosh (*our choice*: it rocks a few times and settles).
const SLOSH_DAMPING: f32 = 0.06;
/// The slosh's step on its lattice of game time (s).
const SLOSH_STEP: f64 = 1.0 / 60.0;
/// Seconds of the hull's motion the slosh remembers (a room not shown catches up over it).
const SLOSH_MEMORY: f64 = 30.0;
/// Shallowest water the sloshing frequency is taken at (m).
const MIN_SLOSH_DEPTH: f32 = 0.05;
/// The ripples' clock repeats after this many seconds (the shader's ripples fit it).
const RIPPLE_PERIOD: f64 = 600.0;
/// Lamps flicker from this height above the water (m; *our choice*); under it they short.
const FLICKER_REACH: f32 = 0.5;
/// Flicker steps per second (*our choice*).
const FLICKER_RATE: f64 = 12.0;
/// The room's light at its darkest with every lamp out, as a share (*our choice*: the
/// light maps carry the lamps' light, so the room dims with them; gauges stay readable).
const DARK_ROOM: f32 = 0.35;
/// Drop places along the room (*our choice*).
const DRIP_PLACES: usize = MAX_DRIPS;
/// A ring on the water lasts this long after a drop falls in (s).
const RING_LIFE: f32 = 1.6;
/// The room's light on the water against its light maps' mean level (*our choice*: the
/// water lies in the lit middle of the room, as the crew stands, `CREW_LIGHT`).
const WATER_LIGHT: f32 = 2.0;
/// Gravity (m/s²).
const G: f32 = 9.81;

/// The flooding of a room's compartment as the simulation reports it (the damage screen's
/// figures; `opensh_present::room_flood`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RoomFlood {
    /// Water in the room's compartment, share of its floodable volume 0..1.
    pub share: f32,
    /// Water is coming in.
    pub leaking: bool,
}

/// A falling drop and the ring it left on the water.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Drip {
    /// The drop's centre (world), while it hangs or falls.
    pub drop: Option<Vec3>,
    /// Where the last drop fell into the water (world) and how long ago (s).
    pub ring: Option<(Vec3, f32)>,
}

/// The water of a room in a frame (world space of the frame), for the room-water pass.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RoomWater {
    /// A point of the surface.
    pub point: Vec3,
    /// The surface's up (unit).
    pub normal: Vec3,
    /// Height above the surface that shows wet (m; 0 while the water is under the floor).
    pub wet_band: f32,
    /// The ripples' clock (s, repeats after [`RIPPLE_PERIOD`]).
    pub clock: f32,
    /// The room's light on the water and on what it mirrors (linear RGB, the radiance of a
    /// white surface lit as the room's light maps light it on average).
    pub light: Vec3,
    /// Falling drops (only while water comes in).
    pub drips: [Drip; MAX_DRIPS],
}

/// A place drops fall from.
#[derive(Debug, Clone, Copy, PartialEq)]
struct DripSource {
    /// On the ceiling (room space).
    at: Vec3,
    /// The floor under it (room y).
    floor: f32,
    /// Seconds between drops.
    period: f32,
    /// Phase (s).
    phase: f32,
}

/// What the water needs of a room's shape (room space), from its triangles at rest.
#[derive(Debug, Clone, PartialEq, Default)]
pub(super) struct RoomShape {
    /// The floor under the first eye.
    floor: f32,
    /// The ceiling over it.
    ceiling: f32,
    /// Middle of the room's box (x, z).
    centre: Vec2,
    /// The box's width (x) and length (z).
    size: Vec2,
    sources: Vec<DripSource>,
}

impl RoomShape {
    /// The shape of `room`: floor and ceiling straight under and over the first eye (the
    /// room's origin), the drop places on the ceiling along the room's middle.
    pub(super) fn of(room: &Interior) -> RoomShape {
        let mut tris = Vec::new();
        for (i, part) in room.model.parts.iter().enumerate() {
            if room.billboards.contains(&i) {
                continue;
            }
            let m = &part.mesh;
            for t in m.indices.chunks_exact(3) {
                let v = |k: usize| {
                    m.positions
                        .get(t[k] as usize)
                        .map(|&p| part.transform.transform_point3(p))
                };
                if let (Some(a), Some(b), Some(c)) = (v(0), v(1), v(2)) {
                    tris.push([a, b, c]);
                }
            }
        }
        let (lo, hi) = tris.iter().flatten().fold(
            (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)),
            |(lo, hi), &p| (lo.min(p), hi.max(p)),
        );
        if tris.is_empty() || !(lo.is_finite() && hi.is_finite()) {
            return RoomShape::default();
        }
        let (floor, ceiling) = span_at(&tris, 0.0, 0.0, 0.0);
        let floor = floor.unwrap_or(lo.y);
        let ceiling = ceiling.unwrap_or(hi.y).max(floor + 0.5);
        let centre = Vec2::new(lo.x + hi.x, lo.z + hi.z) * 0.5;
        let size = Vec2::new(hi.x - lo.x, hi.z - lo.z).max(Vec2::splat(0.5));
        let sources = (0..DRIP_PLACES)
            .filter_map(|k| {
                let u = (k as f32 + 0.5) / DRIP_PLACES as f32 - 0.5;
                let x = centre.x + (hash(k as u32, 1) - 0.5) * 0.4 * size.x;
                let z = centre.y + u * 0.7 * size.y;
                let y0 = 0.5 * (floor + ceiling);
                let (down, up) = span_at(&tris, x, y0, z);
                Some(DripSource {
                    at: Vec3::new(x, up?, z),
                    floor: down.unwrap_or(floor),
                    period: 0.8 + 1.4 * hash(k as u32, 2),
                    phase: 3.0 * hash(k as u32, 3),
                })
            })
            .collect();
        RoomShape {
            floor,
            ceiling,
            centre,
            size,
            sources,
        }
    }

    /// The section's diameter and bottom (room y).
    fn section(&self) -> (f32, f32) {
        let d = (self.ceiling - self.floor) / (1.0 - FLOOR_SHARE);
        (d, self.ceiling - d)
    }

    /// The water's height (room y) at a share of the section filled.
    pub(super) fn level(&self, share: f32) -> f32 {
        let (d, bottom) = self.section();
        bottom + d * fill_height(share)
    }
}

/// The nearest triangle below and above `(x, y, z)` on the vertical line through it.
fn span_at(tris: &[[Vec3; 3]], x: f32, y: f32, z: f32) -> (Option<f32>, Option<f32>) {
    let (mut down, mut up) = (None::<f32>, None::<f32>);
    for t in tris {
        let Some(h) = vertical_hit(t, x, z) else {
            continue;
        };
        if h < y {
            down = Some(down.map_or(h, |d| d.max(h)));
        } else {
            up = Some(up.map_or(h, |u| u.min(h)));
        }
    }
    (down, up)
}

/// The height where the vertical line through `(x, z)` crosses triangle `t`.
fn vertical_hit(t: &[Vec3; 3], x: f32, z: f32) -> Option<f32> {
    let [a, b, c] = *t;
    let (e1, e2, p) = (
        Vec2::new(b.x - a.x, b.z - a.z),
        Vec2::new(c.x - a.x, c.z - a.z),
        Vec2::new(x - a.x, z - a.z),
    );
    let det = e1.perp_dot(e2);
    if det.abs() < 1e-9 {
        return None;
    }
    let v = p.perp_dot(e2) / det;
    let w = e1.perp_dot(p) / det;
    (v >= 0.0 && w >= 0.0 && v + w <= 1.0).then_some(a.y + v * (b.y - a.y) + w * (c.y - a.y))
}

/// The water's height in a circular section, as a share of its diameter, when `share` of
/// the section's area is filled (the segment's area inverted by bisection).
pub(super) fn fill_height(share: f32) -> f32 {
    let s = share.clamp(0.0, 1.0);
    // Area share of a segment of central angle θ: (θ − sin θ) / 2π; height (1 − cos θ/2) / 2.
    let (mut lo, mut hi) = (0.0f32, std::f32::consts::TAU);
    for _ in 0..40 {
        let mid = 0.5 * (lo + hi);
        if (mid - mid.sin()) / std::f32::consts::TAU < s {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let theta = 0.5 * (lo + hi);
    0.5 * (1.0 - (0.5 * theta).cos())
}

/// A value 0..1 from two integers (deterministic).
fn hash(a: u32, b: u32) -> f32 {
    let mut h = a.wrapping_mul(0x9E37_79B9) ^ b.wrapping_mul(0x85EB_CA6B);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^= h >> 15;
    (h >> 8) as f32 / (1u32 << 24) as f32
}

/// The water's tilt against the hull's motion: a damped oscillator per axis whose rest is
/// the world's level, stepped on a lattice of game time over the hull's recorded attitude
/// (like the hanging items, `InteriorPose`): the same at a game time whether the room was
/// shown all along or not.
#[derive(Debug, Clone, Default)]
pub(super) struct Slosh {
    /// The hull's attitude over the last [`SLOSH_MEMORY`]: (game time, attitude).
    log: VecDeque<(f64, HullAttitude)>,
    /// Tilt (scaled axis about the room's x and z) and its rate.
    angle: Vec2,
    rate: Vec2,
    /// The last step run (index: time / [`SLOSH_STEP`]).
    stepped: Option<i64>,
}

/// The tilt that holds a surface level in the world, in the room's frame (scaled axis
/// about x and z), for the hull's attitude.
fn level_tilt(hull: HullAttitude) -> Vec2 {
    let up = hull.rotation().inverse() * Vec3::Y;
    let t = Quat::from_rotation_arc(Vec3::Y, up).to_scaled_axis();
    Vec2::new(t.x, t.z)
}

impl Slosh {
    /// Records the hull's attitude at game time `time` (every frame, shown or not).
    pub(super) fn record(&mut self, time: f64, hull: HullAttitude) {
        if !time.is_finite() {
            return;
        }
        match self.log.back_mut() {
            Some(last) if last.0 >= time => {
                if (last.0 - time).abs() < 1e-12 {
                    last.1 = hull;
                }
            }
            _ => self.log.push_back((time, hull)),
        }
        while self.log.len() > 2
            && self
                .log
                .get(1)
                .is_some_and(|(t, _)| *t < time - SLOSH_MEMORY - 1.0)
        {
            self.log.pop_front();
        }
    }

    fn hull_at(&self, time: f64) -> HullAttitude {
        let i = self.log.partition_point(|(t, _)| *t <= time);
        match (
            i.checked_sub(1).and_then(|j| self.log.get(j)),
            self.log.get(i),
        ) {
            (Some(&(ta, a)), Some(&(tb, b))) if tb > ta => {
                let w = ((time - ta) / (tb - ta)) as f32;
                HullAttitude {
                    roll: a.roll + (b.roll - a.roll) * w,
                    pitch: a.pitch + (b.pitch - a.pitch) * w,
                }
            }
            (Some(&(_, a)), _) => a,
            (None, Some(&(_, b))) => b,
            (None, None) => HullAttitude::default(),
        }
    }

    /// Steps up to game time `time` at the natural frequencies `omega` (rad/s, about the
    /// room's x and z) and returns the surface's tilt in the room's frame.
    pub(super) fn update(&mut self, time: f64, omega: Vec2) -> Vec2 {
        if !time.is_finite() {
            return self.angle;
        }
        let lattice = |t: f64| (t / SLOSH_STEP).floor() as i64;
        let target = lattice(time);
        let memory = (SLOSH_MEMORY / SLOSH_STEP) as i64;
        let first = self.log.front().map_or(target, |(t, _)| lattice(*t));
        let mut k = match self.stepped {
            Some(k) if target - k <= memory && k <= target => k,
            _ => {
                let k = (target - memory).max(first).min(target);
                self.angle = level_tilt(self.hull_at(k as f64 * SLOSH_STEP));
                self.rate = Vec2::ZERO;
                k
            }
        };
        let h = SLOSH_STEP as f32;
        while k < target {
            k += 1;
            let aim = level_tilt(self.hull_at(k as f64 * SLOSH_STEP));
            let accel =
                -omega * omega * (self.angle - aim) - 2.0 * SLOSH_DAMPING * omega * self.rate;
            self.rate += accel * h;
            self.angle += self.rate * h;
        }
        self.stepped = Some(target);
        let aim = level_tilt(self.hull_at(time));
        aim + (self.angle - aim) * SLOSH_GAIN
    }
}

/// A room's flood water: its shape and the slosh.
#[derive(Debug, Clone, Default)]
pub(super) struct FloodState {
    pub shape: RoomShape,
    pub slosh: Slosh,
    /// The luminance of the room's light maps' mean (`room_light_level`).
    pub baked: f32,
}

/// What the flood does to a frame of the room.
#[derive(Debug, Clone, PartialEq, Default)]
pub(super) struct FloodFrame {
    /// The water to draw (`None`: no water).
    pub water: Option<RoomWater>,
    /// Each lamp's light 0..1 (empty: all at 1).
    pub lamps: Vec<f32>,
    /// The room's light as a share (the lamps' mean).
    pub room: f32,
}

impl FloodState {
    /// The water and the lamps' light at game time `time` for `flood`, the room tilted to
    /// world by `world`; the water's light is the room's `ambient` as its light maps
    /// shape it.
    pub(super) fn frame(
        &mut self,
        flood: RoomFlood,
        (time, world): (f64, Mat4),
        lamps: &[Lamp],
        ambient: Vec3,
    ) -> FloodFrame {
        let share = if flood.share.is_finite() {
            flood.share.clamp(0.0, 1.0)
        } else {
            0.0
        };
        if share <= 0.0 && !flood.leaking {
            return FloodFrame {
                room: 1.0,
                ..FloodFrame::default()
            };
        }
        let s = &self.shape;
        let level = s.level(share);
        let (_, bottom) = s.section();
        let depth = (level - bottom).max(MIN_SLOSH_DEPTH);
        let omega = |l: f32| {
            let k = std::f32::consts::PI / l.max(0.5);
            (G * k * (k * depth).tanh()).sqrt()
        };
        // Tilt about x rocks the water along the room's length (z), about z across it.
        let tilt = self
            .slosh
            .update(time, Vec2::new(omega(s.size.y), omega(s.size.x)));
        let up_room = Quat::from_scaled_axis(Vec3::new(tilt.x, 0.0, tilt.y)) * Vec3::Y;
        let normal = world.transform_vector3(up_room).normalize_or(Vec3::Y);
        let point = world.transform_point3(Vec3::new(s.centre.x, level, s.centre.y));
        let above_floor = level > s.floor;
        let mut drips = [Drip::default(); MAX_DRIPS];
        if flood.leaking {
            for (d, src) in drips.iter_mut().zip(&s.sources) {
                *d = drip(src, time, world, (point, normal), level > src.floor);
            }
        }
        let levels: Vec<f32> = lamps
            .iter()
            .enumerate()
            .map(|(i, l)| lamp_level(l.position.y - level, i, time))
            .collect();
        let room = if levels.is_empty() {
            1.0
        } else {
            let mean = levels.iter().sum::<f32>() / levels.len() as f32;
            DARK_ROOM + (1.0 - DARK_ROOM) * mean
        };
        FloodFrame {
            water: Some(RoomWater {
                point,
                normal,
                wet_band: if above_floor { WET_BAND } else { 0.0 },
                clock: time.rem_euclid(RIPPLE_PERIOD) as f32,
                light: ambient * self.baked * WATER_LIGHT * room,
                drips,
            }),
            lamps: levels,
            room,
        }
    }
}

/// One drop place at game time `time`: the drop hangs on the ceiling, then falls to the
/// water (or the floor) and leaves a ring where water is.
fn drip(src: &DripSource, time: f64, world: Mat4, plane: (Vec3, Vec3), wet: bool) -> Drip {
    let start = world.transform_point3(src.at);
    let floor = world
        .transform_point3(Vec3::new(src.at.x, src.floor, src.at.z))
        .y;
    let (p, n) = plane;
    let surface = if n.y.abs() > 1e-3 {
        p.y - ((start.x - p.x) * n.x + (start.z - p.z) * n.z) / n.y
    } else {
        floor
    };
    let end = if wet { surface.max(floor) } else { floor };
    let drop_height = (start.y - end).max(0.0);
    let fall = (2.0 * drop_height / G).sqrt();
    let period = src.period.max(fall + 0.2);
    let u = (time + f64::from(src.phase)).rem_euclid(f64::from(period)) as f32;
    let hang = period - fall;
    let drop = if u < hang {
        // A bead growing on the ceiling.
        (u > 0.4 * hang).then(|| start - Vec3::Y * 0.01)
    } else {
        let t = u - hang;
        Some(start - Vec3::Y * (0.5 * G * t * t).min(drop_height))
    };
    let ring = (wet && u < RING_LIFE).then(|| (Vec3::new(start.x, end, start.z), u));
    Drip { drop, ring }
}

/// A lamp's light 0..1 when it stands `above` metres over the water: steady out of reach,
/// flickering as the water nears it (more often the nearer), out once under it. A function
/// of the game time only.
pub(super) fn lamp_level(above: f32, lamp: usize, time: f64) -> f32 {
    if above <= 0.0 {
        return 0.0;
    }
    if above >= FLICKER_REACH {
        return 1.0;
    }
    let near = 1.0 - above / FLICKER_REACH;
    let step = (time * FLICKER_RATE).floor() as i64 as u32;
    let i = lamp as u32;
    if hash(step, i.wrapping_mul(7) + 11) < 0.6 * near {
        0.1
    } else {
        1.0 - 0.3 * near * hash(step, i.wrapping_mul(7) + 12)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The water rises with the share as a circle's segment fills: none at 0, the middle at
    /// half, the top when full; the first fifth stays under the floor plates (never more
    /// water on screen than the damage screen reports).
    #[test]
    fn the_water_fills_the_section_from_the_bilge_up() {
        assert!(fill_height(0.0) < 1e-3);
        assert!((fill_height(0.5) - 0.5).abs() < 1e-3);
        assert!((fill_height(1.0) - 1.0).abs() < 1e-3);
        let mut last = 0.0;
        for i in 1..=20 {
            let h = fill_height(i as f32 / 20.0);
            assert!(h > last, "rises with the share");
            last = h;
        }
        let shape = RoomShape {
            floor: -1.6,
            ceiling: 0.8,
            ..RoomShape::default()
        };
        assert!(
            shape.level(0.15) < shape.floor,
            "a little water stays in the bilge"
        );
        assert!(shape.level(0.3) > shape.floor);
        assert!((shape.level(1.0) - shape.ceiling).abs() < 1e-3);
    }

    /// A lamp burns steadily out of the water's reach, flickers as the water nears it (by
    /// the game time alone) and is out under it.
    #[test]
    fn lamps_flicker_as_the_water_reaches_them() {
        assert_eq!(lamp_level(2.0, 0, 10.0), 1.0);
        assert_eq!(lamp_level(-0.1, 0, 10.0), 0.0);
        let levels: Vec<f32> = (0..200)
            .map(|i| lamp_level(0.05, 3, i as f64 * 0.1))
            .collect();
        assert!(levels.iter().any(|&l| l < 0.2) && levels.iter().any(|&l| l > 0.6));
        assert_eq!(
            levels[17],
            lamp_level(0.05, 3, 1.7),
            "the same at the same time"
        );
    }

    /// The slosh at a game time is the same whether the room was drawn every frame or only
    /// then (the camera never feeds the water), and settles level in the world.
    #[test]
    fn the_slosh_follows_the_game_not_the_frames() {
        let hull = |i: usize| HullAttitude {
            roll: if i > 60 { 0.1 } else { 0.0 },
            pitch: 0.02 * (i as f32 * 0.05).sin(),
        };
        let omega = Vec2::new(1.5, 2.5);
        let (mut every, mut once) = (Slosh::default(), Slosh::default());
        for i in 0..300 {
            let t = i as f64 / 60.0;
            every.record(t, hull(i));
            once.record(t, hull(i));
            every.update(t, omega);
        }
        let t = 299.0 / 60.0;
        let (a, b) = (every.update(t, omega), once.update(t, omega));
        assert!((a - b).length() < 1e-5, "{a} vs {b}");
        // Held still long after: level in the world.
        let mut still = Slosh::default();
        for i in 0..2400 {
            still.record(i as f64 / 60.0, hull(100));
        }
        let tilt = still.update(2399.0 / 60.0, omega);
        assert!((tilt - level_tilt(hull(100))).length() < 1e-3);
    }

    /// The pass's shader uses the same ripple period and drip count.
    #[test]
    fn the_shader_agrees_on_the_constants() {
        let wgsl = include_str!("../../shaders/room_water.wgsl");
        assert!(wgsl.contains(&format!("RIPPLE_PERIOD: f32 = {RIPPLE_PERIOD:.1};")));
        assert!(wgsl.contains(&format!("MAX_DRIPS: u32 = {MAX_DRIPS}u;")));
    }
}
