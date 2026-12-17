//! Searchlights (`documentation/simulation/searchlights.md`, "Searchlights"): the lights of ships (the
//! `L` mounts of their `.eqp`, *data*: 33 stock classes, escorts and warships) and of the
//! coastal searchlight sites (`land`).
//!
//! The rule is the observer's (2026-12-13, `notes/observed/career/campaign-world.md`), the same in all
//! three sets and for ships and shore alike:
//! - off by day; at night a light comes on when a contact its owner has **spotted** is
//!   within [`REACH_M`], aims at the nearest such contact and sweeps back and forth around
//!   it: ±[`SWEEP_VAGUE_DEG`] while the contact is only a vague sighting, ±[`SWEEP_FIRM_DEG`]
//!   once it is firmly identified; it goes dark when nothing is left within reach;
//! - spotting comes first: the light shows the boat she has been seen, it does not help
//!   anyone see her (night spotting stays the lookouts' and the sites' own sight).
//!
//! A ship's spotting is its sensors' (a held contact, `sensors`); a site's is its sight
//! (`land`). "Firmly identified" is read as held for [`IDENTIFY_S`] (*guess*: the
//! simulation keeps no identification level).

mod data;
mod save;

pub use data::{Lamp, LampLibrary, RANGE_UNIT_M};

use glam::DVec3;
use opensh_core::angle::horizontal;
use opensh_vfs::Vfs;

use crate::physics::SubmarineParams;
use crate::state::{SimState, UnitId, UnitKind};
use crate::time::{DT, Tick};

/// How far a searchlight reaches (m) when its lamp has no record (`data`): the observer, 2026-12-13 ("about 2 km", ships and
/// shore batteries alike, the same in all three sets).
pub const REACH_M: f64 = 2000.0;
/// Half the sweep around a contact only vaguely sighted (degrees; the observer).
pub const SWEEP_VAGUE_DEG: f64 = 45.0;
/// Half the sweep around a contact firmly identified (degrees; the observer).
pub const SWEEP_FIRM_DEG: f64 = 22.0;
/// Seconds a contact is held before it counts as firmly identified. *Guess.*
pub const IDENTIFY_S: f64 = 20.0;
/// Seconds of one sweep, there and back. *Guess.*
pub const SWEEP_PERIOD_S: f64 = 8.0;
/// Height of a ship's light above her waterline (m). *Guess* (a bridge or searchlight
/// platform; the mount's node is kept in [`Searchlight::node`] for the picture).
pub const SHIP_LIGHT_HEIGHT_M: f64 = 10.0;
/// Height of a site's light above its guns' place (m). *Guess.*
pub const SITE_LIGHT_HEIGHT_M: f64 = 5.0;

/// One searchlight.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Searchlight {
    /// The ship carrying it (unit number), if a ship's.
    pub unit: Option<u32>,
    /// The land site it stands on (index into `state.land.sites`), if a site's.
    pub site: Option<u32>,
    /// The mount's node in the ship's `.eqp` (`L01` …; empty for a site).
    pub node: String,
    /// The contact it lights (unit number): the light burns while this is set.
    pub target: Option<u32>,
    /// When it took that contact.
    pub since: Tick,
    /// Reach from the lamp's own record (m; 0 = no record: [`REACH_M`]).
    pub reach: f64,
    /// Half the cone's opening from the record (degrees; 0 = no record).
    pub cone_deg: f64,
    /// Beam colour from the record, packed `0xRRGGBB` (0 = no record).
    pub color: u32,
}

impl Searchlight {
    /// A light with the record of `lamp`.
    fn with_lamp(mut self, lamp: Option<&Lamp>) -> Self {
        if let Some(l) = lamp {
            self.reach = l.reach_m;
            self.cone_deg = l.half_angle_deg;
            self.color = l.packed_color();
        }
        self
    }

    /// How far this light reaches (m): its record's, else [`REACH_M`].
    pub fn reach_m(&self) -> f64 {
        if self.reach > 0.0 {
            self.reach
        } else {
            REACH_M
        }
    }
}

/// Every searchlight in the scenario.
#[derive(Debug, Clone, Default)]
pub struct SearchlightState {
    /// Lights, ships' and sites'.
    pub lights: Vec<Searchlight>,
}

/// A burning light, for the picture.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BeamView {
    /// Where the beam starts (mission frame).
    pub origin: DVec3,
    /// Where it points (unit vector, mission frame), the sweep included.
    pub direction: DVec3,
    /// How far it reaches (m).
    pub reach: f64,
    /// Half the cone's opening (degrees; 0: the picture's own).
    pub cone_deg: f64,
    /// Beam colour `0xRRGGBB` (0: the picture's own).
    pub color: u32,
    /// The contact it lights.
    pub target: UnitId,
    /// The ship carrying it (`None`: a shore light).
    pub unit: Option<UnitId>,
}

/// Registers a ship's lights from her `.eqp` (`L` mounts on `date`, the mission's
/// `loadout`); a second call replaces them.
pub fn fit_unit(
    vfs: &Vfs,
    state: &mut SimState,
    id: UnitId,
    model: &str,
    date: u32,
    loadout: Option<&str>,
) {
    if state.units[id.index()].kind != UnitKind::Ship {
        return;
    }
    let Ok(bytes) = vfs.read(&opensh_vfs::sibling(model, "eqp")) else {
        return;
    };
    let options = opensh_assets::unit::UnitOptions {
        date: Some(date),
        loadout: loadout.map(str::to_string),
        ..Default::default()
    };
    let lamps = LampLibrary::shared(vfs);
    let nodes: Vec<(String, Option<Lamp>)> =
        opensh_assets::unit::select_equipment(&bytes, &options)
            .into_iter()
            .filter(|e| e.node.to_ascii_uppercase().starts_with('L'))
            .map(|e| (e.node, lamps.get(&e.link).copied()))
            .collect();
    state.searchlights.lights.retain(|l| l.unit != Some(id.0));
    for (node, lamp) in nodes {
        state.searchlights.lights.push(
            Searchlight {
                unit: Some(id.0),
                node,
                ..Searchlight::default()
            }
            .with_lamp(lamp.as_ref()),
        );
    }
}

/// Registers the light of land site `site` (a searchlight site).
pub fn add_site(state: &mut SimState, site: usize) {
    state.searchlights.lights.push(Searchlight {
        site: Some(site as u32),
        ..Searchlight::default()
    });
}

impl SearchlightState {
    /// A ship taken out of the scenario for good or a wreck at rest
    /// (`SimState::release_unit`): her lights go. A light whose ship is not alive and in play
    /// burns no more ([`update`]), so only the list was growing (a patrol kept every escort's
    /// lights it ever streamed in, and walked them every tick).
    pub(crate) fn release(&mut self, id: UnitId) {
        self.lights.retain(|l| l.unit != Some(id.0));
    }

    /// The lights of land sites `gone` names (taken out of play for good,
    /// [`crate::land::remove_group`]) go: such a site's light burns no more.
    pub(crate) fn release_sites(&mut self, gone: impl Fn(usize) -> bool) {
        self.lights
            .retain(|l| l.site.is_none_or(|s| !gone(s as usize)));
    }
}

/// The lights of the ships in `state` (for tests and tools).
pub fn count(state: &SimState) -> usize {
    state.searchlights.lights.len()
}

/// Where a light stands now, if its owner is still there.
fn origin(state: &SimState, l: &Searchlight) -> Option<(DVec3, crate::state::Side)> {
    if let Some(u) = l.unit {
        let unit = state.units.get(u as usize)?;
        if !unit.alive || unit.removed {
            return None;
        }
        let p = state.bodies[u as usize].position;
        return Some((p + DVec3::Y * SHIP_LIGHT_HEIGHT_M, unit.side));
    }
    let site = state.land.sites.get(l.site? as usize)?;
    site.in_action()
        .then(|| (site.position + DVec3::Y * SITE_LIGHT_HEIGHT_M, site.side))
}

/// Per tick, after the land defences: each light takes the nearest spotted contact within
/// reach at night, or goes dark.
pub fn update(state: &mut SimState) {
    if state.searchlights.lights.is_empty() {
        return;
    }
    let dark = crate::land::dark(state);
    let tick = state.tick;
    // The units a light can turn on (live ships and surfaced boats), gathered once.
    let candidates: Vec<UnitId> = if dark {
        state
            .live_ids()
            .filter(|&id| {
                let u = &state.units[id.index()];
                u.alive
                    && !u.removed
                    && match u.kind {
                        UnitKind::Ship => true,
                        UnitKind::Submarine => SubmarineParams::surfaced(&state.bodies[id.index()]),
                        _ => false,
                    }
            })
            .collect()
    } else {
        Vec::new()
    };
    for i in 0..state.searchlights.lights.len() {
        let l = &state.searchlights.lights[i];
        let target = if dark {
            origin(state, l)
                .and_then(|(from, side)| nearest_spotted(state, &candidates, l, from, side))
        } else {
            None
        };
        let l = &mut state.searchlights.lights[i];
        if target != l.target {
            l.target = target;
            l.since = tick;
        }
    }
}

/// The nearest contact within reach the light's owner has spotted.
fn nearest_spotted(
    state: &SimState,
    candidates: &[UnitId],
    l: &Searchlight,
    from: DVec3,
    side: crate::state::Side,
) -> Option<u32> {
    candidates
        .iter()
        .copied()
        .filter(|&id| crate::sensors::acoustic::hostile(side, state.units[id.index()].side))
        .map(|id| (id, horizontal(state.bodies[id.index()].position - from)))
        .filter(|&(id, d)| {
            d <= l.reach_m()
                && match (l.unit, l.site) {
                    (Some(u), _) => state.sensors.holds(UnitId(u), id),
                    (None, Some(s)) => state
                        .land
                        .sites
                        .get(s as usize)
                        .is_some_and(|site| crate::land::site_sees(state, site, d)),
                    _ => false,
                }
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(id, _)| id.0)
}

/// The burning lights with their sweep at the current tick.
pub fn beams(state: &SimState) -> Vec<BeamView> {
    state
        .searchlights
        .lights
        .iter()
        .filter_map(|l| {
            let t = l.target?;
            let (from, _) = origin(state, l)?;
            let to = state.bodies.get(t as usize)?.position + DVec3::Y * 2.0;
            let held = state.tick.0.saturating_sub(l.since.0) as f64 * DT;
            let half = if held < IDENTIFY_S {
                SWEEP_VAGUE_DEG
            } else {
                SWEEP_FIRM_DEG
            };
            let phase = std::f64::consts::TAU * held / SWEEP_PERIOD_S;
            let d = to - from;
            let bearing = d.x.atan2(-d.z) + half.to_radians() * phase.sin();
            let range = horizontal(d).max(1.0);
            let dir = DVec3::new(bearing.sin() * range, d.y, -bearing.cos() * range).normalize();
            Some(BeamView {
                origin: from,
                direction: dir,
                reach: l.reach_m(),
                cone_deg: l.cone_deg,
                color: l.color,
                target: UnitId(t),
                unit: l.unit.map(UnitId),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::land::{LandSiteSpec, site_of};
    use crate::physics::{HullDims, ShipParams};
    use crate::state::{Body, ClassParams, Side, UnitClass};

    fn scene(daylight: f64, boat_x: f64) -> SimState {
        let mut state = SimState::new(5);
        let mut sub = SubmarineParams::default();
        sub.ship.hull = HullDims {
            length: 67.0,
            beam: 6.0,
            draught: 4.8,
        };
        let boat = state.add_class(UnitClass {
            name: "Boat".into(),
            model: "boat.dat".into(),
            params: ClassParams::Submarine(sub),
        });
        let ship = state.add_class(UnitClass {
            name: "Escort".into(),
            model: "escort.dat".into(),
            params: ClassParams::Ship(ShipParams::default()),
        });
        state.spawn(
            "boat",
            UnitKind::Submarine,
            Side::Axis,
            boat,
            true,
            Body {
                position: DVec3::new(boat_x, 0.0, 0.0),
                ..Body::default()
            },
        );
        state.spawn(
            "escort",
            UnitKind::Ship,
            Side::Allies,
            ship,
            false,
            Body::default(),
        );
        state.sensors.environment.daylight = daylight;
        state.sensors.environment.visibility = 20_000.0;
        state.searchlights.lights.push(Searchlight {
            unit: Some(1),
            node: "L01".into(),
            ..Searchlight::default()
        });
        state
    }

    #[test]
    fn a_ship_light_burns_at_night_on_a_spotted_contact_within_reach() {
        // Not spotted: dark.
        let mut s = scene(0.0, 1500.0);
        update(&mut s);
        assert_eq!(s.searchlights.lights[0].target, None);
        // Spotted within 2 km: on, aimed at her.
        s.sensors.force_hold(UnitId(1), UnitId(0));
        update(&mut s);
        assert_eq!(s.searchlights.lights[0].target, Some(0));
        let b = beams(&s);
        assert_eq!(b.len(), 1);
        assert!(b[0].direction.x > 0.0, "points east at the boat");
        // By day: off.
        s.sensors.environment.daylight = 1.0;
        update(&mut s);
        assert!(beams(&s).is_empty());
        // Spotted beyond 2 km: off.
        let mut far = scene(0.0, 2500.0);
        far.sensors.force_hold(UnitId(1), UnitId(0));
        update(&mut far);
        assert_eq!(far.searchlights.lights[0].target, None);
    }

    #[test]
    fn a_lamps_own_reach_decides() {
        // A 500 m lamp does not light a contact at 1500 m; a 4 km lamp lights one at 3 km.
        let mut s = scene(0.0, 1500.0);
        s.searchlights.lights[0].reach = 500.0;
        s.sensors.force_hold(UnitId(1), UnitId(0));
        update(&mut s);
        assert_eq!(s.searchlights.lights[0].target, None);
        let mut far = scene(0.0, 3000.0);
        far.searchlights.lights[0].reach = 4000.0;
        far.searchlights.lights[0].color = 0xFFEEDD;
        far.sensors.force_hold(UnitId(1), UnitId(0));
        update(&mut far);
        let b = beams(&far);
        assert_eq!((b.len(), b[0].reach, b[0].color), (1, 4000.0, 0xFFEEDD));
    }

    #[test]
    fn a_ship_removed_for_good_takes_her_lights_along() {
        let mut s = scene(0.0, 1500.0);
        // Another ship's light stays.
        s.searchlights.lights.push(Searchlight {
            unit: Some(0),
            node: "L01".into(),
            ..Searchlight::default()
        });
        crate::mission::remove_units(&mut s, &[UnitId(1)]);
        assert_eq!(count(&s), 1);
        assert_eq!(s.searchlights.lights[0].unit, Some(0));
    }

    #[test]
    fn the_sweep_narrows_once_the_contact_is_identified() {
        let mut s = scene(0.0, 1000.0);
        s.sensors.force_hold(UnitId(1), UnitId(0));
        update(&mut s);
        let widest = |s: &mut SimState, from: u64| {
            let mut w: f64 = 0.0;
            for k in 0..(SWEEP_PERIOD_S / DT) as u64 {
                s.tick = Tick(from + k);
                let d = beams(s)[0].direction;
                w = w.max(d.z.atan2(d.x).abs());
            }
            w.to_degrees()
        };
        let vague = widest(&mut s, 0);
        let firm = widest(&mut s, (IDENTIFY_S / DT) as u64 + 1);
        assert!((vague - SWEEP_VAGUE_DEG).abs() < 2.0, "{vague}");
        assert!((firm - SWEEP_FIRM_DEG).abs() < 2.0, "{firm}");
    }

    #[test]
    fn a_shore_light_follows_its_sites_sight() {
        let mut s = scene(0.0, 1500.0);
        s.searchlights.lights.clear();
        let spec = LandSiteSpec {
            name: "light".into(),
            class: "CDSearchLight".into(),
            side: Side::Allies,
            position: DVec3::ZERO,
            heading: 0.0,
            crew_rating: 3,
            loadout: None,
            group: 1,
        };
        s.land.sites.push(site_of(&spec, &[]).unwrap());
        add_site(&mut s, 0);
        // The night silhouette carries 3 km: seen at 1.5 km, lit.
        update(&mut s);
        assert_eq!(s.searchlights.lights[0].target, Some(0));
        // Gone from play: dark.
        s.land.sites[0].active = false;
        update(&mut s);
        assert_eq!(s.searchlights.lights[0].target, None);
    }
}
