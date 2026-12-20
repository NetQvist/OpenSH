//! Surface-ship flooding, stability and loss (owner: damage; model and sources:
//! `documentation/simulation/damage.md`, "Damage", and `documentation/simulation/physics-review-ships.md`,
//! "Flooding and loss").
//!
//! Each hull is split lengthwise into watertight compartments (stern first) of a length set
//! by the cargo kind. A hole lets the sea in with Torricelli's law `Q = C_d·A·√(2g·Δh)`, Δh
//! the head of the outside water at the hole (draught + sinkage + trim and list there) over
//! the hole or the inside water, whichever is higher. Bulkheads leak once the head across
//! them passes [`BULKHEAD_HEAD`]; a deck under water lets the sea in through its openings.
//! The pumps empty the fullest intact compartment. The posture follows the water: sinkage
//! from the added weight, trim from its moment, list from the off-centre water against the
//! effective metacentric height (less the free surfaces), solved with the wall-sided
//! formula. The ship is lost when its reserve buoyancy is gone (founder), the trim puts the
//! low end's deck well under (plunge), the list passes the deck edge or a negative GM lets
//! her loll over (capsize), or the hull girder broke (break).
//!
//! All arithmetic is plain `f64` in compartment order: deterministic.

use std::f64::consts::PI;

use super::HullProfile;
use crate::time::DT;

const DEG: f64 = PI / 180.0;
/// Gravity (m/s²).
const G: f64 = 9.81;
/// Sea water density (t/m³).
const SEA_WATER: f64 = 1.025;
/// Discharge coefficient of a hole (*historical*: sharp-edged orifice, `documentation/simulation/physics-review-ships.md`).
pub const DISCHARGE: f64 = 0.6;
/// Hole area opened by one reference charge (2000, the stock torpedo warhead) below the
/// waterline (m²); it grows with charge^(2/3). *Guess within history's range*: 20–40 m² for a
/// torpedo on a merchant, about 40 × 9 m on a carrier's bottom (`documentation/simulation/physics-review-ships.md`).
pub const REFERENCE_HOLE: f64 = 25.0;
/// Leak area of an intact bulkhead as a share of its area (doors, pipes, rivets). *Guess.*
pub const BULKHEAD_LEAK: f64 = 0.0005;
/// Leak share of a bulkhead within [`BULKHEAD_REACH`] of a hole (shock). *Guess.*
pub const DAMAGED_BULKHEAD_LEAK: f64 = 0.001;
/// Distance beyond a hole's ends within which the explosion damages bulkheads (m). *Guess.*
pub const BULKHEAD_REACH: f64 = 10.0;
/// Head across a bulkhead below which it holds tight (m). *Guess* (`documentation/simulation/physics-review-ships.md`).
pub const BULKHEAD_HEAD: f64 = 2.0;
/// Openings of a deck under water (hatches, vents, doors) as a share of its area. *Guess.*
pub const DECK_OPENINGS: f64 = 0.005;
/// A broken hull girder opens every bulkhead to this share of its area. *Guess.*
pub const BROKEN_BULKHEAD: f64 = 0.3;
/// A broken hull opens a hole of this share of beam × draught at the break. *Guess.*
pub const BROKEN_HOLE: f64 = 0.3;
/// A compartment filled to this share has no free surface left.
const FULL: f64 = 0.98;
/// Fill at which the water surface spans the compartment's full breadth (bilges, deadrise
/// and cargo narrow it below; the free-surface moment grows with the breadth cubed).
/// *Guess.*
pub const SPREAD_FILL: f64 = 0.2;
/// Time constants of the posture following its equilibrium: sinkage and trim, list (s).
/// *Guess* (about a roll period).
pub const POSE_TAU: f64 = 10.0;
/// See [`POSE_TAU`].
pub const LIST_TAU: f64 = 8.0;
/// Capsize: list beyond the deck-edge angle by this much. *Guess* (`documentation/simulation/physics-review-ships.md`).
pub const CAPSIZE_MARGIN: f64 = 10.0 * DEG;
/// Capsize with a negative effective GM once the loll passes this list. *Guess* (review).
pub const LOLL_CAPSIZE: f64 = 20.0 * DEG;
/// Plunge: the low end's deck is under water over more than this share of the length (the
/// waterplane that holds the trim is lost). *Guess.*
pub const PLUNGE_DECK_SHARE: f64 = 0.4;
/// Share of a torpedo hole's area that floods past the side protection (bulges, holding
/// bulkheads) of an armoured hull. *Guess* (history: battleships capsized 4–15 min after
/// three or four hits, `documentation/simulation/physics-review-ships.md`).
pub const PROTECTION: f64 = 0.2;
/// Sinking time × this with the realism switch `RealisticShipSinkingTime` (string 2346:
/// "The time it takes for a ship to sink is increased") when the OpenSH extra
/// `realistic_damage_factors` is on (the default of the tunable
/// `damage.realistic_sinking_factor`): the water comes in, moves and is pumped this many
/// times slower ([`Flood::step_at`]). In Faithful the pace is the one tuned to the observed
/// sinkings whatever the switch. *Guess* (`documentation/open-values.md`).
pub const REALISTIC_SINKING_FACTOR: f64 = 3.0;
/// Largest list the equilibrium solver returns.
const MAX_LIST: f64 = 75.0 * DEG;
/// A hull broken amidships by a contact hit: within this share of the length of midships, on
/// a ship shorter than [`GIRDER_LENGTH`], with damage at [`GIRDER_SHARE`] of its hit points
/// or more. *Guess* (history: small escorts broke in two;
/// `documentation/simulation/physics-review-ships.md`).
pub const GIRDER_ZONE: f64 = 0.15;
/// See [`GIRDER_ZONE`] (m).
pub const GIRDER_LENGTH: f64 = 120.0;
/// The share of her hit points a short hull's damage must reach for a contact hit amidships to
/// break her ([`GIRDER_ZONE`]; the default of the tunable `damage.girder_share`). *Guess*
/// (history: small escorts broke in two from one torpedo): one torpedo amidships (4 × the
/// set's torpedo effect, stock and OAE 600, GWX 539 hull points) breaks every hull of up to
/// 300 record hit points (1 200 hull points, 0.449 of them in GWX: every stock hull under
/// 120 m, most of the packs' destroyers and small merchants) and none of 400 (1 600: the
/// packs' heavier destroyers and torpedo boats).
pub const GIRDER_SHARE: f64 = 0.44;
/// Sheer of the deck at the bow: this share of the length plus [`SHEER_BASE`]; aft half of
/// it, rising with the square of the distance from midships (*naval architecture*: the
/// standard sheer of the period's load-line rules, about L/60 + 0.5 m forward). *Guess* that
/// the data's hulls follow it.
pub const SHEER: f64 = 1.0 / 60.0;
/// See [`SHEER`] (m).
pub const SHEER_BASE: f64 = 0.5;
/// Least freeboard (m).
const MIN_FREEBOARD: f64 = 1.0;
/// Permeability of machinery spaces (*historical: regulations*, review).
const MACHINERY: f64 = 0.85;
/// Permeability of empty spaces, peaks and accommodation (*historical: regulations*).
const EMPTY: f64 = 0.95;
/// Weight of the sea water that replaces oil in a cargo tank, as a share of its own
/// (`ρ_sw − ρ_oil = 0.15 ρ_sw`; *historical/naval architecture*, review).
const OIL_TANK_DENSITY: f64 = 0.15;

/// What a ship carries, which sets how she floods (the data has no cargo; chosen from the
/// cfg `UnitType` and the length).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CargoKind {
    /// Ore, coal or other dense cargo in long holds, deep laden: cargo ships under 100 m.
    Ore,
    /// General cargo (cargo ships of 100 m and more, coastal and unknown types).
    General,
    /// Oil in many small tanks with longitudinal bulkheads (tankers, replenishment oilers).
    Tanker,
    /// Passenger liners, troopships and auxiliary cruisers: close subdivision, high
    /// freeboard.
    Liner,
    /// Warships: short compartments, side spaces, high freeboard.
    Warship,
}

/// The per-kind numbers (all *guesses* within history's ranges unless the doc says else).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KindRow {
    /// Permeability of the cargo (hold) compartments.
    pub cargo_permeability: f64,
    /// Weight of the water in a cargo compartment as a share of sea water (tanks: 0.15).
    pub cargo_density: f64,
    /// Freeboard to the bulkhead deck as a share of the draught.
    pub freeboard: f64,
    /// Compartment length (m).
    pub compartment: f64,
    /// Free-surface breadth as a share of the beam (longitudinal bulkheads narrow it).
    pub free_surface: f64,
    /// Off-centre lever of the water in a holed compartment, share of the quarter beam.
    pub asymmetry: f64,
    /// Pump capacity (m³/s) plus this much per 1000 t of displacement.
    pub pumps: (f64, f64),
}

impl CargoKind {
    /// The kind for a cfg `UnitType` and length (`notes/content/units/README.md`): 0–12 warships,
    /// 13 auxiliary cruiser and 103 troop transport as liners, 100 replenishment and 101
    /// tanker as tankers, 102 cargo as ore under 100 m else general cargo.
    pub fn of(unit_type: i32, length: f64) -> Self {
        match unit_type {
            0..=12 => CargoKind::Warship,
            13 | 103 => CargoKind::Liner,
            100 | 101 => CargoKind::Tanker,
            102 if length < 100.0 => CargoKind::Ore,
            _ => CargoKind::General,
        }
    }

    /// The kind's numbers.
    pub fn row(self) -> KindRow {
        let row = |cargo_permeability,
                   cargo_density,
                   freeboard,
                   compartment,
                   free_surface,
                   asymmetry,
                   pumps| KindRow {
            cargo_permeability,
            cargo_density,
            freeboard,
            compartment,
            free_surface,
            asymmetry,
            pumps,
        };
        match self {
            // Ore takes a third of the hold; deep laden, long holds (history: ore ships sank
            // in 1–3 min).
            CargoKind::Ore => row(0.70, 1.0, 0.20, 20.0, 1.0, 0.15, (0.15, 0.0)),
            // General cargo 0.60 (review, regulations); 'tween decks and cargo narrow the
            // free surface.
            CargoKind::General => row(0.60, 1.0, 0.40, 15.0, 0.8, 0.15, (0.2, 0.0)),
            // Oil tanks: water replaces oil (0.15), three tanks across.
            CargoKind::Tanker => row(EMPTY, OIL_TANK_DENSITY, 0.30, 12.0, 0.33, 0.33, (0.3, 0.0)),
            // Accommodation 0.95, subdivision about 12 m, bulkhead deck high, many decks.
            CargoKind::Liner => row(EMPTY, 1.0, 0.60, 12.0, 0.6, 0.15, (0.5, 0.0)),
            // Machinery, magazines and stores 0.85; side spaces hold water on one side.
            CargoKind::Warship => row(MACHINERY, 1.0, 0.90, 10.0, 0.5, 0.4, (0.3, 0.05)),
        }
    }
}

/// How a ship was lost (the sinking motion follows it).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum LossMode {
    /// Reserve buoyancy gone: settles nearly level, then goes down.
    Founder,
    /// Down by the bow: the bow's deck went under.
    PlungeBow,
    /// Down by the stern.
    PlungeStern,
    /// Rolled over (list past the deck edge, or a negative GM).
    Capsize,
    /// The hull girder broke (structural damage, a keel or magazine hit).
    Break,
}

/// A surface hull as flooding sees it (metres, tonnes, m³).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShipModel {
    /// The cfg `UnitType` (−1 unknown).
    pub unit_type: i32,
    /// Cargo kind.
    pub kind: CargoKind,
    /// An armoured hull (cruisers, carriers, battleships: `UnitType` 6–11).
    pub armoured: bool,
    /// Length.
    pub length: f64,
    /// Beam.
    pub beam: f64,
    /// Draught.
    pub draft: f64,
    /// Freeboard to the bulkhead deck.
    pub freeboard: f64,
    /// Displacement (t).
    pub displacement: f64,
    /// Displaced volume (m³).
    pub volume: f64,
    /// Block coefficient (0.35..0.9).
    pub block: f64,
    /// Waterplane area (m²).
    pub waterplane: f64,
    /// Intact metacentric height (m).
    pub gm: f64,
    /// Centre of buoyancy above the keel (m; Morrish).
    pub kb: f64,
    /// Centre of gravity above the keel (m): `KB + BM − GM`.
    pub kg: f64,
    /// Transverse metacentric radius (m).
    pub bm: f64,
    /// Longitudinal metacentric radius (m).
    pub bml: f64,
    /// Number of compartments.
    pub compartments: usize,
    /// Pump capacity (m³/s).
    pub pump: f64,
}

impl ShipModel {
    /// The model of a hull of `dims`, cfg type `unit_type`, with metacentric height `gm`
    /// (the class's, `physics::HullResponse`; `None`: 0.05 × beam).
    pub fn new(dims: &HullProfile, unit_type: i32, gm: Option<f64>) -> Self {
        let kind = CargoKind::of(unit_type, dims.length);
        let r = kind.row();
        let length = dims.length.max(5.0);
        let beam = dims.beam.max(1.0);
        let draft = dims.draft.max(0.3);
        let displacement = dims.displacement.max(1.0);
        let volume = displacement / SEA_WATER;
        let block = (volume / (length * beam * draft)).clamp(0.35, 0.9);
        let cwp = (1.0 + 2.0 * block) / 3.0;
        let compartments = (length / r.compartment).round().clamp(3.0, 30.0) as usize;
        let gm = gm
            .filter(|g| g.is_finite() && *g > 0.0)
            .unwrap_or(0.05 * beam);
        let kb = draft * (5.0 / 6.0 - block / (3.0 * cwp));
        let bm = cwp * cwp * beam * beam / (12.0 * block * draft);
        Self {
            unit_type,
            kind,
            armoured: (6..=11).contains(&unit_type),
            length,
            beam,
            draft,
            freeboard: (r.freeboard * draft).max(MIN_FREEBOARD),
            displacement,
            volume,
            block,
            waterplane: cwp * length * beam,
            gm,
            kb,
            kg: kb + bm - gm,
            bm,
            bml: cwp * cwp * length * length / (12.0 * block * draft),
            compartments,
            pump: r.pumps.0 + r.pumps.1 * displacement / 1000.0,
        }
    }

    /// Length of one compartment (m).
    pub fn compartment_length(&self) -> f64 {
        self.length / self.compartments as f64
    }

    /// Centre of compartment `i` from midships, forward positive (m).
    pub fn centre(&self, i: usize) -> f64 {
        -self.length / 2.0 + (i as f64 + 0.5) * self.compartment_length()
    }

    /// Reserve buoyancy: the volume between the waterline and the bulkhead deck (m³).
    pub fn reserve(&self) -> f64 {
        self.waterplane * self.freeboard
    }

    /// Permeability and water density factor of compartment `i` (stern first): the
    /// machinery space aft on tankers and amidships otherwise, the peaks empty.
    pub fn compartment(&self, i: usize) -> (f64, f64) {
        let r = self.kind.row();
        let n = self.compartments;
        let machinery = match self.kind {
            CargoKind::Tanker => 0,
            _ => n / 2,
        };
        if self.kind == CargoKind::Warship || i == machinery {
            (MACHINERY, 1.0)
        } else if i == n - 1 || (i == 0 && self.kind != CargoKind::Tanker) {
            (EMPTY, 1.0)
        } else {
            (r.cargo_permeability, r.cargo_density)
        }
    }

    /// Height of the deck above the keel at compartment `i` (m): draught, freeboard and
    /// sheer.
    pub fn deck(&self, i: usize) -> f64 {
        let x = self.centre(i) / (self.length / 2.0);
        let bow = SHEER * self.length + SHEER_BASE;
        let sheer = if x > 0.0 { bow } else { 0.5 * bow };
        self.draft + self.freeboard + sheer * x * x
    }

    /// Floodable volume of compartment `i` up to the deck (m³).
    pub fn capacity(&self, i: usize) -> f64 {
        self.floor(i) * self.deck(i)
    }

    /// Water volume per metre of height in compartment `i` (m²).
    fn floor(&self, i: usize) -> f64 {
        self.compartment(i).0 * self.block * self.compartment_length() * self.beam
    }

    /// Area of one transverse bulkhead (m²).
    fn bulkhead_area(&self) -> f64 {
        self.block * self.beam * (self.draft + self.freeboard)
    }
}

/// A hole in one compartment.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Hole {
    /// Compartment index (stern first).
    pub compartment: usize,
    /// Area (m²).
    pub area: f64,
    /// Height of the hole above the keel (m).
    pub height: f64,
    /// Side: +1 starboard, −1 port.
    pub side: f64,
}

/// A ship's flooding state: holes, bulkhead leaks and the posture.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Flood {
    /// Holes.
    pub holes: Vec<Hole>,
    /// Leak area of each bulkhead (between compartment k and k + 1, m²).
    pub bulkheads: Vec<f64>,
    /// Sinkage (m, down).
    pub sinkage: f64,
    /// Trim (rad, bow up positive).
    pub trim: f64,
    /// List (rad, starboard down positive).
    pub list: f64,
    /// Effective metacentric height (m).
    pub gm: f64,
    /// The hull girder broke.
    pub broken: bool,
    /// Net inflow per compartment last tick (m³/s).
    pub rate: Vec<f64>,
    /// The state of each of the ship's flotation zones (`super::flotation`; empty: she
    /// floods by her holes alone).
    pub zones: Vec<super::flotation::ZoneWater>,
    /// Which side the zone water of each compartment lies to (−1 port .. +1 starboard).
    pub lean: Vec<f64>,
    /// Water the flooded zones hold (m³): the pumps cannot clear it.
    pub zone_water: f64,
}

impl Flood {
    /// The intact state of `m`.
    pub fn new(m: &ShipModel) -> Self {
        let n = m.compartments;
        Self {
            bulkheads: vec![BULKHEAD_LEAK * m.bulkhead_area(); n.saturating_sub(1)],
            gm: m.gm,
            rate: vec![0.0; n],
            ..Self::default()
        }
    }

    /// True if the ship floods by her flotation zones.
    pub fn zoned(&self) -> bool {
        !self.zones.is_empty()
    }

    /// Pours `volume` m³ of zone water into the compartments that the stretch `fore..aft`
    /// (metres from midships, forward +) covers, in proportion to the overlap, on `side`
    /// (−1 port .. +1 starboard); a stretch outside the hull goes to the end compartment.
    /// What a full compartment cannot take runs on to the nearest ones with room.
    pub fn pour(
        &mut self,
        m: &ShipModel,
        water: &mut [f64],
        span: [f64; 2],
        volume: f64,
        side: f64,
    ) {
        let n = m.compartments.min(water.len());
        if n == 0 || volume <= 0.0 {
            return;
        }
        if self.lean.len() != n {
            self.lean.resize(n, 0.0);
        }
        let seg = m.compartment_length();
        let (lo, hi) = (span[0].min(span[1]), span[0].max(span[1]));
        let shares: Vec<f64> = (0..n)
            .map(|c| {
                let start = -m.length / 2.0 + c as f64 * seg;
                (hi.min(start + seg) - lo.max(start)).max(0.0)
            })
            .collect();
        let total: f64 = shares.iter().sum();
        let mid = 0.5 * (lo + hi);
        let nearest = (((mid + m.length / 2.0) / seg).floor().max(0.0) as usize).min(n - 1);
        let side = side.clamp(-1.0, 1.0);
        let mut spill = 0.0;
        for (c, &share) in shares.iter().enumerate() {
            let part = if total > 0.0 {
                volume * share / total
            } else if c == nearest {
                volume
            } else {
                0.0
            };
            if part > 0.0 {
                spill += self.take(m, water, c, part, side);
            }
        }
        // The rest runs on, nearest compartment first (on a tie the one aft).
        let mut order: Vec<usize> = (0..n).collect();
        order.sort_by_key(|&c| c.abs_diff(nearest));
        for c in order {
            if spill <= 0.0 {
                break;
            }
            spill = self.take(m, water, c, spill, side);
        }
        self.zone_water += volume - spill.max(0.0);
    }

    /// Puts up to `part` m³ into compartment `c` (up to its capacity), with its side; returns
    /// what did not fit.
    fn take(&mut self, m: &ShipModel, water: &mut [f64], c: usize, part: f64, side: f64) -> f64 {
        let room = (m.capacity(c) - water[c]).max(0.0);
        let put = part.min(room);
        if put > 0.0 {
            // The side of the compartment's water: weighted by what each pour brought.
            let before = water[c].max(0.0);
            self.lean[c] = (self.lean[c] * before + side * put) / (before + put).max(1e-9);
            water[c] += put;
        }
        part - put
    }

    /// Opens a hole of `area` m² centred `along` metres from midships (forward +), `half`
    /// metres either way, at `height` above the keel on `side` (+1 starboard), shared by
    /// the compartments it overlaps; damages the bulkheads near it.
    pub fn breach(
        &mut self,
        m: &ShipModel,
        along: f64,
        half: f64,
        area: f64,
        height: f64,
        side: f64,
    ) {
        let area = if m.armoured { area * PROTECTION } else { area };
        let seg = m.compartment_length();
        let half = half.max(0.1);
        for c in 0..m.compartments {
            let lo = -m.length / 2.0 + c as f64 * seg;
            let overlap = ((along + half).min(lo + seg) - (along - half).max(lo)).max(0.0);
            if overlap > 0.0 {
                self.holes.push(Hole {
                    compartment: c,
                    area: area * overlap / (2.0 * half),
                    height: height.clamp(0.1, m.deck(c)),
                    side: if side < 0.0 { -1.0 } else { 1.0 },
                });
            }
        }
        let damaged = DAMAGED_BULKHEAD_LEAK * m.bulkhead_area();
        for (k, leak) in self.bulkheads.iter_mut().enumerate() {
            let x = -m.length / 2.0 + (k + 1) as f64 * seg;
            if (x - along).abs() <= half + BULKHEAD_REACH {
                *leak = leak.max(damaged);
            }
        }
    }

    /// The hull girder breaks at `along`: every bulkhead opens and a large hole opens at
    /// the break, at the keel.
    pub fn break_hull(&mut self, m: &ShipModel, along: f64) {
        if self.broken {
            return;
        }
        self.broken = true;
        let open = BROKEN_BULKHEAD * m.bulkhead_area();
        for leak in &mut self.bulkheads {
            *leak = leak.max(open);
        }
        let area = BROKEN_HOLE * m.beam * m.draft;
        let half = m.compartment_length() / 2.0;
        self.breach(m, along, half, area / 2.0, 0.5, 1.0);
        self.breach(m, along, half, area / 2.0, 0.5, -1.0);
    }

    /// One tick of flooding: hole, deck and bulkhead flows, pumps, then the posture.
    /// `water` holds each compartment's water (m³), filled up to [`ShipModel::capacity`].
    pub fn step(&mut self, m: &ShipModel, water: &mut [f64]) {
        self.step_at(m, water, 1.0);
    }

    /// [`Self::step`] with every flow (holes, decks, bulkheads, pumps) × `pace`: 1 the
    /// quick pace, 1 / [`REALISTIC_SINKING_FACTOR`] the realistic one. The posture follows
    /// the water at its own time constants either way.
    pub fn step_at(&mut self, m: &ShipModel, water: &mut [f64], pace: f64) {
        let n = m.compartments.min(water.len());
        if n == 0 {
            return;
        }
        let before: Vec<f64> = water[..n].to_vec();
        let floor: Vec<f64> = (0..n).map(|i| m.floor(i)).collect();
        let level: Vec<f64> = (0..n).map(|i| water[i] / floor[i]).collect();
        let outside = |i: usize, side: f64| {
            m.draft + self.sinkage - self.trim.sin() * m.centre(i)
                + self.list.sin() * side * m.beam / 2.0
        };
        let flow = |area: f64, head: f64| DISCHARGE * area * (2.0 * G * head).sqrt() * DT * pace;
        let opening = DECK_OPENINGS * m.compartment_length() * m.beam;
        let mut dv = vec![0.0; n];
        for h in &self.holes {
            let i = h.compartment;
            if i >= n {
                continue;
            }
            let out = outside(i, h.side);
            let head = out - level[i].max(h.height);
            // A full compartment passes water on only through the openings of its deck.
            let area = if level[i] >= m.deck(i) - 1e-6 {
                h.area.min(opening)
            } else {
                h.area
            };
            if head > 0.0 {
                dv[i] += flow(area, head).min(head * floor[i]);
            } else if level[i] > h.height {
                // The ship rose: water runs out down to the outside level or the hole.
                let head = level[i] - out.max(h.height);
                dv[i] -= flow(h.area, head).min(head * floor[i]);
            }
        }
        // A deck under water at the centre line (hatches, vents) lets the sea in.
        for i in 0..n {
            let out = outside(i, 0.0);
            let deck = m.deck(i);
            let head = out - deck.max(level[i]);
            if out > deck && head > 0.0 {
                dv[i] += flow(opening, head).min(head * floor[i]);
            }
        }
        // Bulkheads leak once the head across them is large enough (a broken hull at once).
        for k in 0..n - 1 {
            let (a, b) = (k, k + 1);
            let d = level[a] - level[b];
            if d.abs() <= BULKHEAD_HEAD && !self.broken {
                continue;
            }
            let (from, to) = if d > 0.0 { (a, b) } else { (b, a) };
            let equal = d.abs() * floor[a] * floor[b] / (floor[a] + floor[b]);
            let q = flow(self.bulkheads[k], d.abs()).min(equal).min(water[from]);
            dv[from] -= q;
            dv[to] += q;
        }
        for i in 0..n {
            water[i] = (water[i] + dv[i]).max(0.0);
        }
        // A full compartment passes its excess over the deck to the neighbour with room.
        for i in 0..n {
            let cap = m.capacity(i);
            if water[i] <= cap {
                continue;
            }
            let mut excess = water[i] - cap;
            water[i] = cap;
            for j in [i.wrapping_sub(1), i + 1] {
                if j < n && excess > 0.0 {
                    let take = excess.min((m.capacity(j) - water[j]).max(0.0));
                    water[j] += take;
                    excess -= take;
                }
            }
        }
        // Pumps work on the fullest compartment without a hole; what the flooded zones hold
        // is beyond them.
        let clearable = water[..n].iter().sum::<f64>() - self.zone_water;
        if !self.broken && m.pump > 0.0 && clearable > 0.0 {
            let holed = |i: usize| self.holes.iter().any(|h| h.compartment == i);
            if let Some(i) = (0..n)
                .filter(|&i| !holed(i) && water[i] > 0.0)
                .max_by(|&a, &b| water[a].total_cmp(&water[b]))
            {
                water[i] = (water[i] - (m.pump * DT * pace).min(clearable)).max(0.0);
            }
        }
        for i in 0..n {
            if i < self.rate.len() {
                self.rate[i] = (water[i] - before[i]) / DT;
            }
        }
        let (sinkage, trim, list, gm) = self.equilibrium(m, &water[..n]);
        let k = 1.0 - (-DT / POSE_TAU).exp();
        let kl = 1.0 - (-DT / LIST_TAU).exp();
        self.sinkage += (sinkage - self.sinkage) * k;
        self.trim += (trim - self.trim) * k;
        self.list += (list - self.list) * kl;
        self.gm = gm;
    }

    /// Equilibrium sinkage (m), trim and list (rad) and effective GM (m) for `water`.
    pub fn equilibrium(&self, m: &ShipModel, water: &[f64]) -> (f64, f64, f64, f64) {
        let r = m.kind.row();
        let l = m.compartment_length();
        let (mut weight, mut long, mut trans, mut free, mut vertical) = (0.0, 0.0, 0.0, 0.0, 0.0);
        for (i, &w) in water.iter().enumerate() {
            let (mu, density) = m.compartment(i);
            // Zone water weighs as sea water whatever the space held: the zones' shares
            // already tell how much of her buoyancy each holds.
            let density = if self.zoned() { 1.0 } else { density };
            let t = w * SEA_WATER * density;
            weight += t;
            long += t * m.centre(i);
            vertical += t * 0.5 * w / m.floor(i);
            let (area, side) = self
                .holes
                .iter()
                .filter(|h| h.compartment == i)
                .fold((0.0, 0.0), |(a, s), h| (a + h.area, s + h.area * h.side));
            if area > 0.0 {
                trans += t * r.asymmetry * (side / area) * m.beam / 4.0;
            } else if let Some(&lean) = self.lean.get(i) {
                trans += t * r.asymmetry * lean * m.beam / 4.0;
            }
            let fill = w / m.capacity(i);
            if fill > 0.0 && fill < FULL {
                let breadth = r.free_surface * m.beam * (fill / SPREAD_FILL).min(1.0);
                free += mu * l * breadth.powi(3) / 12.0;
            }
        }
        let displacement = m.displacement + weight;
        let sinkage = weight / (SEA_WATER * m.waterplane);
        let trim = -(long / (displacement * m.bml)).atan();
        // Added weight: the water's own centre of gravity lowers G; the added layer of
        // displacement raises B and BM falls with the larger volume (wall sides).
        let volume = displacement / SEA_WATER;
        let kg = (m.displacement * m.kg + vertical) / displacement;
        let kb = (m.volume * m.kb + (volume - m.volume) * (m.draft + 0.5 * sinkage)) / volume;
        let bm = m.bm * m.volume / volume;
        let gm = kb + bm - kg - free / volume;
        let fallback = if self.list < 0.0 { -1.0 } else { 1.0 };
        let list = wall_sided(gm, bm, trans / displacement, fallback);
        (sinkage, trim, list, gm)
    }

    /// The loss mode that fires first in the current posture, if any (a broken hull is
    /// reported as [`LossMode::Break`]).
    pub fn loss(&self, m: &ShipModel) -> Option<LossMode> {
        let left = m.freeboard - self.sinkage;
        let deck_edge = (2.0 * left.max(0.0) / m.beam).atan();
        let mode = if self.list.abs() > deck_edge + CAPSIZE_MARGIN
            || (self.gm < 0.0 && self.list.abs() > LOLL_CAPSIZE)
        {
            Some(LossMode::Capsize)
        } else if left > 0.0 && {
            let n = m.compartments;
            let under = (0..n)
                .filter(|&i| m.draft + self.sinkage - self.trim.sin() * m.centre(i) > m.deck(i))
                .count();
            under as f64 > PLUNGE_DECK_SHARE * n as f64
        } {
            Some(if self.trim < 0.0 {
                LossMode::PlungeBow
            } else {
                LossMode::PlungeStern
            })
        } else if left <= 0.0 {
            Some(LossMode::Founder)
        } else {
            None
        };
        mode.map(|mode| if self.broken { LossMode::Break } else { mode })
    }
}

/// The list (rad) where the wall-sided righting lever `sin φ·(GM + ½·BM·tan² φ)` equals the
/// heeling lever `lever` (m); with a negative GM and no lever the loll angle, to the side of
/// `fallback`'s sign. At most `MAX_LIST`.
pub fn wall_sided(gm: f64, bm: f64, lever: f64, fallback: f64) -> f64 {
    let sign = if lever > 0.0 {
        1.0
    } else if lever < 0.0 {
        -1.0
    } else if gm < 0.0 {
        fallback.signum()
    } else {
        return 0.0;
    };
    let target = lever.abs();
    let f = |phi: f64| phi.sin() * (gm + 0.5 * bm * phi.tan().powi(2)) - target;
    let (mut lo, mut hi) = (1e-6, MAX_LIST);
    if f(hi) < 0.0 {
        return sign * MAX_LIST;
    }
    if f(lo) >= 0.0 {
        return sign * lo;
    }
    for _ in 0..40 {
        let mid = 0.5 * (lo + hi);
        if f(mid) < 0.0 {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    sign * 0.5 * (lo + hi)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c2() -> ShipModel {
        ShipModel::new(
            &HullProfile {
                length: 140.5,
                beam: 19.5,
                draft: 7.8,
                height: 30.0,
                displacement: 14_225.0,
            },
            102,
            Some(1.47),
        )
    }

    #[test]
    fn wall_sided_small_angles_and_loll() {
        // Small angle: tan φ ≈ lever / GM.
        let phi = wall_sided(1.0, 4.0, 0.05, 1.0);
        assert!((phi - 0.05f64.atan()).abs() < 3e-3, "{phi}");
        // Negative GM, no lever: loll at tan φ = √(−2GM/BM).
        let loll = wall_sided(-0.2, 4.0, 0.0, -1.0);
        assert!((loll + (0.1f64).sqrt().atan()).abs() < 1e-6, "{loll}");
        assert_eq!(wall_sided(1.0, 4.0, 0.0, 1.0), 0.0);
    }

    #[test]
    fn hole_floods_to_the_outside_level() {
        let m = c2();
        let mut f = Flood::new(&m);
        let mut water = vec![0.0; m.compartments];
        f.breach(&m, 0.0, 1.0, 10.0, 3.0, 1.0);
        for _ in 0..(20 * 600) {
            f.step(&m, &mut water);
        }
        let i = m.compartments / 2;
        let level = water[i] / m.floor(i);
        // About level with the outside water (draught + sinkage), a little list.
        assert!(
            (level - (m.draft + f.sinkage)).abs() < 0.5,
            "level {level}, sinkage {}",
            f.sinkage
        );
        assert!(f.list > 0.0 && f.list < 5.0 * DEG, "list {}", f.list);
        assert!(f.loss(&m).is_none());
    }

    /// A C2 flooding by zones (one zone state is enough to mark her so).
    fn zoned(m: &ShipModel) -> (Flood, Vec<f64>) {
        let mut f = Flood::new(m);
        f.zones = vec![super::super::flotation::ZoneWater::default()];
        (f, vec![0.0; m.compartments])
    }

    #[test]
    fn zone_water_goes_where_the_zone_lies() {
        let m = c2();
        let (mut f, mut water) = zoned(&m);
        let seg = m.compartment_length();
        let k = m.compartments / 2;
        let start = -m.length / 2.0 + k as f64 * seg;
        // A zone spanning compartment k and half of the next one forward.
        f.pour(&m, &mut water, [start, start + 1.5 * seg], 300.0, 1.0);
        assert!((water[k] - 200.0).abs() < 1e-9, "{water:?}");
        assert!((water[k + 1] - 100.0).abs() < 1e-9, "{water:?}");
        assert_eq!(f.lean[k], 1.0);
        assert!((f.zone_water - 300.0).abs() < 1e-9);
        // The same amount from port: the compartment's water lies half to each side.
        f.pour(&m, &mut water, [start, start + seg], 200.0, -1.0);
        assert!(f.lean[k].abs() < 1e-12, "{}", f.lean[k]);
        // A zone beyond the hull's ends: the end compartment takes it.
        let (mut f, mut water) = zoned(&m);
        f.pour(&m, &mut water, [m.length, m.length + 5.0], 50.0, 0.0);
        assert_eq!(water[m.compartments - 1], 50.0);
    }

    #[test]
    fn a_full_compartment_passes_zone_water_on() {
        let m = c2();
        let (mut f, mut water) = zoned(&m);
        let seg = m.compartment_length();
        let k = m.compartments / 2;
        let start = -m.length / 2.0 + k as f64 * seg;
        let room = m.capacity(k);
        f.pour(&m, &mut water, [start, start + seg], room + 100.0, 1.0);
        // Full, and the rest in the next one aft (the nearer on a tie).
        assert!((water[k] - room).abs() < 1e-9);
        assert!((water[k - 1] - 100.0).abs() < 1e-9, "{water:?}");
        assert_eq!(water[k + 1], 0.0);
        assert!((f.zone_water - (room + 100.0)).abs() < 1e-9);
        // More than the whole hull holds: what does not fit is not counted.
        let (mut f, mut water) = zoned(&m);
        let all: f64 = (0..m.compartments).map(|c| m.capacity(c)).sum();
        f.pour(&m, &mut water, [start, start + seg], all + 500.0, 0.0);
        assert!((f.zone_water - all).abs() < 1e-6, "{} {all}", f.zone_water);
        assert!((water.iter().sum::<f64>() - all).abs() < 1e-6);
    }

    #[test]
    fn pumps_leave_zone_water_and_it_lists_her_to_its_side() {
        let m = c2();
        let (mut f, mut water) = zoned(&m);
        let seg = m.compartment_length();
        let k = m.compartments / 2;
        let start = -m.length / 2.0 + k as f64 * seg;
        f.pour(&m, &mut water, [start, start + seg], 400.0, 1.0);
        for _ in 0..(20 * 300) {
            f.step(&m, &mut water);
        }
        assert!((water.iter().sum::<f64>() - 400.0).abs() < 1e-6);
        assert!(f.list > 0.0, "list {}", f.list);
        // Water the pumps may clear goes; the zones' stays.
        water[k] += 50.0;
        for _ in 0..(20 * 3600) {
            f.step(&m, &mut water);
        }
        let left = water.iter().sum::<f64>();
        assert!((400.0 - 1e-6..450.0).contains(&left), "{left}");
        // To port it lists her the other way.
        let (mut f, mut water) = zoned(&m);
        f.pour(&m, &mut water, [start, start + seg], 400.0, -1.0);
        for _ in 0..(20 * 300) {
            f.step(&m, &mut water);
        }
        assert!(f.list < 0.0, "list {}", f.list);
    }
}
