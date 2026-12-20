//! A hull cut against the sea from its model's profile (`documentation/rendering/hulls-in-water.md`,
//! "The cut"): the drawn-sea cut ([`opensh_render::hullwater::cut_hull`]) for the plan and
//! the waterline, and the stations' decks, vertical speeds and crossings against the calm
//! sea level for the surfacing and diving looks (a boat riding a storm's waves does not
//! surface again with every crest), timed from the boat's calm-water history.

use opensh_render::hullwater::{
    HullCut, HullCutStations, HullPose, HullProfile, HullStation, SETTLE_TIME, SLICES_PER_STATION,
    cut_hull,
};

use super::*;

/// Reuse the last cut and keep water between successive wave samples.
#[derive(Debug, Default, Clone)]
pub(super) struct TrackedCut {
    pub cut: HullCut,
    pub water: opensh_render::hullwater::DeckWater,
}

/// How long a boat's calm-water history reaches back (s): the crossing looks last
/// [`SETTLE_TIME`].
const HISTORY: f64 = SETTLE_TIME as f64 + 2.0;

/// A boat's calm-water pose at a snapshot: the wave heave, pitch and roll left out.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct CalmSample {
    /// Simulation seconds.
    pub t: f64,
    /// Reference-point height (m).
    pub y: f64,
    pub pitch: f64,
    pub roll: f64,
    /// Speed ahead through the water (m/s): a crossing's looks take the speed it had then.
    pub speed: f64,
}

impl CalmSample {
    pub fn of(u: &UnitView, t: f64) -> Self {
        Self {
            t,
            y: u.position.y - u.heave,
            pitch: u.pitch - u.wave_pitch,
            roll: u.roll - u.wave_roll,
            speed: u.speed,
        }
    }

    /// A frame's calm-water pose: the boat `u` posed at `pose` (its wave motion as the
    /// snapshot has it).
    pub fn at(u: &UnitView, pose: &UnitPose, t: f64) -> Self {
        Self {
            t,
            y: pose.position.y - u.heave,
            pitch: pose.pitch - u.wave_pitch,
            roll: pose.roll - u.wave_roll,
            speed: u.speed,
        }
    }

    /// Height above the calm sea level of model point (x, y, z) (heading leaves it).
    fn height(&self, (x, y, z): (f64, f64, f64)) -> f64 {
        let (sp, cp) = self.pitch.sin_cos();
        let (sr, cr) = self.roll.sin_cos();
        self.y + (-x * sr + y * cr) * cp - z * sp
    }

    /// The height's rate per pitch rate at model point (x, y, z).
    fn lever(&self, (x, y, z): (f64, f64, f64)) -> f64 {
        let (sp, cp) = self.pitch.sin_cos();
        let (sr, cr) = self.roll.sin_cos();
        -(-x * sr + y * cr) * sp - z * cp
    }
}

/// A point's last crossing of the calm sea level: when, how fast it went through (m/s, up
/// positive: the slope between the two poses round it), and the boat's speed and pitch then.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Crossing {
    t: f64,
    rate: f64,
    speed: f64,
    pitch: f64,
}

/// A boat's calm-water poses of the last [`HISTORY`] seconds (newest last) and its pitch
/// rate (smoothed as the heave rate, [`HullTrack`]).
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct CalmHistory {
    samples: VecDeque<CalmSample>,
    pitch_rate: f64,
}

impl CalmHistory {
    /// Adds the snapshot's pose (a step back in time forgets the history).
    pub fn push(&mut self, s: CalmSample) {
        match self.samples.back() {
            Some(last) if s.t < last.t => {
                self.samples.clear();
                self.pitch_rate = 0.0;
            }
            Some(last) if s.t <= last.t => {
                // The same snapshot's time again (an order's snapshot within the second).
                self.samples.pop_back();
            }
            Some(last) => {
                let dt = s.t - last.t;
                let rate = (s.pitch - last.pitch) / dt;
                self.pitch_rate += (rate - self.pitch_rate) * (dt / 2.0).min(1.0);
            }
            None => {}
        }
        self.samples.push_back(s);
        while self.samples.front().is_some_and(|f| s.t - f.t > HISTORY) {
            self.samples.pop_front();
        }
    }

    /// When model point `p` last crossed the calm sea level, with `now` the newest pose;
    /// linear between the poses. `None`: not within the history.
    fn crossed(&self, now: &CalmSample, p: (f64, f64, f64)) -> Option<Crossing> {
        let mut after = (now, now.height(p));
        for s in self.samples.iter().rev().filter(|s| s.t < now.t) {
            let h = s.height(p);
            if (h > 0.0) != (after.1 > 0.0) {
                let f = h / (h - after.1);
                let dt = (after.0.t - s.t).max(1e-3);
                return Some(Crossing {
                    t: s.t + (after.0.t - s.t) * f,
                    rate: (after.1 - h) / dt,
                    speed: s.speed + (after.0.speed - s.speed) * f,
                    pitch: s.pitch + (after.0.pitch - s.pitch) * f,
                });
            }
            after = (s, h);
        }
        None
    }
}

/// The model point of station `k`'s deck on the centre line.
fn deck_point(profile: &HullProfile, k: usize) -> (f64, f64, f64) {
    let i = k * SLICES_PER_STATION;
    (
        f64::from(profile.centre_x),
        f64::from(profile.slices[i].deck),
        f64::from(profile.slice_z(i)),
    )
}

/// The stations of a boat (`calm`: its history; `None` for a ship, which neither dives nor
/// surfaces: its decks out, never crossed) from its drawn-sea `cut`, at `time`; `heave_rate`
/// its calm vertical speed, `wet` the piercing part's model-z ends.
pub(super) fn stations(
    profile: &HullProfile,
    cut: &HullCut,
    now: &CalmSample,
    calm: Option<(&CalmHistory, f64)>,
    wet: Option<(f32, f32)>,
    water: Option<(&SeaGrids, DVec3, DVec3)>,
) -> HullCutStations {
    let length = profile.length();
    let wet = wet.map_or([0.0, length], |(a, b)| {
        [
            (a - profile.stem).clamp(0.0, length),
            (b - profile.stem).clamp(0.0, length),
        ]
    });
    let stations = std::array::from_fn(|k| {
        let half_breadth = cut.station(k).half_breadth;
        let p = deck_point(profile, k);
        match calm {
            Some((history, heave_rate)) => {
                let crossing = history.crossed(now, p);
                let deck = now.height(p) as f32;
                // Measure the incident slope on the posed rails. Roll lowers
                // one rail while lifting the other. Keep the centre sample
                // for the calm crossing clocks and the keel cut.
                let cross_wave = water.map_or(0.0, |(sea, origin, right)| {
                    let mid = origin + cut.station(k).deck.as_dvec3();
                    let side = right * f64::from(half_breadth);
                    let difference =
                        surface(Some(sea), mid + side) - surface(Some(sea), mid - side);
                    (0.5 * difference - side.y) as f32
                });
                HullStation {
                    half_breadth,
                    deck,
                    wave: deck - cut.station(k).margin(),
                    cross_wave,
                    retained: [0.0; 2],
                    rise_rate: (heave_rate + history.pitch_rate * now.lever(p)) as f32,
                    crossing_age: crossing.map_or(f32::INFINITY, |c| (now.t - c.t).max(0.0) as f32),
                    crossing_rate: crossing.map_or(0.0, |c| c.rate as f32),
                    crossing_speed: crossing.map_or(0.0, |c| c.speed.max(0.0) as f32),
                    crossing_pitch: crossing.map_or(0.0, |c| c.pitch as f32),
                }
            }
            None => HullStation {
                half_breadth,
                deck: SHIP_DECK,
                crossing_age: f32::INFINITY,
                ..Default::default()
            },
        }
    });
    HullCutStations {
        wet,
        entry_draught: entry_draught(cut, wet, length),
        stations,
    }
}

/// The drawn cut's immersed depth (m, the sea over the keel) behind the wet entry: the
/// deepest over the first tenth of the wet part (the forefoot's run, not the stem's tip).
fn entry_draught(cut: &HullCut, wet: [f32; 2], length: f32) -> f32 {
    let n = cut.slices.len();
    if n < 2 || length <= 0.0 {
        return 0.0;
    }
    let index = |x: f32| ((x / length * (n - 1) as f32).round().max(0.0) as usize).min(n - 1);
    let (a, b) = (index(wet[0]), index(wet[0] + 0.1 * (wet[1] - wet[0])));
    cut.slices[a..=b.max(a)]
        .iter()
        .map(|s| s.sea - s.keel.y)
        .fold(0.0, f32::max)
}

/// Cuts `profile` posed at `pose` against the drawn sea (`sea`, `origin` the render
/// frame's) into `out`.
pub(super) fn cut_against(
    profile: &HullProfile,
    pose: &UnitPose,
    rates: (f64, f64),
    speed: f64,
    origin: DVec3,
    sea: Option<&SeaGrids>,
    out: &mut HullCut,
) {
    let hull_pose = HullPose {
        origin: (pose.position - origin).as_vec3(),
        heading: pose.heading as f32,
        pitch: pose.pitch as f32,
        roll: pose.roll as f32,
        heave_rate: rates.0 as f32,
        pitch_rate: rates.1 as f32,
        speed: speed as f32,
    };
    let mut height = |x: f32, z: f32| {
        let p = origin + DVec3::new(f64::from(x), 0.0, f64::from(z));
        (surface(sea, p) - origin.y) as f32
    };
    cut_hull(profile, &hull_pose, None, &mut height, out);
}

impl CalmHistory {
    /// The smoothed pitch rate (rad/s, bow rising).
    pub fn pitch_rate(&self) -> f64 {
        self.pitch_rate
    }
}
