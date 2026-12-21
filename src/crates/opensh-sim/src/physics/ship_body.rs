//! A ship's buoyant body: her heave, trim and list from her sections' buoyancy against her
//! weight and the water her damage puts in her (part of [`super`]; model in
//! `documentation/simulation/damage-ships.md`, "Posture", "Buoyant body" and "Sinking motion").
//!
//! The hull is the six sections of a boat ([`super::vertical::hull_sections`]), each with
//! its share of the displaced volume and of the waterplane. A section's buoyancy grows
//! with its own draught, the sea standing at its place on the hull's calm pose, from
//! nothing (lifted out) to the hull's volume up to her deck at that place (deck under): the
//! displaced volume plus the waterplane times the immersion change, held between those
//! ([`section_volume`]). The section places are spread so that their moment of inertia is
//! the waterplane's ([`BuoyantHull::of_ship`]): she trims as her hydrostatics say. The
//! damage's load points ([`crate::damage::Loads`]: the water of her zones and compartments,
//! each at its own place) weigh where they lie, so she settles, trims and lists by where the
//! water is; a hull with no water carries no load and rests exactly where she floats. The
//! list answers the righting lever of the wall-sided formula with her effective
//! metacentric height ([`righting_lever`]): past the deck edge it falls away and she rolls
//! over, so a capsize comes out of the body as settling, trim and a plunge do. Once every
//! section is under she keeps the buoyancy of her whole volume and goes down if she is
//! heavier, against her up-and-down resistance (the `.sim`'s `UD` lines, as the boats').
//!
//! A broken ship's halves are bodies of the same kind with four samples
//! ([`BuoyantHull::piece`]). Plain `f64` in a fixed order: deterministic; each body steps
//! alone (one unit's body never reads another's).

use super::model::{self, G};
use super::vertical;
use super::waves::{RHO, ROLL_GYRADIUS};
use super::{Body, HullResponse, Row, ShipParams};
use crate::damage::{Loads, ShipModel};

/// The most samples a body has (a ship's six sections; a piece's four).
pub const MAX_SAMPLES: usize = vertical::HULL_SECTIONS;

/// The body's damping ratios (share of critical) in heave, pitch and roll: the sea's
/// radiation damping of the calm pose, which settles a flooding hull without rocking
/// (heave and pitch *guess*; the wave offset keeps its own lighter damping,
/// `waves::DAMPING`). Roll critical, so the list follows her water without swinging past
/// it: the water's free surface comes and goes as a holed compartment fills (the static
/// list then jumps by several degrees), and a lighter damping let the list overshoot to
/// past her deck edge (*our fit*: a large cargo ship survives one torpedo,
/// `tests/it/damage.rs`).
pub const BODY_DAMPING: [f64; 3] = [0.5, 0.5, 1.0];

/// The righting lever holds this angle past the deck edge (rad; the deck edge's own angle
/// from the freeboard left, `atan(2f/B)`), and beyond it the hull rolls over (the static
/// model's capsize margin, `damage::ship::CAPSIZE_MARGIN`, *guess*).
pub const VANISHING_MARGIN: f64 = crate::damage::ship::CAPSIZE_MARGIN;

/// Least size of the capsizing lever beyond the vanishing angle, as a share of the beam
/// (*ours*: a hull with little stability left still rolls over once past it, and lies keel
/// up at 180°).
pub const CAPSIZE_LEVER_SHARE: f64 = 0.02;

/// The vertical resistance coefficients `[afloat, under]` of a hull whose `.sim` gives
/// none (as the boats', `vertical_step::UD_FALLBACK`).
pub const UD_FALLBACK: [f64; 2] = [0.1, 0.15];

/// A ship's vertical resistance coefficients `[afloat, under]`: her `.sim`'s surfaced and
/// submerged `UD` lines (*data*), [`UD_FALLBACK`] where it gives none (as the boats').
pub fn ud_lines(p: &super::ShipParams) -> [f64; 2] {
    let up = if p.drag_surfaced.ud > 0.0 {
        p.drag_surfaced.ud
    } else {
        UD_FALLBACK[0]
    };
    let down = if p.drag_submerged.ud > 0.0 {
        p.drag_submerged.ud
    } else {
        UD_FALLBACK[1].max(up)
    };
    [up, down]
}

/// One sample of a body: where it lies and what it carries.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct BodySample {
    /// Metres forward of the body's reference point.
    pub place: f64,
    /// Its share of the volume and the waterplane.
    pub share: f64,
    /// Its deck above the floating line (m).
    pub freeboard: f64,
}

/// A hull as its buoyant body sees it (SI: kg, m, m², m³, m⁴).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BuoyantHull {
    /// Mass (kg): the `.sim`'s.
    pub mass: f64,
    /// Displaced volume floating light (m³).
    pub volume: f64,
    /// Waterplane area (m²).
    pub waterplane: f64,
    /// Draught (m).
    pub draught: f64,
    /// Beam (m).
    pub beam: f64,
    /// Length (m).
    pub length: f64,
    /// Freeboard amidships (m): the deck edge's height above the floating line.
    pub freeboard: f64,
    /// Transverse metacentric radius floating light (m).
    pub bm: f64,
    /// The samples (the first `count`).
    pub samples: [BodySample; MAX_SAMPLES],
    /// How many samples it has.
    pub count: usize,
    /// Vertical resistance coefficients `[afloat, under]` (`.sim` `UD` lines).
    pub ud: [f64; 2],
}

impl BuoyantHull {
    /// The body of a ship whose flooding model is `m`, her forward three sections carrying
    /// `forward` of her length (the centre of gravity's place, `HullSteer::forward`), her
    /// vertical resistance `ud`: the six sections ([`vertical::hull_sections`]) at places
    /// stretched about her centre of gravity so that their moment of inertia is her
    /// waterplane's (`BML · V`, *ours*: the sections then trim her as her hydrostatics do),
    /// held inside the hull; each with the deck at its place ([`ShipModel::deck_at`]).
    pub fn of_ship(m: &ShipModel, forward: f64, ud: [f64; 2]) -> Self {
        let length = m.length;
        let base = vertical::hull_sections(length, forward);
        let cg = (forward.clamp(0.05, 0.95) - 0.5) * length;
        let second: f64 = base.iter().map(|s| s.share * s.place * s.place).sum();
        let inertia = m.bml * m.volume;
        let far = base.iter().map(|s| s.place.abs()).fold(0.0, f64::max);
        let most = if far > 0.0 {
            (0.5 * length - cg.abs()) / far
        } else {
            1.0
        };
        let stretch = if second > 0.0 && m.waterplane > 0.0 {
            (inertia / (m.waterplane * second))
                .sqrt()
                .clamp(0.5, most.max(0.5))
        } else {
            1.0
        };
        let mut samples = [BodySample::default(); MAX_SAMPLES];
        for (out, s) in samples.iter_mut().zip(base) {
            let place = cg + s.place * stretch;
            *out = BodySample {
                place,
                share: s.share,
                freeboard: (m.deck_at(place) - m.draft).max(0.0),
            };
        }
        Self::with(m, 1.0, samples, base.len(), ud)
    }

    /// The body of a piece of the ship `m` broken in two: `length` m of her hull centred
    /// `centre` m forward of her reference point, with its length's share of her mass,
    /// volume and waterplane, and four samples at the eighths of its length (*reference*:
    /// a piece floats on four samples), placed from its own centre.
    pub fn piece(m: &ShipModel, centre: f64, length: f64, ud: [f64; 2]) -> Self {
        let length = length.clamp(1.0, m.length);
        let share = length / m.length.max(1e-9);
        let mut samples = [BodySample::default(); MAX_SAMPLES];
        for (k, out) in samples.iter_mut().take(4).enumerate() {
            let place = (k as f64 - 1.5) * 0.25 * length;
            *out = BodySample {
                place,
                share: 0.25,
                freeboard: (m.deck_at(centre + place) - m.draft).max(0.0),
            };
        }
        Self {
            length,
            ..Self::with(m, share, samples, 4, ud)
        }
    }

    fn with(
        m: &ShipModel,
        share: f64,
        samples: [BodySample; MAX_SAMPLES],
        count: usize,
        ud: [f64; 2],
    ) -> Self {
        Self {
            mass: (m.displacement * 1000.0 * share).max(1.0),
            volume: m.volume * share,
            waterplane: m.waterplane * share,
            draught: m.draft,
            beam: m.beam,
            length: m.length,
            freeboard: m.freeboard,
            bm: m.bm,
            samples,
            count,
            ud,
        }
    }

    /// The hull of a ship still afloat: her sections keep the wall-sided buoyancy past
    /// their decks. Over a dipped deck the sea comes in only through its openings (the
    /// flooding's deck flows, weight in her compartments) while the hull above her bulkhead
    /// deck still displaces, and her loss is judged on her pose by the static model's own
    /// rules (`damage::ship::Flood::loss`: the plunge with a share of her decks under, the
    /// founder with her freeboard gone); the body then settles where the static balance
    /// does (*ours*). Once she is lost her hull is open and each section's buoyancy ends at
    /// its deck, so she goes down.
    pub fn decks_closed(mut self) -> Self {
        for s in &mut self.samples[..self.count.min(MAX_SAMPLES)] {
            s.freeboard = f64::MAX;
        }
        self
    }

    /// The samples.
    pub fn samples(&self) -> &[BodySample] {
        &self.samples[..self.count.min(MAX_SAMPLES)]
    }

    /// The moment of inertia of the samples' waterplane about the reference point (m⁴).
    pub fn long_inertia(&self) -> f64 {
        self.samples()
            .iter()
            .map(|s| s.share * self.waterplane * s.place * s.place)
            .sum()
    }

    /// The reserve buoyancy: the samples' volume between the floating line and their decks
    /// (m³).
    pub fn reserve(&self) -> f64 {
        self.samples()
            .iter()
            .map(|s| s.share * self.waterplane * s.freeboard)
            .sum()
    }
}

/// The motion of a body: its calm pose (heave of the reference point above the floating
/// line, bow-up pitch, starboard-down roll) and their rates.
#[derive(Debug, Clone, Copy, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct BodyMotion {
    /// Height of the reference point above the floating line (m; − sinkage).
    pub heave: f64,
    /// Its rate (m/s, + up).
    pub heave_rate: f64,
    /// Trim (rad, + bow up).
    pub pitch: f64,
    /// Its rate (rad/s).
    pub pitch_rate: f64,
    /// List (rad, + starboard down).
    pub roll: f64,
    /// Its rate (rad/s).
    pub roll_rate: f64,
}

/// What acts on a body this step besides its own buoyancy.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BodyForces {
    /// The water it carries, each weight at its place (the damage's load points).
    pub loads: Loads,
    /// Its effective metacentric height (m; the free surfaces and the water's own height
    /// counted, `damage::ship::Flood::gm`).
    pub gm: f64,
    /// A heeling lever (m, + starboard down) on its whole weight: a ship's turn.
    pub heel_arm: f64,
}

impl BodyForces {
    /// No water, the intact metacentric height `gm`, no heel.
    pub fn intact(gm: f64) -> Self {
        Self {
            loads: Loads::NONE,
            gm,
            heel_arm: 0.0,
        }
    }
}

/// The volume (m³) a sample of `share` displaces at the draught `d` (m) there: the hull's
/// light volume plus its waterplane times the change of draught, held between nothing
/// (lifted out) and its volume up to its deck `freeboard` above the floating line (deck
/// under), times its share; and its share of the light volume, so that the change is exactly
/// nothing at the floating line.
pub fn section_volume(hull: &BuoyantHull, s: &BodySample, d: f64) -> (f64, f64) {
    let full = hull.volume + hull.waterplane * s.freeboard;
    let v = (hull.volume + hull.waterplane * (d - hull.draught)).clamp(0.0, full);
    (s.share * v, s.share * hull.volume)
}

/// The righting lever (m) at the list `phi` (rad) of a hull with the effective metacentric
/// height `gm`, the transverse metacentric radius `bm` (m), `freeboard` (m) left above
/// the sea amidships and `beam` (m): the wall-sided `sin φ·(GM + ½·BM·tan² φ)` up to
/// [`VANISHING_MARGIN`] past the deck edge `atan(2f/B)`, where the static model judges a
/// capsize (`damage::ship::Flood::loss`), so the body rights herself wherever that model
/// lets her float; beyond it a capsizing lever, of the lever at the deck edge but at least
/// [`CAPSIZE_LEVER_SHARE`] of the beam, falling back to nothing keel up at 180° (*ours*).
/// Odd in `phi`.
pub fn righting_lever(gm: f64, bm: f64, freeboard: f64, beam: f64, phi: f64) -> f64 {
    let a = phi.abs().min(std::f64::consts::PI);
    let wall = |x: f64| x.sin() * (gm + 0.5 * bm * x.tan().powi(2));
    let edge = (2.0 * freeboard.max(0.0) / beam.max(1e-6)).atan();
    let vanish = edge + VANISHING_MARGIN;
    let peak = wall(edge);
    let lever = if a <= vanish {
        wall(a)
    } else {
        let lobe = peak.abs().max(CAPSIZE_LEVER_SHARE * beam);
        let k = (a - vanish) / (std::f64::consts::PI - vanish).max(1e-6);
        -lobe * (std::f64::consts::PI * k).sin()
    };
    lever * phi.signum()
}

/// What the samples give at the motion `s`: the change of the displaced volume from the
/// floating light (m³), its first moment about the reference point (m⁴) and the share of
/// the samples with their deck under (0..1).
pub fn buoyancy_change(hull: &BuoyantHull, s: &BodyMotion) -> (f64, f64, f64) {
    let sin = s.pitch.sin();
    let (mut change, mut moment, mut under) = (0.0, 0.0, 0.0);
    for x in hull.samples() {
        let d = hull.draught - (s.heave + x.place * sin);
        let (v, light) = section_volume(hull, x, d);
        let dv = v - light;
        change += dv;
        moment += dv * x.place;
        if d >= hull.draught + x.freeboard {
            under += x.share;
        }
    }
    (change, moment, under)
}

/// One step `dt` of a body: heave, pitch and roll under its samples' buoyancy change
/// ([`buoyancy_change`]) against the weights it carries (`f.loads`, each at its place along
/// and across), the righting lever ([`righting_lever`], its metacentric radius falling as the
/// water adds to its volume) and the heeling lever `f.heel_arm`; damped by the sea
/// ([`BODY_DAMPING`] of critical at the hull's own stiffness, in proportion to the
/// waterplane still afloat) and by each sample's up-and-down resistance `c·m·v(1 + |v|)`
/// (the `UD` lines passing from afloat to under, each sample cut so a step at most stops its
/// own motion, as the boats' [`vertical::no_overshoot`]). Its mass is the hull's and the
/// water's; no added mass of the sea (as the boats'); pitch inertia a solid block
/// ([`vertical::pitch_inertia`]), roll inertia with [`ROLL_GYRADIUS`] of the beam.
pub fn step(hull: &BuoyantHull, f: &BodyForces, s: &mut BodyMotion, dt: f64) {
    let water = f.loads.mass().max(0.0);
    let mass = hull.mass + water;
    let (change, first, under) = buoyancy_change(hull, s);
    let afloat = (1.0 - under).clamp(0.0, 1.0);
    let cos = s.pitch.cos();
    let along: f64 = f.loads.as_slice().iter().map(|p| p.mass * p.along).sum();
    let across: f64 = f.loads.as_slice().iter().map(|p| p.mass * p.across).sum();
    // Heave and pitch: the buoyancy's change against the water's weight. Afloat, her moment
    // to trim grows with her displacement (BML held at the light hull's, as the static
    // balance has it, `damage::ship::Flood::equilibrium`; *our fit*: history's sinking
    // times); a hull wholly under keeps her buoyancy's own moment.
    let stiffen = 1.0 + (mass / hull.mass - 1.0) * afloat;
    let k_heave = RHO * G * hull.waterplane;
    let k_pitch = RHO * G * hull.long_inertia() * stiffen;
    let i_pitch = vertical::pitch_inertia(mass, hull.length, hull.draught + hull.freeboard);
    let c_heave = 2.0 * BODY_DAMPING[0] * (k_heave * mass).sqrt() * afloat;
    let c_pitch = 2.0 * BODY_DAMPING[1] * (k_pitch * i_pitch).sqrt() * afloat;
    let ud = hull.ud[0] + (hull.ud[1] - hull.ud[0]) * under;
    let mut force = RHO * G * change - G * water - c_heave * s.heave_rate;
    let mut moment = (RHO * G * first * stiffen - G * along) * cos - c_pitch * s.pitch_rate;
    for x in hull.samples() {
        let v = s.heave_rate + s.pitch_rate * x.place * cos;
        let r = vertical::no_overshoot(
            vertical::section_resistance(v, ud, hull.mass * x.share),
            v,
            mass * x.share,
            dt,
        );
        force += r;
        moment += r * x.place;
    }
    // Roll: the righting lever on her whole weight against the water off the centre line
    // and the heel.
    let volume = hull.volume + water / RHO;
    let bm = hull.bm * hull.volume / volume.max(1e-9);
    let left = hull.freeboard + s.heave;
    let lever = righting_lever(f.gm, bm, left, hull.beam, s.roll);
    let i_roll = mass * (ROLL_GYRADIUS * hull.beam).powi(2);
    let k_roll = mass * G * f.gm.max(CAPSIZE_LEVER_SHARE * hull.beam);
    let c_roll = 2.0 * BODY_DAMPING[2] * (k_roll * i_roll).sqrt();
    let roll_moment = -mass * G * lever + G * across + mass * G * f.heel_arm * s.roll.cos()
        - c_roll * s.roll_rate;
    s.heave_rate += force / mass * dt;
    s.heave += s.heave_rate * dt;
    s.pitch_rate += moment / i_pitch * dt;
    s.pitch += s.pitch_rate * dt;
    s.roll_rate += roll_moment / i_roll * dt;
    s.roll += s.roll_rate * dt;
}

/// The calm pose `(heave, pitch, roll)` the body comes to rest at under `f`, found by
/// stepping it from `start` for `seconds` (tests and the halves' start; the static flood
/// model is what it is checked against).
pub fn settle(hull: &BuoyantHull, f: &BodyForces, start: BodyMotion, seconds: f64) -> BodyMotion {
    let mut s = start;
    let dt = crate::time::DT;
    for _ in 0..(seconds / dt).round() as usize {
        step(hull, f, &mut s, dt);
    }
    s
}

// The physics' step of a ship's body.

/// The heeling lever of a ship's turn (m, + starboard down) on her whole weight: outward
/// `u·r·(KG − T/2)/g` (the centrifugal force at G against the water's pull at half
/// draught; standard ship theory, `documentation/simulation/physics-review-ships.md` item
/// 6), less a brief inward lever while the rudder force leads the turn: 0.2 × that of the
/// rate still to come *(guess)*; at most the lever that heels her
/// [`model::MAX_SHIP_HEEL`] at her effective metacentric height `gm` (her flooding's, the
/// one her body rights her with), so a flooded ship's turn heels her no further than an
/// intact one's. Her body answers it with its righting lever ([`step_ship`]): steady,
/// `tan φ = lever / GM`.
pub(super) fn heel_arm(
    body: &Body,
    hull: &HullResponse,
    draught: f64,
    steady_rate: f64,
    gm: f64,
) -> f64 {
    let lever = (hull.kg - 0.5 * draught).max(0.0) / model::G;
    let arm = |rate: f64| body.speed * rate * lever;
    let outward = arm(body.turn_rate);
    let inward = model::INWARD_HEEL * arm(steady_rate - body.turn_rate);
    let most = gm.max(1e-3) * model::MAX_SHIP_HEEL.tan();
    // Positive roll = starboard down; a starboard turn heels the ship to port (outward).
    (-(outward - inward)).clamp(-most, most)
}

/// A ship's buoyant body for a step ([`step`]): her hull from her flooding model
/// (`load.model`; her sections with `forward` of her length forward, her `UD` lines,
/// [`ud_lines`]), the water her damage puts in her at its places (`load.loads`),
/// her effective metacentric height and the turn's heeling lever `arm`. Her calm pose is the
/// body's (`Body` height, vertical speed, pitch and roll; the rates of pitch and roll in her
/// row). Until she is lost her sections keep displacing past their decks
/// ([`BuoyantHull::decks_closed`]).
pub(super) fn step_ship(
    p: &ShipParams,
    load: &crate::damage::ShipLoad,
    forward: f64,
    arm: f64,
    row: &mut Row,
    body: &mut Body,
) {
    let mut hull = BuoyantHull::of_ship(&load.model, forward, ud_lines(p));
    if !load.lost {
        hull = hull.decks_closed();
    }
    let forces = BodyForces {
        loads: load.loads,
        gm: load.gm,
        heel_arm: arm,
    };
    let mut motion = BodyMotion {
        heave: body.position.y,
        heave_rate: body.vertical_speed,
        pitch: body.pitch,
        pitch_rate: row.pitch_rate,
        roll: body.roll,
        roll_rate: row.roll_rate,
    };
    step(&hull, &forces, &mut motion, crate::time::DT);
    body.position.y = motion.heave;
    body.vertical_speed = motion.heave_rate;
    body.pitch = motion.pitch;
    row.pitch_rate = motion.pitch_rate;
    body.roll = motion.roll;
    row.roll_rate = motion.roll_rate;
}

#[cfg(test)]
mod tests;
