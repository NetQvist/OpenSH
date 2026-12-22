//! Searchlights (`documentation/simulation/searchlights.md`, "Searchlights"): the lights of ships (the
//! `L` mounts of their `.eqp`, *data*: 33 stock classes, escorts and warships) and of the
//! coastal searchlight sites (`land`).
//!
//! The rule:
//! - a light burns only in the dark, the sky's own sunlight below [`SWITCH_ON_LIGHT`]
//!   ([`lamps_on`]), when a contact its owner knows of is within [`REACH_M`], a fixed
//!   pointing limit in every set (the lamp's own range sets how far its beam reaches,
//!   [`BeamView::reach`]); with several, the highest preference
//!   (aircraft; then submarines, escorts and heavy warships alike; merchants last), then
//!   the nearest; it goes dark when nothing is left within the limit;
//! - a ship's light: an aircraft, or a contact the ship's own lookouts hold, gets a steady
//!   beam at once (ships and boats alike); a sea contact held only by radar, hydrophone or
//!   sonar is swept ±[`SWEEP_FIRM_DEG`] at half the rate (0.75-2.25°/s); a contact only
//!   remembered (the escort's hunt, no sensor holding it) ±[`SWEEP_VAGUE_DEG`] at
//!   [`SWEEP_RATE_MIN_DEG_S`]-[`SWEEP_RATE_MAX_DEG_S`] (*reference*), the rate a seeded draw.
//!   The observed ±45° then ±22°
//!   on a surfaced boat at night fits a contact first remembered and then held by
//!   hydrophone or radar while the eyes, their chance cut by the night, never hold it;
//! - a shore site's light (no sensors of its own, only its sight): sweeps ±45° while the
//!   contact is new and ±22.5° once held for [`IDENTIFY_S`] (the observation);
//! - the beam aims at the contact's last known position (the owner's fix) and the lamp
//!   trains and elevates at [`TRAIN_RATE_DEG_S`] within [`ELEVATION_MIN_DEG`]..
//!   [`ELEVATION_MAX_DEG`]; a sweep runs at a rate drawn afresh at each re-aim;
//! - spotting comes first: a lamp only turns on a contact already held, but once burning
//!   its beam lights what lies inside it for every enemy eye (`sensors::beamlight`): only
//!   the units within the beam's half-angle of its axis and within its reach, so a swept
//!   beam lights its contact only as it crosses it (*reference*).

mod data;
mod save;

pub use data::{Lamp, LampLibrary, RANGE_UNIT_M};

use glam::DVec3;
use opensh_core::angle::horizontal;
use opensh_vfs::Vfs;

use crate::state::{SimState, UnitId, UnitKind};
use crate::time::{DT, Tick};

/// The light below which the lamps burn: the sky's own sunlight
/// (`sensors::daylight::night_light`, the light table's sun term), the level the escorts'
/// night rules read too ([`crate::asw::escort::NIGHT`], 0.21, *reference*). The scene's
/// daylight (the eyes' light) is a different scale: dusk under 0.7 is not yet dark for a
/// lamp.
pub const SWITCH_ON_LIGHT: f64 = crate::asw::escort::NIGHT;

/// Whether the lamps may burn now ([`SWITCH_ON_LIGHT`]).
pub fn lamps_on(state: &SimState) -> bool {
    crate::sensors::daylight::night_light(state) < SWITCH_ON_LIGHT
}

/// The fixed pointing limit (m): a light turns only on contacts within it, whatever its
/// lamp's range (the observer, 2026-12-13: "about 2 km", ships and shore batteries alike,
/// the same in all three sets; `documentation/open-values/guesses-audit.md`); also how far a
/// lamp without a record reaches.
pub const REACH_M: f64 = 2000.0;
/// Half the beam's opening a lamp without a record lights within (degrees). *Guess*: every
/// lamp record read in the three sets carries `Angle` 10 (`notes/formats/controllers/
/// dat-rendering.md`, "SearchLightEffect"); the shore sites' lights have no record
/// (`Tunable::SearchlightUnrecordedHalfAngle`).
pub const UNRECORDED_HALF_ANGLE_DEG: f64 = 10.0;
/// Half the sweep around a contact only remembered (a site's: new) (degrees, *reference*;
/// the observer; 45).
pub const SWEEP_VAGUE_DEG: f64 = 45.0;
/// Half the sweep around a contact held only by radar, hydrophone or sonar (a site's: held
/// a while) (degrees, *reference*; the observer's "about 22").
pub const SWEEP_FIRM_DEG: f64 = 22.5;
/// The slowest sweep rate of a remembered contact (degrees per second, *reference*).
pub const SWEEP_RATE_MIN_DEG_S: f64 = 1.5;
/// The fastest sweep rate of a remembered contact (degrees per second, *reference*).
pub const SWEEP_RATE_MAX_DEG_S: f64 = 4.5;
/// The sweep rate of a contact held by another sensor than the eyes relative to a
/// remembered one (*reference*; half, so 0.75-2.25°/s).
pub const SWEEP_PARTIAL_RATE_FACTOR: f64 = 0.5;
/// How fast the light trains and elevates (degrees per second).
pub const TRAIN_RATE_DEG_S: f64 = 30.0;
/// Lowest elevation of the beam (degrees).
pub const ELEVATION_MIN_DEG: f64 = -10.0;
/// Highest elevation of the beam (degrees).
pub const ELEVATION_MAX_DEG: f64 = 89.0;
/// Salt of the sweep-rate draws.
const SWEEP_SALT: u64 = 0x5EA2_C11A_0000;
/// Seconds a shore site's contact is held before its light narrows the sweep. *Guess.*
pub const IDENTIFY_S: f64 = 20.0;
/// Height of a ship's light above her waterline (m). *Guess* (a bridge or searchlight
/// platform; the mount's node is kept in [`Searchlight::node`] for the picture).
pub const SHIP_LIGHT_HEIGHT_M: f64 = 10.0;
/// Height of a site's light above its guns' place (m). *Guess.*
pub const SITE_LIGHT_HEIGHT_M: f64 = 5.0;

/// One searchlight.
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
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
    /// The lamp's own range from its record (m; 0 = no record: [`REACH_M`]): how far its
    /// beam is drawn.
    pub reach: f64,
    /// Half the cone's opening from the record (degrees; 0 = no record).
    pub cone_deg: f64,
    /// Beam colour from the record, packed `0xRRGGBB` (0 = no record).
    pub color: u32,
    /// Where the beam points now (compass radians).
    pub yaw: f64,
    /// Its elevation (radians).
    pub elev: f64,
    /// The beam has been trained on a contact once.
    pub trained: bool,
    /// Sweep offset from the aim (degrees).
    pub offset: f64,
    /// Sweep direction, +1 or -1 (0 = unset).
    pub dir: f64,
    /// Present sweep rate (degrees per second; 0 = draw one).
    pub rate: f64,
    /// Sweep level in force (0 steady, 1 rough, 2 partial).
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

    /// How far this light's beam is drawn (m): its record's range, else [`REACH_M`].
    pub fn reach_m(&self) -> f64 {
        if self.reach > 0.0 {
            self.reach
        } else {
            REACH_M
        }
    }
}

/// Every searchlight in the scenario.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct SearchlightState {
    /// Lights, ships' and sites'.
    pub lights: Vec<Searchlight>,
    /// The data set's lamps, held from the scenario's start so ships streamed in later
    /// find them in memory ([`read_lamps`]; not saved, read again on a load).
    #[serde(skip)]
    pub lamps: Option<std::sync::Arc<LampLibrary>>,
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
    /// Half the opening the beam lights within (degrees): the record's half-angle, else
    /// [`UNRECORDED_HALF_ANGLE_DEG`] (`sensors::beamlight`).
    pub lit_half_deg: f64,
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
    let lamps = read_lamps(vfs, state);
    // One entry fills every mount of its name (a mod hull repeats a name across a group).
    let dat = opensh_assets::shared::unit_scene(vfs, model).ok();
    let nodes: Vec<(String, Option<Lamp>, usize)> =
        opensh_assets::unit::select_equipment(&bytes, &options)
            .into_iter()
            .filter(|e| e.node.to_ascii_uppercase().starts_with('L'))
            .map(|e| {
                let copies = dat
                    .as_ref()
                    .map_or(1, |d| opensh_assets::unit::mount_count(d, &e.node))
                    .max(1);
                (e.node, lamps.get(&e.link).copied(), copies)
            })
            .collect();
    state.searchlights.lights.retain(|l| l.unit != Some(id.0));
    for (node, lamp, copies) in nodes {
        for _ in 0..copies {
            state.searchlights.lights.push(
                Searchlight {
                    unit: Some(id.0),
                    node: node.clone(),
                    ..Searchlight::default()
                }
                .with_lamp(lamp.as_ref()),
            );
        }
    }
}

/// The data set's lamp library ([`LampLibrary::shared`]), read once and held in `state`: a
/// scenario reads it with its guns (`guns::equip_units`), so the ships streamed in later
/// read nothing on the simulation thread (`documentation/game/threads.md`).
pub(crate) fn read_lamps(vfs: &Vfs, state: &mut SimState) -> std::sync::Arc<LampLibrary> {
    state
        .searchlights
        .lamps
        .get_or_insert_with(|| LampLibrary::shared(vfs))
        .clone()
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
/// reach while the lamps may burn ([`lamps_on`]), or goes dark.
pub fn update(state: &mut SimState) {
    if state.searchlights.lights.is_empty() {
        return;
    }
    let on = lamps_on(state);
    let tick = state.tick;
    // The units a light can turn on (live ships, surfaced boats and aircraft), gathered
    // once.
    let candidates: Vec<UnitId> = if on {
        state
            .live_ids()
            .filter(|&id| {
                let u = &state.units[id.index()];
                u.alive
                    && !u.removed
                    && match u.kind {
                        UnitKind::Ship => true,
                        UnitKind::Submarine => state.on_surface(id),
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
        // An enemy ship's light re-picks its contact only at her detection rounds and keeps
        // it in between while it is still one a light can turn on; a shore light and the player's
        // ships every tick.
        let repick = l.unit.is_none_or(|u| {
            state.units.get(u as usize).is_none_or(|info| info.player)
                || state.sensors.rounds.acts(UnitId(u), tick)
        });
        let target = if !on {
            None
        } else if repick {
            origin(state, l)
                .and_then(|(from, side)| nearest_spotted(state, &candidates, l, from, side))
        } else {
            l.target.filter(|&t| candidates.contains(&UnitId(t)))
        };
        let known = target.and_then(|t| knowledge(state, &state.searchlights.lights[i], t));
        let aim = known.map(|k| k.0);
        let from = origin(state, &state.searchlights.lights[i]).map(|o| o.0);
        let ship_level = known.and_then(|k| k.1);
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
        let level = if let Some(level) = ship_level {
            level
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

/// Where a light aims and, for a ship's light, its sweep level (0 steady: held by the eyes,
/// 1 remembered: ±45°, 2 held by radar, hydrophone or sonar: ±22.5° at half rate): the
/// contact's last known position by the owning ship's best knowledge (eyes, then radar,
/// hydrophone or sonar, then the escort's remembered datum); an aircraft steady (held by
/// any sensor). A site's light (no
/// tracks) aims at the true place and has no ship level.
fn knowledge(state: &SimState, l: &Searchlight, t: u32) -> Option<(DVec3, Option<u8>)> {
    let target = UnitId(t);
    let truth = state.bodies[t as usize].position;
    let up = DVec3::Y * 2.0;
    let Some(u) = l.unit.map(UnitId) else {
        return Some((truth + up, None));
    };
    let aircraft = state.units[t as usize].kind == UnitKind::Aircraft;
    // A fix far from the contact (over a quarter of the limit) is no fix at all.
    let near = |p: DVec3| p.distance(truth) <= REACH_M / 4.0;
    if let Some(f) = state.sensors.visual_fix(u, target) {
        let p = if near(f.position) { f.position } else { truth };
        return Some((p + up, Some(0)));
    }
    let a = &state.sensors.acoustic;
    let heard = crate::asw::radar::fix(state, u, target)
        .or_else(|| a.sonar_fix(u, target))
        .or_else(|| a.hydrophone_fix(u, target))
        .map(|f| f.position);
    if let Some(p) = heard {
        let p = if near(p) { p } else { truth };
        return Some((p + up, Some(if aircraft { 0 } else { 2 })));
    }
    let remembered = state
        .asw
        .escort(u)
        .filter(|v| v.mode != crate::asw::EscortMode::Patrol && v.target == Some(target))
        .map(|v| v.datum);
    remembered.map(|p| (DVec3::new(p.x, truth.y.max(0.0), p.z) + up, Some(1)))
}

/// The light's preference between kinds of contact: aircraft; then submarines, escorts and heavy
/// warships alike; merchants last.
fn light_preference(state: &SimState, id: UnitId) -> u8 {
    use crate::ai::kinds::AiKind;
    match AiKind::of(state, id) {
        AiKind::Aircraft => 3,
        AiKind::Submarine | AiKind::Escort | AiKind::HeavyWarship => 2,
        AiKind::Merchant => 1,
        AiKind::Shore | AiKind::None => 0,
    }
}

/// The contact a light turns on: among the hostile ones within [`REACH_M`] (for a ship
/// `asw::hostile_units`: for a neutral, a boat that attacked neutrals) its owner knows of (a
/// ship's: held by any of her sensors or remembered by her hunt, [`knowledge`]; a site's:
/// in its sight), the highest [`light_preference`], then the nearest.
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
        .filter(|&id| match l.unit {
            Some(u) => crate::asw::hostile_units(state, UnitId(u), id),
            None => crate::sensors::acoustic::hostile(side, state.units[id.index()].side),
        })
        .map(|id| (id, horizontal(state.bodies[id.index()].position - from)))
        .filter(|&(id, d)| {
            d <= REACH_M
                && match (l.unit, l.site) {
                    (Some(_), _) => knowledge(state, l, id.0).is_some(),
                    (None, Some(s)) => state
                        .land
                        .sites
                        .get(s as usize)
                        .is_some_and(|site| crate::land::site_sees(state, site, d)),
                    _ => false,
                }
        })
        .max_by(|a, b| {
            light_preference(state, a.0)
                .cmp(&light_preference(state, b.0))
                .then(b.1.total_cmp(&a.1))
        })
        .map(|(id, _)| id.0)
}

/// The burning lights with their trained direction at the current tick.
pub fn beams(state: &SimState) -> Vec<BeamView> {
    let unrecorded = state
        .tunables
        .get(crate::tunables::Tunable::SearchlightUnrecordedHalfAngle);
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
                lit_half_deg: if l.cone_deg > 0.0 {
                    l.cone_deg
                } else {
                    unrecorded
                },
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
    use crate::physics::{HullDims, ShipParams, SubmarineParams};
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
    fn a_neutral_escort_lights_up_a_boat_that_attacked_neutrals() {
        let mut s = scene(0.0, 1500.0);
        s.units[1].side = Side::Neutral;
        s.sensors.force_hold(UnitId(1), UnitId(0));
        update(&mut s);
        assert_eq!(s.searchlights.lights[0].target, None, "at peace");
        s.asw
            .offenders
            .push((UnitId(0), crate::time::Tick(1_000_000)));
        update(&mut s);
        assert_eq!(s.searchlights.lights[0].target, Some(0));
    }

    #[test]
    fn the_lamps_burn_only_below_the_switch_on_light() {
        // The sky's own sunlight (here the hand-set daylight: no light table) below 0.21,
        // with a held contact within 2 km: on. At 0.21 and in dusk below the eyes' night
        // level (0.5): dark.
        for (light, on) in [(0.0, true), (0.2, true), (0.21, false), (0.5, false)] {
            let mut s = scene(light, 1500.0);
            s.sensors.force_hold(UnitId(1), UnitId(0));
            update(&mut s);
            assert_eq!(s.searchlights.lights[0].target.is_some(), on, "{light}");
            assert_eq!(lamps_on(&s), on, "{light}");
        }
        assert_eq!(SWITCH_ON_LIGHT, 0.21);
    }

    #[test]
    fn a_beam_lights_within_its_records_half_angle_else_the_unrecorded_one() {
        let mut s = scene(0.0, 1500.0);
        s.sensors.force_hold(UnitId(1), UnitId(0));
        update(&mut s);
        assert_eq!(beams(&s)[0].lit_half_deg, UNRECORDED_HALF_ANGLE_DEG);
        assert_eq!(beams(&s)[0].cone_deg, 0.0, "the picture keeps its own");
        s.searchlights.lights[0].cone_deg = 4.0;
        assert_eq!(beams(&s)[0].lit_half_deg, 4.0);
    }

    #[test]
    fn the_pointing_limit_is_fixed_and_the_lamp_sets_the_beams_length() {
        // A 500 m lamp still lights a contact
        // at 1500 m (its beam drawn 500 m); a 4 km lamp does not light one at 3 km.
        let mut s = scene(0.0, 1500.0);
        s.searchlights.lights[0].reach = 500.0;
        s.searchlights.lights[0].color = 0xFFEEDD;
        s.sensors.force_hold(UnitId(1), UnitId(0));
        update(&mut s);
        let b = beams(&s);
        assert_eq!((b.len(), b[0].reach, b[0].color), (1, 500.0, 0xFFEEDD));
        let mut far = scene(0.0, 3000.0);
        far.searchlights.lights[0].reach = 4000.0;
        far.sensors.force_hold(UnitId(1), UnitId(0));
        update(&mut far);
        assert_eq!(far.searchlights.lights[0].target, None);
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

    /// The widest offset of a sweep trace and the slowest and fastest rates between its
    /// ends (degrees, degrees per second).
    fn sweep_of(offs: &[f64]) -> (f64, f64, f64) {
        let widest = offs.iter().fold(0.0_f64, |m, a| m.max(a.abs()));
        let rates: Vec<f64> = offs
            .windows(2)
            .filter(|w| w[0].abs() < widest - 0.5 && w[1].abs() < widest - 0.5)
            .map(|w| (w[1] - w[0]).abs() / DT)
            .collect();
        let slowest = rates.iter().copied().fold(f64::INFINITY, f64::min);
        let fastest = rates.iter().copied().fold(0.0_f64, f64::max);
        (widest, slowest, fastest)
    }

    #[test]
    fn a_remembered_contact_is_swept_45_degrees_at_1_5_to_4_5_a_second() {
        // A contact only remembered (the escort's hunt, no sensor holding it).
        let mut s = scene(0.0, 1000.0);
        s.units[0].kind = UnitKind::Ship;
        s.asw.rows[1].force_hunt(UnitId(0), DVec3::new(1000.0, 0.0, 0.0));
        let vague = run(&mut s, 0, 200.0);
        assert_eq!(s.searchlights.lights[0].level, 1);
        let (widest, slowest, fastest) = sweep_of(&vague);
        assert!((widest - SWEEP_VAGUE_DEG).abs() < 1.0, "{widest}");
        assert!(slowest >= SWEEP_RATE_MIN_DEG_S - 0.05, "{slowest}");
        assert!(fastest <= SWEEP_RATE_MAX_DEG_S + 0.05, "{fastest}");
        // Seeded: the same run sweeps the same way, another seed differently.
        let mut again = scene(0.0, 1000.0);
        again.units[0].kind = UnitKind::Ship;
        again.asw.rows[1].force_hunt(UnitId(0), DVec3::new(1000.0, 0.0, 0.0));
        assert_eq!(run(&mut again, 0, 200.0), vague);
        let mut other = scene(0.0, 1000.0);
        other.seed ^= 0x9e37;
        other.units[0].kind = UnitKind::Ship;
        other.asw.rows[1].force_hunt(UnitId(0), DVec3::new(1000.0, 0.0, 0.0));
        assert_ne!(run(&mut other, 0, 200.0), vague);
    }

    #[test]
    fn a_contact_held_by_another_sensor_is_swept_22_5_degrees_at_half_the_rate() {
        // Held by radar alone, not by the eyes.
        let mut s = scene(0.0, 1000.0);
        s.units[0].kind = UnitKind::Ship;
        s.asw.rows[1]
            .radar_tracks
            .push(crate::asw::radar::RadarTrack {
                target: UnitId(0),
                progress: 1.0,
                held: true,
                last_seen: Tick(0),
                position: DVec3::new(1000.0, 0.0, 0.0),
                velocity: DVec3::ZERO,
            });
        let firm = run(&mut s, 0, 200.0);
        assert_eq!(s.searchlights.lights[0].level, 2);
        let (widest, slowest, fastest) = sweep_of(&firm);
        assert!((widest - SWEEP_FIRM_DEG).abs() < 1.0, "{widest}");
        assert!(slowest >= 0.75 - 0.05, "{slowest}");
        assert!(fastest <= 2.25 + 0.05, "{fastest}");
        // Once the eyes hold it too, the beam steadies on it.
        s.sensors.force_hold(UnitId(1), UnitId(0));
        let steady = run(&mut s, 4000, 60.0);
        assert_eq!(s.searchlights.lights[0].level, 0);
        assert!(steady[steady.len() / 2..].iter().all(|a| a.abs() < 0.5));
    }

    #[test]
    fn an_aircraft_and_a_contact_in_sight_are_held_steady() {
        // A contact the ship's own lookouts hold gets a steady beam at once, ships
        // and boats alike; an aircraft too.
        let mut s = scene(0.0, 1000.0);
        s.units[0].kind = UnitKind::Ship;
        s.sensors.force_hold(UnitId(1), UnitId(0));
        let offs = run(&mut s, 0, 200.0);
        assert!(offs.iter().all(|a| a.abs() < 0.5), "{offs:?}");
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
            country: None,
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
