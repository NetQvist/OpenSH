//! Lifeboats and men in the water after a sinking (`documentation/simulation/hazards.md`,
//! "Hazards and aftermath"). The original shows them as atmosphere only: sinking ships put
//! out lifeboats and men in the water that drift for a while; nobody can pick them up
//! (the observer, 2026-12-13, `notes/observed/combat/hazards.md`). Only data sets with the lifeboat
//! models have them (`HazardConfig::survivors`: OAE and GWX).
//!
//! A ship that sank (not alive, not taken out of the scenario) puts out the lifeboats its
//! `.val` names (*data*, [`super::data`]: 2 to 10 by the ship's lifeboat group; a ship
//! without one launches none) beside its hull. A lifeboat drifts away from the wreck at its
//! raft's mover speed for the mover's track time (*data*: OAE and GWX 325 m in 2 h; GWX's
//! second raft 540 m), then is gone; the wind sets it to leeward as it sets the debris
//! ([`LEEWAY`], *ours*). A slow ship of the sunk ship's side that comes alongside takes a
//! lifeboat aboard ([`rescue`], *ours*: neither the data nor the packs' documents have a
//! rescue; the player's boat cannot help survivors, as the packs' documents say). The men
//! in the water are not the simulation's: in the packs' data the debris pieces put them out
//! where they land, so the game draws them with the debris, drifting with it
//! (`opensh_fxdata::sinking::debris_swimmers`). [`SurvivorKind::Swimmer`] stays for saves that
//! hold men from before. Each sunk ship's lifeboats are counted ([`SurvivorTally`]: put
//! out, taken aboard, gone).

use glam::DVec3;

use crate::event::{SimEvent, SimEventKind};
use crate::state::{SimState, UnitId, UnitKind};
use crate::time::{DT, TICKS_PER_SECOND, Tick};

/// A lifeboat stays this long after the sinking when its raft has no mover track (s).
/// *Guess*; the data's rafts run 7200 s.
pub const LIFEBOAT_LIFE: f64 = 7200.0;
/// A man in the water of an older save stays this long (s). *Guess* (the data's men have
/// no track).
pub const SWIMMER_LIFE: f64 = 1200.0;
/// Lifeboat models: two rafts and the rowing boat (variants 0 to 2); men in the water have
/// two (variants 0 and 1).
pub const LIFEBOAT_MODELS: u8 = 3;
/// Survivors kept at most (the oldest go first).
pub const MAX_SURVIVORS: usize = 96;
/// Share of the wind a lifeboat drifts at to leeward, on top of its raft's mover. *Ours*:
/// the debris' drift (`opensh_render::sinking`, 3 % of the wind), so the boats and the men
/// in the water of the debris stay together.
pub const LEEWAY: f64 = 0.03;
/// A ship takes a lifeboat aboard only at or below this speed (m/s, about 8 kn). *Ours*.
pub const RESCUE_SPEED: f64 = 4.0;
/// A lifeboat this close to a rescuing ship's hull (m, from its side or end) is taken
/// aboard. *Ours*.
pub const RESCUE_REACH: f64 = 15.0;

/// A lifeboat or a man in the water.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SurvivorKind {
    /// A lifeboat with its crew.
    #[default]
    Lifeboat,
    /// A man in the water (older saves only: the game draws them with the debris).
    Swimmer,
}

/// One survivor object.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Survivor {
    /// What.
    pub kind: SurvivorKind,
    /// The ship it came from.
    pub ship: UnitId,
    /// Where (mission frame, sea level).
    pub position: DVec3,
    /// Compass heading (radians).
    pub heading: f64,
    /// Its drift (m/s, horizontal; a lifeboat's raft mover, a man none).
    pub push: DVec3,
    /// Put out.
    pub since: Tick,
    /// Which model (a lifeboat 0 to 2, a man 0 or 1).
    pub variant: u8,
    /// Its number among its ship's survivors (with `ship`, a stable key).
    pub index: u8,
}

/// What became of one sunk ship's lifeboats, counted as they go (saved). The boats still
/// adrift are [`SurvivorTally::adrift`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SurvivorTally {
    /// The sunk ship.
    pub ship: UnitId,
    /// Lifeboats it put out.
    pub launched: u32,
    /// Lifeboats taken aboard by ships ([`rescue`]).
    pub rescued: u32,
    /// Lifeboats gone at the end of their drift (the raft's track) or past
    /// [`MAX_SURVIVORS`].
    pub gone: u32,
}

impl Default for SurvivorTally {
    fn default() -> Self {
        Self {
            ship: UnitId(0),
            launched: 0,
            rescued: 0,
            gone: 0,
        }
    }
}

impl SurvivorTally {
    /// Lifeboats still adrift.
    pub fn adrift(&self) -> u32 {
        self.launched.saturating_sub(self.rescued + self.gone)
    }
}

/// The tally of `ship` in `tally` (sorted by ship), added when missing.
fn tally_entry(tally: &mut Vec<SurvivorTally>, ship: UnitId) -> &mut SurvivorTally {
    let at = match tally.binary_search_by_key(&ship.0, |t| t.ship.0) {
        Ok(at) => at,
        Err(at) => {
            tally.insert(
                at,
                SurvivorTally {
                    ship,
                    ..SurvivorTally::default()
                },
            );
            at
        }
    };
    &mut tally[at]
}

/// Counts lifeboats of `gone` as gone in `tally` (men in the water are not counted).
fn count_gone(tally: &mut Vec<SurvivorTally>, gone: impl IntoIterator<Item = Survivor>) {
    for s in gone {
        if s.kind == SurvivorKind::Lifeboat {
            tally_entry(tally, s.ship).gone += 1;
        }
    }
}

/// The tally rebuilt from the survivors afloat (a save from before the tally was kept: the
/// boats already gone or taken aboard are unknown).
pub(super) fn tally_from(survivors: &[Survivor]) -> Vec<SurvivorTally> {
    let mut tally = Vec::new();
    for s in survivors
        .iter()
        .filter(|s| s.kind == SurvivorKind::Lifeboat)
    {
        tally_entry(&mut tally, s.ship).launched += 1;
    }
    tally
}

impl Default for Survivor {
    fn default() -> Self {
        Self {
            kind: SurvivorKind::Lifeboat,
            ship: UnitId(0),
            position: DVec3::ZERO,
            heading: 0.0,
            push: DVec3::ZERO,
            since: Tick(0),
            variant: 0,
            index: 0,
        }
    }
}

impl Survivor {
    /// The renderer's view.
    pub fn view(&self) -> super::SurvivorView {
        super::SurvivorView {
            kind: self.kind,
            position: self.position,
            heading: self.heading,
            variant: self.variant,
            key: (u64::from(self.ship.0) << 8) | u64::from(self.index),
        }
    }

    fn life(&self, config: &super::HazardConfig) -> f64 {
        match self.kind {
            SurvivorKind::Lifeboat => {
                let t = config.raft_drift[usize::from(self.variant % LIFEBOAT_MODELS)].time;
                if t > 0.0 { t } else { LIFEBOAT_LIFE }
            }
            SurvivorKind::Swimmer => SWIMMER_LIFE,
        }
    }
}

/// Puts out the survivors of ships that sank, moves the survivors, removes the old ones.
pub fn update(state: &mut SimState, events: &mut Vec<SimEvent>) {
    if state.hazards.config.survivors {
        let sunk: Vec<UnitId> = state
            .ids()
            .filter(|&id| {
                let u = &state.units[id.index()];
                u.kind == UnitKind::Ship
                    && !u.alive
                    && !u.removed
                    && state.hazards.launched.binary_search(&id.0).is_err()
            })
            .collect();
        for id in sunk {
            launch(state, id, events);
        }
    }
    if state.hazards.survivors.is_empty() {
        return;
    }
    let now = state.tick;
    let wind = state.sea.sea_state().map_or(DVec3::ZERO, |s| {
        let w = s.wind.direction * s.wind.speed;
        DVec3::new(w.x, 0.0, w.y)
    });
    let h = &mut state.hazards;
    let config = &h.config;
    let (keep, gone): (Vec<Survivor>, Vec<Survivor>) =
        std::mem::take(&mut h.survivors).into_iter().partition(|s| {
            let t = now.0.saturating_sub(s.since.0) as f64 / f64::from(TICKS_PER_SECOND);
            t <= s.life(config)
        });
    h.survivors = keep;
    count_gone(&mut h.tally, gone);
    for s in &mut h.survivors {
        let leeway = match s.kind {
            SurvivorKind::Lifeboat => wind * LEEWAY,
            SurvivorKind::Swimmer => DVec3::ZERO,
        };
        s.position += (s.push + leeway) * DT;
    }
    if now.0.is_multiple_of(u64::from(TICKS_PER_SECOND)) {
        rescue(state, events);
    }
}

/// Lifeboats taken aboard (*ours*, checked once a second): a living surface ship of the sunk
/// ship's side, at most [`RESCUE_SPEED`], whose hull comes within [`RESCUE_REACH`] of the
/// boat. Submarines take nobody (the player's boat cannot help survivors). One
/// `SurvivorsRescued` per rescuer and sunk ship.
fn rescue(state: &mut SimState, events: &mut Vec<SimEvent>) {
    if !state
        .hazards
        .survivors
        .iter()
        .any(|s| s.kind == SurvivorKind::Lifeboat)
    {
        return;
    }
    // Slow ships: id, side, centre, forward, half length, half beam.
    let ships: Vec<_> = state
        .ids()
        .filter_map(|id| {
            let u = &state.units[id.index()];
            let b = &state.bodies[id.index()];
            (u.kind == UnitKind::Ship && u.alive && !u.removed && b.speed.abs() <= RESCUE_SPEED)
                .then(|| {
                    let (length, beam) = state.class_of(id).length_beam();
                    let f = b.forward();
                    let forward = glam::DVec2::new(f.x, f.z).normalize_or_zero();
                    let centre = glam::DVec2::new(b.position.x, b.position.z);
                    (id, u.side, centre, forward, length / 2.0, beam / 2.0)
                })
        })
        .collect();
    if ships.is_empty() {
        return;
    }
    let mut taken: Vec<(UnitId, UnitId, u32)> = Vec::new();
    let units = &state.units;
    state.hazards.survivors.retain(|s| {
        if s.kind != SurvivorKind::Lifeboat {
            return true;
        }
        let side = units.get(s.ship.index()).map(|u| u.side);
        let p = glam::DVec2::new(s.position.x, s.position.z);
        let by = ships.iter().find(|&&(_, ship_side, c, f, hl, hb)| {
            let rel = p - c;
            let along = (rel.dot(f).abs() - hl).max(0.0);
            let across = (rel.perp_dot(f).abs() - hb).max(0.0);
            Some(ship_side) == side && along.hypot(across) <= RESCUE_REACH
        });
        let Some(&(rescuer, ..)) = by else {
            return true;
        };
        match taken
            .iter_mut()
            .find(|(r, sh, _)| *r == rescuer && *sh == s.ship)
        {
            Some(t) => t.2 += 1,
            None => taken.push((rescuer, s.ship, 1)),
        }
        false
    });
    for &(_, ship, lifeboats) in &taken {
        tally_entry(&mut state.hazards.tally, ship).rescued += lifeboats;
    }
    for (rescuer, ship, lifeboats) in taken {
        let b = state.bodies[rescuer.index()];
        events.push(SimEvent {
            tick: state.tick,
            kind: SimEventKind::SurvivorsRescued {
                rescuer,
                ship,
                position: DVec3::new(b.position.x, 0.0, b.position.z),
                lifeboats,
            },
        });
    }
}

/// Puts out the survivors of sunk ship `id` beside its hull.
fn launch(state: &mut SimState, id: UnitId, events: &mut Vec<SimEvent>) {
    let h = &mut state.hazards;
    if let Err(at) = h.launched.binary_search(&id.0) {
        h.launched.insert(at, id.0);
    }
    let (length, beam) = state.class_of(id).length_beam();
    let body = state.bodies[id.index()];
    let mut centre = body.position;
    centre.y = 0.0;
    let fwd = body.forward();
    let right = DVec3::new(body.heading.cos(), 0.0, body.heading.sin());
    let boats = state.hazards.config.lifeboats_of(&state.class_of(id).model);
    let drift = state.hazards.config.raft_drift;
    let seed = state.seed;
    let tick = state.tick;
    let r =
        |salt: u64| crate::rng::unit_random(seed ^ crate::rng::seed_key::SURVIVORS, tick, id, salt);
    let mut k = 0u64;
    for i in 0..boats {
        k += 4;
        // Alternate sides, spread along the hull, a few metres off it.
        let side = if i % 2 == 0 { 1.0 } else { -1.0 };
        let along = (r(k) - 0.5) * length.max(10.0) * 0.8;
        let off = beam / 2.0 + 5.0 + 15.0 * r(k + 1);
        let position = centre + fwd * along + right * (side * off);
        let away = (right * side + fwd * (r(k + 2) - 0.5) * 0.6).normalize_or_zero();
        let variant = ((r(k + 3) * f64::from(LIFEBOAT_MODELS)) as u8).min(LIFEBOAT_MODELS - 1);
        state.hazards.survivors.push(Survivor {
            kind: SurvivorKind::Lifeboat,
            ship: id,
            position,
            heading: away.x.atan2(-away.z),
            push: away * drift[usize::from(variant)].speed(),
            since: tick,
            variant,
            index: i as u8,
        });
    }
    if boats > 0 {
        tally_entry(&mut state.hazards.tally, id).launched += boats;
    }
    let h = &mut state.hazards;
    let excess = h.survivors.len().saturating_sub(MAX_SURVIVORS);
    let dropped: Vec<Survivor> = h.survivors.drain(..excess).collect();
    count_gone(&mut h.tally, dropped);
    let seen = state.player().is_some_and(|p| state.sensors.holds(p, id));
    events.push(SimEvent {
        tick,
        kind: SimEventKind::SurvivorsLaunched {
            ship: id,
            position: centre,
            lifeboats: boats,
            seen,
        },
    });
}
