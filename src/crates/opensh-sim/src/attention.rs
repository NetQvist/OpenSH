//! Attention: events that should slow time compression down ("event-driven
//! slow-down"; design in `documentation/simulation/attention.md`, "Attention").
//!
//! The simulation decides, the game applies: at the end of every tick [`update`] looks at
//! the tick's events (and physics reports completed depth orders) and appends a
//! [`SimEventKind::Attention`] with the highest compression the situation allows. The game
//! drops its compression to that value if it is higher ([`limit`]). Only situations of a
//! player boat raise attention; with several player boats (multiplayer) each
//! raises its own, naming the boat. The simulation never reads the compression itself, so
//! runs stay identical at any compression.

use crate::event::{SimEvent, SimEventKind};
use crate::mission::script::MissionStatus;
use crate::state::{SimState, UnitId};
use crate::time::Tick;
use crate::tuning::AttentionCaps;

/// Why the player's attention is wanted.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AttentionReason {
    /// The player gained a contact on a unit (any side).
    EnemyContact {
        /// The unit seen.
        target: UnitId,
    },
    /// The player's boat was damaged.
    Damaged,
    /// An explosion close to the player's boat (under attack, or a hit nearby).
    Explosion {
        /// Horizontal distance from the player's boat (metres).
        distance: f64,
    },
    /// Another unit fired a torpedo close to the player's boat.
    TorpedoLaunched {
        /// The firing unit.
        shooter: UnitId,
        /// The torpedo.
        torpedo: UnitId,
    },
    /// One of the player's torpedoes hit (detonated or dud).
    TorpedoImpact {
        /// The torpedo.
        torpedo: UnitId,
        /// The unit hit.
        target: UnitId,
        /// It detonated (false: dud).
        detonated: bool,
    },
    /// The player's boat or one of its contacts sank.
    Sunk {
        /// The unit.
        unit: UnitId,
    },
    /// The player's boat collided with another hull.
    Collision {
        /// The other unit.
        other: UnitId,
    },
    /// The player's boat reached its ordered depth (keel depth, metres; 0 = surfaced).
    DepthReached {
        /// The depth reached.
        depth: f64,
    },
    /// A mission message reached the player (`SimEventKind::MissionMessage`).
    MissionMessage {
        /// Marked critical in the mission.
        critical: bool,
    },
    /// The mission was accomplished or failed (`SimEventKind::MissionStatusChanged`; the
    /// boat's loss raises [`AttentionReason::Sunk`]).
    MissionStatus {
        /// The new status.
        status: crate::mission::script::MissionStatus,
    },
    /// One of the player's diesels failed from running hard (`SimEventKind::DieselOverloadFailure`).
    DieselOverload,
    /// Fog set in or lifted (only with a data set's [`AttentionCaps::fog_change`]): the
    /// watch's fog warning (`SimEventKind::FogWarning`) with
    /// [`AttentionCaps::fog_change_near_surface`], else any fog change.
    FogChanged {
        /// Fog now (else it lifted).
        fog: bool,
    },
    /// The player's boat opened her oxygen bottles (`SimEventKind::BottlesOpened`).
    BottlesOpened,
    /// The escorts ran out of depth charges and are blinded for a while
    /// (`SimEventKind::EscortsOutOfCharges`, only sent with a non-zero message id).
    EscortsOutOfCharges,
}

/// Largest compression while an enemy is detected. *Data* (Likely): OAE/GWX `Main.cfg`
/// `[TIME COMPRESSION] EnemyDetected=8` (`notes/content/rules/career.md`; stock ships no
/// such file).
pub const ENEMY_DETECTED: u32 = 8;
/// Largest compression on critical damage. *Data* (Likely): `Main.cfg` `CriticalDamage=1`;
/// applied to any hull damage of the player's boat *(guess)*.
pub const DAMAGED: u32 = 1;
/// Largest compression when under attack or a torpedo hits near the boat. *Guess*, by
/// analogy with `CriticalDamage=1` and `AirEnemyDetected=1` (`Main.cfg`).
pub const UNDER_ATTACK: u32 = 1;
/// Largest compression when one of the player's torpedoes hits. *Guess*; the data has an
/// event camera for torpedo impacts (`EventCamera.cfg [TorpedoImpact]`,
/// `notes/content/rules/sim.md`), so impacts are meant to be watched in real time.
pub const TORPEDO_IMPACT: u32 = 1;
/// Largest compression when the boat or one of its contacts sinks. *Guess.*
pub const SUNK: u32 = 1;
/// Largest compression when an ordered depth is reached. *Guess*, at the level the data
/// gives reports (`Main.cfg` `RadioReport=8`).
pub const ORDER_COMPLETED: u32 = 8;

/// Largest compression when the mission is accomplished or failed (and the headquarters'
/// radio reports, game side). *Data* (Likely): `Main.cfg [TIME COMPRESSION] RadioReport=8` (OAE/GWX; stock
/// ships no such file): a mission message is a radio message.
pub const RADIO_REPORT: u32 = 8;
/// Largest compression when a mission message arrives, critical or not (twoteam/
/// behaviour_spec_two_team.md 1.6 (A): every incoming mission message drops compression to
/// 1x).
pub const CRITICAL_MESSAGE: u32 = 1;

/// Largest compression after a diesel overload failure, destroying or not
/// (twoteam/behaviour_spec_two_team.md 1.14 (A)).
pub const DIESEL_OVERLOAD: u32 = 1;

/// Largest compression when the player's boat opens her oxygen bottles (the packs' air
/// model). *Reference.*
pub const BOTTLES_OPENED: u32 = 1;

/// Largest compression when the escorts run out of depth charges (a data set whose
/// out-of-charges rule names a message). *Reference.*
pub const ESCORTS_OUT_OF_CHARGES: u32 = 1;

/// The weather level of the heaviest fog (the mission's `Fog` 3): the data's fog table
/// (`EnvSim.FogDistances[]`, the sky scene) has its shortest fog ends in the fourth entry
/// in every set (stock, OAE and GWX). *Data.*
pub const HEAVIEST_FOG_LEVEL: i64 = 3;
/// The watch's fog warning is given only while the boat's keel is shallower than her
/// type's depth (`Tuning::pack_type_depth`) + this (m). *Reference.*
pub const FOG_WARNING_MARGIN: f64 = 2.0;

/// Explosions within this horizontal distance of the player's boat raise attention
/// (metres). *Guess.*
pub const EXPLOSION_RANGE: f64 = 2000.0;
/// Torpedoes fired by other units within this distance raise attention (metres). *Guess*
/// (a launch this close would be heard on the hydrophone).
pub const TORPEDO_LAUNCH_RANGE: f64 = 5000.0;

impl AttentionReason {
    /// The highest time compression the situation allows with the stock caps.
    pub fn max_compression(&self) -> u32 {
        self.max_compression_with(&AttentionCaps::default())
    }

    /// The highest time compression the situation allows with a data set's caps
    /// ([`crate::SimState::tuning`]).
    pub fn max_compression_with(&self, caps: &AttentionCaps) -> u32 {
        match self {
            Self::EnemyContact { .. } => caps.enemy_detected,
            Self::Damaged | Self::Collision { .. } => caps.damaged,
            Self::Explosion { .. } | Self::TorpedoLaunched { .. } => caps.under_attack,
            Self::TorpedoImpact { .. } => caps.torpedo_impact,
            Self::Sunk { .. } => caps.sunk,
            Self::DepthReached { .. } => caps.order_completed,
            // Every incoming mission message drops compression to 1x
            // (twoteam/behaviour_spec_two_team.md 1.6 (A)).
            Self::MissionMessage { .. } => CRITICAL_MESSAGE,
            Self::DieselOverload => DIESEL_OVERLOAD,
            Self::MissionStatus { .. } => caps.radio_report,
            Self::FogChanged { .. } => caps.fog_change.unwrap_or(u32::MAX),
            Self::BottlesOpened => BOTTLES_OPENED,
            Self::EscortsOutOfCharges => ESCORTS_OUT_OF_CHARGES,
        }
        .max(1)
    }

    /// The event for this reason of player boat `boat` at `tick` with the stock caps.
    pub fn event(self, boat: UnitId, tick: Tick) -> SimEvent {
        self.event_with(boat, tick, &AttentionCaps::default())
    }

    /// The event for this reason of player boat `boat` at `tick` with a data set's caps.
    pub fn event_with(self, boat: UnitId, tick: Tick, caps: &AttentionCaps) -> SimEvent {
        SimEvent {
            tick,
            kind: SimEventKind::Attention {
                boat,
                reason: self,
                max_compression: self.max_compression_with(caps),
            },
        }
    }
}

/// The lowest `max_compression` of the attention events in `events`, if any: the game
/// lowers its compression to this when it is higher.
pub fn limit(events: &[SimEvent]) -> Option<u32> {
    limit_where(events, |_| true)
}

/// [`limit`] of the attention events of the player boats `boat` accepts (a multiplayer
/// host: every seated boat; a machine's own boat only, for its own display).
pub fn limit_where(events: &[SimEvent], boat: impl Fn(UnitId) -> bool) -> Option<u32> {
    events
        .iter()
        .filter_map(|e| match e.kind {
            SimEventKind::Attention {
                boat: b,
                max_compression,
                ..
            } if boat(b) => Some(max_compression),
            _ => None,
        })
        .min()
}

/// Appends attention events for this tick's events `events[first..]` (called last in the
/// tick, after sensors): for each player boat in id order ([`SimState::players`]), its
/// situations, and the watch's fog warnings (`SimEventKind::FogWarning`, each before the
/// attention it raises). Does nothing without a player boat.
pub fn update(state: &SimState, first: usize, events: &mut Vec<SimEvent>) {
    let players: Vec<UnitId> = state.players().collect();
    let mut raised = Vec::new();
    for player in players {
        raise_for(state, player, &events[first..], &mut raised);
    }
    events.extend(raised);
}

/// The attention events of player boat `player` among `events` (a step of [`update`]).
fn raise_for(state: &SimState, player: UnitId, events: &[SimEvent], raised: &mut Vec<SimEvent>) {
    let here = state.bodies[player.index()].position;
    let distance = |p: glam::DVec3| (p.x - here.x).hypot(p.z - here.z);
    for event in events {
        let reason = match event.kind {
            // A new contact cuts the compression once, whatever its side (neutral and
            // friendly ones too; twoteam/behaviour_spec_two_team.md 1.6 (A)).
            SimEventKind::ContactGained { observer, target } if observer == player => {
                Some(AttentionReason::EnemyContact { target })
            }
            SimEventKind::AircraftAttacking { aircraft, target }
            | SimEventKind::HomingTorpedoDropped { aircraft, target }
                if target == player =>
            {
                Some(AttentionReason::EnemyContact { target: aircraft })
            }
            SimEventKind::AirTorpedoDropped {
                aircraft,
                target: Some(target),
            } if target == player => Some(AttentionReason::EnemyContact { target: aircraft }),
            SimEventKind::Damaged { unit, .. } if unit == player => Some(AttentionReason::Damaged),
            SimEventKind::Collision { a, b, .. } if a == player || b == player => {
                Some(AttentionReason::Collision {
                    other: if a == player { b } else { a },
                })
            }
            SimEventKind::Explosion { position, .. } if distance(position) <= EXPLOSION_RANGE => {
                Some(AttentionReason::Explosion {
                    distance: distance(position),
                })
            }
            SimEventKind::TorpedoFired {
                shooter, torpedo, ..
            } if shooter != player
                && distance(state.bodies[torpedo.index()].position) <= TORPEDO_LAUNCH_RANGE =>
            {
                Some(AttentionReason::TorpedoLaunched { shooter, torpedo })
            }
            SimEventKind::TorpedoHit {
                torpedo, target, ..
            } if shot_by(state, torpedo, player) => Some(AttentionReason::TorpedoImpact {
                torpedo,
                target,
                detonated: true,
            }),
            SimEventKind::TorpedoDud { torpedo, target } if shot_by(state, torpedo, player) => {
                Some(AttentionReason::TorpedoImpact {
                    torpedo,
                    target,
                    detonated: false,
                })
            }
            SimEventKind::Sunk { unit } if unit == player || state.sensors.holds(player, unit) => {
                Some(AttentionReason::Sunk { unit })
            }
            SimEventKind::DieselOverloadFailure { unit } if unit == player => {
                Some(AttentionReason::DieselOverload)
            }
            SimEventKind::MissionMessage { critical, .. } => {
                Some(AttentionReason::MissionMessage { critical })
            }
            SimEventKind::MissionStatusChanged { status } if status != MissionStatus::BoatLost => {
                Some(AttentionReason::MissionStatus { status })
            }
            SimEventKind::FogChanged { fog }
                if state.tuning.attention.fog_change.is_some()
                    && !state.tuning.attention.fog_change_near_surface =>
            {
                Some(AttentionReason::FogChanged { fog })
            }
            SimEventKind::WeatherLevelChanged { from, to } => {
                fog_warning(state, player, (from, to)).and_then(|setting_in| {
                    raised.push(SimEvent {
                        tick: event.tick,
                        kind: SimEventKind::FogWarning {
                            unit: player,
                            setting_in,
                        },
                    });
                    let caps = &state.tuning.attention;
                    (caps.fog_change.is_some() && caps.fog_change_near_surface)
                        .then_some(AttentionReason::FogChanged { fog: setting_in })
                })
            }
            SimEventKind::BottlesOpened { unit } if unit == player => {
                Some(AttentionReason::BottlesOpened)
            }
            // The escorts' line names no boat: every player boat's compression drops.
            SimEventKind::EscortsOutOfCharges { message } if message != 0 => {
                Some(AttentionReason::EscortsOutOfCharges)
            }
            _ => None,
        };
        if let Some(r) = reason {
            raised.push(r.event_with(player, event.tick, &state.tuning.attention));
        }
    }
}

/// The watch's fog warning for a weather level change `from` → `to`: `Some(true)` when the
/// heaviest fog ([`HEAVIEST_FOG_LEVEL`]) sets in, `Some(false)` when it lifts, given while
/// `player`'s keel is shallower than her type's depth + [`FOG_WARNING_MARGIN`] (the packs'
/// type depths, `Tuning::type_depth`; the type the crew layout's). `None` for any other
/// change, deeper, or without the type depths (stock).
pub fn fog_warning(state: &SimState, player: UnitId, (from, to): (i64, i64)) -> Option<bool> {
    let setting_in = to == HEAVIEST_FOG_LEVEL;
    if setting_in == (from == HEAVIEST_FOG_LEVEL) {
        return None;
    }
    let depth = state
        .tuning
        .type_depth(crate::supplies::boat_type(state, player))?;
    let crate::state::ClassParams::Submarine(p) = &state.class_of(player).params else {
        return None;
    };
    let keel = p.keel_depth(&state.bodies[player.index()]);
    (keel < depth + FOG_WARNING_MARGIN).then_some(setting_in)
}

fn shot_by(state: &SimState, torpedo: UnitId, shooter: UnitId) -> bool {
    state
        .weapons
        .run(torpedo)
        .is_some_and(|r| r.shooter == shooter)
}

/// Whether an enemy has the player's boat detected now (read-only; what leaving the
/// mission at sea turns into a surrender, `documentation/game/patrols.md`, "Leaving a
/// mission"): a live unit of the other side holds the boat on its sensors (sight, radar,
/// sonar, hydrophone), an escort hunts it, or an aircraft attacks it or holds it on radar.
/// *Ours*: the original only shows that "the enemy has detected you" decides.
pub fn player_detected(state: &SimState) -> bool {
    state.player().is_some_and(|p| boat_detected(state, p))
}

/// [`player_detected`] of player boat `player` (any of a multiplayer battle's).
pub fn boat_detected(state: &SimState, player: UnitId) -> bool {
    let side = state.units[player.index()].side;
    state.units.iter().enumerate().any(|(i, u)| {
        let id = UnitId(i as u32);
        u.alive
            && !u.removed
            && u.side != side
            && u.side != crate::state::Side::Neutral
            && (state.sensors.holds(id, player)
                || state.air.radar_holds(id, player)
                || state.asw.escort(id).is_some_and(|e| {
                    e.target == Some(player) && e.mode != crate::asw::EscortMode::Patrol
                })
                || state.air.view(id).is_some_and(|a| {
                    a.target == Some(player) && a.mode == crate::air::AirMode::Attack
                }))
    })
}

/// A known hostile unit counts for the hunted state while the player's sensors hold it
/// within this distance of the boat, seen or not (m). *Reference.*
pub const HUNTED_HELD_RANGE: f64 = 1000.0;
/// Once damage is recorded on the boat, any hostile unit within this distance counts for
/// the hunted state, known or not (m). *Reference.*
pub const HUNTED_DAMAGED_RANGE: f64 = 4500.0;
/// A visual contact is in sight while its last sighting is at most this many ticks old: a
/// held contact in view is renewed every tick, so a sighting older than the re-evaluation
/// period ([`crate::sensors::HELD_RECHECK_TICKS`]) means the target is out of view and the
/// contact only kept (*ours*).
pub const IN_SIGHT_TICKS: u64 = crate::sensors::HELD_RECHECK_TICKS;

/// One hostile unit as the hunted state weighs it ([`hunted_by`]).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct HostileUnit {
    /// Horizontal distance from the boat (m).
    pub distance: f64,
    /// A current visual contact of the player's (in sight now).
    pub in_sight: bool,
    /// Held by any of the player's sensors (eyes, hydrophone, sonar, radar), seen or not.
    pub held: bool,
    /// The player's selected target (the TDC's locked contact).
    pub selected: bool,
}

/// The hunted rule over plain inputs (`documentation/simulation/attention.md`, "Hunted
/// state"): only `submerged`; then any hostile unit the player knows that is in sight at
/// any range, held by his sensors within [`HUNTED_HELD_RANGE`], or his selected target;
/// once damage is `damaged` (recorded on the boat), also any hostile unit within
/// [`HUNTED_DAMAGED_RANGE`], known or not. Damage plays no part in the first test.
pub fn hunted_by(
    submerged: bool,
    damaged: bool,
    hostiles: impl IntoIterator<Item = HostileUnit>,
) -> bool {
    submerged
        && hostiles.into_iter().any(|h| {
            h.in_sight
                || h.selected
                || (h.held && h.distance <= HUNTED_HELD_RANGE)
                || (damaged && h.distance <= HUNTED_DAMAGED_RANGE)
        })
}

/// Whether the player's boat is hunted now ([`hunted`] of [`SimState::player`]).
pub fn player_hunted(state: &SimState) -> bool {
    state.player().is_some_and(|p| hunted(state, p))
}

/// Whether player boat `player` is hunted now (read-only): the boat is submerged and a
/// hostile unit ([`crate::asw::hostile_units`]: the other side, or a neutral while
/// the boat is an offender to it; warships and merchants, boats and aircraft alike) is in
/// sight, held by her sensors within [`HUNTED_HELD_RANGE`], or the TDC's locked target;
/// once damage is recorded on her ([`damage_recorded`]), any hostile unit within
/// [`HUNTED_DAMAGED_RANGE`] (*reference*). The music's tension sets and the time
/// compression's `PrayState` ceiling follow it (`documentation/simulation/attention.md`).
pub fn hunted(state: &SimState, player: UnitId) -> bool {
    let Some(me) = state.units.get(player.index()) else {
        return false;
    };
    let body = &state.bodies[player.index()];
    if crate::physics::SubmarineParams::surfaced(body) {
        return false;
    }
    if !me.alive {
        return false;
    }
    let here = body.position;
    let damaged = damage_recorded(state, player);
    let lock = state.tdc.get(player).and_then(|t| t.lock);
    let sensors = &state.sensors;
    let tick = state.tick.0;
    let hostiles = state.units.iter().enumerate().filter_map(|(i, u)| {
        let id = UnitId(i as u32);
        let foe = u.alive
            && !u.removed
            && u.kind != crate::state::UnitKind::Torpedo
            && id != player
            && crate::asw::hostile_units(state, player, id);
        if !foe {
            return None;
        }
        let p = state.bodies[i].position;
        let in_sight = sensors
            .visual_fix(player, id)
            .is_some_and(|f| tick.saturating_sub(f.at.0) <= IN_SIGHT_TICKS);
        let held = sensors.holds(player, id)
            || sensors.acoustic.hydrophone_fix(player, id).is_some()
            || sensors.acoustic.sonar_fix(player, id).is_some()
            || sensors.radar.holds(player, id);
        Some(HostileUnit {
            distance: (p.x - here.x).hypot(p.z - here.z),
            in_sight,
            held,
            selected: lock == Some(id),
        })
    });
    hunted_by(true, damaged, hostiles)
}

/// Damage is recorded on boat `id`: her hull has lost structure or holds water, a
/// compartment is damaged, flooded or destroyed, or an equipment item is damaged or
/// destroyed. Hull damage stays until a port or supply repair; an item counts until it is
/// repaired in full (*ours*: the damage the boat carries stands for the damage recorded
/// since the mission started).
pub fn damage_recorded(state: &SimState, id: UnitId) -> bool {
    let d = &state.damage;
    d.integrity(id) < 1.0
        || d.compartment_views(id)
            .iter()
            .any(|c| c.damage > 0.0 || c.flooding > 0.0 || c.destroyed)
        || d.equipment(id)
            .iter()
            .any(|e| d.equipment_condition(id, e.slot) < 1.0)
}

/// Seconds until an enemy detects the player's boat (the stealth meter's reading; its
/// levels are named by minutes, `3 min - highest` to `1000 min - lowest`, data): 0 while
/// [`player_detected`], else the shortest mean time to a detection over the live enemy
/// units whose sensors have a chance at the boat now (one over the detection rate,
/// `sensors::detect`); `None` with no enemy in reach (the meter's lowest level). Observed: green at flank with nothing near, orange then red
/// about 30 s after flank with destroyers near.
pub fn player_detection_time(state: &SimState) -> Option<f64> {
    detection_time(state, state.player()?)
}

/// [`player_detection_time`] of player boat `player` (any of a multiplayer battle's).
pub fn detection_time(state: &SimState, player: UnitId) -> Option<f64> {
    if boat_detected(state, player) {
        return Some(0.0);
    }
    let side = state.units[player.index()].side;
    state
        .units
        .iter()
        .enumerate()
        .filter(|(_, u)| {
            u.alive && !u.removed && u.side != side && u.side != crate::state::Side::Neutral
        })
        .filter_map(|(i, _)| state.sensors.time_to_detect(UnitId(i as u32), player))
        .min_by(f64::total_cmp)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::physics::{ShipParams, SubmarineParams};
    use crate::state::{Body, ClassParams, Side, UnitClass, UnitKind};

    #[test]
    fn every_mission_message_drops_to_real_time() {
        for critical in [false, true] {
            assert_eq!(
                AttentionReason::MissionMessage { critical }.max_compression(),
                1
            );
        }
    }

    #[test]
    fn a_diesel_overload_failure_drops_to_real_time() {
        let mut state = SimState::new(1);
        let boat = state.add_class(UnitClass {
            name: "Boat".into(),
            model: "boat.dat".into(),
            params: ClassParams::Submarine(SubmarineParams::default()),
        });
        let b = Body::default;
        let player = state.spawn("boat", UnitKind::Submarine, Side::Axis, boat, true, b());
        let other = state.spawn("other", UnitKind::Submarine, Side::Allies, boat, false, b());
        let failure = |unit| SimEvent {
            tick: Tick(1),
            kind: SimEventKind::DieselOverloadFailure { unit },
        };
        let mut events = vec![failure(other)];
        update(&state, 0, &mut events);
        assert_eq!(events.len(), 1, "another boat's failure raises nothing");
        events = vec![failure(player)];
        update(&state, 0, &mut events);
        assert_eq!(limit(&events), Some(1));
        assert!(matches!(
            events[1].kind,
            SimEventKind::Attention {
                reason: AttentionReason::DieselOverload,
                ..
            }
        ));
    }

    /// The escorts out of charges drop compression to x1 for every player boat when the
    /// data names a message; with message 0 nothing happens.
    #[test]
    fn the_escorts_out_of_charges_drop_to_real_time_with_a_message() {
        let mut state = SimState::new(1);
        let boat = state.add_class(UnitClass {
            name: "Boat".into(),
            model: "boat.dat".into(),
            params: ClassParams::Submarine(SubmarineParams::default()),
        });
        state.spawn(
            "boat",
            UnitKind::Submarine,
            Side::Axis,
            boat,
            true,
            Body::default(),
        );
        let dry = |message| SimEvent {
            tick: Tick(1),
            kind: SimEventKind::EscortsOutOfCharges { message },
        };
        let mut events = vec![dry(0)];
        update(&state, 0, &mut events);
        assert_eq!(events.len(), 1, "message 0 raises nothing");
        let mut events = vec![dry(4321)];
        update(&state, 0, &mut events);
        assert_eq!(limit(&events), Some(1));
        assert!(matches!(
            events[1].kind,
            SimEventKind::Attention {
                reason: AttentionReason::EscortsOutOfCharges,
                ..
            }
        ));
    }

    /// The hunted rule: submerged only; a known hostile in sight at any range, held within
    /// 1 km, or selected; after damage any hostile within 4.5 km.
    #[test]
    fn the_hunted_rule() {
        let seen = |distance| HostileUnit {
            distance,
            in_sight: true,
            held: true,
            selected: false,
        };
        let heard = |distance| HostileUnit {
            distance,
            held: true,
            ..HostileUnit::default()
        };
        let unknown = |distance| HostileUnit {
            distance,
            ..HostileUnit::default()
        };
        assert!(
            hunted_by(true, false, [seen(10_000.0)]),
            "in sight at 10 km"
        );
        assert!(
            !hunted_by(false, false, [seen(10_000.0)]),
            "surfaced: never"
        );
        assert!(hunted_by(true, false, [heard(900.0)]), "held at 900 m");
        assert!(!hunted_by(true, false, [heard(1100.0)]), "held at 1.1 km");
        assert!(
            !hunted_by(true, false, [unknown(900.0)]),
            "unknown at 900 m"
        );
        let locked = HostileUnit {
            selected: true,
            ..unknown(20_000.0)
        };
        assert!(hunted_by(true, false, [locked]), "the locked target");
        assert!(hunted_by(true, true, [unknown(4400.0)]), "damaged: 4.4 km");
        assert!(!hunted_by(true, true, [unknown(4600.0)]), "damaged: 4.6 km");
        assert!(!hunted_by(true, true, []), "nobody near");
    }

    /// A boat with a merchant and a neutral, the player's boat dived 20 m.
    fn hunted_scene() -> (SimState, UnitId, UnitId, UnitId) {
        let mut state = SimState::new(1);
        let boat = state.add_class(UnitClass {
            name: "Boat".into(),
            model: "boat.dat".into(),
            params: ClassParams::Submarine(SubmarineParams::default()),
        });
        let ship = state.add_class(UnitClass {
            name: "Ship".into(),
            model: "ship.dat".into(),
            params: ClassParams::Ship(ShipParams::default()),
        });
        let mut dived = Body::default();
        dived.position.y = -20.0;
        let player = state.spawn("boat", UnitKind::Submarine, Side::Axis, boat, true, dived);
        let merchant = state.spawn(
            "merchant",
            UnitKind::Ship,
            Side::Allies,
            ship,
            false,
            Body::default(),
        );
        let neutral = state.spawn(
            "neutral",
            UnitKind::Ship,
            Side::Neutral,
            ship,
            false,
            Body::default(),
        );
        (state, player, merchant, neutral)
    }

    #[test]
    fn a_merchant_in_sight_hunts_a_dived_boat_and_a_neutral_only_after_an_offence() {
        let (mut state, player, merchant, neutral) = hunted_scene();
        state.bodies[merchant.index()].position.z = 10_000.0;
        assert!(!hunted(&state, player), "nothing known");
        state.sensors.force_hold(player, neutral);
        assert!(!hunted(&state, player), "a neutral in sight");
        // The boat hit a neutral: neutrals are hostile to her while her clock runs.
        state.asw.offenders.push((player, Tick(state.tick.0 + 100)));
        assert!(hunted(&state, player), "an offended neutral in sight");
        state.asw.offenders.clear();
        state.sensors.force_hold(player, merchant);
        assert!(hunted(&state, player), "a merchant in sight at 10 km");
        assert!(player_hunted(&state));
        state.bodies[player.index()].position.y = 0.0;
        assert!(!hunted(&state, player), "surfaced");
    }

    #[test]
    fn a_contact_out_of_view_hunts_only_within_a_kilometre() {
        let (mut state, player, merchant, _) = hunted_scene();
        state.sensors.force_hold(player, merchant);
        // Last seen long ago: kept, no longer in sight.
        state.tick = Tick(IN_SIGHT_TICKS + 100);
        state.bodies[merchant.index()].position.x = 900.0;
        assert!(hunted(&state, player), "held at 900 m");
        state.bodies[merchant.index()].position.x = 1100.0;
        assert!(!hunted(&state, player), "held at 1.1 km");
    }

    #[test]
    fn after_damage_any_hostile_within_four_and_a_half_kilometres_hunts() {
        let (mut state, player, merchant, _) = hunted_scene();
        state.bodies[merchant.index()].position.x = 4400.0;
        assert!(!damage_recorded(&state, player));
        assert!(!hunted(&state, player), "unknown, no damage");
        assert!(state.damage.script_damage(player, 0.1));
        assert!(damage_recorded(&state, player));
        assert!(hunted(&state, player), "damaged: 4.4 km");
        state.bodies[merchant.index()].position.x = 4600.0;
        assert!(!hunted(&state, player), "damaged: 4.6 km");
    }

    #[test]
    fn the_boat_is_detected_when_an_enemy_holds_it() {
        let mut state = SimState::new(1);
        let boat = state.add_class(UnitClass {
            name: "Boat".into(),
            model: "boat.dat".into(),
            params: ClassParams::Submarine(SubmarineParams::default()),
        });
        let ship = state.add_class(UnitClass {
            name: "Ship".into(),
            model: "ship.dat".into(),
            params: ClassParams::Ship(ShipParams::default()),
        });
        let b = Body::default;
        state.spawn("boat", UnitKind::Submarine, Side::Axis, boat, true, b());
        state.spawn("neutral", UnitKind::Ship, Side::Neutral, ship, false, b());
        state.spawn("escort", UnitKind::Ship, Side::Allies, ship, false, b());
        assert!(!player_detected(&state));
        state.sensors.force_hold(UnitId(1), UnitId(0));
        assert!(
            !player_detected(&state),
            "a neutral seeing the boat is no enemy"
        );
        state.sensors.force_hold(UnitId(2), UnitId(0));
        assert!(player_detected(&state));
    }
}
