//! What a campaign query returns: groups placed at a time, in the unit and route types of
//! the sim's mission loader ([`MisGroup`], [`MisUnit`], [`MisWaypoint`]), plus the
//! formation layout of random groups.

use opensh_core::coords::{GeoPos, WorldPos};
use opensh_sim::mission::mis::{MisFile, MisGroup, MisHeader, MisUnit, MisWaypoint};

use crate::layers::{GroupCategory, Layer, UnitKind};
use crate::route::{MotionState, PathPoint};
use crate::time::CampaignTime;

/// Identity of a placed group: stable across queries with the same seed, so a streaming
/// caller can tell groups apart over time.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub struct GroupKey {
    /// Layer of the template.
    pub layer: Layer,
    /// Index of the template in the campaign's list for that layer.
    pub index: u32,
    /// Spawn attempt number for random groups (0 for scripted and land groups).
    pub instance: u32,
}

/// One unit of a placed group.
#[derive(Debug, Clone, PartialEq)]
pub struct SpawnUnit {
    /// Instance name: a roster hull name in service at the date, else
    /// `<display name>#<n>` (unique inside the group).
    pub name: String,
    /// Unit class (`ClassName`); empty if none could be chosen (see
    /// [`SpawnGroup::unresolved_units`]).
    pub class: String,
    /// `Type` code.
    pub type_code: i64,
    /// Kind from the type code.
    pub kind: UnitKind,
    /// Country folder.
    pub origin: String,
    /// Side at the query time: the country's `DefSide.cfg` side, else the file's.
    pub side: i64,
    /// `Side` as written in the layer.
    pub file_side: i64,
    /// Escort of a random group.
    pub escort: bool,
    /// `DockedShip` of a scripted unit.
    pub docked: bool,
    /// Position (map metres; `y` = height).
    pub position: WorldPos,
    /// Heading, compass degrees.
    pub heading_deg: f64,
    /// Speed, knots.
    pub speed_kn: f64,
    /// `CrewRating`.
    pub crew_rating: i64,
    /// `CfgDate`.
    pub cfg_date: i64,
    /// `CargoExt`.
    pub cargo_ext: i64,
    /// `CargoInt`.
    pub cargo_int: i64,
    /// `Loadout`.
    pub loadout: Option<String>,
    /// Station relative to the group's reference point: metres to starboard and ahead.
    pub station: (f64, f64),
}

impl SpawnUnit {
    /// Latitude/longitude of the unit.
    pub fn geo(&self) -> GeoPos {
        self.position.to_geo()
    }
}

/// A group placed at a time.
#[derive(Debug, Clone, PartialEq)]
pub struct SpawnGroup {
    /// Identity.
    pub key: GroupKey,
    /// Template name (`GroupName`, or the unit name of a stand-alone unit).
    pub name: String,
    /// A stand-alone `[Unit n]` of its layer (a group of one), not a `[Group n]`.
    pub standalone: bool,
    /// Category.
    pub category: GroupCategory,
    /// When this instance started (spawn time of a random instance, entry time of a
    /// scripted group).
    pub started: CampaignTime,
    /// Reference point (the route position: the formation centre of a random group, the
    /// command unit of a scripted group), map metres.
    pub position: WorldPos,
    /// Course, compass degrees.
    pub course_deg: f64,
    /// Speed, knots.
    pub speed_kn: f64,
    /// Under way or stopped.
    pub state: MotionState,
    /// Index of the command unit in `units`.
    pub command: usize,
    /// Units (escorts last in random groups).
    pub units: Vec<SpawnUnit>,
    /// The rest of the route of the reference point, from the next waypoint on, placed
    /// (radius already applied, `Radius` 0) in map metres; `Loop` indices point into this
    /// list.
    pub route: Vec<MisWaypoint>,
    /// `DeleteOnLastWaypoint`.
    pub delete_on_last_waypoint: bool,
    /// `ReportPosMin` (-1 = never) and `ReportPosProbability`.
    pub report_pos: (i64, i64),
    /// Random units whose class could not be chosen from the roster (left out of
    /// `units`).
    pub unresolved_units: usize,
}

impl SpawnGroup {
    /// Latitude/longitude of the reference point.
    pub fn geo(&self) -> GeoPos {
        self.position.to_geo()
    }

    /// Units that are escorts / not escorts.
    pub fn count_escorts(&self) -> (usize, usize) {
        let e = self.units.iter().filter(|u| u.escort).count();
        (self.units.len() - e, e)
    }

    /// The group as a mission-file group for the sim's mission loader: every unit at its
    /// current position, heading and speed; the command unit carries the rest of the route
    /// (shifted by its station), the others keep station on it as the loader does for
    /// group members without waypoints.
    pub fn to_mis_group(&self) -> MisGroup {
        let command = self.units.get(self.command);
        let shift = command.map_or((0.0, 0.0), |c| {
            let p = self.position.to_mission();
            (c.position.east() - p[0], c.position.north() - p[1])
        });
        let units = self
            .units
            .iter()
            .enumerate()
            .map(|(i, u)| {
                let [long, lat, height] = u.position.to_mission();
                let waypoints = if i == self.command {
                    self.route
                        .iter()
                        .map(|w| MisWaypoint {
                            long: w.long + shift.0,
                            lat: w.lat + shift.1,
                            ..w.clone()
                        })
                        .collect()
                } else {
                    Vec::new()
                };
                MisUnit {
                    section: format!(
                        "Campaign {} {}.{}.Unit {}",
                        self.key.layer.suffix(),
                        self.key.index,
                        self.key.instance,
                        i + 1
                    ),
                    name: u.name.clone(),
                    class: u.class.clone(),
                    type_code: u.type_code,
                    origin: u.origin.clone(),
                    side: u.side,
                    commander: false,
                    entry_date: 0,
                    exit_date: 0,
                    long,
                    lat,
                    height,
                    heading_deg: u.heading_deg,
                    speed_kn: u.speed_kn,
                    delay_min: 0,
                    entry_time: 0,
                    exit_time: 0,
                    start_radius_km: 0.0,
                    delete_on_last_waypoint: self.delete_on_last_waypoint,
                    docked: u.docked,
                    crew_rating: u.crew_rating,
                    loadout: u.loadout.clone(),
                    cargo_int: (u.cargo_int >= 0).then_some(u.cargo_int),
                    cargo_ext: (u.cargo_ext >= 0).then_some(u.cargo_ext),
                    // The campaign's traffic is fitted for the campaign date.
                    cfg_date: None,
                    evolve: false,
                    route_ended: false,
                    waypoints,
                    next_wp: 0,
                }
            })
            .collect();
        MisGroup {
            name: self.name.clone(),
            command_unit_name: command.map(|c| c.name.clone()).unwrap_or_default(),
            units,
            start_radius_km: 0.0,
            category: match self.category {
                GroupCategory::Sea => 0,
                GroupCategory::Air => 1,
                GroupCategory::Land => 2,
                GroupCategory::Other(code) => code,
            },
        }
    }
}

/// A mission file holding `groups` (for [`opensh_sim::mission::build_scenario`] at
/// campaign start: add the player's unit to `units`, then build).
pub fn to_mis_file(groups: &[SpawnGroup], header: MisHeader) -> MisFile {
    MisFile {
        header,
        groups: groups
            .iter()
            .filter(|g| !g.units.is_empty())
            .map(SpawnGroup::to_mis_group)
            .collect(),
        ..MisFile::default()
    }
}

/// Distance of the escort screen outside the merchant columns, metres (OpenSH layout
/// choice, a guess: the data and our history notes give no screen distance).
pub const ESCORT_SCREEN_M: f64 = 3000.0;

/// Stations (starboard, ahead) in metres for `merchants` ships in `columns` columns at
/// `spacing` metres between columns and between ships in a column (one `Spacing` value
/// in the data; OpenSH uses it for both, a guess), centred on the reference point, and
/// `escorts` ships evenly round a screen [`ESCORT_SCREEN_M`] outside them, the first
/// ahead. Without merchants the escorts take the columns.
pub fn formation(merchants: usize, escorts: usize, columns: u32, spacing: f64) -> Vec<(f64, f64)> {
    let (column_ships, screen) = if merchants == 0 {
        (escorts, 0)
    } else {
        (merchants, escorts)
    };
    let cols = (columns.max(1) as usize).min(column_ships.max(1));
    let rows = column_ships.div_ceil(cols).max(1);
    let half_w = (cols - 1) as f64 * spacing * 0.5;
    let half_l = (rows - 1) as f64 * spacing * 0.5;
    let mut out = Vec::with_capacity(column_ships + screen);
    for i in 0..column_ships {
        let (col, row) = (i % cols, i / cols);
        out.push((col as f64 * spacing - half_w, half_l - row as f64 * spacing));
    }
    let (rw, rl) = (half_w + ESCORT_SCREEN_M, half_l + ESCORT_SCREEN_M);
    for e in 0..screen {
        let a = std::f64::consts::TAU * e as f64 / screen as f64;
        out.push((rw * a.sin(), rl * a.cos()));
    }
    out
}

/// A station (starboard, ahead) turned to `course_deg`: (east, north) metres.
pub(crate) fn rotate(station: (f64, f64), course_deg: f64) -> (f64, f64) {
    let (s, c) = course_deg.to_radians().sin_cos();
    let (right, ahead) = station;
    (right * c + ahead * s, -right * s + ahead * c)
}

/// The rest of a placed route from waypoint `next`, as mission waypoints with `Loop`
/// indices rebased: `points[next..]`, followed by the whole route again when a jump
/// points before `next` (so cycles keep working).
pub(crate) fn remaining_route(
    points: &[PathPoint],
    next: Option<usize>,
    height: f64,
) -> Vec<MisWaypoint> {
    let Some(next) = next.filter(|&n| n < points.len()) else {
        return Vec::new();
    };
    let head = points.len() - next;
    let needs_copy = points
        .iter()
        .any(|p| matches!(p.jump, Some((to, _)) if to < next));
    let wp = |p: &PathPoint, loop_to: Option<usize>| MisWaypoint {
        speed_kn: p.speed_kn,
        radius: 0.0,
        loop_to: loop_to.map(|l| l as i64),
        loop_probability: p.jump.map_or(100, |(_, prob)| prob),
        long: p.east,
        lat: p.north,
        height,
    };
    let mut out: Vec<MisWaypoint> = points[next..]
        .iter()
        .map(|p| {
            wp(
                p,
                p.jump
                    .map(|(to, _)| if to >= next { to - next } else { head + to }),
            )
        })
        .collect();
    if needs_copy {
        out.extend(
            points
                .iter()
                .map(|p| wp(p, p.jump.map(|(to, _)| head + to))),
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn convoy_layout() {
        let st = formation(6, 2, 3, 500.0);
        assert_eq!(st.len(), 8);
        // Two rows of three, centred.
        assert_eq!(st[0], (-500.0, 250.0));
        assert_eq!(st[5], (500.0, -250.0));
        // First escort ahead of the box, second astern.
        assert!((st[6].0).abs() < 1e-9 && (st[6].1 - 3250.0).abs() < 1e-9);
        assert!((st[7].1 + 3250.0).abs() < 1e-6);
        // Patrol without merchants: escorts in line.
        let st = formation(0, 3, 1, 600.0);
        assert_eq!(st, vec![(0.0, 600.0), (0.0, 0.0), (0.0, -600.0)]);
    }

    #[test]
    fn rotation() {
        let (e, n) = rotate((0.0, 100.0), 90.0);
        assert!((e - 100.0).abs() < 1e-9 && n.abs() < 1e-9);
        let (e, n) = rotate((100.0, 0.0), 90.0);
        assert!(e.abs() < 1e-9 && (n + 100.0).abs() < 1e-9);
    }

    #[test]
    fn rebased_route() {
        let p = |e: f64, jump| PathPoint {
            east: e,
            north: 0.0,
            speed_kn: 0.0,
            jump,
        };
        let pts = [
            p(0.0, None),
            p(1.0, Some((3, 50))),
            p(2.0, None),
            p(3.0, Some((0, 100))),
        ];
        let r = remaining_route(&pts, Some(1), 0.0);
        // [1, 2, 3] then the full route [0, 1, 2, 3].
        assert_eq!(r.len(), 7);
        assert_eq!(r[0].loop_to, Some(2)); // waypoint 3 is index 2 of the rest
        assert_eq!(r[2].loop_to, Some(3)); // back to waypoint 0 = start of the copy
        assert_eq!(r[6].loop_to, Some(3));
        assert!(remaining_route(&pts, None, 0.0).is_empty());
    }
}
