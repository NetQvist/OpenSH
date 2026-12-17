//! A hull's cut against the sea (`documentation/rendering/hulls-in-water.md`, "The cut"):
//! its profile ([`HullProfile`]) posed as the hull lies this frame, each slice's keel and
//! deck against the sea as drawn there: how deep the slice is in the water, whether its deck
//! is out, how broad the hull is where the sea cuts it and how fast the deck rises or sinks
//! against the surface. Engine-neutral and stateless: the caller times the crossings
//! (`opensh_present::effects`) and passes the stations to the map ([`HullCutStations`]).

use glam::{Quat, Vec3};

use super::*;

/// Rotation of a hull pose, as the simulation's (`opensh_sim::pose::pose_rotation`):
/// heading about +Y (compass sense, 0 towards −Z), then pitch (bow up) and roll (starboard
/// down) about the hull's own axes.
pub fn hull_rotation(heading: f32, pitch: f32, roll: f32) -> Quat {
    Quat::from_rotation_y(-heading) * Quat::from_rotation_x(pitch) * Quat::from_rotation_z(-roll)
}

/// A hull's pose and motion for its cut (render frame).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HullPose {
    /// The model's origin (the surfaced waterline's reference point).
    pub origin: Vec3,
    /// Compass heading, pitch and roll (radians; [`hull_rotation`]).
    pub heading: f32,
    pub pitch: f32,
    pub roll: f32,
    /// Vertical speed of the origin (m/s, up) and the pitch rate (rad/s, bow rising).
    pub heave_rate: f32,
    pub pitch_rate: f32,
    /// Speed ahead through the water (m/s).
    pub speed: f32,
}

/// One slice of a hull cut against the sea.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SliceCut {
    /// Model z of the slice.
    pub z: f32,
    /// Its keel and deck on the centre line, posed (render frame).
    pub keel: Vec3,
    pub deck: Vec3,
    /// The sea's height there as drawn (render frame y).
    pub sea: f32,
    /// How deep the slice lies in the water: 0 clear of it, 1 wholly under.
    pub immersion: f32,
    /// Half breadth of the hull where the sea cuts it (m; at the deck when wholly under,
    /// at the keel when clear).
    pub half_breadth: f32,
    /// Vertical speed of the deck against the surface (m/s, positive coming out): the
    /// hull's heave and pitch rates at the slice, less the surface's own rise where known.
    pub rise: f32,
}

impl SliceCut {
    /// The deck's height above the sea (m; negative: under).
    pub fn margin(&self) -> f32 {
        self.deck.y - self.sea
    }

    /// The deck stands out of the sea.
    pub fn deck_out(&self) -> bool {
        self.margin() > 0.0
    }
}

/// A hull's cut ([`cut_hull`]); kept between frames to reuse its list.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HullCut {
    /// The profile's slices, stem first (empty: no cut).
    pub slices: Vec<SliceCut>,
    /// The first and last slice where the hull pierces the surface (0 < immersion < 1);
    /// `None`: wholly under or wholly out.
    pub waterline: Option<(usize, usize)>,
    /// How far the tower's top stands above the sea at its middle (m; negative: under).
    pub tower_out: Option<f32>,
    /// Speed ahead through the water (m/s).
    pub speed: f32,
    /// The hull the caller drew from this cut, its stations included (diagnostics:
    /// `--hull-cut`; [`cut_hull`] leaves it).
    pub water: Option<HullWater>,
}

impl HullCut {
    /// Station `k`'s slice ([`STATIONS`], every [`SLICES_PER_STATION`]-th).
    pub fn station(&self, k: usize) -> &SliceCut {
        &self.slices[k * SLICES_PER_STATION]
    }
}

/// The station on each side of slice `i` and the share of the way to the second.
fn stations_round(i: usize) -> (usize, f32) {
    let k = (i / SLICES_PER_STATION).min(STATIONS - 2);
    (
        k,
        (i - k * SLICES_PER_STATION) as f32 / SLICES_PER_STATION as f32,
    )
}

/// Cuts `profile` posed at `pose` against the sea into `out`: `sea(x, z)` is the sea's
/// height as drawn at render-frame (x, z), asked once per station (on the centre line at the
/// model's waterline) and interpolated between them; `sea_rise` is the surface's own rise
/// at each station (m/s) as the hull passes over it, where the caller knows it. Without a
/// complete profile the cut is empty. No allocation once `out` has held a cut.
pub fn cut_hull(
    profile: &HullProfile,
    pose: &HullPose,
    sea_rise: Option<&[f32; STATIONS]>,
    sea: &mut dyn FnMut(f32, f32) -> f32,
    out: &mut HullCut,
) {
    out.slices.clear();
    out.waterline = None;
    out.tower_out = None;
    out.speed = pose.speed;
    if !profile.is_complete() {
        return;
    }
    let turn = hull_rotation(pose.heading, pose.pitch, pose.roll);
    // The axis the hull pitches about (its athwartships axis, after the heading).
    let axis = Quat::from_rotation_y(-pose.heading) * Vec3::X;
    let cx = profile.centre_x;
    let at = |y: f32, z: f32| pose.origin + turn * Vec3::new(cx, y, z);
    let mut seas = [0.0f32; STATIONS];
    for (k, s) in seas.iter_mut().enumerate() {
        let p = at(0.0, profile.slice_z(k * SLICES_PER_STATION));
        *s = sea(p.x, p.z);
    }
    let lerp = |v: &[f32; STATIONS], i: usize| {
        let (k, f) = stations_round(i);
        v[k] + (v[k + 1] - v[k]) * f
    };
    for (i, s) in profile.slices.iter().enumerate() {
        let z = profile.slice_z(i);
        let (keel, deck) = (at(s.keel, z), at(s.deck, z));
        let sea_y = lerp(&seas, i);
        let span = deck.y - keel.y;
        let immersion = if span > 1e-3 {
            ((sea_y - keel.y) / span).clamp(0.0, 1.0)
        } else if sea_y > deck.y {
            1.0
        } else {
            0.0
        };
        let level = s.keel + immersion * (s.deck - s.keel);
        let body = pose.heave_rate + pose.pitch_rate * axis.cross(deck - pose.origin).y;
        let surface = sea_rise.map_or(0.0, |w| lerp(w, i));
        out.slices.push(SliceCut {
            z,
            keel,
            deck,
            sea: sea_y,
            immersion,
            half_breadth: s.half_breadth(level),
            rise: body - surface,
        });
    }
    let pierced = |c: &SliceCut| c.immersion > 0.0 && c.immersion < 1.0;
    let first = out.slices.iter().position(pierced);
    let last = out.slices.iter().rposition(pierced);
    out.waterline = first.zip(last);
    if let Some(t) = profile.tower {
        let mid = 0.5 * (t.front + t.back);
        let n = out.slices.len();
        let i = (((mid - profile.stem) / profile.length() * (n - 1) as f32).round() as usize)
            .min(n - 1);
        out.tower_out = Some(at(t.top, mid).y - out.slices[i].sea);
    }
}
