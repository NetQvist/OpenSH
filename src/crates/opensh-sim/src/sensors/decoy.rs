//! Sonar decoys (`documentation/simulation/sensors-radar.md`, "Radar, warning receivers and decoys"):
//! a boat fitted with a decoy type (`Sensors.sim` `amun_Bold` + `wpn_BoldsLauncher`,
//! `sensors::library`) ejects one astern on the player's order; the decoy hangs at the depth it
//! was launched at and gives active sonar an echo of its `surface` for its `life_time`.
//! Its `noise` is 0 in every set: hydrophones do not hear it.
//!
//! The doctrine rule (twoteam/behaviour_spec_two_team.md 2.14 (A): a decoy works for its data
//! `life_time` and is never seen through; to sonar it looks a little larger than a boat, so
//! it is often preferred): an escort whose sonar covers a live decoy of the boat it pings
//! takes the decoy for the boat with the chance decoy echo / (decoy echo + the boat's echo),
//! drawn once per escort and decoy, for as long as the decoy lives. The hook is in
//! `sensors::acoustic` (the sonar and hydrophone steps), so the escorts' own code (`asw`)
//! needs no change.

use glam::DVec3;

use super::SURFACED_MAX_DEPTH;
use super::library::DecoyType;
use crate::event::{SimEvent, SimEventKind};
use crate::state::{SimState, UnitClass, UnitId, UnitKind};
use crate::time::{DT, Tick};

/// Shortest time between two launches (s). *Guess.*
pub const RELOAD_TIME: f64 = 10.0;
/// The ejected can loses its speed through the water with this time constant (s).
/// *Guess.*
pub const STOP_TIME: f64 = 4.0;
/// Equipment slot of the decoy launcher (`Basic.cfg`; stern room).
pub const LAUNCHER_SLOT: u16 = 42;
/// Why a launch was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecoyRefusal {
    /// No launcher fitted.
    NotFitted,
    /// All decoys used.
    NoneLeft,
    /// The boat is surfaced.
    Surfaced,
    /// The launcher is reloading.
    Reloading,
    /// The launcher is out of action.
    Damaged,
}

/// One decoy in the water.
#[derive(Debug, Clone, PartialEq)]
pub struct Decoy {
    /// Serial number (per scenario).
    pub id: u32,
    /// The boat that launched it.
    pub owner: UnitId,
    /// Position (mission frame).
    pub position: DVec3,
    /// Velocity (m/s).
    pub velocity: DVec3,
    /// Launched.
    pub launched: Tick,
    /// Stops working.
    pub expires: Tick,
    /// Echo for active sonar (m²).
    pub surface: f64,
}

/// The launcher for the HUD.
#[derive(Debug, Clone, PartialEq)]
pub struct DecoyLauncherView {
    /// The decoy type's name (`BoldType1`..).
    pub name: String,
    /// Decoys left.
    pub left: u32,
    /// Ready to launch now (left, reloaded, submerged and working).
    pub ready: bool,
    /// The boat's decoys working in the water.
    pub active: usize,
    /// How long one works (s).
    pub life: f64,
}

/// An escort that took a decoy for the boat, and since when.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Taken {
    observer: u32,
    decoy: u32,
    at: Tick,
}

/// A decoy taken for the boat by one sensor: the detection rate, where, how it moves.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Lure {
    pub(crate) rate: f64,
    pub(crate) position: DVec3,
    pub(crate) velocity: DVec3,
    pub(crate) decoy: u32,
}

#[derive(Debug, Clone, Default)]
struct Row {
    kind: Option<DecoyType>,
    left: u32,
    last: Option<Tick>,
}

/// What [`DecoyState::lure`] is asked about: the seed, the listening unit and where it is,
/// the boat it listens for, and her echo area (the chance a decoy fools the escort).
#[derive(Debug, Clone, Copy)]
pub(crate) struct LureQuery {
    pub seed: u64,
    pub observer: UnitId,
    pub observer_position: DVec3,
    pub target: UnitId,
    pub boat_echo: f64,
}

/// Launchers (one row per unit) and the decoys in the water (part of `SensorState`).
#[derive(Debug, Clone, Default)]
pub struct DecoyState {
    rows: Vec<Row>,
    decoys: Vec<Decoy>,
    next_id: u32,
    taken: Vec<Taken>,
}

impl DecoyState {
    pub(super) fn on_spawn(&mut self, _class: &UnitClass) {
        self.rows.push(Row::default());
    }

    /// Fits (or removes) a unit's decoy launcher, fully stocked.
    pub fn set_launcher(&mut self, id: UnitId, kind: Option<DecoyType>) {
        if let Some(r) = self.rows.get_mut(id.index()) {
            *r = Row {
                left: kind.as_ref().map_or(0, |k| k.count),
                kind,
                last: None,
            };
        }
    }

    /// A unit taken out of the scenario for good (`SimState::release_unit`): its decoy
    /// type is freed (the decoys it launched carry their own).
    pub(super) fn release(&mut self, id: UnitId) {
        if let Some(r) = self.rows.get_mut(id.index()) {
            r.kind = None;
        }
    }

    /// A unit's decoy type.
    pub fn launcher(&self, id: UnitId) -> Option<&DecoyType> {
        self.rows.get(id.index())?.kind.as_ref()
    }

    /// Decoys left.
    pub fn left(&self, id: UnitId) -> u32 {
        self.rows.get(id.index()).map_or(0, |r| r.left)
    }

    /// Sets the decoys left (resupply, saves).
    pub fn set_left(&mut self, id: UnitId, left: u32) {
        if let Some(r) = self.rows.get_mut(id.index()) {
            r.left = left;
        }
    }

    /// Every decoy working in the water.
    pub fn decoys(&self) -> &[Decoy] {
        &self.decoys
    }

    /// The working decoys of one boat.
    pub fn of(&self, owner: UnitId) -> impl Iterator<Item = &Decoy> {
        self.decoys.iter().filter(move |d| d.owner == owner)
    }
}

impl DecoyState {
    /// Records that `observer`'s sonar took `decoy` for the boat at `tick` (the first time
    /// counts).
    pub(crate) fn note_taken(&mut self, observer: UnitId, decoy: u32, tick: Tick) {
        if !self
            .taken
            .iter()
            .any(|t| t.observer == observer.0 && t.decoy == decoy)
        {
            self.taken.push(Taken {
                observer: observer.0,
                decoy,
                at: tick,
            });
        }
    }

    /// The decoy of `target` that `observer`'s sonar (or hydrophone) takes for the boat
    /// now, if any: the nearest live decoy the sensor may detect (`detect` gives its
    /// detection rate) that the escort is fooled by (see the module docs).
    pub(crate) fn lure(
        &self,
        q: &LureQuery,
        mut detect: impl FnMut(&Decoy) -> Option<f64>,
    ) -> Option<Lure> {
        let LureQuery {
            seed,
            observer,
            observer_position,
            target,
            boat_echo,
            ..
        } = *q;
        let mut best: Option<(f64, Lure)> = None;
        for decoy in self.of(target) {
            if !fooled(seed, observer, decoy, boat_echo) {
                continue;
            }
            let Some(rate) = detect(decoy) else { continue };
            let r = (decoy.position - observer_position).length();
            if best.as_ref().is_none_or(|(br, _)| r < *br) {
                best = Some((
                    r,
                    Lure {
                        rate,
                        position: decoy.position,
                        velocity: decoy.velocity,
                        decoy: decoy.id,
                    },
                ));
            }
        }
        best.map(|b| b.1)
    }
}

/// The chance that an escort takes a decoy for the boat: decoy echo / (decoy echo + the
/// boat's echo). *Our rule.*
pub fn fool_chance(decoy_surface: f64, boat_echo: f64) -> f64 {
    let d = decoy_surface.max(0.0);
    let b = boat_echo.max(0.0);
    if d + b <= 0.0 { 0.0 } else { d / (d + b) }
}

/// Whether `observer` takes decoy `decoy` for the boat (one deterministic draw per escort
/// and decoy).
pub fn fooled(seed: u64, observer: UnitId, decoy: &Decoy, boat_echo: f64) -> bool {
    let draw = crate::rng::unit_random(
        seed,
        Tick(u64::from(decoy.id)),
        observer,
        crate::rng::Stream::DecoyFool.salt(),
    );
    draw < fool_chance(decoy.surface, boat_echo)
}

/// Launches a decoy from `unit` (the player's order).
pub fn launch(state: &mut SimState, unit: UnitId, events: &mut Vec<SimEvent>) {
    let tick = state.tick;
    let refuse = |reason| SimEvent {
        tick,
        kind: SimEventKind::DecoyRefused { unit, reason },
    };
    let Some(row) = state.sensors.decoys.rows.get(unit.index()) else {
        return;
    };
    let Some(kind) = row.kind.clone() else {
        events.push(refuse(DecoyRefusal::NotFitted));
        return;
    };
    if row.left == 0 {
        events.push(refuse(DecoyRefusal::NoneLeft));
        return;
    }
    if row
        .last
        .is_some_and(|t| (tick.0.saturating_sub(t.0)) as f64 * DT < RELOAD_TIME)
    {
        events.push(refuse(DecoyRefusal::Reloading));
        return;
    }
    if state.damage.equipment_health(unit, LAUNCHER_SLOT) <= 0.0 {
        events.push(refuse(DecoyRefusal::Damaged));
        return;
    }
    let body = state.bodies[unit.index()];
    if state.units[unit.index()].kind != UnitKind::Submarine || body.depth() <= SURFACED_MAX_DEPTH {
        events.push(refuse(DecoyRefusal::Surfaced));
        return;
    }
    let length = state.damage.hull(unit).map_or(60.0, |h| h.length);
    let fwd = body.forward();
    let position = body.position - fwd * (0.5 * length);
    let velocity = fwd * body.speed - fwd * kind.eject_speed;
    let id = state.sensors.decoys.next_id;
    state.sensors.decoys.next_id += 1;
    let expires = Tick(tick.0 + (kind.life / DT).round() as u64);
    state.sensors.decoys.decoys.push(Decoy {
        id,
        owner: unit,
        position,
        velocity,
        launched: tick,
        expires,
        surface: kind.surface,
    });
    let row = &mut state.sensors.decoys.rows[unit.index()];
    row.left -= 1;
    row.last = Some(tick);
    events.push(SimEvent {
        tick,
        kind: SimEventKind::DecoyLaunched {
            unit,
            decoy: id,
            left: row.left,
        },
    });
}

/// Moves the decoys and ends the spent ones (in `sensors::update`, before the acoustic
/// sensors).
pub fn update(state: &mut SimState, events: &mut Vec<SimEvent>) {
    let tick = state.tick;
    let slow = (-DT / STOP_TIME).exp();
    let decoys = &mut state.sensors.decoys.decoys;
    for d in decoys.iter_mut() {
        d.position += d.velocity * DT;
        // The can keeps its depth (the data gives no sink rate).
        d.velocity *= slow;
        d.velocity.y = 0.0;
    }
    let taken = &mut state.sensors.decoys.taken;
    let decoys = &state.sensors.decoys.decoys;
    taken.retain(|t| decoys.iter().any(|d| d.id == t.decoy));
    let decoys = &mut state.sensors.decoys.decoys;
    decoys.retain(|d| {
        let live = tick.0 < d.expires.0;
        if !live {
            events.push(SimEvent {
                tick,
                kind: SimEventKind::DecoyExpired {
                    unit: d.owner,
                    decoy: d.id,
                },
            });
        }
        live
    });
}

/// The launcher of a unit for the HUD.
pub fn view(state: &SimState, id: UnitId) -> Option<DecoyLauncherView> {
    let row = state.sensors.decoys.rows.get(id.index())?;
    let kind = row.kind.as_ref()?;
    let tick = state.tick;
    let reloaded = row
        .last
        .is_none_or(|t| (tick.0.saturating_sub(t.0)) as f64 * DT >= RELOAD_TIME);
    let submerged = state.bodies[id.index()].depth() > SURFACED_MAX_DEPTH;
    Some(DecoyLauncherView {
        name: kind.name.clone(),
        left: row.left,
        ready: row.left > 0
            && reloaded
            && submerged
            && state.damage.equipment_health(id, LAUNCHER_SLOT) > 0.0,
        active: state.sensors.decoys.of(id).count(),
        life: kind.life,
    })
}

impl Default for Decoy {
    fn default() -> Self {
        Self {
            id: 0,
            owner: UnitId(0),
            position: DVec3::ZERO,
            velocity: DVec3::ZERO,
            launched: Tick(0),
            expires: Tick(0),
            surface: 0.0,
        }
    }
}

/// The decoys' part of a patrol save (`crate::save`, `documentation/saves.md`): decoys
/// left and the last launch per boat, the decoys in the water, which escorts took which
/// decoy, the serial counter. The decoy types come back from the fit.
mod save {
    use opensh_save::persist::{join, load_slice, save_slice};
    use opensh_save::{DocSection, Persist, SaveError};

    use super::{Decoy, DecoyState, Row, Taken};

    opensh_save::persist_struct!(Decoy {
        id,
        owner,
        position,
        velocity,
        launched,
        expires,
        surface,
    });
    opensh_save::persist_struct!(Taken {
        observer,
        decoy,
        at
    });
    opensh_save::persist_struct!(Row { left, last } [skip: kind]);

    impl Persist for DecoyState {
        fn save(&self, s: &mut DocSection, key: &str) {
            save_slice(s, &join(key, "rows"), &self.rows);
            self.decoys.save(s, &join(key, "decoys"));
            self.taken.save(s, &join(key, "taken"));
            self.next_id.save(s, &join(key, "next_id"));
        }
        fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
            load_slice(s, &join(key, "rows"), &mut self.rows)?;
            self.decoys.load(s, &join(key, "decoys"))?;
            self.taken.load(s, &join(key, "taken"))?;
            self.next_id.load(s, &join(key, "next_id"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bigger_echo_fools_more_often() {
        // A VIIC side on (67 m × 6 m) against the first and last decoy.
        assert!((fool_chance(250.0, 400.0) - 250.0 / 650.0).abs() < 1e-12);
        assert!(fool_chance(350.0, 400.0) > fool_chance(250.0, 400.0));
        // End on the boat's echo is small: the decoy nearly always wins.
        assert!(fool_chance(250.0, 36.0) > 0.85);
        assert_eq!(fool_chance(0.0, 0.0), 0.0);
        // The draw is fixed per escort and decoy.
        let d = Decoy {
            id: 3,
            owner: UnitId(0),
            position: DVec3::ZERO,
            velocity: DVec3::ZERO,
            launched: Tick(0),
            expires: Tick(100),
            surface: 250.0,
        };
        let a = fooled(7, UnitId(1), &d, 400.0);
        assert_eq!(a, fooled(7, UnitId(1), &d, 400.0));
        let n = (0..200)
            .filter(|&o| fooled(7, UnitId(o), &d, 400.0))
            .count();
        assert!((50..110).contains(&n), "{n} of 200");
    }

    #[test]
    fn a_decoy_lures_for_its_whole_life_and_overhead() {
        let mut st = DecoyState::default();
        st.decoys.push(Decoy {
            id: 1,
            owner: UnitId(0),
            position: DVec3::new(100.0, -30.0, 0.0),
            velocity: DVec3::ZERO,
            launched: Tick(0),
            expires: Tick(100_000),
            surface: 250.0,
        });
        let q = LureQuery {
            seed: 1,
            observer: UnitId(1),
            observer_position: DVec3::ZERO,
            target: UnitId(0),
            boat_echo: 0.0,
        };
        // The echo is the boat's own, so the escort always takes the decoy: no time limit,
        // no plotting apart, no overhead exception (twoteam 2.14 (A)).
        assert!(st.lure(&q, |_| Some(1.0)).is_some());
        st.note_taken(UnitId(1), 1, Tick(0));
        assert!(st.lure(&q, |_| Some(1.0)).is_some());
    }
}
