//! Periscopes: raising and lowering, the boat's own view, and enemy detection of a raised
//! periscope by its exposure (synthetic scenarios;
//! `documentation/simulation/sensors-periscopes-acoustic.md`, "Periscopes").

use crate::common::viic_hull as viic;
use glam::DVec3;
use opensh_sim::physics::{HullDims, ShipParams};
use opensh_sim::sensors::periscope::{FALLBACK_EXT_TIME, MastSpec, Scope, StopReason};
use opensh_sim::state::ClassParams;
use opensh_sim::weapons::KNOT;
use opensh_sim::{
    Body, Command, Order, Side, SimEvent, SimEventKind, SimState, Snapshot, UnitClass, UnitId,
    UnitKind, step,
};

/// A boat at periscope depth at the origin heading east at `knots`, and a stopped ship of
/// `unit_type` (2 an escort, 102 a cargo ship) `range` metres north of it, broadside on.
fn scenario_with(range: f64, knots: f64, unit_type: i32) -> (SimState, UnitId, UnitId) {
    let mut state = SimState::new(11);
    // The enemy eye's band as stock's `AI_Visual` record (8000 m, data); the stand-in has
    // no end (the data's long contact range, 20 km, would stand in).
    state.sensors.visual.ai_range = 8000.0;
    let params = viic();
    let scope_depth = params.depths.periscope;
    let reference = params.depths.reference_depth(scope_depth);
    let sub = state.add_class(UnitClass {
        name: "boat".into(),
        model: String::new(),
        params: ClassParams::Submarine(params),
    });
    let ship = state.add_class(UnitClass {
        name: "ship".into(),
        model: String::new(),
        params: ClassParams::Ship(ShipParams {
            hull: HullDims {
                length: 62.5,
                beam: 10.1,
                draught: 3.5,
            },
            mast: Some(20.0),
            unit_type,
            ..ShipParams::default()
        }),
    });
    let boat = state.spawn(
        "boat",
        UnitKind::Submarine,
        Side::Axis,
        sub,
        true,
        Body {
            position: DVec3::new(0.0, -reference, 0.0),
            heading: std::f64::consts::FRAC_PI_2,
            speed: knots * KNOT,
            ..Body::default()
        },
    );
    let observer = state.spawn(
        "ship",
        UnitKind::Ship,
        Side::Allies,
        ship,
        false,
        Body {
            position: DVec3::new(0.0, 0.0, -range),
            heading: std::f64::consts::FRAC_PI_2,
            ..Body::default()
        },
    );
    // The eyes alone: no hydrophone or sonar (an enemy sonar looks at all times).
    state.sensors.acoustic.set_sets(observer, None, None);
    state.physics.set_crew_orders(false);
    let mut events = Vec::new();
    step(
        &mut state,
        &[
            order(boat, Command::Depth(scope_depth)),
            order(boat, Command::Speed(knots * KNOT)),
        ],
        &mut events,
    );
    (state, boat, observer)
}

/// [`scenario_with`] an escort.
fn scenario(range: f64, knots: f64) -> (SimState, UnitId, UnitId) {
    scenario_with(range, knots, 2)
}

fn order(unit: UnitId, command: Command) -> Order {
    Order { unit, command }
}

fn scope(boat: UnitId, up: bool) -> Order {
    order(
        boat,
        Command::Periscope {
            scope: Scope::Attack,
            extension: if up { 1.0 } else { 0.0 },
        },
    )
}

fn run(state: &mut SimState, seconds: f64, events: &mut Vec<SimEvent>) {
    for _ in 0..(seconds * 20.0).round() as u64 {
        step(state, &[], events);
    }
}

fn gained(events: &[SimEvent], observer: UnitId, target: UnitId) -> Option<f64> {
    events.iter().find_map(|e| match e.kind {
        SimEventKind::ContactGained {
            observer: o,
            target: t,
        } if o == observer && t == target => Some(e.tick.seconds()),
        _ => None,
    })
}

/// When the observer first sights a periscope raised at the start and left up for
/// `seconds`, if at all.
fn sighted(mut state: SimState, boat: UnitId, observer: UnitId, seconds: f64) -> Option<f64> {
    let mut events = Vec::new();
    step(&mut state, &[scope(boat, true)], &mut events);
    run(&mut state, seconds, &mut events);
    gained(&events, observer, boat)
}

/// [`sighted`] with the scenario's seed `seed` (several seeds give the spread of the
/// rule's chance).
fn sighted_seeded(
    mut state: SimState,
    boat: UnitId,
    observer: UnitId,
    seconds: f64,
    seed: u64,
) -> Option<f64> {
    state.seed = seed;
    sighted(state, boat, observer, seconds)
}

/// Eight seeds.
const SEEDS: [u64; 8] = [7919, 15838, 23757, 31676, 39595, 47514, 55433, 63352];

// The enemy's detection rule of twoteam/ai_escorts_spec_two_team.md 2.3-2.5 and the
// periscope's area of 2.14 (A for the rules, A? for the figures; the specification wins
// over the observer's rule of thumb here, the observer's decision of 2026-12-17): only the
// masts above the water count, √(area ÷ `Enemy surface factor`). The synthetic boat has no
// model: its head is 0.3 m wide (`HEAD_WIDTH`), 1 m out, 0.3 m², an area term of 0.027 with
// stock's 400. The observer's rule of thumb (2026-12-12, from play; not data) is printed
// beside it where they differ: by day in a calm sea an alert escort usually spots a scope
// left up a minute or more inside about 1000-1500 m; short looks of 10-20 s at creeping
// speed usually not; above 3-4 kn sooner; night or a heavy sea much shorter ranges;
// merchants much worse than escorts.

#[test]
fn a_periscope_is_hard_to_see_at_1200_m() {
    // At 1200 m the head's strength stays under the sensitivity: never seen (the rule of
    // thumb: 20-90 s). At 300 m it is seen within minutes (16 seeds, 2026-12-18: 7-193 s,
    // median 43 s; 600 m median 111 s, 1000 m 5 of 16 within 20 min).
    for seed in SEEDS {
        let (state, boat, escort) = scenario(1200.0, 2.0);
        assert_eq!(
            sighted_seeded(state, boat, escort, 180.0, seed),
            None,
            "1200 m"
        );
    }
    let mut times = Vec::new();
    for seed in SEEDS {
        let (state, boat, escort) = scenario(300.0, 2.0);
        times.push(sighted_seeded(state, boat, escort, 600.0, seed).expect("300 m"));
    }
    eprintln!(
        "raised periscope at 300 m, 2 kn: sighted after {times:?} s (observed at 1200 m 20-90 s)"
    );
}

#[test]
fn short_looks_count_only_by_their_exposure() {
    // No rule punishes a short look as such (2.14 (A)): at 300 m the 20 s looks are seen
    // for some seeds; at 1200 m, under the sensitivity, never.
    let looks = |range: f64, seed: u64| {
        let (mut state, boat, escort) = scenario(range, 2.0);
        state.seed = seed;
        let mut events = Vec::new();
        // A 20 s look (10 s of it raising) every 90 s, for 6 minutes.
        for _ in 0..4 {
            step(&mut state, &[scope(boat, true)], &mut events);
            run(&mut state, 20.0, &mut events);
            step(&mut state, &[scope(boat, false)], &mut events);
            run(&mut state, 70.0, &mut events);
        }
        // The boat had its looks: the escort was sighted.
        assert!(gained(&events, boat, escort).is_some());
        gained(&events, escort, boat)
    };
    let near: Vec<Option<f64>> = SEEDS.iter().map(|&s| looks(300.0, s)).collect();
    eprintln!("20 s looks at 300 m: seen after {near:?} s");
    assert!(near.iter().any(Option::is_some));
    assert_eq!(looks(1200.0, SEEDS[0]), None);
}

#[test]
fn speed_adds_only_the_target_speed_term() {
    // No feather: only the target speed term (×1.1 at 5 kn, ×1.5 at 15 kn) helps, lost in
    // the chance's spread (8 seeds at 600 m, 2026-12-18: means 136 s at 2 kn, 177 s at 5
    // kn; 16 seeds: medians 111 s and 57 s).
    let mean = |knots: f64| {
        let total: f64 = SEEDS
            .iter()
            .map(|&seed| {
                let (s, b, e) = scenario(600.0, knots);
                sighted_seeded(s, b, e, 900.0, seed).unwrap_or(900.0)
            })
            .sum();
        total / SEEDS.len() as f64
    };
    let (creeping, fast) = (mean(2.0), mean(5.0));
    eprintln!("600 m: 2 kn {creeping:.1} s, 5 kn {fast:.1} s (means of 8 seeds)");
    assert!(fast < 900.0 && creeping < 900.0, "{fast} {creeping}");
    let (s, b, e) = scenario(4000.0, 5.0);
    assert_eq!(sighted(s, b, e, 300.0), None, "4000 m");
}

#[test]
fn night_and_a_heavy_sea_shrink_the_range() {
    let (mut state, boat, escort) = scenario(300.0, 2.0);
    state.sensors.environment.daylight = 0.1;
    assert_eq!(sighted(state, boat, escort, 300.0), None, "night");
    let (mut state, boat, escort) = scenario(300.0, 2.0);
    state.sensors.environment.sea_state = 6.0;
    assert_eq!(sighted(state, boat, escort, 300.0), None, "heavy sea");
    let (state, boat, escort) = scenario(300.0, 2.0);
    assert!(sighted(state, boat, escort, 600.0).is_some(), "day, calm");
}

#[test]
fn merchant_lookouts_see_by_their_own_eye() {
    // The enemy rule has no lookout factor by ship type (2.14 (A)): a merchant sees with
    // its own visual record, here the same stand-in as the escort's (the observer's rule of
    // thumb: much worse than escorts), so it sees the scope as the escort does; past the
    // eye's falloff not.
    let (state, boat, merchant) = scenario_with(600.0, 2.0, 102);
    let m = sighted(state, boat, merchant, 600.0);
    let (state, boat, escort) = scenario(600.0, 2.0);
    let e = sighted(state, boat, escort, 600.0);
    eprintln!("at 600 m: merchant {m:?}, escort {e:?}");
    assert!(m.is_some());
    assert_eq!(m, e);
    let (state, boat, merchant) = scenario_with(3000.0, 2.0, 102);
    assert_eq!(
        sighted(state, boat, merchant, 300.0),
        None,
        "merchant at 3000 m"
    );
}

#[test]
fn a_ship_past_the_watchs_reach_is_in_plain_sight_and_lockable() {
    // A cargo ship 8 km off: beyond the periscope's sighting range, so the watch never
    // reports it, but the raised scope shows it and the lock takes it.
    let (mut state, boat, ship) = scenario_with(8000.0, 0.0, 102);
    let mut events = Vec::new();
    step(&mut state, &[scope(boat, true)], &mut events);
    run(&mut state, 20.0, &mut events);
    assert!(!state.sensors.holds(boat, ship));
    assert!(opensh_sim::tdc::sight::in_plain_sight(&state, boat, ship));
    let view = Snapshot::capture(&state).player.unwrap();
    let seen = view
        .sighted
        .iter()
        .find(|c| c.target == ship)
        .expect("sighted");
    assert!((seen.range - 8000.0).abs() < 50.0, "{}", seen.range);
    // Lowered, the boat sees nothing.
    step(&mut state, &[scope(boat, false)], &mut events);
    run(&mut state, 20.0, &mut events);
    assert!(!opensh_sim::tdc::sight::in_plain_sight(&state, boat, ship));
}

#[test]
fn lowered_or_distant_still_periscope_is_not_seen() {
    let (mut state, boat, escort) = scenario(1200.0, 2.0);
    let mut events = Vec::new();
    run(&mut state, 300.0, &mut events);
    assert_eq!(gained(&events, escort, boat), None, "lowered");
    // A lowered periscope gives the boat no view either.
    assert_eq!(gained(&events, boat, escort), None, "the boat is blind");
    let p = Snapshot::capture(&state).player.expect("player");
    assert!(!p.periscopes[0].sees && p.periscopes[0].extension == 0.0);
    // Raised, stopped, 4 km off: the head alone is not seen (at 2 km it is, by the
    // specification's rule; the observer's rule of thumb: not).
    let (state, boat, escort) = scenario(4000.0, 0.0);
    assert_eq!(sighted(state, boat, escort, 300.0), None, "still at 4 km");
    // Raised barely clear of the water (85 % of the 5 m fallback travel: the head 0.25 m up)
    // at 2500 m (at 2000 m the specification's rule sees even that).
    let (mut state, boat, escort) = scenario(2500.0, 2.0);
    let mut events = Vec::new();
    step(
        &mut state,
        &[order(
            boat,
            Command::Periscope {
                scope: Scope::Attack,
                extension: 0.85,
            },
        )],
        &mut events,
    );
    run(&mut state, 300.0, &mut events);
    let p = Snapshot::capture(&state).player.expect("player");
    eprintln!("head barely clear: {:.2} m", p.periscopes[0].head_height);
    assert!(p.periscopes[0].sees && p.periscopes[0].head_height < 0.5);
    assert_eq!(gained(&events, escort, boat), None, "barely clear");
}

#[test]
fn periscope_moves_at_the_fallback_rate_and_diving_lowers_it() {
    let (mut state, boat, _) = scenario(5000.0, 3.0);
    let mut events = Vec::new();
    step(&mut state, &[scope(boat, true)], &mut events);
    let full = FALLBACK_EXT_TIME;
    run(&mut state, 0.5 * full, &mut events);
    let m = state.sensors.periscopes.mast(boat, Scope::Attack).unwrap();
    assert!((m.extension - 0.5).abs() < 0.02, "{m:?}");
    run(&mut state, 0.6 * full, &mut events);
    let p = Snapshot::capture(&state).player.unwrap();
    assert_eq!(p.periscopes[0].extension, 1.0);
    assert!(p.periscopes[0].sees && p.periscopes[0].head_height > 0.5);
    // Dive to 40 m: the periscope comes down on the way.
    step(
        &mut state,
        &[order(boat, Command::Depth(40.0))],
        &mut events,
    );
    run(&mut state, 120.0, &mut events);
    let m = state.sensors.periscopes.mast(boat, Scope::Attack).unwrap();
    assert!(state.bodies[boat.index()].depth() > 20.0);
    assert_eq!((m.ordered, m.extension), (0.0, 0.0));
}

#[test]
fn periscope_raised_below_periscope_depth_shows_the_water() {
    // Held 4 m below periscope depth, the periscope still goes up (observer's report: it
    // did nothing there); its head is under the water, so the boat sees nothing.
    let (mut state, boat, _) = scenario(5000.0, 2.0);
    let deeper = viic().depths.periscope + 4.0;
    let mut events = Vec::new();
    step(
        &mut state,
        &[order(boat, Command::Depth(deeper))],
        &mut events,
    );
    run(&mut state, 240.0, &mut events);
    assert!(state.bodies[boat.index()].vertical_speed.abs() < 0.1);
    step(&mut state, &[scope(boat, true)], &mut events);
    run(&mut state, 1.1 * FALLBACK_EXT_TIME, &mut events);
    let p = Snapshot::capture(&state).player.unwrap();
    let m = p.periscopes[0];
    assert_eq!(m.extension, 1.0, "{m:?}");
    assert!(m.head_height < -2.0 && !m.sees, "{m:?}");
    let depth = state.bodies[boat.index()].depth();
    assert!((m.head_above_reference - (m.head_height + depth)).abs() < 1e-9);
}

#[test]
fn damaged_periscope_stays_down_and_speed_limit_lowers_it() {
    let (mut state, boat, _) = scenario(5000.0, 3.0);
    state.damage.set_equipment_health(boat, 0, 0.0);
    let mut events = Vec::new();
    step(&mut state, &[scope(boat, true)], &mut events);
    run(&mut state, 10.0, &mut events);
    let p = Snapshot::capture(&state).player.unwrap();
    assert!(!p.periscopes[0].working && p.periscopes[0].extension == 0.0);
    // The refused raise is reported once, so the player knows why.
    assert_eq!(
        stops(&events),
        vec![(Scope::Attack, StopReason::Damaged, true)]
    );
    events.clear();
    // The observation periscope still works.
    step(
        &mut state,
        &[order(
            boat,
            Command::Periscope {
                scope: Scope::Observation,
                extension: 1.0,
            },
        )],
        &mut events,
    );
    run(&mut state, 10.0, &mut events);
    assert!(Snapshot::capture(&state).player.unwrap().periscopes[1].sees);
    // A data set's speed limit (OAE: 7.5 kn) lowers it above that speed, and says so.
    let limit = 2.0 * KNOT;
    state.tuning.periscope_max_speed = Some(limit);
    run(&mut state, 1.1 * FALLBACK_EXT_TIME, &mut events);
    let m = state
        .sensors
        .periscopes
        .mast(boat, Scope::Observation)
        .unwrap();
    assert_eq!(m.extension, 0.0);
    let too_fast = StopReason::TooFast { limit };
    assert_eq!(stops(&events), vec![(Scope::Observation, too_fast, false)]);
    // A raise while too fast is refused, once per order.
    events.clear();
    state.damage.set_equipment_health(boat, 0, 1.0);
    step(&mut state, &[scope(boat, true)], &mut events);
    run(&mut state, 5.0, &mut events);
    assert_eq!(stops(&events), vec![(Scope::Attack, too_fast, true)]);
}

#[test]
fn a_destroyed_mast_is_housed_at_once_and_published_as_destroyed() {
    let (mut state, boat, _) = scenario(5000.0, 2.0);
    let mut events = Vec::new();
    step(&mut state, &[scope(boat, true)], &mut events);
    run(&mut state, 1.1 * FALLBACK_EXT_TIME, &mut events);
    assert!(Snapshot::capture(&state).player.unwrap().periscopes[0].sees);
    // No hit points left: down in the same tick, and the drawn mast is hidden.
    state.damage.set_equipment_health(boat, 0, 0.0);
    step(&mut state, &[], &mut events);
    let snap = Snapshot::capture(&state);
    let p = snap.player.as_ref().unwrap().periscopes[0];
    assert!(p.destroyed && p.extension == 0.0 && !p.sees, "{p:?}");
    let unit = snap.units.iter().find(|u| u.id == boat).unwrap();
    assert_eq!(unit.masts_destroyed, [true, false]);
    assert_eq!(unit.periscopes[0], 0.0);
}

/// The player's cancelled periscope orders: (scope, reason, refused).
fn stops(events: &[SimEvent]) -> Vec<(Scope, StopReason, bool)> {
    events
        .iter()
        .filter_map(|e| match e.kind {
            SimEventKind::PeriscopeStopped {
                scope,
                reason,
                refused,
                ..
            } => Some((scope, reason, refused)),
            _ => None,
        })
        .collect()
}

/// OAE's patch settings (the OAE pack's patch settings file, supplied by the observer
/// 2026-12-12): the view blurs above the blur speed; the night visibility 0.5 (the pack
/// option's night-vision cut) leaves the enemy's eyes alone.
#[test]
fn blur_speed_flags_the_view_and_the_night_cut_spares_enemy_eyes() {
    let (mut state, boat, _) = scenario(5000.0, 3.0);
    let mut events = Vec::new();
    step(&mut state, &[scope(boat, true)], &mut events);
    run(&mut state, 10.0, &mut events);
    let blurred = |s: &SimState| Snapshot::capture(s).player.unwrap().periscopes[0].blurred;
    assert!(!blurred(&state), "stock never blurs");
    state.tuning.periscope_blur_speed = Some(2.0 * KNOT);
    assert!(blurred(&state), "3 kn above a 2 kn blur speed");
    state.tuning.periscope_blur_speed = Some(5.0 * KNOT);
    assert!(!blurred(&state));
    // In half light an escort 400 m off spots a raised scope; the night-vision cut (the pack
    // option with the packs' 0.5) never reaches the enemy's eyes, so it spots it just the
    // same with the cut on. The escort's anti-submarine fit is taken off so it keeps its
    // place: with it, its hydrophone hears the boat and it attacks at once, running over
    // the scope.
    let dusk = |daylight: f64, cut: bool| {
        let (mut state, boat, escort) = scenario(400.0, 2.0);
        opensh_sim::asw::set_fit(&mut state, escort, opensh_sim::asw::AswFit::default());
        state.sensors.environment.daylight = daylight;
        if cut {
            state.tuning.night_visibility = 0.5;
            state
                .fidelity
                .set(opensh_sim::fidelity::Switch::PackNightVisionCut, true);
        }
        sighted(state, boat, escort, 300.0)
    };
    let seen = dusk(0.5, false);
    assert!(seen.is_some(), "spotted at daylight 0.5");
    assert_eq!(dusk(0.5, true), seen, "the enemy's eyes are never cut");
}

#[test]
fn data_masts_set_travel_time_and_head_and_a_mast_can_stop_midway() {
    // The GWX VIIC's figures: attack 5 m in 16.7 s, observation 2.5 m in 8.3 s, both
    // housed heads 5.26 m above the reference point.
    let mut state = SimState::new(3);
    let mut params = viic();
    params.masts = Box::new([
        Some(MastSpec {
            travel: 5.0,
            ext_time: 16.7,
            housed_head: Some(5.26),
            section: None,
        }),
        Some(MastSpec {
            travel: 2.5,
            ext_time: 8.3,
            housed_head: Some(5.26),
            section: None,
        }),
    ]);
    let reference = params.depths.reference_depth(params.depths.periscope);
    let class = state.add_class(UnitClass {
        name: "boat".into(),
        model: String::new(),
        params: ClassParams::Submarine(params),
    });
    let boat = state.spawn(
        "boat",
        UnitKind::Submarine,
        Side::Axis,
        class,
        true,
        Body {
            position: DVec3::new(0.0, -reference, 0.0),
            ..Body::default()
        },
    );
    state.physics.set_crew_orders(false);
    let mut events = Vec::new();
    let raise = |s: Scope, e: f64| {
        order(
            boat,
            Command::Periscope {
                scope: s,
                extension: e,
            },
        )
    };
    step(
        &mut state,
        &[raise(Scope::Attack, 1.0), raise(Scope::Observation, 1.0)],
        &mut events,
    );
    run(&mut state, 8.35, &mut events);
    let p = Snapshot::capture(&state).player.unwrap();
    let (a, o) = (p.periscopes[0], p.periscopes[1]);
    assert_eq!(o.extension, 1.0, "{o:?}");
    assert!((a.extension - 0.5).abs() < 0.02, "{a:?}");
    assert!(
        (o.head_above_reference - (5.26 + 2.5)).abs() < 1e-9,
        "{o:?}"
    );
    assert!((a.head_above_reference - (5.26 + 5.0 * a.extension)).abs() < 1e-9);
    // Stopped half way: it stays there.
    step(
        &mut state,
        &[raise(Scope::Attack, a.extension)],
        &mut events,
    );
    run(&mut state, 10.0, &mut events);
    let m = state.sensors.periscopes.mast(boat, Scope::Attack).unwrap();
    assert!((m.extension - a.extension).abs() < 0.01, "{m:?}");
    // Down again over the same time.
    step(&mut state, &[raise(Scope::Attack, 0.0)], &mut events);
    run(&mut state, 0.5 * 16.7 + 0.1, &mut events);
    let m = state.sensors.periscopes.mast(boat, Scope::Attack).unwrap();
    assert_eq!(m.extension, 0.0, "{m:?}");
}
