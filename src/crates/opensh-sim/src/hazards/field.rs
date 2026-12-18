//! Minefields and anti-submarine nets from the data's `[OrdnanceUnit N]` sections
//! (`notes/formats/mis/sections.md`): their geometry in the mission frame, and the mines of a field,
//! which are never stored but drawn the same way every time from the scenario seed
//! (`documentation/simulation/hazards.md`, "Hazards and aftermath").
//!
//! A minefield is the band swept by a circle along its waypoints, the waypoint's `Radius`
//! (km) the circle's radius, so half the band's width (the observer's reading, 2026-12-14);
//! a field with one waypoint is a disc. Where the circles of two segments overlap (at a
//! waypoint) the mines are those of one segment, so the density is not doubled. `Density`
//! is mines per km² (the same reading), drawn square by square of the minefield object's
//! `SquareLength` (20 m, `StaticObject` in `MineFieldDummy.dat`; the observer, 2026-12-13:
//! squares that fill with mines), each mine at a random place in its square and a depth
//! in a band centred on `HeightIntervalMin` as thick as the Min-Max gap. A net runs from the
//! entity's position through its waypoints and hangs from its `Height`.

use glam::{DVec2, DVec3};
use opensh_core::coords::WorldPos;
use opensh_formats::ini::{Comments, Ini, Section};

use crate::state::{Side, UnitId};
use crate::time::Tick;

/// Side of a minefield's square (m) when the data has no `SquareLength` (the stock
/// `MineFieldDummy.dat` value).
pub const SQUARE: f64 = 20.0;
/// Mines per square at most.
pub const MAX_PER_SQUARE: u32 = 8;

/// How a field's mines are laid out: the square's side and the mine's body radius (m),
/// both from the data ([`super::HazardConfig`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MineLayout {
    /// Side of a square (`SquareLength`).
    pub square: f64,
    /// Radius of a mine's body (a mine on the floor rests this high).
    pub body_radius: f64,
}
/// Metres in a km: a waypoint `Radius` (km) is the field's half width.
const KM: f64 = 1000.0;
/// Square metres in a km² (`Density` is mines per km²).
const KM2: f64 = KM * KM;

/// What an ordnance entity is (`Type` 500 / 501, else by `Class`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum FieldKind {
    /// A minefield (`Minefield`, type 500).
    #[default]
    Mines,
    /// An anti-submarine net (`AntiSubNet`, type 501).
    Net,
}

/// Whose a field is: a net acts on the boats of the other sides (a minefield hurts everyone,
/// only its dates matter: twoteam/behaviour_spec_two_team.md 11.2 (A)). `Unknown` (and `Neutral`)
/// fields act on every boat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum FieldOwner {
    /// Side not known.
    #[default]
    Unknown,
    /// The Axis (the player's side).
    Axis,
    /// The Allies.
    Allies,
    /// Neutral.
    Neutral,
}

impl FieldOwner {
    /// The owner of side `side`.
    pub fn of(side: Side) -> Self {
        match side {
            Side::Axis => Self::Axis,
            Side::Allies => Self::Allies,
            Side::Neutral => Self::Neutral,
        }
    }

    /// True if the field acts on a boat of `side`.
    pub fn threatens(self, side: Side) -> bool {
        match self {
            Self::Unknown | Self::Neutral => true,
            Self::Axis => side != Side::Axis,
            Self::Allies => side != Side::Allies,
        }
    }

    /// True if the field acts on a surface ship of `side`: only a field whose owner is
    /// known and not the ship's own (*guess*: a side's shipping keeps to the swept
    /// channels and opened gates of its own and its friends' fields; a field of unknown
    /// owner is left alone, so the data's harbour traffic is not held at its own nets).
    pub fn threatens_ship(self, side: Side) -> bool {
        match self {
            Self::Unknown => false,
            Self::Neutral => side != Side::Neutral,
            Self::Axis => side != Side::Axis,
            Self::Allies => side != Side::Allies,
        }
    }
}

/// One point of a field's line: mission frame at sea level, and the band's half width.
#[derive(Debug, Clone, Copy, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct FieldPoint {
    /// Position (mission frame, `y` = 0).
    pub position: DVec3,
    /// Half the field's width here (metres; 0 for nets).
    pub half_width: f64,
}

/// A minefield or net in the mission frame.
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Field {
    /// `Name`.
    pub name: String,
    /// Mines or net.
    pub kind: FieldKind,
    /// Whose it is.
    pub owner: FieldOwner,
    /// The line: waypoints (a net starts at the entity).
    pub points: Vec<FieldPoint>,
    /// `Density`: mines per km² (the observer's reading, 2026-12-14).
    pub density: f64,
    /// Shallowest mine depth (m, positive down; a net's `-HeightIntervalMax`; a minefield's
    /// band is centred on `-HeightIntervalMin`, see [`Field::from_ordnance`]).
    pub depth_top: f64,
    /// Deepest mine depth (m; a net's `-HeightIntervalMin`).
    pub depth_bottom: f64,
    /// The entity's `Height` (m, ≤ 0): where a net's top hangs.
    pub height: f64,
    /// In place from this simulation time on (s; `None`: from the start). A campaign
    /// layer's `GameEntryDate` after the patrol's start.
    pub from: Option<f64>,
    /// Gone from this simulation time on (s; `None`: never). A campaign layer's
    /// `GameExitDate` during the patrol.
    pub until: Option<f64>,
}

/// An `[OrdnanceUnit N]` as written (map metres, km, the file's heights): what a loader
/// hands to [`Field::from_ordnance`].
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Ordnance {
    /// `Name`.
    pub name: String,
    /// `Class` (`Minefield`, `AntiSubNet`).
    pub class: String,
    /// `Type` (500, 501; -1 if absent).
    pub type_code: i64,
    /// `Origin` (country).
    pub origin: String,
    /// `Side` (0 neutral, 1 Allies, 2 Axis).
    pub side: i64,
    /// `GameEntryDate` (`YYYYMMDD`, 0 if absent).
    pub entry_date: i64,
    /// `GameExitDate` (`YYYYMMDD`, 0 if absent).
    pub exit_date: i64,
    /// Entity position, map metres east.
    pub long: f64,
    /// Map metres north.
    pub lat: f64,
    /// `Height` (m).
    pub height: f64,
    /// `Density`.
    pub density: f64,
    /// `HeightIntervalMin` (m, negative).
    pub depth_min: f64,
    /// `HeightIntervalMax` (m, negative).
    pub depth_max: f64,
    /// Waypoints: map metres east, north and `Radius` (km).
    pub waypoints: Vec<(f64, f64, f64)>,
}

impl Ordnance {
    /// Mines or net, from `Type`, else from `Class`.
    pub fn kind(&self) -> Option<FieldKind> {
        match self.type_code {
            500 => Some(FieldKind::Mines),
            501 => Some(FieldKind::Net),
            _ if self.class.eq_ignore_ascii_case("Minefield") => Some(FieldKind::Mines),
            _ if self.class.eq_ignore_ascii_case("AntiSubNet") => Some(FieldKind::Net),
            _ => None,
        }
    }

    /// In service on `date` (`YYYYMMDD`; a 0 bound is open).
    pub fn active_on(&self, date: i64) -> bool {
        (self.entry_date <= 0 || self.entry_date <= date)
            && (self.exit_date <= 0 || date <= self.exit_date)
    }
}

/// The `[OrdnanceUnit N]` sections of a mission or layer file, with their waypoints, in
/// file order.
pub fn parse_ordnance(bytes: &[u8]) -> Vec<Ordnance> {
    let ini = Ini::parse(bytes, Comments::LineOnly);
    let mut out: Vec<(u32, Ordnance)> = Vec::new();
    let mut waypoints: Vec<(u32, u32, (f64, f64, f64))> = Vec::new();
    for s in &ini.sections {
        let Some(rest) = strip_prefix_ci(&s.name, "OrdnanceUnit ") else {
            continue;
        };
        match rest.split_once('.') {
            None => {
                if let Ok(n) = rest.trim().parse::<u32>() {
                    out.push((n, ordnance(s)));
                }
            }
            Some((n, wp)) => {
                let (Ok(n), Some(k)) = (
                    n.trim().parse::<u32>(),
                    strip_prefix_ci(wp, "Waypoint ").and_then(|k| k.trim().parse::<u32>().ok()),
                ) else {
                    continue;
                };
                let long = s.float_or("Long", f64::NAN);
                let lat = s.float_or("Lat", f64::NAN);
                if long.is_finite() && lat.is_finite() {
                    waypoints.push((n, k, (long, lat, s.float_or("Radius", 0.0).max(0.0))));
                }
            }
        }
    }
    waypoints.sort_by_key(|w| (w.0, w.1));
    out.sort_by_key(|o| o.0);
    for (n, _, wp) in waypoints {
        if let Some((_, o)) = out.iter_mut().find(|o| o.0 == n) {
            o.waypoints.push(wp);
        }
    }
    out.into_iter().map(|(_, o)| o).collect()
}

fn strip_prefix_ci<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    let head = s.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix)
        .then(|| &s[prefix.len()..])
}

fn ordnance(s: &Section) -> Ordnance {
    Ordnance {
        name: s.get("Name").unwrap_or_default().to_string(),
        class: s.get("Class").unwrap_or_default().to_string(),
        type_code: s.int_or("Type", -1),
        origin: s.get("Origin").unwrap_or_default().to_string(),
        side: s.int_or("Side", 0),
        entry_date: s.int_or("GameEntryDate", 0),
        exit_date: s.int_or("GameExitDate", 0),
        long: s.float_or("Long", f64::NAN),
        lat: s.float_or("Lat", f64::NAN),
        height: s.float_or("Height", 0.0),
        density: s.float_or("Density", 0.0).max(0.0),
        depth_min: s.float_or("HeightIntervalMin", 0.0),
        depth_max: s.float_or("HeightIntervalMax", 0.0),
        waypoints: Vec::new(),
    }
}

impl Field {
    /// The field of `o` in the frame whose origin is `origin`; its owner from the `Side`
    /// code (1 Allies, 2 Axis), else from `side_of_origin` (the country's side on the
    /// date, `DefSide.cfg`), else unknown. `None` for an unknown kind, a minefield without
    /// waypoints or density, or a net without a line.
    pub fn from_ordnance(
        o: &Ordnance,
        origin: WorldPos,
        side_of_origin: impl Fn(&str) -> Option<Side>,
    ) -> Option<Field> {
        let kind = o.kind()?;
        let at = |long: f64, lat: f64| {
            let mut p = origin.delta_to(WorldPos::from_mission(long, lat, 0.0));
            p.y = 0.0;
            p
        };
        let mut points: Vec<FieldPoint> = Vec::new();
        if kind == FieldKind::Net && o.long.is_finite() && o.lat.is_finite() {
            points.push(FieldPoint {
                position: at(o.long, o.lat),
                half_width: 0.0,
            });
        }
        for &(long, lat, radius_km) in &o.waypoints {
            points.push(FieldPoint {
                position: at(long, lat),
                half_width: if kind == FieldKind::Mines {
                    radius_km * KM
                } else {
                    0.0
                },
            });
        }
        let usable = match kind {
            FieldKind::Mines => {
                !points.is_empty() && o.density > 0.0 && points.iter().any(|p| p.half_width > 0.0)
            }
            FieldKind::Net => points.len() >= 2,
        };
        if !usable {
            return None;
        }
        let owner = match o.side {
            1 => FieldOwner::Allies,
            2 => FieldOwner::Axis,
            _ => side_of_origin(&o.origin).map_or(FieldOwner::Unknown, FieldOwner::of),
        };
        let (a, b) = (-o.depth_max, -o.depth_min);
        let (top, bottom) = match kind {
            // A minefield's band is centred on `HeightIntervalMin` with the thickness of the
            // Min-Max gap (twoteam/behaviour_spec_two_team.md 11.2 (A): -15 to -4 m lies about
            // 9.5-20.5 m down).
            FieldKind::Mines => {
                let (centre, half) = (b, (b - a).abs() / 2.0);
                ((centre - half).max(0.0), (centre + half).max(0.0))
            }
            FieldKind::Net => (a.min(b).max(0.0), a.max(b).max(0.0)),
        };
        Some(Field {
            name: o.name.clone(),
            kind,
            owner,
            points,
            density: o.density,
            depth_top: top,
            depth_bottom: bottom,
            height: o.height.min(0.0),
            from: None,
            until: None,
        })
    }

    /// In place at simulation time `seconds` (its window, [`Field::from`] .. [`Field::until`]).
    pub fn active_at(&self, seconds: f64) -> bool {
        self.from.is_none_or(|f| f <= seconds) && self.until.is_none_or(|u| seconds < u)
    }

    /// Horizontal bounds of the line widened by the band (x, z).
    pub fn bounds(&self) -> (DVec2, DVec2) {
        let mut lo = DVec2::splat(f64::INFINITY);
        let mut hi = DVec2::splat(f64::NEG_INFINITY);
        for p in &self.points {
            let c = DVec2::new(p.position.x, p.position.z);
            lo = lo.min(c - p.half_width);
            hi = hi.max(c + p.half_width);
        }
        (lo, hi)
    }

    /// True if the field's bounds come within `reach` of horizontal point `c`.
    pub fn near(&self, c: DVec2, reach: f64) -> bool {
        if self.points.is_empty() {
            return false;
        }
        let (lo, hi) = self.bounds();
        c.x >= lo.x - reach && c.x <= hi.x + reach && c.y >= lo.y - reach && c.y <= hi.y + reach
    }

    /// The line's segments (a one-point minefield is one segment of length 0).
    pub fn segments(&self) -> impl Iterator<Item = (usize, FieldPoint, FieldPoint)> + '_ {
        let n = self.points.len();
        let single = (n == 1).then(|| (0, self.points[0], self.points[0]));
        single
            .into_iter()
            .chain((1..n).map(move |i| (i - 1, self.points[i - 1], self.points[i])))
    }
}

/// One mine of a field.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mine {
    /// Its key in the field (segment, cell, index), stable for the scenario.
    pub key: u64,
    /// Centre of the mine's body (mission frame).
    pub position: DVec3,
}

/// A deterministic number in [0, 1) for field `field`, segment `segment`, cell `cell` and
/// draw `k` of scenario seed `seed`.
fn draw(seed: u64, field: u32, segment: u32, cell: u64, k: u64) -> f64 {
    crate::rng::unit_random(
        seed ^ crate::rng::seed_key::MINEFIELD,
        Tick(u64::from(field)),
        UnitId(segment),
        cell.wrapping_mul(64).wrapping_add(k),
    )
}

/// Mines in one square for `mean` mines per square, from `u` in [0, 1): the whole part,
/// plus one with the chance of the rest; capped.
fn square_count(mean: f64, u: f64) -> u32 {
    if mean <= 0.0 {
        return 0;
    }
    let whole = mean.floor();
    let n = whole as u32 + u32::from(u < mean - whole);
    n.min(MAX_PER_SQUARE)
}

/// Packs a cell: segment, along index, across index (offset), mine index.
fn mine_key(segment: usize, along: i64, across: i64, k: u32) -> u64 {
    ((segment as u64 & 0xFFFF) << 48)
        | (((along + (1 << 23)) as u64 & 0xFF_FFFF) << 24)
        | (((across + (1 << 11)) as u64 & 0xFFF) << 12)
        | (u64::from(k) & 0xFFF)
}

/// The mines of minefield `field` (index `index` in the state, scenario seed `seed`)
/// within `radius` metres horizontally of `c` (`around` = `(c, radius)`), each at its drawn depth; `floor` gives the
/// sea floor's depth under a point (a mine deeper than the floor lies on it, its body
/// radius above it).
pub fn mines_near(
    field: &Field,
    index: u32,
    seed: u64,
    (c, radius): (DVec2, f64),
    layout: MineLayout,
    floor: &dyn Fn(f64, f64) -> Option<f64>,
    out: &mut Vec<Mine>,
) {
    if field.kind != FieldKind::Mines || field.density <= 0.0 {
        return;
    }
    let hmax = field
        .points
        .iter()
        .map(|p| p.half_width)
        .fold(0.0, f64::max);
    if hmax <= 0.0 || !field.near(c, radius) {
        return;
    }
    let cell = layout.square.max(1.0);
    // Mines per square from mines per km².
    let mean = field.density * cell * cell / KM2;
    for (seg, a, b) in field.segments() {
        let p0 = DVec2::new(a.position.x, a.position.z);
        let p1 = DVec2::new(b.position.x, b.position.z);
        let len = p0.distance(p1);
        let dir = if len > 1e-6 {
            (p1 - p0) / len
        } else {
            DVec2::X
        };
        let normal = dir.perp();
        let rel = c - p0;
        let (u_c, v_c) = (rel.dot(dir), rel.dot(normal));
        // The segment's circles: round ends of the waypoints' radii.
        let (u_lo, u_hi) = (
            (u_c - radius).max(-a.half_width),
            (u_c + radius).min(len + b.half_width),
        );
        let half = a.half_width.max(b.half_width);
        let (v_lo, v_hi) = ((v_c - radius).max(-half), (v_c + radius).min(half));
        if u_lo > u_hi || v_lo > v_hi {
            continue;
        }
        for iu in (u_lo / cell).floor() as i64..=(u_hi / cell).floor() as i64 {
            for iv in (v_lo / cell).floor() as i64..=(v_hi / cell).floor() as i64 {
                let key = mine_key(seg, iu, iv, 0);
                let n = square_count(mean, draw(seed, index, seg as u32, key, 0));
                for k in 1..=n {
                    let u =
                        (iu as f64 + draw(seed, index, seg as u32, key, u64::from(k) * 4)) * cell;
                    let v = (iv as f64 + draw(seed, index, seg as u32, key, u64::from(k) * 4 + 1))
                        * cell;
                    let h = p0 + dir * u + normal * v;
                    // In this segment's band and in no earlier one's (where two overlap,
                    // the mines are the earlier segment's).
                    if h.distance(c) > radius
                        || !swept_contains(a, b, h)
                        || field
                            .segments()
                            .take(seg)
                            .any(|(_, e, f)| swept_contains(e, f, h))
                    {
                        continue;
                    }
                    let r = draw(seed, index, seg as u32, key, u64::from(k) * 4 + 2);
                    let mut depth = field.depth_top + (field.depth_bottom - field.depth_top) * r;
                    if let Some(f) = floor(h.x, h.y).filter(|f| f.is_finite() && *f > 0.0) {
                        depth = depth.min((f - layout.body_radius).max(0.0));
                    }
                    out.push(Mine {
                        key: mine_key(seg, iu, iv, k),
                        position: DVec3::new(h.x, -depth, h.y),
                    });
                }
            }
        }
    }
}

/// True if horizontal point `h` lies in the band a circle sweeps from `a` to `b`, its
/// radius going from `a`'s half width to `b`'s.
fn swept_contains(a: FieldPoint, b: FieldPoint, h: DVec2) -> bool {
    let p0 = DVec2::new(a.position.x, a.position.z);
    let d = DVec2::new(b.position.x, b.position.z) - p0;
    let len2 = d.length_squared();
    let t = if len2 > 1e-12 {
        ((h - p0).dot(d) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let half = a.half_width + (b.half_width - a.half_width) * t;
    h.distance(p0 + d * t) <= half
}

/// A net's panels: where each starts (mission frame, at sea level) and its compass
/// heading along the line, `stride` metres apart, for the panels whose start is within
/// `reach` of `c`.
pub fn net_panels(field: &Field, stride: f64, c: DVec2, reach: f64) -> Vec<(DVec3, f64)> {
    let mut out = Vec::new();
    if field.kind != FieldKind::Net || stride <= 0.0 || !field.near(c, reach) {
        return out;
    }
    for (_, a, b) in field.segments() {
        let d = b.position - a.position;
        let len = d.length();
        if len <= 1e-6 {
            continue;
        }
        let heading = d.x.atan2(-d.z);
        let n = (len / stride).ceil().max(1.0) as usize;
        for i in 0..n {
            let p = a.position + d * ((i as f64 * stride) / len);
            if DVec2::new(p.x, p.z).distance(c) <= reach {
                out.push((p, heading));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests;
