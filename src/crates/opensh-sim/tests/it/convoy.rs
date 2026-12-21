//! Convoys (`convoy`) and the escort AI against a boat (`asw`): formation keeping through
//! a turn, zig-zag, torpedo dodges of members and hunting escorts, members leaving at their
//! first damage or too far from the leader, the lead passing on, emergency turn and scatter
//! (OpenSH's switches), straggler, the screen's station and sweeps out, a screen sonar
//! finding a boat unpinged, an escort's hunt and return, hedgehog and star shells;
//! synthetic classes, no data. The 40-ship timing is the `stress_convoy_*` test
//! (`--ignored`).

use crate::common::boat_class;
use glam::DVec3;
use opensh_sim::ai::{Route, Waypoint, bearing_of};
use opensh_sim::asw::{self, AswFit, EscortMode, Launcher};
use opensh_sim::convoy::{self, ConvoyId, MemberState, Reaction};
use opensh_sim::fidelity::{Fidelity, Profile, Switch};
use opensh_sim::physics::model::MAX_RUDDER;
use opensh_sim::physics::{HullDims, KNOT, Propulsion, ShipParams};
use opensh_sim::sensors::acoustic::AcousticSet;
use opensh_sim::state::ClassParams;
use opensh_sim::weapons::{EJECT_SECONDS, Guidance, SubmarineFit, TorpedoParams};
use opensh_sim::{
    Body, Command, Order, Side, SimEvent, SimEventKind, SimState, UnitClass, UnitId, UnitKind, step,
};

const HP: f64 = 745.7;

fn cargo(max_kn: f64) -> UnitClass {
    UnitClass {
        name: format!("cargo{max_kn}"),
        model: String::new(),
        params: ClassParams::Ship(ShipParams {
            unit_type: 102,
            hull: HullDims {
                length: 130.0,
                beam: 17.0,
                draught: 8.0,
            },
            mass: 12_000.0e3,
            propulsion: Propulsion {
                max_speed: max_kn * KNOT,
                power: 3000.0 * HP,
                rpm: 90.0,
            },
            ..ShipParams::default()
        }),
    }
}

fn raider() -> UnitClass {
    let mut c = cargo(30.0);
    c.name = "cruiser".into();
    if let ClassParams::Ship(p) = &mut c.params {
        p.unit_type = 7;
        p.mast = Some(35.0);
    }
    c
}

struct Convoy {
    state: SimState,
    id: ConvoyId,
    merchants: Vec<UnitId>,
    escorts: Vec<UnitId>,
    events: Vec<SimEvent>,
}

/// `rows × cols` merchants (`spacing` between columns, half between rows) heading north
/// at `speed_kn`, escorts on a ring 2.5 km outside, the route north 20 km, then east.
fn convoy(cols: usize, rows: usize, escorts: usize, speed_kn: f64, date: u32, seed: u64) -> Convoy {
    formation(cols, rows, escorts, speed_kn, date, seed, 0)
}

/// [`convoy`] formed on its ship `lead` (the merchants first, then the escorts).
fn formation(
    cols: usize,
    rows: usize,
    escorts: usize,
    speed_kn: f64,
    date: u32,
    seed: u64,
    lead: usize,
) -> Convoy {
    let mut state = SimState::new(seed);
    let m = state.add_class(cargo(11.0));
    let e = state.add_class(asw::stand_in_escort_class());
    let spacing = 900.0;
    let speed = speed_kn * KNOT;
    let mut stations = Vec::new();
    for r in 0..rows {
        for c in 0..cols {
            let x = (c as f64 - (cols - 1) as f64 / 2.0) * spacing;
            let y = ((rows - 1) as f64 / 2.0 - r as f64) * spacing / 2.0;
            stations.push((m, DVec3::new(x, 0.0, -y)));
        }
    }
    let (hw, hl) = (
        (cols - 1) as f64 * spacing / 2.0,
        (rows - 1) as f64 * spacing / 4.0,
    );
    for k in 0..escorts {
        let a = std::f64::consts::TAU * k as f64 / escorts as f64;
        stations.push((
            e,
            DVec3::new((hw + 2500.0) * a.sin(), 0.0, -(hl + 2500.0) * a.cos()),
        ));
    }
    let mut ids = Vec::new();
    for (class, p) in stations {
        ids.push(state.spawn(
            "ship",
            UnitKind::Ship,
            Side::Allies,
            class,
            false,
            Body {
                position: p,
                speed,
                ..Body::default()
            },
        ));
    }
    let leader = ids[lead];
    let lp = state.bodies[leader.index()].position;
    let route = Route::new(
        vec![
            Waypoint::new(lp + DVec3::new(0.0, 0.0, -20_000.0), speed),
            Waypoint::new(lp + DVec3::new(60_000.0, 0.0, -20_000.0), speed),
        ],
        speed,
    );
    for &id in &ids {
        state.ai.set_route(id, route.clone());
    }
    state.asw.date = date;
    let cid = convoy::form(&mut state, &ids, leader, date).expect("formed");
    let n = cols * rows;
    Convoy {
        state,
        id: cid,
        merchants: ids[..n].to_vec(),
        escorts: ids[n..].to_vec(),
        events: Vec::new(),
    }
}

impl Convoy {
    fn run(&mut self, seconds: f64, mut each: impl FnMut(&SimState)) {
        for _ in 0..(seconds * 20.0).round() as u64 {
            step(&mut self.state, &[], &mut self.events);
            if self.state.tick.0.is_multiple_of(200) {
                each(&self.state);
            }
        }
    }

    fn station_error(&self, id: UnitId) -> f64 {
        let s = self.state.convoy.station_position(id).expect("on station");
        let p = self.state.bodies[id.index()].position;
        (s - p).with_y(0.0).length()
    }

    fn count(&self, f: impl Fn(&SimEventKind) -> bool) -> usize {
        self.events.iter().filter(|e| f(&e.kind)).count()
    }
}

#[test]
#[ignore = "slow: 2.5 simulated hours"]
fn stress_convoy_keeps_formation_through_a_turn() {
    let mut c = convoy(3, 3, 4, 8.0, 19_410_601, 5);
    let lp = c.state.bodies[c.merchants[0].index()].position;
    let mut worst = 0.0f64;
    let merchants = c.merchants.clone();
    let mut t = 0;
    c.run(2.5 * 3600.0, |s| {
        t += 1;
        if t > 60 {
            for &m in &merchants {
                let st = s.convoy.station_position(m).unwrap();
                let e = (st - s.bodies[m.index()].position).with_y(0.0).length();
                worst = worst.max(e);
            }
        }
    });
    let v = c.state.convoy.view(c.id).unwrap();
    eprintln!(
        "after 2.5 h: course {:.0}°, speed {:.1} kt, worst merchant station error {worst:.0} m, collisions {}",
        v.course.to_degrees(),
        v.speed / KNOT,
        c.count(|k| matches!(k, SimEventKind::Collision { .. }))
    );
    // Wheeled east: the guide comes out of the wheel north of the leg (the turn at the
    // merchants' 1.5 kt extra takes about 35 minutes) and turns on, as slowly, towards the
    // leg's end, a little south of east: the axis lies between east and that bearing. (The
    // guide at the route's own speed, as the leader's fixed throttle sails it,
    // twoteam/behaviour_spec_two_team.md 1.13 (A), round 9, is a few hundred metres further
    // on than one held back by the station law's standing offset, and its axis then about 2°
    // further round.)
    let to = lp + DVec3::new(60_000.0, 0.0, -20_000.0) - v.position;
    let bearing = to.x.atan2(-to.z).to_degrees();
    let course = v.course.to_degrees();
    assert!(
        (88.0..=bearing + 0.5).contains(&course) && bearing < 110.0,
        "wheeled east: course {course:.1}°, the leg's end on {bearing:.1}°"
    );
    assert!(!v.zigzag, "8 kt convoys do not zig-zag");
    assert_eq!(v.on_station, (9, 4));
    assert!(worst < 600.0, "worst station error {worst:.0} m");
    assert_eq!(c.count(|k| matches!(k, SimEventKind::Collision { .. })), 0);
    for &e in &c.escorts {
        eprintln!(
            "escort {e:?}: station error {:.0} m, mode {:?}, avoiding {}, speed {:.1} kt",
            c.station_error(e),
            c.state.asw.escort(e).unwrap().mode,
            c.state.avoid.active(e),
            c.state.bodies[e.index()].speed / KNOT
        );
    }
    for &e in &c.escorts {
        assert!(c.station_error(e) < 1500.0, "escort {e:?} near its station");
    }
}

#[test]
#[ignore = "slow: an hour in a gale"]
fn stress_convoy_keeps_station_in_a_gale_under_gwx_wind_cut() {
    let mut c = convoy(2, 2, 2, 9.0, 19_410_601, 8);
    c.state.tuning.wind_cuts_orders = true;
    c.state.sea = opensh_sim::sea::Sea::new(
        opensh_ocean::SeaState::wind(17.0, opensh_sim::sea::wind_direction(0.0)),
        8,
        opensh_sim::sea::WaveConfig::default(),
    );
    let merchants = c.merchants.clone();
    let mut worst = 0.0f64;
    let mut t = 0;
    c.run(3600.0, |s| {
        t += 1;
        if t > 60 {
            for &m in &merchants {
                let st = s.convoy.station_position(m).unwrap();
                worst = worst.max((st - s.bodies[m.index()].position).with_y(0.0).length());
            }
        }
    });
    let cut = merchants
        .iter()
        .map(|&m| c.state.physics.storm_cap(m).expect("cut in a gale"))
        .fold(1.0, f64::min);
    let v = c.state.convoy.view(c.id).unwrap();
    eprintln!(
        "gale: convoy {:.1} kt, the wind's cut {cut:.2}, worst station error {worst:.0} m",
        v.speed / KNOT,
    );
    assert!(
        v.speed <= 9.0 * KNOT * cut + 1e-6,
        "the convoy's speed of advance is cut as its ships' orders"
    );
    assert_eq!(v.on_station.0, 4, "no stragglers");
    assert!(worst < 600.0, "worst station error {worst:.0} m");
}

#[test]
fn a_convoy_streamed_out_whole_gives_back_its_rows() {
    let mut c = convoy(2, 2, 2, 8.0, 19_410_601, 4);
    c.run(30.0, |_| {});
    let all: Vec<UnitId> = c.merchants.iter().chain(&c.escorts).copied().collect();
    // Part of it goes: the formation stays.
    opensh_sim::mission::remove_units(&mut c.state, &all[..2]);
    c.run(2.0, |_| {});
    assert_eq!(c.state.convoy.convoy_of(all[0]), Some(c.id));
    assert_eq!(c.state.convoy.view(c.id).unwrap().on_station.0, 2);
    // The rest goes: the formation's rows (members, route) and the members' index go.
    opensh_sim::mission::remove_units(&mut c.state, &all[2..]);
    c.run(2.0, |_| {});
    for &u in &all {
        assert!(c.state.units[u.index()].released);
        assert_eq!(c.state.convoy.convoy_of(u), None, "{u:?}");
    }
    let v = c.state.convoy.view(c.id).expect("the id stays");
    assert_eq!((v.on_station, v.stragglers, v.hits), ((0, 0), 0, 0));
    assert!(!v.zigzag);
    assert_eq!(c.state.convoy.count(), 1);
}

#[test]
fn fast_convoy_zigzags() {
    let mut c = convoy(2, 2, 0, 13.0, 19_420_601, 3);
    // Make the merchants fast enough for a 13 kt convoy.
    let fast = c.state.add_class(cargo(15.0));
    for &m in &c.merchants {
        c.state.units[m.index()].class = fast;
    }
    let c2 = convoy::form(
        &mut c.state,
        &c.merchants.clone(),
        c.merchants[0],
        19_420_601,
    );
    let id = c2.expect("re-formed");
    let mut offsets = Vec::new();
    c.run(3600.0, |s| {
        let v = s.convoy.view(id).unwrap();
        offsets.push(opensh_sim::physics::model::angle_diff(v.heading, v.course).to_degrees());
    });
    let v = c.state.convoy.view(id).unwrap();
    assert!(v.zigzag);
    let max = offsets.iter().copied().fold(f64::MIN, f64::max);
    let min = offsets.iter().copied().fold(f64::MAX, f64::min);
    assert!(max > 20.0 && min < -20.0, "legs {min:.0}..{max:.0}°");
}

/// A torpedo hit on the starboard column of `c` (no damage: the reaction alone).
fn hit_starboard(c: &mut Convoy) {
    let hit = c.merchants[2];
    let tick = c.state.tick;
    c.events.push(SimEvent {
        tick,
        kind: SimEventKind::TorpedoHit {
            torpedo: hit,
            target: hit,
            position: c.state.bodies[hit.index()].position,
        },
    });
    let first = c.events.len() - 1;
    convoy::update(&mut c.state, first, &mut c.events);
}

/// OpenSH's emergency turn (`convoy_emergency_turns`, on in OpenSH+): a hit turns the
/// formation together away from the side that was hit and back after the turn's time.
#[test]
fn torpedo_hit_turns_the_convoy_away_and_back() {
    let mut c = convoy(3, 2, 2, 8.0, 19_410_601, 7);
    c.state.fidelity = Fidelity::new(Profile::OpenShPlus);
    c.run(60.0, |_| {});
    hit_starboard(&mut c);
    let v = c.state.convoy.view(c.id).unwrap();
    let Reaction::EmergencyTurn { offset, .. } = v.reaction else {
        panic!("{:?}", v.reaction);
    };
    assert!(offset < 0.0, "hit to starboard: turn to port");
    assert_eq!(
        c.count(|k| matches!(k, SimEventKind::ConvoyEmergencyTurn { .. })),
        1
    );
    c.run(600.0, |_| {});
    let h = c.state.bodies[c.merchants[0].index()].heading.to_degrees();
    assert!(
        (h - 315.0).abs() < 15.0,
        "merchants turned together to about 315°: {h:.0}"
    );
    c.run(1300.0, |_| {});
    assert_eq!(
        c.state.convoy.view(c.id).unwrap().reaction,
        Reaction::Steady
    );
}

/// Faithful: a hit is counted (the convoy is alerted) but the formation holds its course.
#[test]
fn a_faithful_convoy_holds_its_course_after_a_hit() {
    let mut c = convoy(3, 2, 2, 8.0, 19_410_601, 7);
    c.run(60.0, |_| {});
    hit_starboard(&mut c);
    let v = c.state.convoy.view(c.id).unwrap();
    assert_eq!((v.reaction, v.hits), (Reaction::Steady, 1));
    assert!(convoy::is_alerted(&c.state, c.id));
    c.run(600.0, |_| {});
    assert_eq!(
        c.count(|k| matches!(k, SimEventKind::ConvoyEmergencyTurn { .. })),
        0
    );
    let h = c.state.bodies[c.merchants[0].index()].heading;
    let off = opensh_sim::physics::model::angle_diff(h, 0.0).to_degrees();
    assert!(off.abs() < 15.0, "still on her course north: {off:.0}");
}

#[test]
fn a_ship_that_cannot_keep_up_straggles() {
    let mut c = convoy(2, 2, 0, 8.0, 19_410_601, 9);
    let slow = c.state.add_class(cargo(4.0));
    let lame = c.merchants[3];
    c.run(60.0, |_| {});
    c.state.units[lame.index()].class = slow;
    c.run(3600.0, |_| {});
    assert_eq!(
        c.state.convoy.member_state(lame),
        Some(MemberState::Straggling)
    );
    assert_eq!(
        c.count(|k| matches!(k, SimEventKind::ConvoyStraggler { unit, .. } if *unit == lame)),
        1
    );
    assert!(!c.state.convoy.steers(lame));
    assert!(c.state.ai.helmsman(lame).is_some(), "on its own route");
    let v = c.state.convoy.view(c.id).unwrap();
    assert_eq!((v.on_station, v.stragglers), ((3, 0), 1));
}

/// OpenSH's scatter order (`convoy_scatter`): a hostile surface warship in sight scatters
/// the convoy, the merchants fanning out; Faithful holds the formation.
#[test]
fn a_surface_raider_scatters_the_convoy_only_with_the_switch() {
    let mut c = convoy(3, 2, 1, 8.0, 19_400_601, 4);
    let r = c.state.add_class(raider());
    c.state.spawn(
        "raider",
        UnitKind::Ship,
        Side::Axis,
        r,
        false,
        Body {
            position: DVec3::new(0.0, 0.0, -9000.0),
            heading: std::f64::consts::PI,
            ..Body::default()
        },
    );
    c.run(600.0, |_| {});
    assert_eq!(
        c.count(|k| matches!(k, SimEventKind::ConvoyScattered { .. })),
        0,
        "Faithful: no scatter"
    );
    c.state.fidelity.set(Switch::ConvoyScatter, true);
    c.run(60.0, |_| {});
    assert_eq!(
        c.count(|k| matches!(k, SimEventKind::ConvoyScattered { .. })),
        1
    );
    assert_eq!(
        c.state.convoy.view(c.id).unwrap().reaction,
        Reaction::Scattered
    );
    c.run(900.0, |_| {});
    let headings: Vec<f64> = c
        .merchants
        .iter()
        .map(|m| c.state.bodies[m.index()].heading.to_degrees())
        .collect();
    let spread = headings
        .iter()
        .map(|h| opensh_sim::physics::model::angle_diff(h.to_radians(), 0.0).to_degrees())
        .fold((f64::MAX, f64::MIN), |(a, b), h| (a.min(h), b.max(h)));
    assert!(spread.1 - spread.0 > 100.0, "fanned out: {headings:?}");
}

#[test]
fn the_screen_sits_on_station_and_sweeps_out_now_and_then() {
    // Faithful escorts: each screen escort keeps her station and now and then (a seeded
    // clock, 20 minutes on average) runs 640-960 m out and back; no collision, none stuck.
    // Hard escorts weave instead and never sweep.
    let mut c = convoy(2, 2, 2, 8.0, 19_410_601, 9);
    let escorts = c.escorts.clone();
    let mut sweeps = 0;
    let mut reach = (f64::MAX, 0.0f64);
    let mut was = [false; 2];
    let mut settled = [false; 2];
    for _ in 0..(90 * 60) {
        c.run(1.0, |_| {});
        for (k, &e) in escorts.iter().enumerate() {
            let out = c.state.convoy.sweep_point(e);
            if let (Some(to), false) = (out, was[k]) {
                // Its point out from her station as the sweep starts.
                sweeps += 1;
                let station = c.state.convoy.station_position(e).unwrap();
                let d = (to - station).with_y(0.0).length();
                reach = (reach.0.min(d), reach.1.max(d));
            }
            was[k] = out.is_some();
            settled[k] |= out.is_none() && c.station_error(e) < 50.0;
        }
    }
    eprintln!("{sweeps} sweeps, points {reach:?} m out");
    assert!(settled.iter().all(|&s| s), "on station between sweeps");
    assert!((2..=12).contains(&sweeps), "{sweeps} sweeps in 90 minutes");
    // 800 m × 0.8-1.2 from her station (within a tick's run of the formation).
    assert!(reach.0 > 630.0 && reach.1 < 970.0, "{reach:?}");
    assert_eq!(c.count(|k| matches!(k, SimEventKind::Collision { .. })), 0);
    for &e in &escorts {
        assert!(c.station_error(e) < 1200.0, "escort {e:?} near its station");
    }
    let mut hard = convoy(2, 2, 2, 8.0, 19_410_601, 9);
    hard.state.fidelity.escorts = opensh_sim::fidelity::EscortDoctrine::Hard;
    let mut swept = false;
    for _ in 0..(30 * 60) {
        hard.run(1.0, |_| {});
        swept |= hard
            .escorts
            .iter()
            .any(|&e| hard.state.convoy.sweep_point(e).is_some());
    }
    assert!(!swept, "Hard escorts weave");
}

#[test]
fn a_screen_sonar_finds_a_boat_at_periscope_depth_before_any_ping() {
    // Every enemy sonar detects at all times: a screen escort (the formation's leader, at
    // rest, the stock `AI_Sonar` and no hydrophone) gains a boat at periscope depth (keel
    // 12 m) creeping by at 3 kt 600 m off, with no ping heard before.
    let mut state = SimState::new(13);
    let m = state.add_class(cargo(11.0));
    let e = state.add_class(asw::stand_in_escort_class());
    let escort = state.spawn(
        "escort",
        UnitKind::Ship,
        Side::Allies,
        e,
        false,
        Body::default(),
    );
    let merchant = state.spawn(
        "merchant",
        UnitKind::Ship,
        Side::Allies,
        m,
        false,
        Body {
            position: DVec3::new(0.0, 0.0, 1500.0),
            ..Body::default()
        },
    );
    convoy::form(&mut state, &[escort, merchant], escort, 19_410_601).expect("formed");
    state
        .sensors
        .acoustic
        .set_sets(escort, None, Some(AcousticSet::ai_sonar()));
    let boat = add_boat(&mut state, DVec3::new(-1500.0, -7.2, -600.0), 90.0, 3.0);
    let mut events = Vec::new();
    let mut gained = None;
    for _ in 0..(1500 * 20) {
        step(&mut state, &[], &mut events);
        if state.sensors.acoustic.sonar_fix(escort, boat).is_some() {
            gained = Some(state.tick.seconds());
            break;
        }
    }
    let at = state.bodies[boat.index()].position;
    eprintln!("gained at {gained:?} s, the boat at {at:?}");
    assert!(gained.is_some(), "the screen's sonar gains her");
    assert!(
        !events.iter().any(|e| matches!(
            e.kind,
            SimEventKind::PingHeard { .. } | SimEventKind::Pinged { .. }
        )),
        "no ping before the gain"
    );
}

fn add_boat(state: &mut SimState, at: DVec3, heading_deg: f64, speed_kn: f64) -> UnitId {
    let b = state.add_class(boat_class());
    let boat = state.spawn(
        "boat",
        UnitKind::Submarine,
        Side::Axis,
        b,
        true,
        Body {
            position: at,
            heading: heading_deg.to_radians(),
            speed: speed_kn * KNOT,
            ..Body::default()
        },
    );
    let mut ev = Vec::new();
    step(
        state,
        &[
            Order {
                unit: boat,
                command: Command::Depth(-at.y + 4.8),
            },
            Order {
                unit: boat,
                command: Command::Speed(speed_kn * KNOT),
            },
        ],
        &mut ev,
    );
    boat
}

#[test]
#[ignore = "slow: up to 3 simulated hours of a hunt and return"]
fn stress_convoy_escort_hunts_a_contact_then_rejoins_its_station() {
    // 1940: no partner, 15 min search (× crew); the boat goes deep and slips away.
    let mut c = convoy(2, 2, 3, 7.0, 19_400_601, 21);
    let lead = c.escorts[0];
    let lp = c.state.bodies[lead.index()].position;
    // At 7 kn, loud enough for the screen's hydrophones (the enemy hears a boat by her noise,
    // which falls with her speed: twoteam/ai_escorts_spec_two_team.md 2.3 (A); at 3 kn they
    // never hear her).
    let boat = add_boat(
        &mut c.state,
        lp + DVec3::new(300.0, -40.0, -1200.0),
        90.0,
        7.0,
    );
    let mut hunted = None;
    let mut back = None;
    for k in 0..(3 * 3600 / 10) {
        c.run(10.0, |_| {});
        let v = c.state.asw.escort(lead).unwrap();
        if hunted.is_none() && v.mode != EscortMode::Patrol {
            hunted = Some(k * 10);
            // The boat goes deep and silent, crawling away east.
            let o = [
                Order {
                    unit: boat,
                    command: Command::Depth(150.0),
                },
                Order {
                    unit: boat,
                    command: Command::SilentRunning(true),
                },
            ];
            step(&mut c.state, &o, &mut c.events);
        }
        if hunted.is_some() && back.is_none() && v.mode == EscortMode::Patrol {
            back = Some(k * 10);
        }
        if back.is_some() && c.station_error(lead) < 800.0 {
            break;
        }
    }
    let hunted = hunted.expect("the screen found the boat");
    let back = back.expect("the escort gave up");
    eprintln!(
        "escort hunted from {hunted} s, gave up at {back} s, station error {:.0} m, attacks {}",
        c.station_error(lead),
        c.state.asw.escort(lead).unwrap().attacks
    );
    assert!(c.station_error(lead) < 800.0, "back on station");
    assert!(c.count(|k| matches!(k, SimEventKind::EscortGaveUp { .. })) >= 1);
}

/// Tops `id`'s flooding up to about `share` of its reserve buoyancy, spread over the after
/// half of its compartments (a leak its pumps just hold). Water in most of her compartments
/// would put her out of the fight (twoteam/ai_escorts_spec_two_team.md 8.2 (A):
/// `asw::DROP_OUT_FLOTATION`).
fn flood(state: &mut SimState, id: UnitId, share: f64) {
    let n = state.damage.compartments(id).len();
    let wet = n.div_ceil(2).max(1);
    let volume = (share - state.damage.flooding(id)).max(0.0) * state.damage.reserve_buoyancy(id);
    for k in 0..wet {
        state.damage.add_water(id, k, volume / wet as f64);
    }
}

#[test]
#[ignore = "slow: twelve rejoin runs"]
fn stress_convoy_escort_regains_its_station_from_the_rejoin_boundary() {
    // An escort placed just outside and just inside `rejoin_distance` behind (and ahead
    // of) its station, whole or flooded down to about half its flank speed, regains its
    // station while the convoy steams on at 7 kn, within a time bounded by the speed it
    // has over the convoy. Flooded, it used to sit at the boundary for ever: it was
    // ordered weave legs its engines could not make, dropped back out, ran in, and wove
    // again.
    let cfg = convoy::ConvoyConfig::default();
    let rejoin = cfg.rejoin_distance;
    let mut worst = 0.0f64;
    // A ship's throttle is 1 − 2 × her flooded share (twoteam/behaviour_spec_two_team.md
    // 1.13 (A), round 9): 0.2 and 0.25 leave 0.6 and 0.5 of her flank speed.
    for flooding in [0.0, 0.2, 0.25] {
        for (along, label) in [
            (-(rejoin + 50.0), "behind, outside"),
            (-(rejoin - 50.0), "behind, inside"),
            (rejoin + 50.0, "ahead, outside"),
            (rejoin - 50.0, "ahead, inside"),
        ] {
            let mut c = convoy(2, 2, 3, 7.0, 19_410_601, 23);
            let lead = c.escorts[0];
            flood(&mut c.state, lead, flooding);
            let share = c.state.damage.speed_factor(lead);
            let flank = match &c.state.class_of(lead).params {
                ClassParams::Ship(p) => p.max_speed(),
                _ => unreachable!(),
            };
            // Let the orders settle, then move the escort `along` metres ahead of its
            // station (negative: astern) at the convoy's course and speed.
            c.run(30.0, |_| {});
            let s = c.state.convoy.station_position(lead).expect("on station");
            let v = c.state.convoy.view(c.id).unwrap();
            let fwd = DVec3::new(v.course.sin(), 0.0, -v.course.cos());
            let b = &mut c.state.bodies[lead.index()];
            b.position = s + fwd * along;
            b.heading = v.course;
            b.speed = v.speed;
            // Twice the time at the speed it has over (or under) the convoy, with the
            // correction limit, plus ten minutes to turn and settle.
            let closing = if along < 0.0 {
                (share * flank - v.speed).min(2.0 * cfg.max_correction)
            } else {
                v.speed.min(2.0 * cfg.max_correction)
            };
            assert!(closing > 0.2, "{label}: share {share:.2} cannot close");
            let bound = 2.0 * along.abs() / closing + 600.0;
            let mut regained = None;
            let mut t = 0.0;
            while t < bound + 600.0 {
                c.run(10.0, |_| {});
                flood(&mut c.state, lead, flooding);
                t += 10.0;
                if c.station_error(lead) < 300.0 {
                    regained = Some(t);
                    break;
                }
            }
            eprintln!(
                "{label}, speed share {share:.2} -> {:.2}: regained in {regained:?} s (bound {bound:.0} s)",
                c.state.damage.speed_factor(lead)
            );
            let t = regained.unwrap_or(f64::INFINITY);
            assert!(
                t <= bound,
                "{label}, share {share:.2}: station error {:.0} m after {t:.0} s",
                c.station_error(lead)
            );
            worst = worst.max(t / bound);
        }
    }
    eprintln!("worst time / bound {worst:.2}");
}

#[test]
fn a_convoy_escort_calls_a_partner() {
    // twoteam/ai_escorts_spec_two_team.md 3.3, 3.4 (A): an escort that starts an attack
    // brings free escorts of its group: four free escorts, the finder included, so 3
    // attack (any year); the helpers call nobody.
    let mut c = convoy(2, 2, 4, 7.0, 19_400_901, 22);
    let lead = c.escorts[0];
    let lp = c.state.bodies[lead.index()].position;
    // 7 kt, 800 m off: heard by the enemy's rule (a boat creeping at 2 kt is not,
    // twoteam/ai_escorts_spec_two_team.md 2.4, 2.10 (A)).
    let _boat = add_boat(
        &mut c.state,
        lp + DVec3::new(200.0, -50.0, -800.0),
        90.0,
        7.0,
    );
    let mut called = Vec::new();
    for _ in 0..1200 {
        c.run(1.0, |_| {});
        called = c
            .events
            .iter()
            .filter_map(|e| match e.kind {
                SimEventKind::EscortCalled { escort, by } => Some((escort, by)),
                _ => None,
            })
            .collect();
        if !called.is_empty() {
            break;
        }
    }
    eprintln!("{called:?}");
    let &(helper, by) = called.first().expect("a partner was called");
    let p = c.state.asw.escort(helper).unwrap();
    assert_eq!(p.partner, Some(by));
    assert!(
        called.iter().all(|&(_, b)| b == by) && called.len() <= 2,
        "{called:?}"
    );
}

#[test]
fn a_merchants_sighting_brings_the_attack_of_the_nearest_escorts() {
    // A contact a merchant holds firm is planned like an escort's own: the free escorts
    // nearest the contact attack it (two of two or three, three of four or more), not one
    // escort searching it.
    let mut c = convoy(2, 2, 4, 7.0, 19_410_601, 24);
    // The screen 12 km astern, beyond its own sight of the boat.
    for &e in &c.escorts {
        c.state.bodies[e.index()].position.z += 12_000.0;
    }
    let m = c.merchants[3];
    let mp = c.state.bodies[m.index()].position;
    // Creeping at 1 kn: too quiet for the screen's hydrophones.
    let boat = add_boat(&mut c.state, mp + DVec3::new(250.0, 0.0, 0.0), 0.0, 1.0);
    let mut attacking = Vec::new();
    for _ in 0..600 {
        c.run(1.0, |_| {});
        let hunting: Vec<(UnitId, EscortMode)> = c
            .escorts
            .iter()
            .filter_map(|&e| c.state.asw.escort(e).map(|v| (e, v.mode)))
            .filter(|(_, mode)| *mode != EscortMode::Patrol)
            .collect();
        if !hunting.is_empty() {
            attacking = hunting;
            break;
        }
    }
    let called = c.count(|k| matches!(k, SimEventKind::EscortCalled { .. }));
    eprintln!("{attacking:?}, {called} called");
    assert_eq!(called, 0, "no escort found the boat itself");
    assert_eq!(attacking.len(), 3, "{attacking:?}");
    for (e, mode) in attacking {
        assert_eq!(mode, EscortMode::Attack);
        assert_eq!(c.state.asw.escort(e).unwrap().target, Some(boat));
    }
}

#[test]
fn a_merchants_sighting_turns_escorts_searching_a_datum_on_the_boat() {
    // The observer, 2026-12-19: the merchants held the boat's periscope in sight while the
    // escort searched a dud's fix far off. A boat a unit holds beats a remembered datum: the
    // escorts searching one are free for the attack (*ours*).
    let mut c = convoy(2, 2, 4, 7.0, 19_410_601, 24);
    for &e in &c.escorts {
        c.state.bodies[e.index()].position.z += 12_000.0;
        let far = c.state.bodies[e.index()].position + DVec3::new(0.0, 0.0, 8_000.0);
        asw::escort::tell_datum(&mut c.state, e, far).unwrap();
    }
    c.run(5.0, |_| {});
    assert!(
        c.escorts
            .iter()
            .all(|&e| c.state.asw.escort(e).unwrap().mode == EscortMode::Investigate),
        "every escort searches the far datum"
    );
    let m = c.merchants[3];
    let mp = c.state.bodies[m.index()].position;
    let boat = add_boat(&mut c.state, mp + DVec3::new(250.0, 0.0, 0.0), 0.0, 1.0);
    let mut attacking = Vec::new();
    for _ in 0..120 {
        c.run(1.0, |_| {});
        attacking = c
            .escorts
            .iter()
            .copied()
            .filter(|&e| {
                c.state
                    .asw
                    .escort(e)
                    .is_some_and(|v| v.mode == EscortMode::Attack && v.target == Some(boat))
            })
            .collect();
        if !attacking.is_empty() {
            break;
        }
    }
    assert!(
        !attacking.is_empty(),
        "the searching escorts turn on the boat"
    );
}

#[test]
fn escorts_sharing_fixes_sink_a_boat_that_only_runs_ahead() {
    // The observer, 2026-12-19: two destroyers holding a boat that ran straight ahead at
    // flank at 60 m dropped far off her. Escorts that hunt together share their fixes by
    // voice radio; a bearing heard by one is that ship's, and the track it keeps must still
    // bring the charges onto a boat that never turns.
    let mut c = convoy(2, 2, 3, 7.0, 19_420_601, 5);
    c.state.fidelity.escorts = opensh_sim::fidelity::EscortDoctrine::Hard;
    let lead = c.escorts[0];
    let lp = c.state.bodies[lead.index()].position;
    let boat = add_boat(&mut c.state, lp + DVec3::new(1500.0, -60.0, 0.0), 90.0, 7.0);
    let datum = c.state.bodies[boat.index()].position;
    asw::escort::tell_datum(&mut c.state, lead, datum).unwrap();
    let mut sunk = None;
    for s in 0..(30 * 60) {
        c.run(1.0, |_| {});
        if !c.state.units[boat.index()].alive || c.state.damage.integrity(boat) <= 0.0 {
            sunk = Some(s);
            break;
        }
    }
    let called = c.count(|k| matches!(k, SimEventKind::EscortCalled { .. }));
    eprintln!("sunk after {sunk:?} s, {called} called");
    assert!(
        sunk.is_some(),
        "the boat running ahead is sunk within 30 min"
    );
}

fn single_escort(fit: AswFit, boat_at: DVec3, rating: i64) -> (SimState, UnitId, UnitId) {
    let mut state = SimState::new(31);
    let e = state.add_class(asw::stand_in_escort_class());
    let escort = state.spawn(
        "escort",
        UnitKind::Ship,
        Side::Allies,
        e,
        false,
        Body::default(),
    );
    asw::set_fit(&mut state, escort, fit);
    asw::set_crew_rating(&mut state, escort, rating);
    state.asw.date = 19_440_101;
    let boat = add_boat(&mut state, boat_at, 90.0, 0.0);
    (state, escort, boat)
}

#[test]
fn hedgehog_salvo_explodes_only_on_the_hull() {
    let fit = AswFit {
        hydrophone: Some(AcousticSet::ai_hydrophone()),
        sonar: Some(AcousticSet::ai_sonar()),
        launchers: vec![Launcher::stock_hedgehog()],
        radar: None,
        eye: Default::default(),
    };
    let (mut state, escort, _boat) = single_escort(fit, DVec3::new(0.0, -30.0, -900.0), 4);
    state.sensors.acoustic.set_sonar_active(escort, true);
    let mut events = Vec::new();
    for _ in 0..(1200 * 20) {
        step(&mut state, &[], &mut events);
        if events
            .iter()
            .any(|e| matches!(e.kind, SimEventKind::HedgehogFired { .. }))
            && state.asw.charges().is_empty()
        {
            break;
        }
    }
    let fired = events
        .iter()
        .filter(|e| matches!(e.kind, SimEventKind::HedgehogFired { .. }))
        .count();
    let blasts = events
        .iter()
        .filter(|e| matches!(e.kind, SimEventKind::DepthChargeDetonated { .. }))
        .count();
    eprintln!("hedgehog salvos {fired}, bombs exploded {blasts}");
    assert!(fired >= 1);
    assert!(blasts <= 24);
    assert_eq!(
        state.asw.escort(escort).unwrap().hedgehog_salvos as usize,
        fired
    );
}

#[test]
fn star_shells_light_the_datum_at_night() {
    let fit = AswFit {
        hydrophone: Some(AcousticSet::ai_hydrophone()),
        sonar: Some(AcousticSet::ai_sonar()),
        launchers: vec![Launcher::stock_rack()],
        radar: None,
        eye: Default::default(),
    };
    let (mut state, escort, _boat) = single_escort(fit, DVec3::new(0.0, -30.0, -2000.0), 3);
    state.sensors.environment.daylight = 0.05;
    // Give it guns with star shells.
    let mut gun = opensh_sim::guns::data::GunParams::stand_in_ship_gun();
    gun.ammo.push(opensh_sim::guns::data::AmmoSlot {
        kind: opensh_sim::guns::data::AmmoKind::Star,
        shell: None,
        amount: 10,
    });
    state
        .guns
        .set_mounts(escort, vec![std::sync::Arc::new(gun)]);
    // A ship of the escort's side torpedoed 2 km ahead.
    let alarm = DVec3::new(0.0, 0.0, -2000.0);
    let m = state.add_class(cargo(10.0));
    let victim = state.spawn(
        "victim",
        UnitKind::Ship,
        Side::Allies,
        m,
        false,
        Body {
            position: alarm + DVec3::new(300.0, 0.0, 0.0),
            ..Body::default()
        },
    );
    let mut events = Vec::new();
    let hit = SimEvent {
        tick: state.tick,
        kind: SimEventKind::TorpedoHit {
            torpedo: victim,
            target: victim,
            position: alarm,
        },
    };
    events.push(hit);
    asw::update(&mut state, &mut events);
    // 80 s while it hunts: the first shell goes up at once (over the datum it runs to), the
    // next at a random time, on average ten minutes later (`asw::escort::STAR_INTERVAL`;
    // twoteam/ai_escorts_spec_two_team.md 3.5, 3.7 (A); this seed draws 76 s).
    // The shell burns for `asw::FLARE_TIME` (32 s): it lights the datum while it burns.
    let mut lit = 0.0;
    for _ in 0..(80 * 20) {
        step(&mut state, &[], &mut events);
        if lit == 0.0
            && let Some(position) = events.iter().find_map(|e| match e.kind {
                SimEventKind::StarShell { position, .. } => Some(position),
                _ => None,
            })
        {
            lit = state.asw.illumination(position, state.tick);
        }
    }
    let shells: Vec<(f64, UnitId)> = events
        .iter()
        .filter_map(|e| match e.kind {
            SimEventKind::StarShell { escort, .. } => Some((e.tick.seconds(), escort)),
            _ => None,
        })
        .collect();
    eprintln!("star shells {shells:?}");
    assert!(shells[0].0 < 2.0 && shells.len() <= 2, "{shells:?}");
    assert!(lit > 0.5, "{lit}");
}

#[test]
#[ignore]
fn stress_convoy_40_ships() {
    let mut c = convoy(8, 4, 8, 8.0, 19_420_601, 40);
    let t0 = std::time::Instant::now();
    let ticks = 3600 * 20;
    c.run(3600.0, |_| {});
    let per_tick = t0.elapsed().as_secs_f64() / f64::from(ticks) * 1e6;
    let v = c.state.convoy.view(c.id).unwrap();
    eprintln!(
        "40-ship convoy: {per_tick:.0} µs per tick ({:.0}× real time), on station {:?}, collisions {}",
        50_000.0 / per_tick,
        v.on_station,
        c.count(|k| matches!(k, SimEventKind::Collision { .. }))
    );
    assert_eq!(v.on_station, (32, 8));
}

/// A torpedo class of data `type` `type_index` (0: the `T_I` family, the only one whose
/// track lookouts see; 2: `T_II`).
fn torpedo_class(type_index: i32) -> UnitClass {
    UnitClass {
        name: format!("torpedo{type_index}"),
        model: String::new(),
        params: ClassParams::Torpedo(TorpedoParams {
            speeds: vec![(30.0 * KNOT, 12_500.0)],
            type_index,
            guidance: Guidance::Straight,
            ..TorpedoParams::default()
        }),
    }
}

/// Fires a torpedo of data `type` `type_index` at 30 kt from a friendly boat (no hunt,
/// nothing to avoid) 1 km on `target`'s starboard beam, aimed ahead of her by her run while
/// it closes; returns it.
fn torpedo_at(c: &mut Convoy, target: UnitId, type_index: i32) -> UnitId {
    let mut class = boat_class();
    class.name = "DodgeBoat".into();
    c.state.weapons.register_fit(
        "DodgeBoat",
        SubmarineFit {
            unit: "boat".into(),
            class_name: "DodgeBoat".into(),
            fore_tubes: 1,
            aft_tubes: 0,
            kinds: vec![torpedo_class(type_index)],
            tubes: vec![Some(0)],
            fore_reserve: vec![],
            aft_reserve: vec![],
            fore_external: vec![],
            aft_external: vec![],
            fore_reload_seconds: 600.0,
            aft_reload_seconds: 600.0,
            transfer_seconds: 396.0,
            eject_seconds: EJECT_SECONDS,
            salvos: Vec::new(),
            slots: Default::default(),
        },
    );
    let bc = c.state.add_class(class);
    let t = c.state.bodies[target.index()];
    let right = DVec3::new(t.heading.cos(), 0.0, t.heading.sin());
    let at = (t.position + right * 1000.0).with_y(0.0);
    let velocity = t.forward().with_y(0.0) * t.speed;
    let mut aim = t.position;
    for _ in 0..4 {
        let run = EJECT_SECONDS + (aim - at).with_y(0.0).length() / (30.0 * KNOT);
        aim = t.position + velocity * run;
    }
    let course = bearing_of(aim - at);
    let boat = c.state.spawn(
        "boat",
        UnitKind::Submarine,
        Side::Allies,
        bc,
        true,
        Body {
            position: at,
            heading: course,
            ..Body::default()
        },
    );
    c.state.weapons.open_doors_at_once(boat);
    let from = c.events.len();
    let fire = Order {
        unit: boat,
        command: Command::Fire {
            tube: 0,
            course,
            depth: 4.0,
            speed_setting: 0,
        },
    };
    step(&mut c.state, &[fire], &mut c.events);
    c.events[from..]
        .iter()
        .find_map(|e| match e.kind {
            SimEventKind::TorpedoFired { torpedo, .. } => Some(torpedo),
            _ => None,
        })
        .expect("a torpedo was fired")
}

/// Runs `c` up to 150 s after a torpedo was fired at `ship`: `None` if her lookouts never
/// saw it heading for her. Else, from the dodge's first tick until it ends, her rudder is
/// ordered hard over to the dodge's one side (whenever collision avoidance does not have
/// her) and at least her full speed; once it ends her course is ordered again. Returns
/// whether `steered` (the convoy or the escort AI has her) held as the dodge started.
fn dodge_of(c: &mut Convoy, ship: UnitId, steered: fn(&SimState, UnitId) -> bool) -> Option<bool> {
    let full = match &c.state.class_of(ship).params {
        ClassParams::Ship(p) => {
            p.telegraph.fraction(opensh_sim::command::EngineOrder::Full) * p.max_speed()
        }
        _ => 0.0,
    };
    let mut start: Option<(f64, bool)> = None;
    for _ in 0..150 * 20 {
        step(&mut c.state, &[], &mut c.events);
        let now = c.state.ai.dodging(ship);
        match (start, now) {
            (None, Some(side)) => start = Some((side, steered(&c.state, ship))),
            (Some(_), None) => break,
            _ => {}
        }
        if let (Some((side, _)), Some(s)) = (start, now) {
            assert_eq!(s, side, "one side for the whole dodge");
            if !c.state.avoid.active(ship) {
                assert_eq!(
                    c.state.physics.ordered_rudder(ship),
                    Some(side * MAX_RUDDER),
                    "hard over away from the torpedo"
                );
                let speed = c.state.physics.helm(ship).ordered_speed.unwrap_or(0.0);
                assert!(speed >= full - 1e-9, "full speed: {speed} < {full}");
            }
        }
    }
    let (_, steered_then) = start?;
    assert_eq!(
        c.state.ai.dodging(ship),
        None,
        "the torpedo passed or stopped"
    );
    c.run(5.0, |_| {});
    assert_eq!(
        c.state.physics.ordered_rudder(ship),
        None,
        "her course is ordered again"
    );
    Some(steered_then)
}

/// A convoy member whose lookouts see a `T_I` family torpedo heading for her turns hard
/// away at full speed while the convoy steers her, and takes her course again once it has
/// passed or stopped.
#[test]
fn a_convoy_member_dodges_a_torpedo_she_sees() {
    for seed in 1..=20 {
        let mut c = convoy(1, 2, 0, 8.0, 19_410_601, seed);
        c.run(20.0, |_| {});
        let ship = c.merchants[0];
        torpedo_at(&mut c, ship, 0);
        if let Some(held) = dodge_of(&mut c, ship, |s, u| s.convoy.steers(u)) {
            assert!(held, "the convoy steered her as the dodge started");
            return;
        }
    }
    panic!("no seed's lookouts saw the torpedo");
}

/// A hunting escort dodges a `T_I` family torpedo she sees while the escort AI has her: the
/// dodge comes before the hunt's course.
#[test]
fn a_hunting_escort_dodges_a_torpedo_she_sees() {
    for seed in 1..=20 {
        let mut c = convoy(1, 2, 1, 8.0, 19_410_601, seed);
        c.run(10.0, |_| {});
        let escort = c.escorts[0];
        let b = c.state.bodies[escort.index()];
        let datum = b.position + b.forward().with_y(0.0) * 8000.0;
        asw::tell_datum(&mut c.state, escort, datum).unwrap();
        c.run(60.0, |_| {});
        assert!(c.state.asw.controls(escort), "on her way to the datum");
        torpedo_at(&mut c, escort, 0);
        if let Some(held) = dodge_of(&mut c, escort, |s, u| s.asw.controls(u)) {
            assert!(held, "hunting as the dodge started");
            return;
        }
    }
    panic!("no seed's lookouts saw the torpedo");
}

/// A torpedo of a family whose track lookouts cannot see (`T_II`) is never dodged.
#[test]
fn an_unseen_torpedo_family_is_not_dodged() {
    for seed in 1..=3 {
        let mut c = convoy(1, 2, 0, 8.0, 19_410_601, seed);
        c.run(20.0, |_| {});
        let ship = c.merchants[0];
        let t = torpedo_at(&mut c, ship, 2);
        for _ in 0..100 * 20 {
            step(&mut c.state, &[], &mut c.events);
            assert_eq!(c.state.ai.dodging(ship), None, "seed {seed}");
            if !c.state.units[t.index()].alive {
                break;
            }
        }
    }
}

/// A member's first damage takes her out of the formation for good: she sails on alone on
/// her own route; a damaged leader hands the lead to a warship on station; the rest keep
/// their stations.
#[test]
fn a_member_leaves_the_formation_at_her_first_damage() {
    let mut c = convoy(2, 2, 1, 8.0, 19_410_601, 5);
    c.run(30.0, |_| {});
    // A deck-gun round that does real damage (hit points lost): its `Damaged` event.
    let damage = |c: &mut Convoy, unit: UnitId| {
        let first = c.events.len();
        let record = opensh_sim::guns::data::AmmoDamage {
            min_effect: 60.0,
            max_effect: 60.0,
            penetration: 40.0,
            min_radius: 0.0,
            max_radius: 0.0,
        };
        let at = c.state.bodies[unit.index()].position;
        let charge = c.state.damage.scale.charge(60.0);
        opensh_sim::damage::shell_hit_record(
            &mut c.state,
            unit,
            at,
            charge,
            &record,
            &mut c.events,
        );
        assert!(c.state.damage.integrity(unit) < 1.0, "real damage");
        convoy::leave_damaged(&mut c.state, first, &mut c.events);
    };
    // A hit that did nothing (an armour-stopped round's event) leaves no one.
    let whole = c.merchants[1];
    let first = c.events.len();
    c.events.push(SimEvent {
        tick: c.state.tick,
        kind: SimEventKind::Damaged {
            unit: whole,
            integrity: 1.0,
        },
    });
    convoy::leave_damaged(&mut c.state, first, &mut c.events);
    assert_eq!(
        c.state.convoy.member_state(whole),
        Some(MemberState::OnStation)
    );
    let hit = c.merchants[3];
    damage(&mut c, hit);
    assert_eq!(
        c.state.convoy.member_state(hit),
        Some(MemberState::Straggling)
    );
    assert!(!c.state.convoy.steers(hit));
    assert!(c.state.ai.helmsman(hit).is_some(), "on her own route");
    // A later damage finds her gone already.
    damage(&mut c, hit);
    let left = |c: &Convoy, u: UnitId| {
        c.count(|k| matches!(k, SimEventKind::ConvoyStraggler { unit, .. } if *unit == u))
    };
    assert_eq!(left(&c, hit), 1);
    // The leader damaged: the lead passes to the escort on station.
    let leader = c.merchants[0];
    assert_eq!(c.state.convoy.leader(c.id), Some(leader));
    damage(&mut c, leader);
    assert_eq!(c.state.convoy.leader(c.id), Some(c.escorts[0]));
    c.run(300.0, |_| {});
    let v = c.state.convoy.view(c.id).unwrap();
    assert_eq!((v.on_station, v.stragglers), ((2, 1), 2));
    assert_eq!(v.reaction, Reaction::Steady);
    for &m in &c.merchants[1..3] {
        assert!(c.station_error(m) < 500.0, "{m:?} on station");
    }
    for u in [hit, leader] {
        assert!(c.state.bodies[u.index()].speed > 2.0, "{u:?} sails on");
    }
}

/// A member farther than 25 km from the leader leaves the formation; one nearer runs back
/// to her station.
#[test]
fn a_member_farther_than_25_km_from_the_leader_leaves() {
    let mut c = convoy(2, 2, 0, 8.0, 19_410_601, 6);
    c.run(10.0, |_| {});
    let (far, near) = (c.merchants[3], c.merchants[2]);
    c.state.bodies[far.index()].position.x += 26_000.0;
    c.state.bodies[near.index()].position.x += 20_000.0;
    c.run(2.0, |_| {});
    assert_eq!(
        c.state.convoy.member_state(far),
        Some(MemberState::Straggling)
    );
    assert_eq!(
        c.state.convoy.member_state(near),
        Some(MemberState::OnStation)
    );
    const { assert!(convoy::LEAVE_DISTANCE == 25_000.0) };
}

/// The leading escort breaks off to hunt and is sunk while her convoy sails on: the lead
/// passes to the other escort, the formation keeps its route, stations and speed; nothing
/// scatters, stalls or collides.
#[test]
fn the_convoy_sails_on_when_its_leading_escort_is_sunk() {
    let mut c = formation(2, 2, 2, 8.0, 19_410_601, 8, 4);
    let (lead, other) = (c.escorts[0], c.escorts[1]);
    assert_eq!(c.state.convoy.leader(c.id), Some(lead));
    c.run(60.0, |_| {});
    let b = c.state.bodies[lead.index()];
    asw::tell_datum(
        &mut c.state,
        lead,
        b.position + DVec3::new(-4000.0, 0.0, 3000.0),
    )
    .unwrap();
    c.run(120.0, |_| {});
    assert!(c.state.asw.controls(lead), "she broke off to hunt");
    c.state.units[lead.index()].alive = false;
    let start = c.state.convoy.view(c.id).unwrap().position;
    c.run(900.0, |_| {});
    assert_eq!(c.state.convoy.leader(c.id), Some(other));
    assert_eq!(c.state.convoy.member_state(lead), Some(MemberState::Lost));
    let v = c.state.convoy.view(c.id).unwrap();
    assert_eq!(v.reaction, Reaction::Steady);
    assert_eq!((v.on_station.0, v.stragglers), (4, 0));
    let run = (v.position - start).with_y(0.0).length();
    assert!(
        run > 0.8 * 8.0 * KNOT * 900.0,
        "the guide sails on: {run:.0} m"
    );
    for &m in &c.merchants {
        assert!(c.station_error(m) < 600.0, "{m:?} on station");
        assert!(c.state.bodies[m.index()].speed > 3.0, "{m:?} under way");
    }
    assert_eq!(c.count(|k| matches!(k, SimEventKind::Collision { .. })), 0);
    assert_eq!(
        c.count(|k| matches!(k, SimEventKind::ConvoyScattered { .. })),
        0
    );
}
