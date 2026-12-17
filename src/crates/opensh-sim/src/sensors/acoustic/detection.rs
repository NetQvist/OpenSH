//! Hydrophone and sonar detection per tick ([`update`]): a per-unit precompute, then for each
//! listener a hydrophone pass and a sonar pass over the targets within the set's reach (the
//! broad phase, `crate::broad`) and those whose track is not idle, and the tracks (part of
//! [`super`]).

use super::*;
use crate::broad::{IdSet, SweepIndex};
use crate::sensors::table::step;
use crate::weather::local_sea;

/// Per-tick values every listener's passes read ([`update`]): the sea, the player, and
/// per unit its contact class, operators, sensor factors and what it presents as a target
/// (the per-unit lists borrowed from [`AcousticScratch`]).
pub(super) struct Hearing<'a> {
    tick: Tick,
    n: usize,
    env: SensorEnvironment,
    /// `env` without the sea, for the player's sets when `RealisticSensors` is off.
    calm: SensorEnvironment,
    /// The first player boat ([`SimState::player`]): its hydrophone fills `heard`.
    player: Option<UnitId>,
    /// Every player boat ([`SimState::players`]; several in multiplayer, ADR 0025): pings
    /// heard, sound-contact reports and signals heard are theirs.
    players: Vec<UnitId>,
    classes: &'a [ContactClass],
    operators: &'a [f64],
    factors: crate::sensors::factors::AcousticFactors,
    floors: &'a [Option<f64>],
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
}

/// The acoustic sensors' per-unit buffers, refilled every tick (`scratch`; read through
/// [`Hearing`]).
#[derive(Default)]
pub(crate) struct AcousticScratch {
    classes: Vec<ContactClass>,
    operators: Vec<f64>,
    noises: Vec<f64>,
    floors: Vec<Option<f64>>,
    boats: Vec<bool>,
    ai: Vec<bool>,
    deaf: Vec<bool>,
    targets: Vec<Option<(Body, HullProfile, f64, f64)>>,
    velocities: Vec<DVec3>,
    seas: Vec<f64>,
    shares: Vec<f64>,
    /// Decoys taken for boats this tick: (listener, decoy).
    taken: Vec<(UnitId, u32)>,
    /// The targets by position (broad phase) and the ones a pass visits.
    near: Near,
    /// Per target: in water disturbed by depth charges.
    stirred: Vec<bool>,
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

/// The per-tick precompute of [`update`], filling the buffers of `buf`.
pub(super) fn hearing<'a>(state: &SimState, buf: &'a mut AcousticScratch) -> Hearing<'a> {
    let tick = state.tick;
    let n = state.units.len();
    let mut env = state.sensors.environment;
    if let Some(s) = state.sea.douglas_sea_state() {
        env.sea_state = s;
    }
    let player = state.player();
    let players: Vec<UnitId> = state.players().collect();
    // Units streamed out of the patrol (`removed`) neither listen nor make a target: their
    // operators, noise, floor, sea, deafness and velocity are never read and get the
    // values a removed unit gets (`fill_live`: a patrol keeps a row for every unit it ever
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
    let play: Vec<UnitId> = state.live_ids().filter(|&id| !gone(id)).collect();
    let factors = fill_listeners(state, buf, known, &play, gone);
    // `RealisticSensors` off: the player's hydrophone and sonar are not limited by the sea
    // or their own speed (`documentation/simulation/sensor-factors.md`, "Realistic sensors").
    let realistic = state.realism.realistic_sensors;
    let calm = SensorEnvironment {
        sea_state: 0.0,
        ..env
    };
    // The data set's tuning (`tuning`): disturbance time, deaf hydrophone on the snorkel.
    let disturbance_time = state.tuning.disturbance_time;
    crate::scratch::fill_live(&mut buf.deaf, n, false, play.iter().copied(), |id| {
        state.tuning.hydrophone_deaf_on_snorkel && !gone(id) && state.physics.snorkelling(id)
    });
    let seed = state.seed;
    fill_targets(state, buf, env.sea_state, &play, gone);
    Hearing {
        tick,
        n,
        env,
        calm,
        player,
        players,
        classes: &buf.classes,
        operators: &buf.operators,
        factors,
        floors: &buf.floors,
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
    }
}

/// A unit's share of its class's full revolutions: speed over top speed (0 for a class
/// without a top speed). Propeller revolutions follow speed (our reading of the share).
fn revolution_share(state: &SimState, id: UnitId) -> f64 {
    let top = match &state.class_of(id).params {
        ClassParams::Ship(p) => p.max_speed(),
        ClassParams::Submarine(p) => p.ship.max_speed(),
        _ => 0.0,
    };
    if top > 0.0 {
        state.bodies[id.index()].speed.abs() / top
    } else {
        0.0
    }
}

/// [`hearing`], the listeners' values: operators, radiated noise, the data set's sensor
/// factors (returned) and the floor under each boat, which units are boats and which AI
/// (`known`: the rows whose kind is already filled; `play`, `gone`: as in [`hearing`]).
fn fill_listeners(
    state: &SimState,
    buf: &mut AcousticScratch,
    known: usize,
    play: &[UnitId],
    gone: impl Fn(UnitId) -> bool + Copy,
) -> crate::sensors::factors::AcousticFactors {
    use crate::scratch::{fill_live, refill};
    let n = state.units.len();
    // The radio room's efficiency (1.0 without a crew) scales both sets' ranges.
    fill_live(&mut buf.operators, n, 1.0, play.iter().copied(), |id| {
        if gone(id) {
            1.0
        } else {
            crate::crew::efficiency(state, id, crate::crew::System::Hydrophone)
        }
    });
    // Radiated noise of every unit (snorkel diesels, pumps).
    fill_live(&mut buf.noises, n, 0.0, play.iter().copied(), |id| {
        if gone(id) {
            return 0.0;
        }
        let dims = state.damage.hull(id);
        let keel = keel_depth(&state.bodies[id.index()], dims.as_ref());
        unit_noise(state, id, keel)
    });
    // Each unit's share of full revolutions (`revolution_share`).
    fill_live(&mut buf.shares, n, 0.0, play.iter().copied(), |id| {
        revolution_share(state, id)
    });
    // The data set's sensor factors (`factors`: year, near the surface, shallow water,
    // thermal layers; stock none) and the sea floor under each boat they need.
    let factors = crate::sensors::factors::acoustic(state);
    fill_live(&mut buf.floors, n, None, play.iter().copied(), |id| {
        let (b, u) = (&state.bodies[id.index()], &state.units[id.index()]);
        (factors.shallow_water.is_some() && u.kind == UnitKind::Submarine && !gone(id))
            .then(|| state.seabed.depth_at(b.position.x, b.position.z))
            .flatten()
    });
    buf.boats.truncate(known);
    buf.boats.extend(
        state.units[known..n]
            .iter()
            .map(|u| u.kind == UnitKind::Submarine),
    );
    refill(&mut buf.ai, state.units.iter().map(|u| !u.player));
    factors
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
    fill_live(&mut buf.targets, n, None, play.iter().copied(), |id| {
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
    fill_live(
        &mut buf.velocities,
        n,
        DVec3::ZERO,
        state.live_ids(),
        |id| {
            let b = &state.bodies[id.index()];
            b.forward() * b.speed
        },
    );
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
}

/// Runs hydrophone and sonar detection and the pinging reports (after visual detection).
pub fn update(state: &mut SimState, events: &mut Vec<SimEvent>) {
    let mut buf = std::mem::take(&mut state.scratch.acoustic);
    let mut taken = std::mem::take(&mut buf.taken);
    taken.clear();
    let mut near = std::mem::take(&mut buf.near);
    let mut stirred = std::mem::take(&mut buf.stirred);
    near.brute = state.scratch.brute_force;
    let h = hearing(state, &mut buf);
    near.index
        .rebuild(h.targets.iter().enumerate().filter_map(|(t, x)| {
            let (b, ..) = x.as_ref()?;
            Some((t as u32, b.position.x, b.position.z))
        }));
    let (tick, n) = (h.tick, h.n);
    let cfg = prepare(&mut state.sensors.acoustic, &h, &mut stirred);
    for o in 0..n {
        listen(state, &h, &cfg, o, &mut near, &stirred, &mut taken, events);
    }
    for &(observer, decoy) in &taken {
        state.sensors.decoys.note_taken(observer, decoy, tick);
    }
    buf.taken = taken;
    buf.near = near;
    buf.stirred = stirred;
    state.scratch.acoustic = buf;
}

/// [`update`] before the listeners: clears the signals heard, lets the depth-charge
/// disturbances older than the disturbance time go, marks the targets in disturbed water
/// (`stirred`); the acoustic constants.
fn prepare(acoustic: &mut AcousticState, h: &Hearing, stirred: &mut Vec<bool>) -> AcousticConfig {
    let tick = h.tick;
    acoustic.heard.clear();
    acoustic.heard_others.clear();
    acoustic
        .disturbances
        .retain(|(_, t)| (tick.0.saturating_sub(t.0)) as f64 * DT <= h.disturbance_time);
    let cfg = acoustic.config.clone();
    crate::scratch::refill(
        stirred,
        h.targets.iter().map(|x| {
            x.as_ref()
                .is_some_and(|(b, ..)| acoustic.disturbed(b.position, tick, h.disturbance_time))
        }),
    );
    cfg
}

/// [`update`], one listener `o`: its hydrophone and sonar passes (or its tracks dropped
/// when it cannot listen), then its pings ([`pings`]).
#[allow(clippy::too_many_arguments)]
fn listen(
    state: &mut SimState,
    h: &Hearing,
    cfg: &AcousticConfig,
    o: usize,
    near: &mut Near,
    stirred: &[bool],
    taken: &mut Vec<(UnitId, u32)>,
    events: &mut Vec<SimEvent>,
) {
    let (tick, n) = (h.tick, h.n);
    let acoustic = &mut state.sensors.acoustic;
    // Decoys in the water may be taken for the boat that launched them (`decoy`).
    let decoys = &state.sensors.decoys;
    let observer = UnitId(o as u32);
    acoustic.hydro.widen(o, n);
    acoustic.sonar.widen(o, n);
    let alive = state.units[o].alive
        && !matches!(state.units[o].kind, UnitKind::Torpedo | UnitKind::Aircraft);
    let Some((ob, _, okeel, _)) = h.targets[o].filter(|_| state.detail.observes(observer)) else {
        drop_all(&mut acoustic.hydro, o, tick, alive, cfg.hydrophone_decay);
        drop_all(&mut acoustic.sonar, o, tick, alive, cfg.sonar_decay);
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
    let l = Listener {
        o,
        observer,
        ob,
        okeel,
        disturbed,
        unlimited,
        env,
        speed,
    };
    let hhealth = state.damage.system_health(observer, BoatSystem::Hydrophone) * h.operators[o];
    let ears = Ears {
        near: &mut *near,
        stirred,
    };
    hydrophone_pass(h, cfg, acoustic, decoys, &l, hhealth, ears, events);
    let shealth = state.damage.system_health(observer, BoatSystem::Sonar) * h.operators[o];
    let ears = Ears {
        near: &mut *near,
        stirred,
    };
    sonar_pass(h, cfg, acoustic, decoys, &l, shealth, ears, taken);
    pings(acoustic, &state.units, h, cfg, &l, events);
}

/// [`listen`], last: the active sonar's pings, one per the data's sonar detection time;
/// each one the player's boat hears is a `PingHeard`, and "Enemy is pinging us" is
/// reported with a heard ping at most every `PING_REPORT_INTERVAL`.
fn pings(
    acoustic: &mut AcousticState,
    units: &[crate::state::UnitInfo],
    h: &Hearing,
    cfg: &AcousticConfig,
    l: &Listener,
    events: &mut Vec<SimEvent>,
) {
    let tick = h.tick;
    let (o, observer, ob, okeel) = (l.o, l.observer, l.ob, l.okeel);
    let Some(heard) = active_sonar(acoustic, o, okeel).map(|s| s.max_range * PING_HEARD_FACTOR)
    else {
        acoustic.last_ping[o] = None;
        return;
    };
    if !ping_due(acoustic.last_ping[o], tick, cfg.sonar.detection_time) {
        return;
    }
    acoustic.last_ping[o] = Some(tick);
    for &p in &h.players {
        if p == observer || !hostile(units[o].side, units[p.index()].side) {
            continue;
        }
        let Some((pb, ..)) = h.targets[p.index()] else {
            continue;
        };
        if horizontal_hypot(pb.position - ob.position) > heard {
            continue;
        }
        events.push(SimEvent {
            tick,
            kind: SimEventKind::PingHeard {
                by: observer,
                target: p,
            },
        });
        if acoustic.last_pinged[p.index()]
            .is_none_or(|t| (tick.0 - t.0) as f64 * DT >= PING_REPORT_INTERVAL)
        {
            acoustic.last_pinged[p.index()] = Some(tick);
            events.push(SimEvent {
                tick,
                kind: SimEventKind::Pinged {
                    by: observer,
                    target: p,
                },
            });
        }
    }
}

/// Unit `o`'s sonar when it is pinging and at a depth it works at.
pub(super) fn active_sonar(acoustic: &AcousticState, o: usize, okeel: f64) -> Option<&AcousticSet> {
    acoustic.sonars[o]
        .as_ref()
        .filter(|s| acoustic.sonar_active[o] && listening(s, okeel))
}

/// What the passes share besides the hearing: the broad phase and the disturbed water.
pub(super) struct Ears<'a> {
    near: &'a mut Near,
    /// Per target: in disturbed water.
    stirred: &'a [bool],
}

/// The hydrophone pass of one listener over the targets in reach and those not idle:
/// detection (or a decoy's lure), the track, and the player's sound-contact reports.
#[allow(clippy::too_many_arguments)]
pub(super) fn hydrophone_pass(
    h: &Hearing,
    cfg: &AcousticConfig,
    acoustic: &mut AcousticState,
    decoys: &crate::sensors::decoy::DecoyState,
    l: &Listener,
    hhealth: f64,
    ears: Ears,
    events: &mut Vec<SimEvent>,
) {
    let (tick, n, seed) = (h.tick, h.n, h.seed);
    let player = h.players.contains(&l.observer);
    let any_decoys = !decoys.decoys().is_empty();
    let (o, observer, ob, okeel) = (l.o, l.observer, l.ob, l.okeel);
    let hset = acoustic.hydrophones[o]
        .as_ref()
        .filter(|s| !h.deaf[o] && listening(s, okeel));
    // No range beats the set's own (`hydrophone_range`: every other factor ≤ 1).
    let hreach = hset.map_or(0.0, |s| s.max_range * cfg.hydrophone.range_factor);
    let (row, busy) = acoustic.hydro.pass(o);
    ears.near.gather(n, ob.position, hreach, busy);
    let mut cursor = 0;
    for t in ears.near.visit.iter() {
        let mut signal = None;
        let det = hset.filter(|_| t != o && !l.disturbed).and_then(|set| {
            let (tb, _, tk, noise) = h.targets[t]?;
            if beyond(&ob, &tb, hreach) {
                return None;
            }
            if ears.stirred[t] {
                return None;
            }
            let g = geometry(&ob, okeel, &tb, tk);
            if !covers(set, &g, tk) {
                return None;
            }
            if h.shares[t] < set.rpm_level {
                return None;
            }
            let (fh, _) = if l.unlimited {
                (1.0, 1.0)
            } else {
                h.factors
                    .ranges(h.ai[o], h.boats[t], okeel, tk, h.floors[t])
            };
            let r = hydrophone_range(cfg, &l.env, set, l.speed, noise, hhealth) * fh;
            let real = acoustic_detection_time(&cfg.hydrophone, g.range, r)
                .map(|time| (time, tb.position, h.velocities[t]));
            if real.is_some() && player {
                signal = Some(HydrophoneSignal {
                    target: UnitId(t as u32),
                    bearing: g.bearing,
                    range: g.range,
                    reach: r,
                });
            }
            if !any_decoys {
                return real;
            }
            // The bubbling can, heard as the boat for a few seconds.
            let query = crate::sensors::decoy::LureQuery {
                seed,
                tick,
                observer,
                observer_position: ob.position,
                target: UnitId(t as u32),
                target_position: tb.position,
                boat_echo: echo_area(&h.targets[t]?.1, tb.heading, g.bearing),
                sonar: false,
            };
            let lure = decoys.lure(&query, |d| {
                let dg = geometry(&ob, okeel, &decoy_body(d), -d.position.y);
                covers(set, &dg, -d.position.y)
                    .then(|| acoustic_detection_time(&cfg.hydrophone, dg.range, r))
                    .flatten()
            });
            lure.map(|l| (l.time, l.position, l.velocity)).or(real)
        });
        if let Some(s) = signal {
            if Some(observer) == h.player {
                acoustic.heard.push(s);
            } else {
                acoustic.heard_others.push((observer, s));
            }
        }
        let (gained, track) = step(row, busy, &mut cursor, t, |track| {
            track_step(track, det, tick, &cfg.hydrophone, cfg.hydrophone_decay)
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

/// The active-sonar pass of one listener over the targets in reach and those not idle:
/// detection (or a decoy's echo taken for the boat, noted in `taken`) and the track.
#[allow(clippy::too_many_arguments)]
pub(super) fn sonar_pass(
    h: &Hearing,
    cfg: &AcousticConfig,
    acoustic: &mut AcousticState,
    decoys: &crate::sensors::decoy::DecoyState,
    l: &Listener,
    shealth: f64,
    ears: Ears,
    taken: &mut Vec<(UnitId, u32)>,
) {
    let (tick, seed) = (h.tick, h.seed);
    let any_decoys = !decoys.decoys().is_empty();
    let (o, observer, ob, okeel) = (l.o, l.observer, l.ob, l.okeel);
    let sset = acoustic.sonars[o]
        .as_ref()
        .filter(|s| acoustic.sonar_active[o] && listening(s, okeel));
    // `sonar_range` never exceeds the set's own.
    let sreach = sset.map_or(0.0, |s| s.max_range * cfg.sonar.range_factor);
    let (row, busy) = acoustic.sonar.pass(o);
    ears.near.gather(h.n, ob.position, sreach, busy);
    let mut cursor = 0;
    for t in ears.near.visit.iter() {
        let det = sset.filter(|_| t != o && !l.disturbed).and_then(|set| {
            let (tb, td, tk, _) = h.targets[t]?;
            if beyond(&ob, &tb, sreach) {
                return None;
            }
            if ears.stirred[t] {
                return None;
            }
            let g = geometry(&ob, okeel, &tb, tk);
            if !covers(set, &g, tk) {
                return None;
            }
            let (_, fs) = if l.unlimited {
                (1.0, 1.0)
            } else {
                h.factors
                    .ranges(h.ai[o], h.boats[t], okeel, tk, h.floors[t])
            };
            let r = sonar_range(
                cfg,
                &l.env,
                set,
                l.speed,
                echo_area(&td, tb.heading, g.bearing),
                shealth,
            ) * fs;
            let real = acoustic_detection_time(&cfg.sonar, g.range, r)
                .map(|time| (time, tb.position, h.velocities[t]));
            if !any_decoys {
                return real;
            }
            // A decoy's echo taken for the boat (`decoy`).
            let query = crate::sensors::decoy::LureQuery {
                seed,
                tick,
                observer,
                observer_position: ob.position,
                target: UnitId(t as u32),
                target_position: tb.position,
                boat_echo: echo_area(&td, tb.heading, g.bearing),
                sonar: true,
            };
            let lure = decoys.lure(&query, |d| {
                let dg = geometry(&ob, okeel, &decoy_body(d), -d.position.y);
                if !covers(set, &dg, -d.position.y) {
                    return None;
                }
                let dr = sonar_range(cfg, &l.env, set, ob.speed, d.surface, shealth);
                acoustic_detection_time(&cfg.sonar, dg.range, dr)
            });
            match lure {
                Some(l) => {
                    taken.push((observer, l.decoy));
                    Some((l.time, l.position, l.velocity))
                }
                None => real,
            }
        });
        step(row, busy, &mut cursor, t, |track| {
            track_step(track, det, tick, &cfg.sonar, cfg.sonar_decay)
        });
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

/// Advances one track with a detection (time to detect, position, velocity) or none;
/// returns true when the contact is gained this tick.
pub(super) fn track_step(
    track: &mut Track,
    det: Option<(f64, DVec3, DVec3)>,
    tick: Tick,
    f: &AcousticFamily,
    decay: f64,
) -> bool {
    match det {
        Some((time, position, velocity)) => {
            track.last_seen = tick;
            track.last_position = position;
            track.last_velocity = velocity;
            if !track.held {
                let bonus = track
                    .lost_at
                    .is_some_and(|l| (tick.0 - l.0) as f64 * DT <= f.tracking_decay);
                let rate = if bonus { f.tracking_modifier } else { 1.0 };
                track.progress += rate * DT / time;
                track.note_eta(rate, time);
                if track.progress >= 1.0 {
                    track.held = true;
                    track.progress = 0.0;
                    return true;
                }
            }
            false
        }
        None => {
            track.eta = None;
            // A ping heard (progress 1 set by `manual_ping`) makes a contact on the
            // sender's last position.
            if !track.held && track.progress >= 1.0 {
                track.held = true;
                track.progress = 0.0;
                track.last_seen = tick;
                return true;
            }
            // Progress fades over one base detection time (sweeps and turns interrupt an
            // acoustic contact without losing what was built; *guess*).
            track.progress = (track.progress - DT / f.detection_time.max(DT)).max(0.0);
            if track.held && (tick.0 - track.last_seen.0) as f64 * DT >= decay {
                track.held = false;
                track.lost_at = Some(tick);
            }
            false
        }
    }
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
