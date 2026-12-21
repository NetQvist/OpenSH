//! Sonar decoys (`documentation/simulation/sensors-radar.md`, "Radar, warning receivers and decoys"):
//! a boat fitted with a decoy type (`Sensors.sim` `amun_Bold` + `wpn_BoldsLauncher`,
//! `sensors::library`) ejects one astern on the player's order; the decoy drifts at the depth
//! it was launched at and gives active sonar an echo of its `surface` for its `life_time`,
//! then sinks away and gives none. Its `noise` is 0 in every set: hydrophones never hear it.
//!
//! A decoy is a target of its own in the enemy sonars' tables ([`DecoyEchoes`]): a short-lived
//! submarine-kind echo with no noise. Each enemy sonar finds it by the common detection rule
//! (its echo area in place of the boat's) and holds it as a track of its own. While a sonar
//! holds more than one echo of a boat (the boat's own and her decoys'), the ship follows one
//! of them by the target choice (fewest other ships on it, then the nearer, the present one
//! kept unless another lies [`crate::asw::escort::TARGET_NEARER`] nearer), and her sonar's fix
//! of the boat is the followed echo's (`AcousticState::sonar_fix`). So escorts tend to split
//! between the boat and her decoy, and a decoy is never seen through while it works.

use glam::DVec3;

use super::library::DecoyType;
use super::{SURFACED_MAX_DEPTH, Track};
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
/// A decoy's echo area (m²) when its data node gives no `surface`. *Reference.*
pub const DEFAULT_SURFACE: f64 = 300.0;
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
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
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

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Row {
    #[serde(skip)]
    kind: Option<DecoyType>,
    left: u32,
    last: Option<Tick>,
}

/// Launchers (one row per unit) and the decoys in the water (part of `SensorState`).
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct DecoyState {
    rows: Vec<Row>,
    decoys: Vec<Decoy>,
    next_id: u32,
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

/// One enemy sonar's echo of one decoy: its own track (part of [`DecoyEchoes`]).
#[derive(Debug, Clone, Copy, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Echo {
    listener: u32,
    decoy: u32,
    /// The boat that launched it.
    boat: u32,
    track: Track,
}

/// Which echo of a boat with decoys out one enemy sonar follows: her own (`decoy` `None`) or
/// one of her decoys'.
#[derive(Debug, Clone, Copy, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Follow {
    listener: u32,
    boat: u32,
    decoy: Option<u32>,
}

/// The decoys as targets in the enemy sonars' tables (part of `AcousticState`, saved with
/// it): each sonar's track of each decoy it looks at, and per sonar and boat with decoys out
/// the echo it follows (see the module docs).
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(super) struct DecoyEchoes {
    echoes: Vec<Echo>,
    follows: Vec<Follow>,
}

impl DecoyEchoes {
    /// Drops the echoes of decoys no longer in the water and the choices of boats with none
    /// left (`live`: the decoys working now).
    pub(super) fn prune(&mut self, live: &[Decoy]) {
        if self.echoes.is_empty() && self.follows.is_empty() {
            return;
        }
        self.echoes.retain(|e| live.iter().any(|d| d.id == e.decoy));
        self.follows.retain(|f| {
            live.iter().any(|d| d.owner.0 == f.boat)
                && f.decoy.is_none_or(|k| live.iter().any(|d| d.id == k))
        });
    }

    /// `listener`'s track of `decoy` (launched by `boat`), made untouched when it has none.
    pub(super) fn track_mut(&mut self, listener: u32, decoy: u32, boat: u32) -> &mut Track {
        let k = match self
            .echoes
            .iter()
            .position(|e| e.listener == listener && e.decoy == decoy)
        {
            Some(k) => k,
            None => {
                self.echoes.push(Echo {
                    listener,
                    decoy,
                    boat,
                    track: Track::default(),
                });
                self.echoes.len() - 1
            }
        };
        &mut self.echoes[k].track
    }

    /// A listener that cannot listen: its held echoes are dropped once unheard for `decay`
    /// seconds (at once when it is dead), and it follows nothing.
    pub(super) fn drop_listener(&mut self, listener: u32, tick: Tick, alive: bool, decay: f64) {
        for e in self.echoes.iter_mut().filter(|e| e.listener == listener) {
            let t = &mut e.track;
            if t.held && (!alive || tick.0.saturating_sub(t.last_seen.0) as f64 * DT >= decay) {
                t.held = false;
                t.lost_at = Some(tick);
            }
        }
        self.follows.retain(|f| f.listener != listener);
    }

    /// The echo of `boat` that `listener` follows when it is one of her decoys' and held:
    /// that decoy's fix (`None`: her own echo, or nothing followed).
    pub(super) fn fix(&self, listener: UnitId, boat: UnitId) -> Option<super::acoustic::Fix> {
        let f = self
            .follows
            .iter()
            .find(|f| f.listener == listener.0 && f.boat == boat.0)?;
        let decoy = f.decoy?;
        let e = self
            .echoes
            .iter()
            .find(|e| e.listener == listener.0 && e.decoy == decoy)?;
        e.track.held.then_some(super::acoustic::Fix {
            position: e.track.last_position,
            velocity: e.track.last_velocity,
            at: e.track.last_seen,
        })
    }

    /// The decoy of `boat` that `listener` follows (`None`: her own echo or nothing).
    pub(super) fn followed(&self, listener: UnitId, boat: UnitId) -> Option<u32> {
        self.follows
            .iter()
            .find(|f| f.listener == listener.0 && f.boat == boat.0)
            .and_then(|f| f.decoy)
    }

    /// `listener` at `from` picks the echo of `boat` it follows (after its sonar's round):
    /// among her own echo (`own`: where its sonar holds her, if it does) and the decoys' echoes
    /// it holds, the one the fewest other sonars follow, then the nearer, the present one
    /// counted `keep` m nearer (the target choice; `crate::asw::escort::TARGET_NEARER`).
    /// Holding none, it follows nothing.
    pub(super) fn choose(
        &mut self,
        listener: u32,
        boat: u32,
        from: DVec3,
        own: Option<DVec3>,
        keep: f64,
    ) {
        let present = self
            .follows
            .iter()
            .position(|f| f.listener == listener && f.boat == boat);
        let current = present.map(|k| self.follows[k].decoy);
        let held = self
            .echoes
            .iter()
            .filter(|e| e.listener == listener && e.boat == boat && e.track.held)
            .map(|e| (Some(e.decoy), e.track.last_position));
        let mut best: Option<(usize, f64, Option<u32>)> = None;
        for (echo, at) in own.map(|p| (None, p)).into_iter().chain(held) {
            let others = self
                .follows
                .iter()
                .filter(|f| f.listener != listener && f.boat == boat && f.decoy == echo)
                .count();
            let d = at - from;
            let d = d.x.hypot(d.z) - if current == Some(echo) { keep } else { 0.0 };
            if best.is_none_or(|(bo, bd, _)| others < bo || (others == bo && d < bd)) {
                best = Some((others, d, echo));
            }
        }
        match (best, present) {
            (Some((_, _, decoy)), Some(k)) => self.follows[k].decoy = decoy,
            (Some((_, _, decoy)), None) => self.follows.push(Follow {
                listener,
                boat,
                decoy,
            }),
            (None, Some(k)) => {
                self.follows.swap_remove(k);
            }
            (None, None) => {}
        }
    }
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
        surface: if kind.surface > 0.0 {
            kind.surface
        } else {
            DEFAULT_SURFACE
        },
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
        // It drifts on with what is left of its ejection and keeps its depth while it works
        // (the data gives no sink rate); at the end of its life it sinks away.
        d.position += d.velocity * DT;
        d.velocity *= slow;
        d.velocity.y = 0.0;
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn held_at(x: f64) -> Track {
        Track {
            held: true,
            last_position: DVec3::new(x, -60.0, 0.0),
            ..Track::default()
        }
    }

    /// Two pinging escorts, both holding the boat and her one decoy: the target choice puts
    /// one on each, and they stay so round after round.
    #[test]
    fn one_decoy_draws_one_escort_of_two() {
        let mut e = DecoyEchoes::default();
        let (boat, decoy) = (0, 7);
        for listener in [1, 2] {
            *e.track_mut(listener, decoy, boat) = held_at(80.0);
        }
        // Both escorts nearer the decoy than the boat.
        let from = DVec3::new(1000.0, 0.0, 0.0);
        let own = Some(DVec3::new(0.0, -60.0, 0.0));
        for _ in 0..5 {
            for listener in [1, 2] {
                e.choose(listener, boat, from, own, 100.0);
            }
            let a = e.followed(UnitId(1), UnitId(boat));
            let b = e.followed(UnitId(2), UnitId(boat));
            assert_eq!(a, Some(decoy), "the first takes the nearer echo");
            assert_eq!(b, None, "the second the one nobody follows");
        }
        // The decoy's fix stands for the boat's on the first escort's sonar.
        let f = e.fix(UnitId(1), UnitId(boat)).expect("followed");
        assert_eq!(f.position.x, 80.0);
        assert!(e.fix(UnitId(2), UnitId(boat)).is_none());
        // A lone escort takes the nearer echo, keeps it unless another is 100 m nearer.
        let mut lone = DecoyEchoes::default();
        *lone.track_mut(1, decoy, boat) = held_at(80.0);
        lone.choose(1, boat, from, own, 100.0);
        assert_eq!(lone.followed(UnitId(1), UnitId(boat)), Some(decoy));
        let nearer_boat = Some(DVec3::new(950.0, -60.0, 0.0));
        lone.choose(1, boat, from, nearer_boat, 100.0);
        assert_eq!(lone.followed(UnitId(1), UnitId(boat)), None);
    }

    #[test]
    fn spent_decoys_and_deaf_listeners_follow_nothing() {
        let mut e = DecoyEchoes::default();
        *e.track_mut(1, 3, 0) = held_at(10.0);
        e.choose(1, 0, DVec3::ZERO, None, 100.0);
        assert_eq!(e.followed(UnitId(1), UnitId(0)), Some(3));
        // Not holding anything any more: nothing followed.
        e.track_mut(1, 3, 0).held = false;
        e.choose(1, 0, DVec3::ZERO, None, 100.0);
        assert!(e.follows.is_empty());
        // A listener that cannot listen drops its echo after the grace and follows nothing.
        *e.track_mut(1, 3, 0) = held_at(10.0);
        e.choose(1, 0, DVec3::ZERO, None, 100.0);
        e.drop_listener(1, Tick(100), true, 3.0);
        assert!(e.follows.is_empty() && !e.echoes[0].track.held);
        // The decoy spent: its echoes go.
        e.prune(&[]);
        assert!(e.echoes.is_empty());
    }
}
