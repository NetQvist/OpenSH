//! Searchlights (`documentation/simulation/searchlights.md`, "Searchlights"): the lights of ships (the
//! `L` mounts of their `.eqp`, *data*: 33 stock classes, escorts and warships) and of the
//! coastal searchlight sites (`land`).
//!
//! The rule is the observer's (2026-12-13, `notes/observed/career/campaign-world.md`), the same in all
//! three sets and for ships and shore alike:
//! - off by day; at night a light comes on when a contact its owner has **spotted** is
//!   within [`REACH_M`], aims at the nearest such contact and sweeps back and forth around
//!   it: ±[`SWEEP_VAGUE_DEG`] while the contact is only a vague sighting, ±[`SWEEP_FIRM_DEG`]
//!   once it is firmly identified; it goes dark when nothing is left within reach; every
//!   sea contact, a surfaced boat too, gets the sweep (the observation; it ranks above
//!   twoteam/behaviour_spec_two_team.md 11.1 (A)'s steady beam on a submarine, and
//!   twoteam/ai_escorts_spec_two_team.md 11.1 (A) agrees); an aircraft held by the
//!   owner's sensors gets a steady beam (twoteam/ai_escorts_spec_two_team.md 11.1 (A));
//! - the beam aims at the contact's last known position (the owner's held fix) and
//!   the lamp trains and elevates at [`TRAIN_RATE_DEG_S`] within [`ELEVATION_MIN_DEG`]..
//!   [`ELEVATION_MAX_DEG`]; a sweep runs at a rate drawn afresh at each re-aim;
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
/// Half the sweep around a contact identified in part (degrees; the observer's "about 22",
/// twoteam/behaviour_spec_two_team.md 11.1 (A): 22.5).
pub const SWEEP_FIRM_DEG: f64 = 22.5;
/// The slowest sweep rate of a rough contact (degrees per second; twoteam/behaviour_spec_two_team.md 11.1 (A)).
pub const SWEEP_RATE_MIN_DEG_S: f64 = 1.5;
/// The fastest sweep rate of a rough contact (degrees per second; twoteam/behaviour_spec_two_team.md 11.1 (A)).
pub const SWEEP_RATE_MAX_DEG_S: f64 = 4.5;
/// The sweep rate of a partly identified contact relative to a rough one
/// (twoteam/behaviour_spec_two_team.md 11.1 (A): half).
pub const SWEEP_PARTIAL_RATE_FACTOR: f64 = 0.5;
/// How fast the light trains and elevates (degrees per second; twoteam/behaviour_spec_two_team.md 11.1 (A)).
pub const TRAIN_RATE_DEG_S: f64 = 30.0;
/// Lowest elevation of the beam (degrees; twoteam/behaviour_spec_two_team.md 11.1 (A)).
pub const ELEVATION_MIN_DEG: f64 = -10.0;
/// Highest elevation of the beam (degrees; twoteam/behaviour_spec_two_team.md 11.1 (A)).
pub const ELEVATION_MAX_DEG: f64 = 89.0;
/// Salt of the sweep-rate draws.
const SWEEP_SALT: u64 = 0x5EA2_C11A_0000;
/// Seconds a contact is held before it counts as firmly identified. *Guess.*
pub const IDENTIFY_S: f64 = 20.0;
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
    /// Where the beam points now (compass radians; not saved).
    pub yaw: f64,
    /// Its elevation (radians; not saved).
    pub elev: f64,
    /// The beam has been trained on a contact once (not saved).
    pub trained: bool,
    /// Sweep offset from the aim (degrees; not saved).
    pub offset: f64,
    /// Sweep direction, +1 or -1 (0 = unset; not saved).
    pub dir: f64,
    /// Present sweep rate (degrees per second; 0 = draw one; not saved).
    pub rate: f64,
    /// Sweep level in force (0 steady, 1 rough, 2 partial; not saved).
    pub level: u8,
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
    // The units a light can turn on (live ships, surfaced boats and aircraft), gathered
    // once.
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
                        UnitKind::Aircraft => true,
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
        let aim = target.and_then(|t| aim_point(state, &state.searchlights.lights[i], t));
        let from = origin(state, &state.searchlights.lights[i]).map(|o| o.0);
        let steady = target.is_some_and(|t| state.units[t as usize].kind == UnitKind::Aircraft);
        let seed = state.seed;
        let owner = UnitId(state.searchlights.lights[i].unit.unwrap_or(0));
        let l = &mut state.searchlights.lights[i];
        if target != l.target {
            l.target = target;
            l.since = tick;
            l.rate = 0.0;
            l.dir = 0.0;
            l.offset = 0.0;
        }
        let (Some(_), Some(aim), Some(from)) = (l.target, aim, from) else {
            continue;
        };
        let held = tick.0.saturating_sub(l.since.0) as f64 * DT;
        let level = if steady {
            0
        } else if held < IDENTIFY_S {
            1
        } else {
            2
        };
        if level != l.level {
            l.level = level;
            l.rate = 0.0;
        }
        let half = match level {
            0 => 0.0,
            1 => SWEEP_VAGUE_DEG,
            _ => SWEEP_FIRM_DEG,
        };
        let draw = |l: &mut Searchlight, n: u64| {
            let r = crate::rng::unit_random(seed, tick, owner, SWEEP_SALT + i as u64 * 16 + n);
            let base = SWEEP_RATE_MIN_DEG_S + (SWEEP_RATE_MAX_DEG_S - SWEEP_RATE_MIN_DEG_S) * r;
            l.rate = if l.level == 2 {
                base * SWEEP_PARTIAL_RATE_FACTOR
            } else {
                base
            };
        };
        if half == 0.0 {
            l.offset = 0.0;
        } else {
            if l.dir == 0.0 {
                l.dir = 1.0;
            }
            if l.rate <= 0.0 {
                draw(l, 0);
            }
            l.offset = (l.offset + l.dir * l.rate * DT).clamp(-half, half);
            if l.offset.abs() >= half {
                // End of the sweep: re-aim and draw a fresh rate.
                l.dir = -l.dir;
                draw(l, 1);
            }
        }
        let d = aim - from;
        let want_yaw = d.x.atan2(-d.z) + l.offset.to_radians();
        let want_elev = d.y.atan2(horizontal(d).max(1.0)).clamp(
            ELEVATION_MIN_DEG.to_radians(),
            ELEVATION_MAX_DEG.to_radians(),
        );
        if !l.trained {
            l.yaw = want_yaw;
            l.elev = want_elev;
            l.trained = true;
        } else {
            let step = (TRAIN_RATE_DEG_S * DT).to_radians();
            let dy = (want_yaw - l.yaw + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU)
                - std::f64::consts::PI;
            l.yaw += dy.clamp(-step, step);
            l.elev += (want_elev - l.elev).clamp(-step, step);
        }
    }
}

/// Where a light aims: the contact's last known position (the owning ship's held fix), the
/// true place for a site's light (it has no tracks).
fn aim_point(state: &SimState, l: &Searchlight, t: u32) -> Option<DVec3> {
    let truth = state.bodies[t as usize].position;
    // A fix far from the contact (over a quarter of the reach; a contact held by another sensor has no visual one) is no
    // fix at all.
    let fix = l
        .unit
        .and_then(|u| state.sensors.visual_fix(UnitId(u), UnitId(t)))
        .map(|f| f.position)
        .filter(|p| p.distance(truth) <= l.reach_m() / 4.0);
    let p = fix.unwrap_or(truth);
    Some(p + DVec3::Y * 2.0)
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

/// The burning lights with their trained direction at the current tick.
pub fn beams(state: &SimState) -> Vec<BeamView> {
    state
        .searchlights
        .lights
        .iter()
        .filter_map(|l| {
            let t = l.target?;
            if !l.trained {
                return None;
            }
            let (from, _) = origin(state, l)?;
            let dir = DVec3::new(
                l.yaw.sin() * l.elev.cos(),
                l.elev.sin(),
                -l.yaw.cos() * l.elev.cos(),
            );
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

    /// Runs `secs` of ticks from `from`; returns the beam's offset from the contact (degrees) per tick.
    fn run(s: &mut SimState, from: u64, secs: f64) -> Vec<f64> {
        (0..(secs / DT) as u64)
            .map(|k| {
                s.tick = Tick(from + k);
                update(s);
                let d = beams(s)[0].direction;
                d.z.atan2(d.x).to_degrees()
            })
            .collect()
    }

    #[test]
    fn a_rough_contact_sweeps_slowly_and_narrows_once_identified() {
        let mut s = scene(0.0, 1000.0);
        s.units[0].kind = UnitKind::Ship;
        s.sensors.force_hold(UnitId(1), UnitId(0));
        let vague = run(&mut s, 0, 200.0);
        let widest = vague.iter().fold(0.0_f64, |m, a| m.max(a.abs()));
        assert!((widest - SWEEP_VAGUE_DEG).abs() < 2.0, "{widest}");
        let fastest = vague
            .windows(2)
            .map(|w| (w[1] - w[0]).abs() / DT)
            .fold(0.0_f64, f64::max);
        assert!(fastest <= SWEEP_RATE_MAX_DEG_S + 0.1, "{fastest}");
        let firm = run(&mut s, (200.0 / DT) as u64, 200.0);
        let widest = firm.iter().fold(0.0_f64, |m, a| m.max(a.abs()));
        assert!((widest - SWEEP_FIRM_DEG).abs() < 2.0, "{widest}");
    }

    #[test]
    fn a_surfaced_boat_is_swept_an_aircraft_held_steady() {
        let mut s = scene(0.0, 1000.0);
        s.sensors.force_hold(UnitId(1), UnitId(0));
        let offs = run(&mut s, 0, 200.0);
        let widest = offs.iter().fold(0.0_f64, |m, a| m.max(a.abs()));
        assert!((widest - SWEEP_VAGUE_DEG).abs() < 2.0, "{widest}");
        let mut s = scene(0.0, 1000.0);
        s.units[0].kind = UnitKind::Aircraft;
        s.bodies[0].position.y = 300.0;
        s.sensors.force_hold(UnitId(1), UnitId(0));
        let offs = run(&mut s, 0, 20.0);
        assert!(offs.iter().all(|a| a.abs() < 0.5), "{offs:?}");
    }

    #[test]
    fn a_beam_trains_at_30_degrees_a_second() {
        let mut s = scene(0.0, 1000.0);
        s.units[0].kind = UnitKind::Aircraft;
        s.sensors.force_hold(UnitId(1), UnitId(0));
        let _ = run(&mut s, 0, 20.0);
        // The target jumps to the other side: the beam follows no faster than 30 deg/s.
        s.bodies[0].position = DVec3::new(-1000.0, 0.0, 0.0);
        let mut last = beams(&s)[0].direction;
        for k in 0..60 {
            s.tick = Tick(1000 + k);
            update(&mut s);
            let d = beams(&s)[0].direction;
            assert!(last.angle_between(d).to_degrees() <= TRAIN_RATE_DEG_S * DT + 0.01);
            last = d;
        }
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
