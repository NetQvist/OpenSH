//! Hydrophone and sonar detection per tick ([`update`]): a per-unit precompute, then for each
//! listener a hydrophone pass and a sonar pass over the targets within the set's reach (the
//! broad phase, `crate::broad`) and those whose track is not idle, and the tracks (part of
//! [`super`]).

use super::*;
use crate::broad::{IdSet, SweepIndex};
use crate::sensors::blocking::Screens;
use crate::sensors::rows::Rows;
use crate::sensors::table::step;
use crate::weather::local_sea;

/// The height (m) a decoy's bubble cloud counts for the sets' height band (*ours*: the
/// band test needs a body, and the cloud is a metre or so across).
const DECOY_HEIGHT: f64 = 1.0;

/// Per-tick values every listener's passes read ([`update`]): the sea, the player, the
/// enemy's impairment totals, and per unit its contact class, operators and what it presents
/// as a target (the per-unit lists borrowed from [`AcousticScratch`]).
pub(super) struct Hearing<'a> {
    tick: Tick,
    n: usize,
    env: SensorEnvironment,
    /// `env` without the sea, for the player's sets when `RealisticSensors` is off.
    calm: SensorEnvironment,
    /// The first player boat ([`SimState::player`]): its hydrophone fills `heard`.
    player: Option<UnitId>,
    /// Every player boat ([`SimState::players`]; several in multiplayer): pings
    /// heard, sound-contact reports and signals heard are theirs.
    players: &'a [UnitId],
    /// The units that listen or make a target (not removed, in play), in id order: the
    /// rows of the per-unit values not left at a removed unit's.
    play: &'a [UnitId],
    classes: &'a [ContactClass],
    operators: &'a [f64],
    /// The patrol's factors on the enemy's (hydrophone, sonar) health (`SensorFactors::
    /// enemy_acoustic_scale`; 1 without the random sonar option).
    enemy_scale: (f64, f64),
    /// The enemy's impairment totals by player boat, worked out once this update
    /// (`sensors::impairment`): read only.
    impairment: &'a crate::sensors::impairment::Impairment,
    boats: &'a [bool],
    ai: &'a [bool],
    realistic: bool,
    disturbance_time: f64,
    deaf: &'a [bool],
    seed: u64,
    /// Body, hull, keel depth and radiated noise of every unit that can be heard.
    targets: &'a [Option<(Body, HullProfile, f64, f64)>],
    /// Target velocities (horizontal, m/s) for the tracks.
    velocities: &'a [DVec3],
    /// The sea state where each unit is (`weather::local_sea::unit_sea_state`; `env`'s
    /// without a modelled sea): the listener's sea noise and waves term.
    seas: &'a [f64],
    /// Each unit's share of its full revolutions (speed / class top speed): the boat
    /// hydrophone's `RPMDetLevel` gate.
    shares: &'a [f64],
    /// Each unit's enemy detection round this tick (`detect::Rounds::round`).
    rounds: &'a [Option<f64>],
    /// Each hunting unit's memory of its boat (`asw::escort::memory`), for regaining it
    /// near the old spot.
    memory: &'a [Option<crate::asw::escort::Memory>],
    /// The hulls that hide others from the player's sets.
    screens: &'a Screens,
}

/// The acoustic sensors' per-unit buffers, refilled every tick (`scratch`; read through
/// [`Hearing`]).
#[derive(Default)]
pub(crate) struct AcousticScratch {
    players: Vec<UnitId>,
    play: Vec<UnitId>,
    classes: Vec<ContactClass>,
    operators: Rows<f64>,
    noises: Rows<f64>,
    boats: Vec<bool>,
    ai: Vec<bool>,
    deaf: Rows<bool>,
    targets: Rows<Option<(Body, HullProfile, f64, f64)>>,
    velocities: Rows<DVec3>,
    seas: Vec<f64>,
    shares: Rows<f64>,
    /// Each listener's enemy detection round this tick (its length, s; `detect::Rounds`;
    /// read for the listeners in play only).
    rounds: Rows<Option<f64>>,
    /// Each hunting listener's memory of its boat (`asw::escort::memory`; read for the
    /// listeners in play only).
    memory: Rows<Option<crate::asw::escort::Memory>>,
    /// One listener's buffers ([`Others`]).
    others: Others,
    /// The targets by position (broad phase) and the ones a pass visits.
    near: Near,
    /// Per target: in water disturbed by depth charges.
    stirred: Rows<bool>,
    /// The enemy's impairment totals this update (`sensors::impairment::compute`).
    impairment: crate::sensors::impairment::Impairment,
}

/// What one enemy listener's passes read besides its own sets, refilled per listener: the
/// targets its eyes or radar hold (sorted ids; the cross-sensor help, `detect::Known::Helped`)
/// and the decoys in the water of the boats hostile to it (indices into
/// `DecoyState::decoys`).
#[derive(Default)]
pub(super) struct Others {
    seen: Vec<u32>,
    lures: Vec<usize>,
}

/// The broad phase of the acoustic passes: the targets by position, and the set of
/// targets one pass visits.
#[derive(Default)]
pub(super) struct Near {
    index: SweepIndex,
    visit: IdSet,
    /// Visit every target (`SimState::set_brute_force_pairs`).
    brute: bool,
}

impl Near {
    /// Fills the visit set for a listener at `from` with a set reaching `reach` (m; ≤ 0:
    /// none): the targets not idle in `busy`, and those within reach.
    fn gather(&mut self, n: usize, from: DVec3, reach: f64, busy: &IdSet) {
        self.visit.reset(n);
        if self.brute {
            (0..n).for_each(|t| self.visit.insert(t));
            return;
        }
        self.visit.union_with(busy);
        if reach > 0.0 {
            // `beyond`'s own margin, then the index's.
            let r = reach * (1.0 + 1.0e-6) + 1.0e-6;
            let visit = &mut self.visit;
            self.index
                .query(from.x, from.z, r, |t| visit.insert(t as usize));
        }
    }
}

/// The per-tick precompute of [`update`], filling the buffers of `buf`; `screens`: the hulls
/// that hide others from the player's sensors this tick.
pub(super) fn hearing<'a>(
    state: &SimState,
    buf: &'a mut AcousticScratch,
    screens: &'a Screens,
) -> Hearing<'a> {
    let tick = state.tick;
    let n = state.units.len();
    let mut env = state.sensors.environment;
    if let Some(s) = state.sea.douglas_sea_state() {
        env.sea_state = s;
    }
    let player = state.player();
    crate::scratch::refill(&mut buf.players, state.players());
    // Units streamed out of the patrol (`removed`) neither listen nor make a target: their
    // operators, noise, floor, sea, deafness and velocity are never read and get the
    // values a removed unit gets (`Rows::fill`: a patrol keeps a row for every unit it ever
    // streamed in). Their class is: a fading held track still describes its target. Units
    // out of play (`detail`) are beyond every listener's reach (a hostile set within reach
    // brings them into play): they neither listen nor make a target either.
    let gone = |id: UnitId| state.units[id.index()].removed || !state.detail.full(id);
    // A unit's class and kind never change: only new rows are worked out.
    let known = buf.classes.len().min(buf.boats.len()).min(n);
    buf.classes.truncate(known);
    buf.classes
        .extend((known..n).map(|i| contact_class(state.class_of(UnitId(i as u32)))));
    // The units that listen or make a target (not gone): the per-unit values below are
    // worked out for them only; every other row gets what a gone unit gets.
    let mut play = std::mem::take(&mut buf.play);
    crate::scratch::refill(&mut play, state.live_ids().filter(|&id| !gone(id)));
    fill_listeners(state, buf, known, &play, gone);
    // The enemy's impairment totals, once for every listener (`sensors::impairment`).
    crate::sensors::impairment::compute(state, &mut buf.impairment);
    // `RealisticSensors` off: the player's hydrophone and sonar are not limited by the sea
    // or their own speed (`documentation/simulation/sensor-factors.md`, "Realistic sensors").
    let realistic = state.realism.realistic_sensors;
    let calm = SensorEnvironment {
        sea_state: 0.0,
        ..env
    };
    // The data set's tuning (`tuning`): disturbance time; the player boats' hydrophone block
    // (`hydrophone_block_cause`, noted this tick before the precompute).
    let disturbance_time = super::disturbance_time(state);
    let blocks = &state.sensors.acoustic;
    buf.deaf.fill(n, false, play.iter().copied(), |id| {
        !gone(id) && blocks.hydrophone_blocked(id, tick)
    });
    let seed = state.seed;
    fill_targets(state, buf, env.sea_state, &play, gone);
    // Only a listener in play (one that makes a target) reads its round and memory.
    buf.rounds.fill(n, None, play.iter().copied(), |id| {
        state.sensors.rounds.round(id, tick)
    });
    buf.memory.fill(n, None, play.iter().copied(), |id| {
        crate::asw::escort::memory(state, id)
    });
    buf.play = play;
    Hearing {
        tick,
        n,
        env,
        calm,
        player,
        players: &buf.players,
        play: &buf.play,
        classes: &buf.classes,
        operators: &buf.operators,
        enemy_scale: state.tuning.sensor_factors.enemy_acoustic_scale(state.seed),
        impairment: &buf.impairment,
        boats: &buf.boats,
        ai: &buf.ai,
        realistic,
        disturbance_time,
        deaf: &buf.deaf,
        seed,
        targets: &buf.targets,
        velocities: &buf.velocities,
        seas: &buf.seas,
        shares: &buf.shares,
        rounds: &buf.rounds,
        memory: &buf.memory,
        screens,
    }
}

/// A unit's share of its class's full revolutions: speed over top speed (0 for a class
/// without a top speed). Propeller revolutions follow speed (our reading of the share); a
/// ship's never more than the share of her rated revolutions her screws turn
/// (`snapshot::view_shaft_share`), so a ship running on with her screws stopped (engines
/// out, going down) falls below the set's `RPMDetLevel` and is no longer heard.
fn revolution_share(state: &SimState, id: UnitId) -> f64 {
    let (top, ship) = match &state.class_of(id).params {
        ClassParams::Ship(p) => (p.max_speed(), true),
        ClassParams::Submarine(p) => (p.ship.max_speed(), false),
        _ => (0.0, false),
    };
    if top <= 0.0 {
        return 0.0;
    }
    let share = state.bodies[id.index()].speed.abs() / top;
    if ship {
        share.min(crate::snapshot::view_shaft_share(state, id))
    } else {
        share
    }
}

/// [`hearing`], the listeners' values: operators, radiated noise, which units are boats and
/// which AI (`known`: the rows whose kind is already filled; `play`, `gone`: as in
/// [`hearing`]).
fn fill_listeners(
    state: &SimState,
    buf: &mut AcousticScratch,
    known: usize,
    play: &[UnitId],
    gone: impl Fn(UnitId) -> bool + Copy,
) {
    use crate::scratch::refill;
    let n = state.units.len();
    // The radio room's efficiency (1.0 without a crew) scales both sets' ranges.
    buf.operators.fill(n, 1.0, play.iter().copied(), |id| {
        if gone(id) {
            1.0
        } else {
            crate::crew::efficiency(state, id, crate::crew::System::Hydrophone)
        }
    });
    // Radiated noise of every unit (snorkel diesels, pumps).
    buf.noises.fill(n, 0.0, play.iter().copied(), |id| {
        if gone(id) {
            return 0.0;
        }
        let dims = state.damage.hull(id);
        let keel = keel_depth(&state.bodies[id.index()], dims.as_ref());
        unit_noise(state, id, keel)
    });
    // Each unit's share of full revolutions (`revolution_share`).
    buf.shares.fill(n, 0.0, play.iter().copied(), |id| {
        revolution_share(state, id)
    });
    buf.boats.truncate(known);
    buf.boats.extend(
        state.units[known..n]
            .iter()
            .map(|u| u.kind == UnitKind::Submarine),
    );
    refill(&mut buf.ai, state.units.iter().map(|u| !u.player));
}

/// [`hearing`], the targets' values: body, hull, keel and noise of every unit that can be
/// heard, the velocities and the sea where each unit is (`sea_state`: the sea's own).
fn fill_targets(
    state: &SimState,
    buf: &mut AcousticScratch,
    sea_state: f64,
    play: &[UnitId],
    gone: impl Fn(UnitId) -> bool + Copy,
) {
    use crate::scratch::fill_live;
    let n = state.units.len();
    // Per-unit values needed as targets.
    let noises = &buf.noises;
    buf.targets.fill(n, None, play.iter().copied(), |id| {
        let t = id.index();
        {
            let info = &state.units[t];
            if !info.alive
                || gone(id)
                || matches!(info.kind, UnitKind::Torpedo | UnitKind::Aircraft)
                || !super::super::is_contact(&state.classes[info.class.0 as usize].params)
            {
                return None;
            }
            let dims = state.damage.hull(id)?;
            let body = state.bodies[t];
            let keel = keel_depth(&body, Some(&dims));
            Some((body, dims, keel, noises[t]))
        }
    });
    buf.velocities.fill(n, DVec3::ZERO, state.live_ids(), |id| {
        let b = &state.bodies[id.index()];
        b.forward() * b.speed
    });
    fill_live(&mut buf.seas, n, sea_state, play.iter().copied(), |id| {
        if gone(id) {
            sea_state
        } else {
            local_sea::unit_sea_state(state, id).unwrap_or(sea_state)
        }
    });
}

/// One listening unit this tick: its body and keel depth, whether its own position is
/// disturbed, and the sea and own speed its sets work in (`unlimited`: the player's sets
/// without `RealisticSensors`).
pub(super) struct Listener {
    o: usize,
    observer: UnitId,
    ob: Body,
    okeel: f64,
    disturbed: bool,
    unlimited: bool,
    /// The sea where the listener is (`weather::local_sea::unit_sea_state`), calm for
    /// `unlimited`.
    env: SensorEnvironment,
    speed: f64,
    /// Its speed as the crew's own-speed term counts it (`sight::speed_share`).
    own_share: f64,
    /// Its hydrophone's and sonar's beams after this tick's turn (`detect::Beam`).
    beams: [crate::sensors::detect::Beam; 2],
}

impl Listener {
    /// The sea figure where the listener is (m; `detect::wave_figure`): its waves term's
    /// and its crew's wave height.
    fn waves(&self) -> f64 {
        crate::sensors::detect::wave_figure_of(self.env.sea_state)
    }

    /// The hulls that hide others from the player's sets, with the height above the sea of
    /// the sets at her keel (`None`: an enemy's sets, from which no hull hides anything).
    fn screens<'a>(&self, h: &Hearing<'a>) -> Option<(&'a Screens, f64)> {
        (!h.ai[self.o]).then_some((h.screens, -self.okeel))
    }
}

/// A sweeping set's beam turns only while its part's health is above this (damaged less than 60 %).
const BEAM_HEALTH_MIN: f64 = 0.4;

/// Runs hydrophone and sonar detection (after visual detection).
pub fn update(state: &mut SimState, events: &mut Vec<SimEvent>) {
    let mut buf = std::mem::take(&mut state.scratch.acoustic);
    let mut others = std::mem::take(&mut buf.others);
    // The decoys spent since the last tick leave the sonars' tables.
    let live = state.sensors.decoys.decoys();
    state.sensors.acoustic.decoy_echoes.prune(live);
    let mut near = std::mem::take(&mut buf.near);
    let mut stirred = std::mem::take(&mut buf.stirred);
    near.brute = state.scratch.brute_force;
    // Spent detonations leave the impairment's ring; a blinding that ran out ends.
    let tick = state.tick;
    state.sensors.acoustic.impairment.expire(tick);
    // The player boats' hydrophone block: this tick's cause, before anyone listens.
    super::block::note_blocks(state);
    let screens = std::mem::take(&mut state.scratch.visual.screens);
    let h = hearing(state, &mut buf, &screens);
    // Only the units in play make a target (every other row is `None`), in id order.
    near.index.rebuild(h.play.iter().filter_map(|&id| {
        let (b, ..) = h.targets[id.index()].as_ref()?;
        Some((id.0, b.position.x, b.position.z))
    }));
    let n = h.n;
    let cfg = prepare(&mut state.sensors.acoustic, &h, &mut stirred);
    // The rows' widths only grow: all at once (nothing in the passes reads them).
    state.sensors.acoustic.hydro.widen_all(n);
    state.sensors.acoustic.sonar.widen_all(n);
    for o in 0..n {
        listen(state, &h, &cfg, o, &mut near, &stirred, &mut others, events);
    }
    buf.others = others;
    buf.near = near;
    buf.stirred = stirred;
    state.scratch.visual.screens = screens;
    state.scratch.acoustic = buf;
}

/// [`update`] before the listeners: clears the signals heard, lets the depth-charge
/// disturbances older than the disturbance time go, marks the targets in disturbed water
/// (`stirred`); the acoustic constants.
fn prepare(acoustic: &mut AcousticState, h: &Hearing, stirred: &mut Rows<bool>) -> AcousticConfig {
    let tick = h.tick;
    acoustic.heard.clear();
    acoustic.heard_others.clear();
    acoustic
        .disturbances
        .retain(|(_, t)| (tick.0.saturating_sub(t.0)) as f64 * DT <= h.disturbance_time);
    let cfg = acoustic.config.clone();
    // Every row but those of the units in play has no target: not stirred.
    stirred.fill(h.n, false, h.play.iter().copied(), |id| {
        h.targets[id.index()]
            .as_ref()
            .is_some_and(|(b, ..)| acoustic.disturbed(b.position, tick, h.disturbance_time))
    });
    cfg
}

/// [`update`], one listener `o`: its hydrophone and sonar passes (or its tracks dropped
/// when it cannot listen). The pings the player hears follow all sensors ([`ping_sounds`]).
#[allow(clippy::too_many_arguments)]
fn listen(
    state: &mut SimState,
    h: &Hearing,
    cfg: &AcousticConfig,
    o: usize,
    near: &mut Near,
    stirred: &[bool],
    others: &mut Others,
    events: &mut Vec<SimEvent>,
) {
    let tick = h.tick;
    let observer = UnitId(o as u32);
    let listener = h.targets[o].filter(|_| state.detail.observes(observer));
    fill_others(state, h, o, listener.is_some(), others);
    // Only a listener that listens reads its own speed's share.
    let own_share = if listener.is_some() {
        crate::sensors::sight::speed_share(state, observer, state.bodies[o].speed)
    } else {
        0.0
    };
    let acoustic = &mut state.sensors.acoustic;
    // Decoys in the water are targets of the enemy's sonar (`decoy`).
    let decoys = &state.sensors.decoys;
    let alive = state.units[o].alive
        && !matches!(state.units[o].kind, UnitKind::Torpedo | UnitKind::Aircraft);
    let Some((ob, _, okeel, _)) = listener else {
        // The enemy's sets keep a contact the 3 s grace; the crew's the data's.
        let (hd, sd) = if h.ai[o] {
            let g = crate::sensors::detect::CONTACT_GRACE;
            (g, g)
        } else {
            (cfg.hydrophone_decay, cfg.sonar_decay)
        };
        drop_all(&mut acoustic.hydro, o, tick, alive, hd);
        drop_all(&mut acoustic.sonar, o, tick, alive, sd);
        acoustic
            .decoy_echoes
            .drop_listener(o as u32, tick, alive, sd);
        acoustic.sonar_looks.retain(|k| k.listener != o as u32);
        return;
    };
    let disturbed = acoustic.disturbed(ob.position, tick, h.disturbance_time);
    let unlimited = !h.ai[o] && !h.realistic;
    let (env, speed) = if unlimited {
        (h.calm, 0.0)
    } else {
        (
            SensorEnvironment {
                sea_state: h.seas[o],
                ..h.env
            },
            ob.speed,
        )
    };
    // The beams turn while the station is manned and its part damaged less than 60 % (A? the crew).
    let turning = |system| {
        h.operators[o] > 0.0 && state.damage.system_health(observer, system) > BEAM_HEALTH_MIN
    };
    let beams = acoustic.turn_beams(
        o,
        [turning(BoatSystem::Hydrophone), turning(BoatSystem::Sonar)],
    );
    let l = Listener {
        o,
        observer,
        ob,
        okeel,
        disturbed,
        unlimited,
        env,
        speed,
        own_share: if unlimited { 0.0 } else { own_share },
        beams,
    };
    let hhealth = state.damage.system_health(observer, BoatSystem::Hydrophone) * h.operators[o];
    let ears = Ears {
        near: &mut *near,
        stirred,
        seen: &others.seen,
    };
    hydrophone_pass(h, cfg, acoustic, &l, hhealth, ears, events);
    let shealth = state.damage.system_health(observer, BoatSystem::Sonar) * h.operators[o];
    let ears = Ears {
        near: &mut *near,
        stirred,
        seen: &others.seen,
    };
    sonar_pass(h, cfg, acoustic, &l, shealth, ears);
    let lures = Lures {
        decoys: decoys.decoys(),
        of: &others.lures,
    };
    decoy_pass(h, cfg, acoustic, &l, shealth, &lures);
}

/// [`listen`], the enemy listener `o`'s [`Others`] at its round (`listens`: it is in play):
/// the targets its eyes or radar hold, and the hostile boats' decoys in the water. Empty for
/// the crew's sets and between rounds.
fn fill_others(state: &SimState, h: &Hearing, o: usize, listens: bool, others: &mut Others) {
    others.seen.clear();
    others.lures.clear();
    if !listens || !h.ai[o] || h.rounds[o].is_none() {
        return;
    }
    let observer = UnitId(o as u32);
    others
        .seen
        .extend(state.sensors.held_by(observer).map(|t| t.0));
    if let Some(row) = state.asw.rows.get(o) {
        others.seen.extend(
            row.radar_tracks
                .iter()
                .filter(|k| k.held)
                .map(|k| k.target.0),
        );
    }
    others.seen.sort_unstable();
    others.seen.dedup();
    let side = state.units[o].side;
    others.lures.extend(
        state
            .sensors
            .decoys
            .decoys()
            .iter()
            .enumerate()
            .filter(|(_, d)| {
                state
                    .units
                    .get(d.owner.index())
                    .is_some_and(|u| hostile(side, u.side))
            })
            .map(|(k, _)| k),
    );
}

/// Unit `o`'s sonar at a depth it works at, while it looks: an enemy's (`ai`) always (it
/// detects whether or not it pings), the player's own only while switched on.
pub(super) fn active_sonar(
    acoustic: &AcousticState,
    o: usize,
    okeel: f64,
    ai: bool,
) -> Option<&AcousticSet> {
    active_sonar_set(&acoustic.sonars, &acoustic.sonar_active, o, okeel, ai)
}

/// What the passes share besides the hearing: the broad phase, the disturbed water and the
/// targets another sensor of the listener holds.
pub(super) struct Ears<'a> {
    near: &'a mut Near,
    /// Per target: in disturbed water.
    stirred: &'a [bool],
    /// The targets the listener's eyes or radar hold ([`Others`]).
    seen: &'a [u32],
}

impl Ears<'_> {
    /// Whether another sensor of the listener holds target `t`: its eyes or radar, or its
    /// `other` acoustic set (the cross-sensor help, `detect::Known::Helped`).
    fn helped(&self, other: Option<&Track>, t: usize) -> bool {
        other.is_some_and(|k| k.held) || self.seen.binary_search(&(t as u32)).is_ok()
    }
}

/// The decoys an enemy sonar looks at in its round ([`decoy_pass`]).
pub(super) struct Lures<'a> {
    /// Every decoy in the water.
    decoys: &'a [crate::sensors::decoy::Decoy],
    /// Those of the boats hostile to the listener (indices into `decoys`).
    of: &'a [usize],
}

/// The hydrophone pass of one listener over the targets in reach and those not idle:
/// detection, the track, and the player's sound-contact reports. Decoys make no noise: no
/// hydrophone hears them.
pub(super) fn hydrophone_pass(
    h: &Hearing,
    cfg: &AcousticConfig,
    acoustic: &mut AcousticState,
    l: &Listener,
    hhealth: f64,
    ears: Ears,
    events: &mut Vec<SimEvent>,
) {
    let (tick, n, seed) = (h.tick, h.n, h.seed);
    let player = h.players.contains(&l.observer);
    let (o, observer, ob, okeel) = (l.o, l.observer, l.ob, l.okeel);
    // The enemy listens only at its detection rounds.
    let Some(rule) = rule_of(h, l) else {
        return;
    };
    let hset = acoustic.hydrophones[o]
        .as_ref()
        .filter(|s| !h.deaf[o] && listening(s, okeel));
    // No set hears beyond its own range.
    let hreach = hset.map_or(0.0, |s| s.max_range);
    let (row, busy) = acoustic.hydro.pass(o);
    ears.near.gather(n, ob.position, hreach, busy);
    let crew = hset
        .map(|s| cfg.hydrophone.crew_keys(s))
        .unwrap_or_default();
    let mut cursor = 0;
    for t in ears.near.visit.iter() {
        let mut signal = None;
        let det = hset.filter(|_| t != o && !l.disturbed).and_then(|set| {
            let (tb, td, tk, noise) = h.targets[t]?;
            let tk_height = td.height;
            if beyond(&ob, &tb, hreach) {
                return None;
            }
            if ears.stirred[t] {
                return None;
            }
            let g = geometry(&ob, okeel, &tb, tk);
            let top = tb.position.y + td.height;
            if !covers(set, &g, tk, top) {
                return None;
            }
            if h.shares[t] < set.rpm_level {
                return None;
            }
            // The enemy's: the patrol's factor on its health, its keys under the
            // impairment total of the boat it listens for (the player's sets: neither).
            let (fh, family) = if h.ai[o] {
                let total = h.impairment.against(t).hydrophone;
                (
                    h.enemy_scale.0,
                    cfg.hydrophone.impaired(AcousticKind::Hydrophone, total),
                )
            } else {
                (1.0, cfg.hydrophone)
            };
            let heard = |distance, noise| Heard {
                distance,
                noise,
                area: 0.0,
                own_speed: l.speed,
                own_share: l.own_share,
                revs: h.shares[t],
                target_height: tk_height,
                waves: l.waves(),
                wave_height: l.waves(),
                health: hhealth * fh,
            };
            let rate = acoustic_rate(&family, set, rule, &heard(g.range, noise));
            if rate > 0.0 && player {
                // How loud it is: the rate against the set's at the boat.
                let full = acoustic_rate(&family, set, rule, &heard(set.min_range, 1.0));
                let margin = if full > 0.0 {
                    (rate / full).min(0.999)
                } else {
                    0.0
                };
                signal = Some(HydrophoneSignal {
                    target: UnitId(t as u32),
                    bearing: g.bearing,
                    range: g.range,
                    reach: g.range / (1.0 - margin),
                });
            }
            // A sweeping crew set hears only inside its sweep's window (the signal above
            // is what the set picks up, whatever the window).
            let open = in_sweep_window(set, rule, &l.beams[0], g.bearing - ob.heading);
            let rate = if open { rate } else { 0.0 };
            Some((rate, tb.position, h.velocities[t]))
        });
        if let Some(s) = signal {
            if Some(observer) == h.player {
                acoustic.heard.push(s);
            } else {
                acoustic.heard_others.push((observer, s));
            }
        }
        let look = StepLook {
            tick,
            seed,
            observer,
            target: UnitId(t as u32),
            kind: crate::sensors::detect::HYDROPHONE,
            round: h.rounds[o],
            crew: &crew,
            // The enemy's hydrophone keeps a contact only the 3 s grace after
            // its last catch (`sensors::grace`); the crew's set keeps the data's decay.
            decay: if h.ai[o] {
                crate::sensors::detect::CONTACT_GRACE
            } else {
                cfg.hydrophone_decay
            },
            regain: regain(h, o, t),
            slip: None,
            // Another sensor of the ship holds the target: ×200.
            helped: h.ai[o] && ears.helped(acoustic.sonar.get(o, t), t),
            slip_key: 0,
            screens: l.screens(h),
        };
        let (gained, track) = step(row, busy, &mut cursor, t, |track| {
            track_step(track, det, &look)
        });
        // A track gained or held is kept.
        let Some(track) = track else {
            continue;
        };
        if gained && player {
            let view = describe(cfg, h.classes[t], &ob, UnitId(t as u32), track);
            acoustic.reports.insert(
                (observer.0, t as u32),
                (view.speed, view.closing, view.range, tick),
            );
            events.push(SimEvent {
                tick,
                kind: SimEventKind::SoundContact {
                    observer,
                    contact: view,
                },
            });
        } else if player && track.held {
            // Re-report a held contact whose description changed.
            let view = describe(cfg, h.classes[t], &ob, UnitId(t as u32), track);
            let key = (observer.0, t as u32);
            let changed = acoustic.reports.get(&key).is_none_or(|&(s, c, r, at)| {
                (s, c, r) != (view.speed, view.closing, view.range)
                    && (tick.0 - at.0) as f64 * DT >= REPORT_INTERVAL
            });
            if changed {
                acoustic
                    .reports
                    .insert(key, (view.speed, view.closing, view.range, tick));
                events.push(SimEvent {
                    tick,
                    kind: SimEventKind::SoundContact {
                        observer,
                        contact: view,
                    },
                });
            }
        }
    }
}

/// The rule a listener follows now: the enemy's at its detection rounds only (`None` in
/// between), the player's crew's every tick.
fn rule_of(h: &Hearing, l: &Listener) -> Option<Rule> {
    if h.ai[l.o] {
        h.rounds[l.o].map(|_| Rule::Ai)
    } else {
        Some(Rule::Crew {
            realistic: !l.unlimited,
        })
    }
}

/// The active-sonar pass of one listener over the targets in reach and those not idle:
/// detection and the track. An enemy sonar looks at every round, whether or not it pings.
pub(super) fn sonar_pass(
    h: &Hearing,
    cfg: &AcousticConfig,
    acoustic: &mut AcousticState,
    l: &Listener,
    shealth: f64,
    ears: Ears,
) {
    let (tick, seed) = (h.tick, h.seed);
    let (o, observer, ob, okeel) = (l.o, l.observer, l.ob, l.okeel);
    let Some(rule) = rule_of(h, l) else {
        return;
    };
    let sset = active_sonar_set(&acoustic.sonars, &acoustic.sonar_active, o, okeel, h.ai[o]);
    // No set reaches beyond its own range.
    let sreach = sset.map_or(0.0, |s| s.max_range);
    let (row, busy) = acoustic.sonar.pass(o);
    ears.near.gather(h.n, ob.position, sreach, busy);
    let crew = sset.map(|s| cfg.sonar.crew_keys(s)).unwrap_or_default();
    // This round's look at the player boats, for the pings she hears (`ping`).
    let looks = &mut acoustic.sonar_looks;
    looks.retain(|k| k.listener != o as u32);
    let mut cursor = 0;
    for t in ears.near.visit.iter() {
        // The enemy's sonar under the impairment total of the boat it listens for: its keys
        // and its `Lose time` ÷ the total (the player's set: none).
        let (fs, family, lose) = if h.ai[o] {
            let total = h.impairment.against(t).sonar;
            (
                h.enemy_scale.1,
                cfg.sonar.impaired(AcousticKind::Sonar, total),
                cfg.sonar_decay / total,
            )
        } else {
            (1.0, cfg.sonar, cfg.sonar_decay)
        };
        let det = sset.filter(|_| t != o && !l.disturbed).and_then(|set| {
            let (tb, td, tk, _) = h.targets[t]?;
            let tk_height = td.height;
            if beyond(&ob, &tb, sreach) {
                return None;
            }
            if ears.stirred[t] {
                return None;
            }
            let g = geometry(&ob, okeel, &tb, tk);
            let top = tb.position.y + td.height;
            if !covers(set, &g, tk, top) {
                return None;
            }
            let heard = |distance, area| Heard {
                distance,
                noise: 1.0,
                area,
                own_speed: l.speed,
                own_share: l.own_share,
                revs: h.shares[t],
                target_height: tk_height,
                waves: l.waves(),
                wave_height: l.waves(),
                health: shealth * fs,
            };
            let area = echo_area(&td, tb.heading, g.bearing, band_part(set, tk, top));
            if h.ai[o] && h.players.contains(&UnitId(t as u32)) {
                let (strength, s) = ai_acoustic_strength(&family, set, &heard(g.range, area));
                looks.push(SonarLook {
                    listener: o as u32,
                    target: t as u32,
                    strength,
                    s,
                });
            }
            let rate = acoustic_rate(&family, set, rule, &heard(g.range, area));
            // A sweeping crew set finds only inside its sweep's window.
            let rate = if in_sweep_window(set, rule, &l.beams[1], g.bearing - ob.heading) {
                rate
            } else {
                0.0
            };
            Some((rate, tb.position, h.velocities[t]))
        });
        let look = StepLook {
            tick,
            seed,
            observer,
            target: UnitId(t as u32),
            kind: crate::sensors::detect::SONAR,
            round: h.rounds[o],
            crew: &crew,
            // The enemy's `Lose time` is the slip's, not a decay: its sonar keeps
            // a contact the 3 s grace after its last echo; the crew's set keeps
            // the decay it had.
            decay: if h.ai[o] {
                crate::sensors::detect::CONTACT_GRACE
            } else {
                cfg.sonar_decay
            },
            regain: regain(h, o, t),
            slip: h.ai[o].then_some(lose),
            // Another sensor of the ship holds the target: ×200.
            helped: h.ai[o] && ears.helped(acoustic.hydro.get(o, t), t),
            slip_key: 0,
            screens: l.screens(h),
        };
        step(row, busy, &mut cursor, t, |track| {
            track_step(track, det, &look)
        });
    }
}

/// [`active_sonar`] on the sets and switches alone (a pass's borrow of the tables).
fn active_sonar_set<'a>(
    sonars: &'a [Option<AcousticSet>],
    switched: &[bool],
    o: usize,
    okeel: f64,
    ai: bool,
) -> Option<&'a AcousticSet> {
    let looks = ai || switched.get(o).copied().unwrap_or(false);
    sonars
        .get(o)?
        .as_ref()
        .filter(|s| looks && listening(s, okeel))
}

/// The enemy sonar's look at the decoys in the water in its round ([`Lures`]): each decoy is
/// a target of its own, a submarine-kind echo of the decoy's surface with no noise, found by
/// the common rule and held as its own track; then for each boat with decoys out the ship
/// picks the echo it follows (`decoy::DecoyEchoes::choose`).
fn decoy_pass(
    h: &Hearing,
    cfg: &AcousticConfig,
    acoustic: &mut AcousticState,
    l: &Listener,
    shealth: f64,
    lures: &Lures,
) {
    let (o, ob, okeel) = (l.o, l.ob, l.okeel);
    if lures.of.is_empty() || !h.ai[o] {
        return;
    }
    let Some(rule) = rule_of(h, l) else {
        return;
    };
    let tick = h.tick;
    let sset = active_sonar_set(&acoustic.sonars, &acoustic.sonar_active, o, okeel, true);
    let crew = sset.map(|s| cfg.sonar.crew_keys(s)).unwrap_or_default();
    for &k in lures.of {
        let d = &lures.decoys[k];
        let body = decoy_body(d);
        let depth = -d.position.y;
        let boat = d.owner.index();
        // The impairment total of the boat whose decoy it is.
        let total = h.impairment.against(boat).sonar;
        let family = cfg.sonar.impaired(AcousticKind::Sonar, total);
        let det = sset.filter(|_| !l.disturbed).and_then(|set| {
            if beyond(&ob, &body, set.max_range)
                || acoustic.disturbed(d.position, tick, h.disturbance_time)
            {
                return None;
            }
            let g = geometry(&ob, okeel, &body, depth);
            if !covers(set, &g, depth, d.position.y + DECOY_HEIGHT) {
                return None;
            }
            let heard = Heard {
                distance: g.range,
                noise: 0.0,
                area: d.surface,
                own_speed: l.speed,
                own_share: l.own_share,
                revs: 0.0,
                target_height: DECOY_HEIGHT,
                waves: l.waves(),
                wave_height: l.waves(),
                health: shealth * h.enemy_scale.1,
            };
            let rate = acoustic_rate(&family, set, rule, &heard);
            let open = in_sweep_window(set, rule, &l.beams[1], g.bearing - ob.heading);
            Some((if open { rate } else { 0.0 }, d.position, d.velocity))
        });
        let look = StepLook {
            tick,
            seed: h.seed,
            observer: l.observer,
            target: d.owner,
            // The decoys' stream with the decoy's serial number: apart from every look at a
            // unit, its slips too.
            kind: crate::rng::Stream::DecoyEcho.salt() ^ u64::from(d.id),
            round: h.rounds[o],
            crew: &crew,
            decay: crate::sensors::detect::CONTACT_GRACE,
            regain: 1.0,
            slip: Some(cfg.sonar_decay / total),
            helped: false,
            slip_key: crate::rng::Stream::DecoyEcho.salt() ^ u64::from(d.id),
            screens: None,
        };
        let track = acoustic.decoy_echoes.track_mut(o as u32, d.id, boat as u32);
        track_step(track, det, &look);
    }
    // Per boat with decoys out, the echo the ship follows.
    for (j, &k) in lures.of.iter().enumerate() {
        let boat = lures.decoys[k].owner;
        if lures.of[..j].iter().any(|&e| lures.decoys[e].owner == boat) {
            continue;
        }
        let own = acoustic
            .sonar
            .get(o, boat.index())
            .filter(|t| t.held)
            .map(|t| t.last_position);
        acoustic.decoy_echoes.choose(
            o as u32,
            boat.0,
            ob.position,
            own,
            crate::asw::escort::TARGET_NEARER,
        );
    }
}

/// The factor on listener `o`'s rate for target `t` from its hunt's memory: only for a boat, only
/// for the enemy.
fn regain(h: &Hearing, o: usize, t: usize) -> f64 {
    match (h.memory[o], h.targets[t]) {
        (Some(m), Some((tb, ..))) if h.ai[o] && h.boats[t] => {
            m.factor(UnitId(t as u32), tb.position)
        }
        _ => 1.0,
    }
}

/// A decoy as a body for the acoustic geometry (no heading, no speed).
pub(super) fn decoy_body(d: &crate::sensors::decoy::Decoy) -> Body {
    Body {
        position: d.position,
        ..Body::default()
    }
}

/// True when `target` lies horizontally farther from `listener` than `reach` (m), with a
/// margin for rounding: a cheap test before the exact geometry (`reach` ≤ 0: always).
pub(super) fn beyond(listener: &Body, target: &Body, reach: f64) -> bool {
    let d = target.position - listener.position;
    let b = reach * (1.0 + 1.0e-6) + 1.0e-6;
    !(reach > 0.0 && d.x * d.x + d.z * d.z <= b * b)
}

/// One listener's look at one target for [`track_step`]: the draw's keys, the enemy's
/// round (`None` for the crew), the crew's keys for a held contact and how long a contact
/// is kept unheard (s).
pub(super) struct StepLook<'a> {
    pub(super) tick: Tick,
    pub(super) seed: u64,
    pub(super) observer: UnitId,
    pub(super) target: UnitId,
    pub(super) kind: u64,
    pub(super) round: Option<f64>,
    pub(super) crew: &'a crate::sensors::detect::CrewKeys,
    pub(super) decay: f64,
    /// The factor on the enemy's rate for a boat it is regaining near the old spot (1 otherwise).
    pub(super) regain: f64,
    /// The enemy sonar's `Lose time` (s; `Sim.cfg [Sonar]`): a held contact slips back to
    /// the normal rate for a round with the chance round length ÷ it.
    pub(super) slip: Option<f64>,
    /// Another sensor of the enemy's ship holds the target (its eyes, radar or other
    /// acoustic set): a contact this set does not hold itself works plainly ×200
    /// (`documentation/simulation/sensors-periscopes-acoustic.md`; `detect::Known::Helped`).
    pub(super) helped: bool,
    /// Keys the slip draw apart from the observer's track of the target itself: 0 for a
    /// look at a unit, the look's [`kind`](Self::kind) for a look at a decoy's echo (so an
    /// echo slips on its own draw, not with the sonar's track of the boat that let it go).
    pub(super) slip_key: u64,
    /// The hulls that may hide the target from the player's set, and the set's height above
    /// the sea (m; [`Listener::screens`]).
    pub(super) screens: Option<(&'a Screens, f64)>,
}

impl StepLook<'_> {
    /// Whether other hulls hide the target from the set.
    fn hidden(&self) -> bool {
        self.screens
            .is_some_and(|(s, height)| s.hide(self.observer, height, self.target))
    }
}

/// Advances one track with a look (rate per second, position, velocity; `None` outside
/// the set's limits): a draw against the look's chance (`detect::look_chance`), lost when
/// other hulls hide the target from the player's set; returns true when the contact is
/// gained this tick.
pub(super) fn track_step(
    track: &mut Track,
    det: Option<(f64, DVec3, DVec3)>,
    look: &StepLook,
) -> bool {
    use crate::sensors::detect;
    let tick = look.tick;
    // A ping heard (progress 1 set by `manual_ping`) makes a contact on the sender's last
    // position.
    if !track.held && track.progress >= 1.0 {
        track.held = true;
        track.progress = 0.0;
        track.last_seen = tick;
        track.eta = None;
        return true;
    }
    let unseen = tick.0.saturating_sub(track.last_seen.0) as f64 * DT;
    // The enemy: a contact the set holds itself works ×200, at least 50/s. The
    // crew: a contact within the decay time: the held value
    // × a sweeping set's rate, else in place of the base rate (at least 1 per second).
    // The enemy's sonar can slip: in each round a held contact falls back to its normal
    // rate with the chance round length ÷ `Lose time`.
    let slipped = match (look.slip, look.round) {
        (Some(lose), Some(length)) if track.held && lose > 0.0 => {
            let key = detect::SLIP ^ look.slip_key;
            detect::draw(look.seed, tick, look.observer, look.target, key) < length / lose
        }
        _ => false,
    };
    let known = if track.held && !slipped {
        detect::Known::Own
    } else if look.helped {
        detect::Known::Helped
    } else {
        detect::Known::No
    };
    let regain = if known == detect::Known::Own {
        1.0
    } else {
        look.regain
    };
    let held = (look.round.is_none() && (track.held || track.lost_at.is_some()))
        .then(|| detect::crew_held(look.crew, unseen))
        .flatten();
    let chance = det.map_or(0.0, |(rate, ..)| {
        let rate = rate * regain;
        let rate = match held {
            Some(h) if look.crew.sweeping => rate * h,
            Some(h) if look.crew.base_rate > 0.0 => rate / look.crew.base_rate * h.max(1.0),
            _ => rate,
        };
        detect::look_chance(rate, known, look.round)
    });
    if let Some((_, position, velocity)) = det
        && chance > 0.0
        && detect::draw(look.seed, tick, look.observer, look.target, look.kind) < chance
        && !look.hidden()
    {
        track.last_seen = tick;
        track.last_position = position;
        track.last_velocity = velocity;
        track.eta = None;
        let gained = !track.held;
        track.held = true;
        return gained;
    }
    match det {
        Some((rate, ..)) if !track.held => track.note_rate(rate),
        _ => track.eta = None,
    }
    if track.held && unseen >= look.decay {
        track.held = false;
        track.lost_at = Some(tick);
    }
    false
}

/// Clears the progress of every track of `observer`'s row and drops the contacts of a dead
/// listener or those out of hearing for `decay` seconds (a listener that cannot listen).
/// Idle tracks are left as they are (it would not change them).
pub(super) fn drop_all(
    table: &mut TrackTable,
    observer: usize,
    tick: Tick,
    alive: bool,
    decay: f64,
) {
    let (row, busy) = table.pass(observer);
    busy.retain(|k| {
        // Every non-idle track is in the row.
        let Some(t) = row.get_mut(k) else {
            return false;
        };
        t.progress = 0.0;
        if t.held && (!alive || (tick.0 - t.last_seen.0) as f64 * DT >= decay) {
            t.held = false;
            t.lost_at = Some(tick);
        }
        !t.idle()
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sensors::detect;

    /// The share of `n` fresh tracks an enemy hydrophone gains in one round of 1 s at `rate`,
    /// with or without another sensor of the ship holding the target.
    fn gained(rate: f64, helped: bool, n: u64) -> f64 {
        let crew = detect::CrewKeys::default();
        let mut count = 0;
        for k in 0..n {
            let look = StepLook {
                tick: Tick(k),
                seed: 3,
                observer: UnitId(1),
                target: UnitId(2),
                kind: detect::HYDROPHONE,
                round: Some(1.0),
                crew: &crew,
                decay: detect::CONTACT_GRACE,
                regain: 1.0,
                slip: None,
                helped,
                slip_key: 0,
                screens: None,
            };
            let mut track = Track::default();
            if track_step(&mut track, Some((rate, DVec3::ZERO, DVec3::ZERO)), &look) {
                count += 1;
            }
        }
        count as f64 / n as f64
    }

    /// A hydrophone gains a target at 200 times its rate while another sensor of the ship
    /// (here its eyes) holds it (the cross-sensor help).
    #[test]
    fn another_sensor_holding_the_target_speeds_the_hydrophone_200_times() {
        let (rate, n) = (0.001, 100_000);
        let alone = gained(rate, false, n);
        let helped = gained(rate, true, n);
        let expect = |r: f64| detect::round_chance(r, 1.0);
        assert!((alone / expect(rate) - 1.0).abs() < 0.25, "{alone}");
        assert!(
            (helped / expect(200.0 * rate) - 1.0).abs() < 0.03,
            "{helped}"
        );
        // The eyes' or radar's hold, or the other acoustic set's, is the help.
        let mut near = Near::default();
        let ears = Ears {
            near: &mut near,
            stirred: &[],
            seen: &[2, 5],
        };
        assert!(ears.helped(None, 2) && ears.helped(None, 5) && !ears.helped(None, 3));
        let held = Track {
            held: true,
            ..Track::default()
        };
        assert!(ears.helped(Some(&held), 3));
        assert!(!ears.helped(Some(&Track::default()), 3));
    }
}
