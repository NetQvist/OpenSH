//! Per-hull handling: machinery response and turning (`documentation/simulation/physics.md`,
//! "Steering"; `documentation/simulation/physics-review-ships.md`, "Yaw").
//!
//! Every hull turns by the same forces: the rudder's force law and the six sections'
//! sideways resistance from her `.sim` ([`HullSteer`]; `step::surge` for boats,
//! `step::ship_turn` for ships). [`Handling`] is what the course helmsman expects of the
//! turn: a surface ship's own response from those forces, a submarine's the Type VIIC
//! calibration (surfaced trials) with her own submerged gain law, scaled by her data
//! ([`SubmarineHandling`]).

use std::f64::consts::PI;

use super::params::{ShipParams, SubmarineParams};
use super::{model, vertical};

/// How fast a surface ship's screws follow the order (revolution share per second): the
/// whole range in about a second, with no slow raising of steam or power and no rule per
/// machinery or for merchants (twoteam/behaviour_spec_two_team.md 1.13 (A; A? for the
/// second)).
pub const SHIP_SCREW_RATE: f64 = 1.0;
/// A surface ship's screws push astern with this share of the push ahead at the same
/// revolutions (twoteam/behaviour_spec_two_team.md 1.13 (A)).
pub const SHIP_ASTERN: f64 = 0.9;
/// A computer-controlled ship's throttle per m/s of error between the wanted and the
/// actual speed, on top of the share the present speed needs (twoteam/
/// behaviour_spec_two_team.md 1.13 (A): about one unit per m/s).
pub const SHIP_SPEED_GAIN: f64 = 1.0;

/// A submarine's steady astern speed as a share of the data's speed at the telegraph
/// fraction (`SpeedDynamics::astern_speed`). *Tuning* on the stock
/// Type VIIC: Back slow about 4 kn (data −0.26 of 17 kn, still
/// rising), Back standard 6 (−0.40), Back full 7 (−0.53), Back emergency 9 (−0.66); whole
/// knots on the gauge, so the four shares overlap at 0.81-0.84 of the data's speed. Was
/// 0.54 of the thrust, fitted to full and emergency only (Back slow 2.9 kn).
pub const SUBMARINE_ASTERN_SPEED: f64 = 0.82;

/// The stock Type VIIC's data values that anchor [`SubmarineHandling`]: with them every
/// derived term equals the constant it replaces, so the VIIC keeps its observed and
/// historical fits (`documentation/simulation/physics.md`, "Per-boat handling").
pub mod anchor {
    use crate::physics::params::LONG_TON;

    // The `.sim` holds f32 values; the anchors are those values exactly.

    /// `Rudders.drag` (0.05).
    pub const RUDDER_DRAG: f64 = 0.05_f32 as f64;
    /// `Front_diveplane.drag` + `Rear_diveplane.drag` (0.025 each).
    pub const PLANE_DRAG: f64 = 2.0 * (0.025_f32 as f64);
    /// Surfaced mass (kg; `Surfaced.displacement` 761 long tons).
    pub const MASS: f64 = 761.0 * LONG_TON;
    /// Length (m; cfg 67.4).
    pub const LENGTH: f64 = 67.4;
    /// Seconds to flood the main tanks per second of `reserve / ManBT_flood_speed`: 1, the
    /// `.sim`'s rate read as litres a second (twoteam/diving_spec_two_team.md 2.2 (A): a
    /// VIIC's 104 long tons at 10 000 l/s, about 10.6 s at the full rate). The museum's "Dive time"
    /// is description text the game does not use.
    pub const FLOOD_RATIO: f64 = 1.0;
}

/// Authority of a control surface with no propeller wash over it, from the observer
/// (2026-12-12): without the wash a boat turns about 20 times worse; the stern planes
/// lose it the same way (the bow planes do not). The data's `prop_fact` 0.05 of the
/// rudders and stern planes of the playable boats matches it and is used where present.
pub const NO_WASH_AUTHORITY: f64 = 0.05_f32 as f64;

/// Shortest and longest main-tank flood time from the data (s). *Guess* (keeps odd data
/// within reason).
const FLOOD_TIME_RANGE: (f64, f64) = (2.0, 60.0);
/// Rudder flow (m/s) a kick of the screws gives a boat at rest or nearly so: the turn rate
/// then is that of the boat under way at this speed (about 3 kt). *Guess* of the size; the
/// effect is the observer's (2026-12-12).
pub const KICK_SPEED: f64 = 1.5;
/// Range of the yaw inertia factor. *Guess* (the same purpose).
const INERTIA_RANGE: (f64, f64) = (0.25, 4.0);

/// A submarine's handling terms derived from its own `.sim`/`.cfg` at load
/// (`data::load_entry`), anchored on the stock Type VIIC ([`anchor`]): the VIIC's values
/// give exactly the calibrated constants of `model` and `vertical`. A value missing from
/// the data (mod AI boats with a bare `unit_Ship` tree, synthetic test classes) keeps the
/// VIIC's term. One code path for every boat; the scaling laws are *guesses* unless noted
/// (`documentation/open-values.md`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SubmarineHandling {
    /// Rudder gain: multiplies the Nomoto gain K′ surfaced and submerged.
    /// `Rudders.drag / 0.05` (*guess*: the data's rudder coefficient as the rudder's
    /// share of the turning moment; the length enters through `K′·u/L`).
    pub rudder_gain: f64,
    /// Rudder authority with no propeller wash (share; 1 = no wash term). `Rudders.prop_fact`
    /// when in (0, 1] (*Likely*: 0.05, matching the observer's "20 times worse", 2026-12-12);
    /// 0 in the data = no wash term.
    pub rudder_no_wash: f64,
    /// Plane gain: multiplies the path angle the planes can hold at a speed.
    /// (`Front_diveplane.drag + Rear_diveplane.drag`) / 0.05 (*guess*, as the rudder).
    pub plane_gain: f64,
    /// The stern planes' share of the planes' authority (`Rear_diveplane.drag` over the
    /// sum; 0.5 without data).
    pub stern_share: f64,
    /// Stern-plane authority with no propeller wash (`Rear_diveplane.prop_fact`, as
    /// [`rudder_no_wash`](Self::rudder_no_wash)); the bow planes have no wash term
    /// (`Front_diveplane.prop_fact` is 0 in every file).
    pub stern_no_wash: f64,
    /// Yaw and pitch inertia against the VIIC's: (mass / 761 t) × (67.4 m / length), within
    /// 0.25-4 (*guess*: inertia ∝ m·L², the rudder's and planes' moments ∝ L, the length's
    /// own share already in `T = T′·L/u`). Multiplies the Nomoto time constant T′ and
    /// divides the planes' pitch rate (never above the VIIC's): big boats are heavier to
    /// swing (the observer, 2026-12-12).
    pub yaw_inertia: f64,
    /// Main-tank flood time (s): (submerged − surfaced displacement) / `ManBT_flood_speed`
    /// × [`anchor::FLOOD_RATIO`] (the VIIC's 105 670 kg / 10 000 = 10.6 s;
    /// twoteam/diving_spec_two_team.md 2.2 (A)), within 2-60 s.
    pub flood_time: f64,
}

impl Default for SubmarineHandling {
    fn default() -> Self {
        Self::VIIC
    }
}

impl SubmarineHandling {
    /// The anchor: the calibrated constants unchanged (the stock VIIC).
    pub const VIIC: SubmarineHandling = SubmarineHandling {
        rudder_gain: 1.0,
        rudder_no_wash: NO_WASH_AUTHORITY,
        plane_gain: 1.0,
        stern_share: 0.5,
        stern_no_wash: NO_WASH_AUTHORITY,
        yaw_inertia: 1.0,
        flood_time: super::vertical::FLOOD_TIME,
    };

    /// The terms from a boat's loaded parameters (the raw `.sim` values in `p`).
    pub fn derive(p: &SubmarineParams) -> Self {
        let a = Self::VIIC;
        let ship = &p.ship;
        let ratio = |value: f64, reference: f64| (value > 0.0).then(|| value / reference);
        let no_wash = |prop_fact: f64, fallback: f64| {
            if prop_fact > 0.0 && prop_fact <= 1.0 {
                prop_fact
            } else if prop_fact == 0.0 {
                fallback
            } else {
                NO_WASH_AUTHORITY
            }
        };
        let [front, rear] = p.dive_plane_drag;
        let planes = front.max(0.0) + rear.max(0.0);
        let reserve = p.reserve();
        // The main ballast (submerged less surfaced displacement) over its flood rate.
        let flood = (reserve > 0.0 && p.ballast_flood_speed > 0.0)
            .then(|| reserve / p.ballast_flood_speed * anchor::FLOOD_RATIO)
            .map(|t| t.clamp(FLOOD_TIME_RANGE.0, FLOOD_TIME_RANGE.1));
        // A boat with no plane data keeps the VIIC's wash terms; with data, 0 = no term.
        let has_planes = planes > 0.0;
        Self {
            rudder_gain: ratio(ship.rudder_drag, anchor::RUDDER_DRAG).unwrap_or(1.0),
            rudder_no_wash: if ship.rudder_drag > 0.0 {
                no_wash(ship.rudder_prop_fact, 1.0)
            } else {
                a.rudder_no_wash
            },
            plane_gain: ratio(planes, anchor::PLANE_DRAG).unwrap_or(1.0),
            stern_share: if has_planes {
                rear.max(0.0) / planes
            } else {
                a.stern_share
            },
            stern_no_wash: if has_planes {
                no_wash(p.dive_plane_prop_fact[1], 1.0)
            } else {
                a.stern_no_wash
            },
            yaw_inertia: if ship.mass > 0.0 && ship.hull.length > 0.0 {
                (ship.mass / anchor::MASS * anchor::LENGTH / ship.hull.length)
                    .clamp(INERTIA_RANGE.0, INERTIA_RANGE.1)
            } else {
                1.0
            },
            flood_time: flood.unwrap_or(a.flood_time),
        }
    }

    /// Squared flow over a control surface behind the screws (m²/s², signed like the
    /// flow; the observer, 2026-12-12): the hull's flow `s·u|u|` plus the screws' wash
    /// `(1 − s)·w|w|`, `s` the surface's no-wash share, `u` the speed through the water and
    /// `w` the wash speed ([`model::wash_speed`]). Steady running ahead (`w = u`) gives
    /// exactly `u|u|`; with the screws stopped `s·u|u|` (a twentieth); kicked from rest
    /// `(1 − s)·w²`; astern thrust adds a weaker wash the other way.
    #[expect(
        clippy::float_cmp,
        reason = "exact steady running; near pairs agree to rounding"
    )]
    pub fn behind_screws(no_wash: f64, u: f64, wash: f64) -> f64 {
        if no_wash >= 1.0 || u == wash {
            return u * u.abs();
        }
        no_wash * u * u.abs() + (1.0 - no_wash) * wash * wash.abs()
    }

    /// The rudder's flow as Nomoto sees it: `(drive, response)` (m/s). The steady turn
    /// rate is `K′·drive/L·δ` and the time constant `T′·L/response`.
    ///
    /// The rudder's force goes with the squared flow `q` ([`behind_screws`](Self::behind_screws));
    /// the hull's yaw damping with its speed through the water, so `drive = q/max(|u|,
    /// 0.5 m/s)`: `u` in steady running, a twentieth of it coasting on stopped screws,
    /// weaker and reversed with the screws astern while she runs ahead. It never exceeds
    /// the hull's own speed, or [`KICK_SPEED`] (no more than `√|q|`) at low speed: a kick
    /// ahead swings a boat at rest, while in a steady turn (hull slower than the wash) the
    /// calibrated turn is unchanged. The response uses the larger of `|u|` and `√|q|`:
    /// ringing up revolutions makes the stern answer at once (the observer, 2026-12-12).
    #[expect(
        clippy::float_cmp,
        reason = "exact steady running; near pairs agree to rounding"
    )]
    pub fn rudder_flow(&self, u: f64, wash: f64) -> (f64, f64) {
        if self.rudder_no_wash >= 1.0 || u == wash {
            return (u, u.abs());
        }
        let q = Self::behind_screws(self.rudder_no_wash, u, wash);
        let root = q.abs().sqrt();
        let cap = u.abs().max(KICK_SPEED.min(root));
        let drive = q.signum() * (q.abs() / u.abs().max(model::MIN_STEER_SPEED)).min(cap);
        (drive, u.abs().max(root))
    }

    /// Squared flow the planes work with (m²/s², ≥ 0, × [`plane_gain`](Self::plane_gain)):
    /// the stern planes' share of [`behind_screws`](Self::behind_screws) plus, when
    /// `bow_out` (submerged; folded on the surface), the bow planes' share of the hull's
    /// own `u²` (they sit far forward, outside the wash; the observer, 2026-12-12). Steady
    /// running ahead submerged gives `u²` for the VIIC.
    pub fn plane_flow(&self, u: f64, wash: f64, bow_out: bool) -> f64 {
        let [bow, stern] = self.plane_flows(u, wash);
        if bow_out { bow + stern } else { stern }
    }

    /// The two planes' shares of [`plane_flow`](Self::plane_flow) `[bow, stern]`
    /// (m²/s², ≥ 0): the bow planes' as if rigged out, the stern planes' in the screws'
    /// wash. Each set's lift is its share times its deflection (`physics::dive`).
    pub fn plane_flows(&self, u: f64, wash: f64) -> [f64; 2] {
        let stern = Self::behind_screws(self.stern_no_wash, u, wash).abs();
        [
            self.plane_gain * (1.0 - self.stern_share) * u * u,
            self.plane_gain * self.stern_share * stern,
        ]
    }

    /// The boat's turning [`Handling`] at speed `u` and wash speed `wash`, with hard-over
    /// rudder `max_rudder` (rad): [`Handling::SUBMARINE`] with the gains × the rudder gain,
    /// the time constant × the yaw inertia and the rudder's flow
    /// ([`rudder_flow`](Self::rudder_flow)).
    pub fn turning(&self, max_rudder: f64, u: f64, wash: f64) -> Handling {
        let g = self.rudder_gain;
        let base = Handling::SUBMARINE;
        Handling {
            max_rudder,
            nomoto_k: base.nomoto_k * g,
            submerged: base.submerged.map(|(k0, beta)| (k0 * g, beta)),
            nomoto_t: base.nomoto_t * self.yaw_inertia,
            flow: Some(self.rudder_flow(u, wash)),
            ..base
        }
    }
}

/// Turning of one hull: the helmsman's expectation of the turn and the rudder's limits.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Handling {
    /// Nomoto gain K′ at Froude number 0 (submarines; 0 for a hull turned by
    /// [`forces`](Self::forces)).
    pub nomoto_k: f64,
    /// Growth of the turning diameter with the Froude number (β; submarines).
    pub froude_slope: f64,
    /// Nomoto time constant T′ (T = T′·L/u; submarines).
    pub nomoto_t: f64,
    /// Hard-over rudder (rad).
    pub max_rudder: f64,
    /// Rudder slew rate (rad/s).
    pub rudder_rate: f64,
    /// Submerged gain law `K′ = k₀/(1 + β·u_kt)` (submarines): (k₀, β per knot).
    pub submerged: Option<(f64, f64)>,
    /// The rudder's `(drive, response)` flow speeds (m/s) when they differ from the speed
    /// through the water (submarines: hull flow plus the screws' wash,
    /// [`SubmarineHandling::rudder_flow`]); `None` = the speed.
    pub flow: Option<(f64, f64)>,
    /// The hull's own steering forces (surface ships, [`HullSteer`]): the steady rate, the
    /// time constant and the helmsman's rudder come from them instead of the Nomoto terms.
    pub forces: Option<HullSteer>,
}

/// Submerged Nomoto gain at rest (*historical calibration*: Type VIIC submerged circles at
/// 32°, port, 280 m at 8 kt and 180 m at 1.5 kt, `notes/history/uboat-performance.md`;
/// `documentation/simulation/physics-review-submarine.md` item 5), rescaled from the trials' 32° to the observed
/// 40° hard over ([`model::MAX_RUDDER`], observed 2026-12-12) so hard over keeps the circles.
pub const SUBMERGED_NOMOTO_K: f64 = 1.54 * model::TRIAL_RUDDER / model::MAX_RUDDER;
/// Fall of the submerged gain per knot (same calibration).
pub const SUBMERGED_GAIN_SLOPE: f64 = 0.098;

const DEG: f64 = PI / 180.0;

/// A surface ship's hard-over rudder: the ordered angle is held to ±40° (*reference*).
pub const SHIP_MAX_RUDDER: f64 = 40.0 * DEG;
/// A surface ship's rudder moves at 10°/s (*reference*).
pub const SHIP_RUDDER_RATE: f64 = 10.0 * DEG;
/// The rudder's drag is this share of itself while the rudder's point is out of the water
/// (*reference*).
pub const RUDDER_OUT_OF_WATER: f64 = 0.00123;
/// A ship's rudder point lies this share of her draught below her waterline, for the
/// out-of-the-water test (*ours*: no set's data places it in height).
pub const RUDDER_DEPTH_SHARE: f64 = 0.5;

/// A ship's `Rudders.drag` where her data gives none (0 or no `.sim`): the stock ships'
/// 0.03 (*ours*: without it the rudder would not turn her; props carry none and never move).
const SHIP_RUDDER_DRAG_FALLBACK: f64 = 0.03;
/// A ship's `LR` line where her data gives none: the stock ships' 0.5 (*ours*: without it
/// nothing would resist her drift or her turn).
const SHIP_LR_FALLBACK: f64 = 0.5;
/// The forward sections' share of a ship's hull where her `.sim` gives no `fr_ratio`
/// (*ours*: every set's boats hold a half).
const SHIP_FORWARD_SHARE: f64 = 0.5;

/// A boat's `Rudders.drag` where her data gives none: the stock VIIC's 0.05 (*ours*, for
/// hand-built boats: without it the rudder would not turn her; every set's boat has one).
const RUDDER_DRAG_FALLBACK: f64 = 0.05;
/// A boat's `LR` lines (surfaced, submerged) where her data gives none: the stock VIIC's
/// 0.3 and 0.2 (*ours*, for hand-built boats: without them nothing would resist her drift
/// or her turn).
const LR_FALLBACK: [f64; 2] = [0.3, 0.2];
/// The rudder's place along the hull (share of the length aft of the centre of gravity)
/// where the data places no rudder (a ship: her parameters carry no rudder part; a boat
/// with neither a rudder nor stern planes in her model): near the stern. *Ours* (the
/// rudders hang beside the stern planes in every stock boat).
pub const RUDDER_PLACE_SHARE: f64 = 0.43;

/// Newton steps of the steady turn ([`HullSteer::steady_turn`]) at most (*ours*; it
/// settles in under 15 from straight running on every set's hulls).
const STEADY_STEPS: usize = 30;
/// Steps of the search for the rudder of a wanted rate ([`HullSteer::rudder_for_rate`]) at
/// most (*ours*).
const RUDDER_SEARCH_STEPS: usize = 40;
/// The search for the rudder of a wanted rate stops within this share of the rate, or of
/// hard over (*ours*: the helmsman's damping takes up the rest).
const RUDDER_SEARCH_TOLERANCE: f64 = 1.0e-4;
/// The steady turn's Newton steps stop once a step moves the drift, or the hull's end by the
/// turn, by less than this (m/s; *ours*).
const STEADY_TOLERANCE: f64 = 1.0e-9;
/// The longest yaw time constant the helmsman reckons with (s; *ours*: a guard for a hull
/// whose straight running would not settle by itself).
const LONGEST_YAW_TIME: f64 = 60.0;

/// A hull's steering terms from her data, for the rudder's force law and the sections'
/// sideways resistance (`step::rudder_force`, `step::side_forces`): one law for ships and
/// boats. The rudder's force along its normal is the cross-flow `c` at its place times
/// `1 + |c|` times [`rudder_drag`](Self::rudder_drag) times the mass, plus the screws' push
/// times [`prop_fact`](Self::prop_fact) times sin δ; it acts at
/// [`place`](Self::place) against the six sections' sideways resistance
/// `LR·m·share·w(1 + |w|)` and the yaw inertia `m(L² + B²)/12`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HullSteer {
    /// The `.sim`'s mass (kg): the rudder's and the sections' coefficients are per it.
    pub mass: f64,
    /// `Rudders.drag` (*data*; the fallback where the data has none).
    pub rudder_drag: f64,
    /// `Rudders.prop_fact` (*data*): the screws' push on the rudder; none below 0 (*ours*:
    /// one GWX battleship holds −10, which would throw her the wrong way when her screws
    /// kick from rest).
    pub prop_fact: f64,
    /// The rudder's place (m forward of the centre of gravity, − aft).
    pub place: f64,
    /// The `.sim`'s `LR` lines, surfaced and submerged (*data*; the fallback where the data
    /// has none).
    pub lr: [f64; 2],
    /// The length the sections spread over and the yaw inertia's (m).
    pub length: f64,
    /// Beam (m).
    pub beam: f64,
    /// The forward sections' share of the hull.
    pub forward: f64,
}

impl HullSteer {
    /// A surface ship's terms from her `.sim` and cfg (`Rudders.drag`, `Rudders.prop_fact`,
    /// the surfaced `LR`, `obj_Hydro.fr_ratio` (else [`SHIP_FORWARD_SHARE`]), length and
    /// beam); the rudder at [`RUDDER_PLACE_SHARE`] of the length aft (her parameters carry
    /// no rudder part: the sim reads no ship's model).
    pub fn of_ship(p: &ShipParams) -> Self {
        let line = |v: f64, fallback: f64| if v > 0.0 { v } else { fallback };
        let lr = line(p.drag_surfaced.lr, SHIP_LR_FALLBACK);
        let length = p.hull.length.max(1.0);
        Self {
            mass: p.mass.max(1.0),
            rudder_drag: line(p.rudder_drag, SHIP_RUDDER_DRAG_FALLBACK),
            prop_fact: p.rudder_prop_fact.max(0.0),
            place: -RUDDER_PLACE_SHARE * length,
            lr: [lr, line(p.drag_submerged.lr, lr)],
            length,
            beam: p.hull.beam.max(0.0),
            forward: if p.fr_ratio > 0.0 && p.fr_ratio < 1.0 {
                p.fr_ratio
            } else {
                SHIP_FORWARD_SHARE
            },
        }
    }

    /// A boat's terms: her `Rudders` and `LR` lines (the VIIC's where her data has none,
    /// [`RUDDER_DRAG_FALLBACK`], [`LR_FALLBACK`]), the hull part's length
    /// (`SubmarineParams::section_length`) and the rudder's place: its first named part's
    /// in the model (`SubmarineParams::rudder_place`; twoteam/answers_round9_boat.md r7dive
    /// DIV 9.4 (A)), else the stern planes' (*ours*: they
    /// hang beside each other in every stock boat), else [`RUDDER_PLACE_SHARE`] of the
    /// length aft (*ours*).
    pub fn of_boat(p: &SubmarineParams) -> Self {
        let line = |v: f64, fallback: f64| if v > 0.0 { v } else { fallback };
        let ship = &p.ship;
        Self {
            mass: ship.mass.max(1.0),
            rudder_drag: line(ship.rudder_drag, RUDDER_DRAG_FALLBACK),
            prop_fact: ship.rudder_prop_fact.max(0.0),
            place: p
                .rudder_place
                .or(p.plane_places[1])
                .map(|[x, _]| x)
                .filter(|x| *x < 0.0)
                .unwrap_or(-RUDDER_PLACE_SHARE * ship.hull.length),
            lr: [
                line(ship.drag_surfaced.lr, LR_FALLBACK[0]),
                line(ship.drag_submerged.lr, LR_FALLBACK[1]),
            ],
            length: p.section_length(),
            beam: ship.hull.beam,
            forward: p.forward_share(),
        }
    }

    /// The six sections of a hull on the surface (all wet, none under; their keel depth and
    /// buoyancy unused here).
    pub fn sections(&self) -> [vertical::SectionAt; vertical::HULL_SECTIONS] {
        vertical::hull_sections(self.length, self.forward).map(|s| vertical::SectionAt {
            place: s.place,
            share: s.share,
            keel: 0.0,
            wet: 1.0,
            under: 0.0,
            height: 0.0,
            buoyancy: 0.0,
        })
    }

    /// The sideways and the turning acceleration (m/s², rad/s²) of the hull on the surface
    /// at speed `u` with the drift `sway` and the turn `rate` and the rudder at `delta`: the
    /// rudder's force (in the water, whole, the screws' small push left out) and the
    /// sections' resistance less the momentum's `u·r` ([`super::step::turn_motion`]'s law).
    fn accelerations(
        &self,
        sections: &[vertical::SectionAt; vertical::HULL_SECTIONS],
        u: f64,
        sway: f64,
        rate: f64,
        delta: f64,
    ) -> [f64; 2] {
        let normal = super::step::rudder_force(self, u, sway, rate, delta, 0.0, 1.0, 1.0);
        let (force, moment) =
            super::step::side_forces(self, rate, sections, sway, normal * delta.cos(), self.mass);
        [
            force / self.mass - u * rate,
            moment / super::step::yaw_inertia(self.mass, self.length, self.beam),
        ]
    }

    /// The steady drift and turn rate `(sway, rate)` (m/s, rad/s) with the rudder held at
    /// `delta` (rad) at speed `u` (m/s, held): where the sideways and turning accelerations
    /// ([`accelerations`](Self::accelerations)) vanish, by damped Newton steps from `start`.
    pub fn steady_turn(&self, u: f64, delta: f64, start: (f64, f64)) -> (f64, f64) {
        if delta == 0.0 {
            return (0.0, 0.0);
        }
        let sections = self.sections();
        let f = |v: f64, r: f64| self.accelerations(&sections, u, v, r, delta);
        // The turning acceleration counted as the sideways one at the hull's end.
        let size = |a: [f64; 2]| a[0].abs() + a[1].abs() * self.length;
        let (mut v, mut r) = start;
        let mut at = f(v, r);
        for _ in 0..STEADY_STEPS {
            let (hv, hr) = (1.0e-6, 1.0e-6 / self.length);
            let (a, b) = (f(v + hv, r), f(v, r + hr));
            let j = [
                [(a[0] - at[0]) / hv, (b[0] - at[0]) / hr],
                [(a[1] - at[1]) / hv, (b[1] - at[1]) / hr],
            ];
            let det = j[0][0] * j[1][1] - j[0][1] * j[1][0];
            if !det.is_finite() || det.abs() < f64::MIN_POSITIVE {
                break;
            }
            let dv = (j[1][1] * at[0] - j[0][1] * at[1]) / det;
            let dr = (j[0][0] * at[1] - j[1][0] * at[0]) / det;
            // Damped: halve the step until it lowers the accelerations.
            let mut share = 1.0;
            let mut next = f(v - dv, r - dr);
            while size(next) > size(at) && share > 1.0e-3 {
                share *= 0.5;
                next = f(v - share * dv, r - share * dr);
            }
            v -= share * dv;
            r -= share * dr;
            at = next;
            if (share * dv).abs() < STEADY_TOLERANCE
                && (share * dr).abs() * self.length < STEADY_TOLERANCE
            {
                break;
            }
        }
        (v, r)
    }

    /// The steady turn rate (rad/s, + to starboard) with the rudder held at `delta` (rad) at
    /// speed `u` (m/s): [`steady_turn`](Self::steady_turn) from straight running.
    pub fn steady_rate(&self, delta: f64, u: f64) -> f64 {
        self.steady_turn(u, delta, (0.0, 0.0)).1
    }

    /// The same hull with her rudder working at `efficiency` (0..1, its damage): the
    /// rudder's force × the efficiency (`step::rudder_force`) is its own law with its
    /// coefficients × the efficiency.
    pub fn with_efficiency(self, efficiency: f64) -> Self {
        let e = efficiency.clamp(0.0, 1.0);
        Self {
            rudder_drag: self.rudder_drag * e,
            prop_fact: self.prop_fact * e,
            ..self
        }
    }

    /// The steady turn rate (rad/s) with the rudder held at `delta` (rad) at speed `u`
    /// (m/s), and the way that turn costs (m/s², against the way): `step::ship_turn`'s
    /// terms at the steady drift and rate ([`steady_turn`](Self::steady_turn)): the rudder's
    /// force along the hull by the sine of its angle, the side-by-side sections' forward
    /// flows differing by the turn rate × a quarter of the beam (the resistance law `d`
    /// ahead), less the drift turning into her heading (`v·r`); the screws' small push on
    /// the rudder left out. No loss going astern or at rest (as `ship_turn`), never below 0.
    pub fn steady_turn_loss(&self, d: &model::SpeedDynamics, u: f64, delta: f64) -> (f64, f64) {
        let (sway, rate) = self.steady_turn(u, delta, (0.0, 0.0));
        if rate == 0.0 || u <= 0.0 {
            return (rate, 0.0);
        }
        let normal = super::step::rudder_force(self, u, sway, rate, delta, 0.0, 1.0, 1.0);
        let along = normal * delta.sin() / self.mass;
        let side = rate * 0.25 * self.beam;
        let ahead = self
            .sections()
            .iter()
            .zip(super::step::SIDE_BY_SIDE)
            .map(|(sec, at)| sec.share * d.drag(u + at * side))
            .sum::<f64>()
            - d.drag(u);
        (rate, (along + ahead - sway * rate).max(0.0))
    }

    /// The hull's own yaw time constant (s) at speed `u`: the slower of the two modes of the
    /// sideways and turning motion about straight running with the rudder amidships, at
    /// most [`LONGEST_YAW_TIME`].
    pub fn yaw_time(&self, u: f64) -> f64 {
        let sections = self.sections();
        let f = |v: f64, r: f64| self.accelerations(&sections, u, v, r, 0.0);
        let (hv, hr) = (1.0e-6, 1.0e-6 / self.length);
        let (a, b) = (f(hv, 0.0), f(0.0, hr));
        let (j00, j01, j10, j11) = (a[0] / hv, b[0] / hr, a[1] / hv, b[1] / hr);
        let trace = j00 + j11;
        let det = j00 * j11 - j01 * j10;
        let disc = 0.25 * trace * trace - det;
        let slow = if disc >= 0.0 {
            0.5 * trace + disc.sqrt()
        } else {
            0.5 * trace
        };
        if slow < -1.0 / LONGEST_YAW_TIME {
            -1.0 / slow
        } else {
            LONGEST_YAW_TIME
        }
    }

    /// The rudder (rad, within ±`max`) whose steady turn at speed `u` is `rate` (rad/s):
    /// hard over for a rate beyond hard over's; running astern the rudder goes the other
    /// way. A regula falsi (Illinois) search on the steady rate, which grows with the
    /// rudder's angle.
    pub fn rudder_for_rate(&self, rate: f64, u: f64, max: f64) -> f64 {
        self.rudder_search(rate, u, max, self.steady_turn(u, max, (0.0, 0.0)))
    }

    /// [`rudder_for_rate`](Self::rudder_for_rate) with hard over's steady turn `hard`
    /// already solved.
    fn rudder_search(&self, rate: f64, u: f64, max: f64, hard: (f64, f64)) -> f64 {
        if rate == 0.0 || max <= 0.0 {
            return 0.0;
        }
        let side = rate.signum() * if u < 0.0 { -1.0 } else { 1.0 };
        let want = rate.abs();
        let mut warm = hard;
        let top = warm.1.abs();
        if want >= top {
            return side * max;
        }
        let (mut lo, mut hi) = (0.0, max);
        let (mut g_lo, mut g_hi) = (-want, top - want);
        let mut delta = max * want / top;
        for i in 0..RUDDER_SEARCH_STEPS {
            delta = if i == 0 {
                delta
            } else {
                (lo * g_hi - hi * g_lo) / (g_hi - g_lo)
            };
            warm = self.steady_turn(u, delta, warm);
            let g = warm.1.abs() - want;
            if g.abs() < RUDDER_SEARCH_TOLERANCE * want || hi - lo < RUDDER_SEARCH_TOLERANCE * max {
                break;
            }
            if g < 0.0 {
                lo = delta;
                g_lo = g;
                g_hi *= 0.5;
            } else {
                hi = delta;
                g_hi = g;
                g_lo *= 0.5;
            }
        }
        side * delta.clamp(0.0, max)
    }
}

/// A ship's rudder efficiency (0..1): 1 less her rudder's damage, the mean wreck of the
/// boxes of her `Zones.cfg` `Rudders` zone in her zone plan (`damage::flotation`; each of
/// two rudders alike); 1 without a plan or a rudder zone.
pub fn ship_rudder_efficiency(
    plan: Option<&crate::damage::flotation::FloatPlan>,
    zones: &[crate::damage::flotation::ZoneWater],
) -> f64 {
    let Some(plan) = plan else {
        return 1.0;
    };
    let (sum, n) = (0..plan.boxes.len().min(zones.len()))
        .filter(|&i| {
            plan.zone(i)
                .is_some_and(|z| z.name.trim().eq_ignore_ascii_case("Rudders"))
        })
        .fold((0.0, 0usize), |(s, n), i| {
            (s + zones[i].wreck.clamp(0.0, 1.0), n + 1)
        });
    if n == 0 { 1.0 } else { 1.0 - sum / n as f64 }
}

/// Ship `id`'s rudder efficiency from her zones' damage ([`ship_rudder_efficiency`]).
pub fn ship_rudder_health(state: &crate::state::SimState, id: crate::state::UnitId) -> f64 {
    let plan = state.damage.keel.plan(id);
    ship_rudder_efficiency(plan.as_deref(), state.damage.flotation_zones(id))
}

/// The helmsman's wanted turn rate (rad/s, towards the course) for a heading error `error`
/// with the hard-over rate `max_rate` and the lag `lag` (s; [`model::helm_rudder`]'s
/// braking profile).
fn wanted_rate(error: f64, max_rate: f64, lag: f64) -> f64 {
    let alpha = max_rate / (model::HELM_LEAD * lag);
    let size = error.abs();
    error.signum()
        * max_rate
            .min((2.0 * alpha * size).sqrt())
            .min(size / (model::HELM_TAIL * lag))
}

impl Handling {
    /// The Type VIIC calibration used for every submarine's helmsman (surfaced trials and
    /// submerged gain law, *historical*; rudder 40° at 10°/s, observed 2026-12-12).
    pub const SUBMARINE: Handling = Handling {
        nomoto_k: model::NOMOTO_K,
        froude_slope: model::TURN_FROUDE_SLOPE,
        nomoto_t: model::NOMOTO_T,
        max_rudder: model::MAX_RUDDER,
        rudder_rate: model::RUDDER_RATE,
        submerged: Some((SUBMERGED_NOMOTO_K, SUBMERGED_GAIN_SLOPE)),
        flow: None,
        forces: None,
    };

    /// A surface ship's handling: the rudder ±[`SHIP_MAX_RUDDER`] at [`SHIP_RUDDER_RATE`]
    /// and her own steering forces ([`HullSteer::of_ship`]), the same for every type.
    pub fn for_ship(p: &ShipParams) -> Handling {
        Handling {
            nomoto_k: 0.0,
            froude_slope: 0.0,
            nomoto_t: 0.0,
            max_rudder: SHIP_MAX_RUDDER,
            rudder_rate: SHIP_RUDDER_RATE,
            submerged: None,
            flow: None,
            forces: Some(HullSteer::of_ship(p)),
        }
    }

    /// Nomoto gain K′ at `speed` (submerged: the submerged law).
    pub fn nomoto(&self, speed: f64, length: f64, submerged: bool) -> f64 {
        match self.submerged {
            Some((k0, beta)) if submerged => k0 / (1.0 + beta * speed.abs() / super::KNOT),
            _ => self.nomoto_k / (1.0 + self.froude_slope * model::froude(speed, length)),
        }
    }

    /// The rudder's drive speed (signed): the first of [`flow`](Self::flow), else `speed`.
    pub fn drive(&self, speed: f64) -> f64 {
        self.flow.map_or(speed, |f| f.0)
    }

    /// The speed the time constant sees: the second of [`flow`](Self::flow), else `|speed|`.
    fn response_speed(&self, speed: f64) -> f64 {
        self.flow.map_or(speed.abs(), |f| f.1)
    }

    /// Steady turn rate for rudder `rudder` (rad/s): from the hull's own forces
    /// ([`HullSteer::steady_rate`]) where she has them, else `K′·u_r/L·δ` with `u_r` the
    /// rudder's drive ([`drive`](Self::drive)).
    pub fn steady_rate(&self, rudder: f64, speed: f64, length: f64, submerged: bool) -> f64 {
        if let Some(f) = &self.forces {
            return f.steady_rate(rudder, speed);
        }
        let k = self.nomoto(speed, length, submerged);
        k * self.drive(speed) / length.max(1.0) * rudder
    }

    /// The yaw time constant (s): the hull's own ([`HullSteer::yaw_time`]) where she has
    /// steering forces, else `T′·L/u`.
    pub fn yaw_time(&self, speed: f64, length: f64) -> f64 {
        if let Some(f) = &self.forces {
            return f.yaw_time(speed);
        }
        self.nomoto_t * length.max(1.0) / self.response_speed(speed).max(model::MIN_STEER_SPEED)
    }

    /// The course helmsman ([`model::helm_rudder`]) with this handling: he wants the
    /// braking profile's rate towards the course plus a damping term on the rate's error,
    /// within hard over's rate, and orders the rudder whose steady turn gives it: by the
    /// hull's own response where she has steering forces
    /// ([`HullSteer::rudder_for_rate`]), else by the Nomoto gain.
    pub fn helm_rudder(
        &self,
        error: f64,
        rate: f64,
        speed: f64,
        length: f64,
        submerged: bool,
    ) -> f64 {
        if error.abs() < model::COURSE_DEADBAND && rate.abs() < 1.0e-5 {
            return 0.0;
        }
        // A hull with steering forces: hard over's steady turn, solved once.
        let hard = self
            .forces
            .map(|f| f.steady_turn(speed, self.max_rudder, (0.0, 0.0)));
        let max_rate = match hard {
            Some((_, r)) => r.abs(),
            None => self
                .steady_rate(self.max_rudder, speed, length, submerged)
                .abs(),
        };
        if max_rate < 1.0e-6 {
            return self.max_rudder * error.signum();
        }
        let lag = self.yaw_time(speed, length) + self.max_rudder / self.rudder_rate;
        let wanted = wanted_rate(error, max_rate, lag);
        let target = wanted + model::HELM_DAMPING * (wanted - rate);
        if let (Some(f), Some(hard)) = (&self.forces, hard) {
            let target = target.clamp(-max_rate, max_rate);
            return f.rudder_search(target, speed, self.max_rudder, hard);
        }
        // Rate per radian of rudder, linear.
        let gain = max_rate / self.max_rudder;
        let sign = self.drive(speed).signum();
        (sign * target / gain).clamp(-self.max_rudder, self.max_rudder)
    }
}

#[cfg(test)]
mod tests;
