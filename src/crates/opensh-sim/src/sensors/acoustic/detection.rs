//! Hydrophone and sonar detection per tick ([`update`]): a per-unit precompute, then for each
//! listener a hydrophone pass and a sonar pass over the targets within the set's reach (the
//! broad phase, `crate::broad`) and those whose track is not idle, and the tracks (part of
//! [`super`]).

use super::*;
use crate::broad::{IdSet, SweepIndex};
use crate::sensors::rows::Rows;
use crate::sensors::table::step;
use crate::weather::local_sea;

/// The height (m) a decoy's bubble cloud counts for the sets' height band (*ours*: the
/// band test needs a body, and the cloud is a metre or so across).
const DECOY_HEIGHT: f64 = 1.0;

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
    players: &'a [UnitId],
    /// The units that listen or make a target (not removed, in play), in id order: the
    /// rows of the per-unit values not left at a removed unit's.
    play: &'a [UnitId],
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
    /// `[Mech]` `Waves amplitude` (m; the enemy's wave figure, `detect::wave_figure`).
    amplitude: f64,
    /// Each unit's enemy detection round this tick (`detect::Rounds::round`).
    rounds: &'a [Option<f64>],
    /// Each hunting unit's memory of its boat (`asw::escort::memory`), for regaining it
    /// near the old spot (twoteam/ai_escorts_spec_two_team.md 2.6 (A)).
    memory: &'a [Option<crate::asw::escort::Memory>],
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
    floors: Rows<Option<f64>>,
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
    /// Decoys taken for boats this tick: (listener, decoy).
    taken: Vec<(UnitId, u32)>,
    /// The targets by position (broad phase) and the ones a pass visits.
    near: Near,
    /// Per target: in water disturbed by depth charges.
    stirred: Rows<bool>,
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
    buf.deaf.fill(n, false, play.iter().copied(), |id| {
        state.tuning.hydrophone_deaf_on_snorkel && !gone(id) && state.physics.snorkelling(id)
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
        amplitude: state.sea.config().amplitude,
        rounds: &buf.rounds,
        memory: &buf.memory,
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
    // The data set's sensor factors (`factors`: year, near the surface, shallow water,
    // thermal layers; stock none) and the sea floor under each boat they need.
    let factors = crate::sensors::factors::acoustic(state);
    buf.floors.fill(n, None, play.iter().copied(), |id| {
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
    /// The sea's mean rise or fall where the listener is ÷ `amplitude` (m; 1 for the
    /// height itself): twoteam/ai_escorts_spec_two_team.md 2.4 (A; A? the surface averaged).
    fn waves(&self, amplitude: f64) -> f64 {
        use crate::sensors::detect;
        detect::wave_figure(detect::significant_height_of(self.env.sea_state), amplitude)
    }
}

/// A sweeping set's beam turns only while its part's health is above this (damaged less
/// than 60 %: twoteam/ai_escorts_spec_two_team.md 2.5 (A)).
const BEAM_HEALTH_MIN: f64 = 0.4;

/// Runs hydrophone and sonar detection (after visual detection).
pub fn update(state: &mut SimState, events: &mut Vec<SimEvent>) {
    let mut buf = std::mem::take(&mut state.scratch.acoustic);
    let mut taken = std::mem::take(&mut buf.taken);
    taken.clear();
    let mut near = std::mem::take(&mut buf.near);
    let mut stirred = std::mem::take(&mut buf.stirred);
    near.brute = state.scratch.brute_force;
    let h = hearing(state, &mut buf);
    // Only the units in play make a target (every other row is `None`), in id order.
    near.index.rebuild(h.play.iter().filter_map(|&id| {
        let (b, ..) = h.targets[id.index()].as_ref()?;
        Some((id.0, b.position.x, b.position.z))
    }));
    let (tick, n) = (h.tick, h.n);
    let cfg = prepare(&mut state.sensors.acoustic, &h, &mut stirred);
    // The rows' widths only grow: all at once (nothing in the passes reads them).
    state.sensors.acoustic.hydro.widen_all(n);
    state.sensors.acoustic.sonar.widen_all(n);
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
    taken: &mut Vec<(UnitId, u32)>,
    events: &mut Vec<SimEvent>,
) {
    let tick = h.tick;
    let observer = UnitId(o as u32);
    let listener = h.targets[o].filter(|_| state.detail.observes(observer));
    // Only a listener that listens reads its own speed's share.
    let own_share = if listener.is_some() {
        crate::sensors::sight::speed_share(state, observer, state.bodies[o].speed)
    } else {
        0.0
    };
    let acoustic = &mut state.sensors.acoustic;
    // Decoys in the water may be taken for the boat that launched them (`decoy`).
    let decoys = &state.sensors.decoys;
    let alive = state.units[o].alive
        && !matches!(state.units[o].kind, UnitKind::Torpedo | UnitKind::Aircraft);
    let Some((ob, _, okeel, _)) = listener else {
        // The enemy's sets keep a contact the 3 s grace of 2.8 (A); the crew's the data's.
        let (hd, sd) = if h.ai[o] {
            let g = crate::sensors::detect::CONTACT_GRACE;
            (g, g)
        } else {
            (cfg.hydrophone_decay, cfg.sonar_decay)
        };
        drop_all(&mut acoustic.hydro, o, tick, alive, hd);
        drop_all(&mut acoustic.sonar, o, tick, alive, sd);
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
    // The beams turn while the station is manned and its part damaged less than 60 %
    // (answers_round5_detect AI 2.5 (A; A? the crew)).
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
    };
    hydrophone_pass(h, cfg, acoustic, decoys, &l, hhealth, ears, events);
    let shealth = state.damage.system_health(observer, BoatSystem::Sonar) * h.operators[o];
    let ears = Ears {
        near: &mut *near,
        stirred,
    };
    sonar_pass(h, cfg, acoustic, decoys, &l, shealth, ears, taken);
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
    // The enemy listens only at its detection rounds (twoteam/ai_escorts_spec_two_team.md
    // 2.1 (A)).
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
            let (fh, _) = if l.unlimited {
                (1.0, 1.0)
            } else {
                h.factors
                    .ranges(h.ai[o], h.boats[t], okeel, tk, h.floors[t])
            };
            let heard = |distance, noise| Heard {
                distance,
                noise,
                area: 0.0,
                own_speed: l.speed,
                own_share: l.own_share,
                revs: h.shares[t],
                target_height: tk_height,
                waves: l.waves(h.amplitude),
                wave_height: l.waves(1.0),
                health: hhealth * fh,
            };
            let rate = acoustic_rate(&cfg.hydrophone, set, rule, &heard(g.range, noise));
            if rate > 0.0 && player {
                // How loud it is: the rate against the set's at the boat.
                let full = acoustic_rate(&cfg.hydrophone, set, rule, &heard(set.min_range, 1.0));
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
            let real = Some((rate, tb.position, h.velocities[t]));
            if !any_decoys {
                return real;
            }
            // The bubbling can, heard as the boat for a few seconds.
            let query = crate::sensors::decoy::LureQuery {
                seed,
                observer,
                observer_position: ob.position,
                target: UnitId(t as u32),
                boat_echo: echo_area(&td, tb.heading, g.bearing, band_part(set, tk, top)),
            };
            let lure = decoys.lure(&query, |d| {
                let dg = geometry(&ob, okeel, &decoy_body(d), -d.position.y);
                covers(set, &dg, -d.position.y, d.position.y + DECOY_HEIGHT)
                    .then(|| acoustic_rate(&cfg.hydrophone, set, rule, &heard(dg.range, noise)))
                    .filter(|r| *r > 0.0)
            });
            lure.map(|l| (l.rate, l.position, l.velocity)).or(real)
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
            // The enemy's hydrophone keeps a contact only the 3 s grace of 2.8 (A) after
            // its last catch (`sensors::grace`); the crew's set keeps the data's decay.
            decay: if h.ai[o] {
                crate::sensors::detect::CONTACT_GRACE
            } else {
                cfg.hydrophone_decay
            },
            regain: regain(h, o, t),
            slip: None,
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
    let Some(rule) = rule_of(h, l) else {
        return;
    };
    let sset = acoustic.sonars[o]
        .as_ref()
        .filter(|s| acoustic.sonar_active[o] && listening(s, okeel));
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
            let (_, fs) = if l.unlimited {
                (1.0, 1.0)
            } else {
                h.factors
                    .ranges(h.ai[o], h.boats[t], okeel, tk, h.floors[t])
            };
            let heard = |distance, area| Heard {
                distance,
                noise: 1.0,
                area,
                own_speed: l.speed,
                own_share: l.own_share,
                revs: h.shares[t],
                target_height: tk_height,
                waves: l.waves(h.amplitude),
                wave_height: l.waves(1.0),
                health: shealth * fs,
            };
            let area = echo_area(&td, tb.heading, g.bearing, band_part(set, tk, top));
            if h.ai[o] && h.players.contains(&UnitId(t as u32)) {
                let (strength, s) = ai_acoustic_strength(&cfg.sonar, set, &heard(g.range, area));
                looks.push(SonarLook {
                    listener: o as u32,
                    target: t as u32,
                    strength,
                    s,
                });
            }
            let rate = acoustic_rate(&cfg.sonar, set, rule, &heard(g.range, area));
            // A sweeping crew set finds only inside its sweep's window.
            let rate = if in_sweep_window(set, rule, &l.beams[1], g.bearing - ob.heading) {
                rate
            } else {
                0.0
            };
            let real = Some((rate, tb.position, h.velocities[t]));
            if !any_decoys {
                return real;
            }
            // A decoy's echo taken for the boat (`decoy`).
            let query = crate::sensors::decoy::LureQuery {
                seed,
                observer,
                observer_position: ob.position,
                target: UnitId(t as u32),
                boat_echo: area,
            };
            let lure = decoys.lure(&query, |d| {
                let dg = geometry(&ob, okeel, &decoy_body(d), -d.position.y);
                if !covers(set, &dg, -d.position.y, d.position.y + DECOY_HEIGHT) {
                    return None;
                }
                Some(acoustic_rate(
                    &cfg.sonar,
                    set,
                    rule,
                    &heard(dg.range, d.surface),
                ))
                .filter(|r| *r > 0.0)
            });
            match lure {
                Some(l) => {
                    taken.push((observer, l.decoy));
                    Some((l.rate, l.position, l.velocity))
                }
                None => real,
            }
        });
        let look = StepLook {
            tick,
            seed,
            observer,
            target: UnitId(t as u32),
            kind: crate::sensors::detect::SONAR,
            round: h.rounds[o],
            crew: &crew,
            // The enemy's `Lose time` is the slip's, not a decay (2.6 (A)): its sonar keeps
            // a contact the 3 s grace of 2.8 (A) after its last echo; the crew's set keeps
            // the decay it had.
            decay: if h.ai[o] {
                crate::sensors::detect::CONTACT_GRACE
            } else {
                cfg.sonar_decay
            },
            regain: regain(h, o, t),
            slip: h.ai[o].then_some(cfg.sonar_decay),
        };
        step(row, busy, &mut cursor, t, |track| {
            track_step(track, det, &look)
        });
    }
}

/// The factor on listener `o`'s rate for target `t` from its hunt's memory (2.6 (A),
/// "Regaining near the old spot"): only for a boat, only for the enemy.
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
    /// The factor on the enemy's rate for a boat it is regaining near the old spot
    /// (2.6 (A); 1 otherwise).
    pub(super) regain: f64,
    /// The enemy sonar's `Lose time` (s; `Sim.cfg [Sonar]`): a held contact slips back to
    /// the normal rate for a round with the chance round length ÷ it (2.6 (A)).
    pub(super) slip: Option<f64>,
}

/// Advances one track with a look (rate per second, position, velocity; `None` outside
/// the set's limits): a draw against the look's chance (`detect::look_chance`); returns
/// true when the contact is gained this tick.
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
    // The enemy: a contact the set holds itself works ×200, at least 50/s (2.6 (A)). The
    // crew: a contact within the decay time (2.5, the player's crew (A)): the held value
    // × a sweeping set's rate, else in place of the base rate (at least 1 per second).
    // The enemy's sonar can slip: in each round a held contact falls back to its normal
    // rate with the chance round length ÷ `Lose time` (2.6 (A)).
    let slipped = match (look.slip, look.round) {
        (Some(lose), Some(length)) if track.held && lose > 0.0 => {
            detect::draw(look.seed, tick, look.observer, look.target, detect::SLIP) < length / lose
        }
        _ => false,
    };
    let known = if track.held && !slipped {
        detect::Known::Own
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
