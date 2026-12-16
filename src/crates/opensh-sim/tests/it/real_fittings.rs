//! Real-data group `real_fittings` (simulation side): the packs' fitting graphs' triggers
//! become the boat classes' rules (`opensh_sim::fittings::FittingRules`,
//! `documentation/simulation/fittings.md`) and move the fittings as their graphs say: OAE's
//! radio reports raise the aerial; hits, collisions, manning the guns, silent running and
//! flank or full speed send OAE's deck crew below; ahead slow or one third start OAE's deck
//! crew waving and faster orders end it; GWX's graphs react to their own orders and the
//! depth orders only, and raise the flag in port; stock has no graphs (the depth orders'
//! default). `#[ignore]`; roots
//! from `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX`.

use glam::DVec3;
use opensh_sim::command::RadioReport;
use opensh_sim::data::load_unit_class;
use opensh_sim::fittings::{Fitting, FittingCue, FittingRules, FittingTarget};
use opensh_sim::guns::{GunCommand, GunStation};
use opensh_sim::state::ClassParams;
use opensh_sim::{
    Body, Command, EngineOrder, Order, Side, SimEvent, SimEventKind, SimState, UnitId, UnitKind,
    step,
};
use opensh_testkit::par_sets;

/// The VIIC's rules in a set.
fn rules(vfs: &opensh_vfs::Vfs) -> (opensh_sim::UnitClass, FittingRules) {
    let class = load_unit_class(vfs, "SSTypeVIIC").expect("the VIIC");
    let ClassParams::Submarine(p) = &class.params else {
        panic!("the VIIC is a submarine");
    };
    let rules = p.fittings.clone();
    (class, rules)
}

/// A surfaced VIIC of the set, stopped.
fn boat(class: opensh_sim::UnitClass) -> (SimState, UnitId) {
    let mut s = SimState::new(3);
    let c = s.add_class(class);
    let id = s.spawn(
        "u",
        UnitKind::Submarine,
        Side::Axis,
        c,
        true,
        Body {
            position: DVec3::ZERO,
            ..Body::default()
        },
    );
    s.physics.set_crew_orders(false);
    let mut ev = Vec::new();
    for _ in 0..20 {
        step(&mut s, &[], &mut ev);
    }
    (s, id)
}

/// Gives `command` to `unit` and runs the tick.
fn order(s: &mut SimState, unit: UnitId, command: Command) {
    let mut ev = Vec::new();
    step(s, &[Order { unit, command }], &mut ev);
}

#[test]
#[ignore = "real data (OPENSH_DATA, OPENSH_DATA_OAE, OPENSH_DATA_GWX)"]
fn real_fittings_graph_triggers_move_the_fittings() {
    let results = par_sets(|set, vfs| {
        let (class, r) = rules(vfs);
        let has = |target, up, cue| {
            r.rules
                .iter()
                .any(|x| x.target == target && x.up == up && x.cue == cue)
        };
        let crew = FittingTarget::Fitting(Fitting::CrewOnDeck);
        let aerial = FittingTarget::Fitting(Fitting::Aerial);
        // Every set: the depth orders lower the aerial, the flag and the deck crew.
        for f in [Fitting::Aerial, Fitting::Flag, Fitting::CrewOnDeck] {
            assert!(
                has(FittingTarget::Fitting(f), false, FittingCue::DepthOrder),
                "{set} {f:?}: {:?}",
                r.rules
            );
        }
        let oae = set == "oae";
        assert_eq!(has(aerial, true, FittingCue::Report), oae, "{set}");
        // OAE's deck figures: three officers and sixteen men; the others have none.
        let figures = if oae { [3, 16] } else { [0, 0] };
        assert_eq!(r.deck_figures, figures, "{set}");
        for cue in [
            FittingCue::Hit,
            FittingCue::Collision,
            FittingCue::ManGuns,
            FittingCue::SilentRunning,
            FittingCue::Telegraph(EngineOrder::Flank),
            FittingCue::Telegraph(EngineOrder::Full),
        ] {
            assert_eq!(has(crew, false, cue), oae, "{set} {cue:?}");
        }
        assert_eq!(
            has(
                FittingTarget::Wave,
                true,
                FittingCue::Telegraph(EngineOrder::Slow)
            ),
            oae,
            "{set}"
        );
        assert_eq!(
            has(
                FittingTarget::Wave,
                false,
                FittingCue::Telegraph(EngineOrder::Standard)
            ),
            oae,
            "{set}"
        );

        // Played out on a surfaced boat.
        let (mut s, u) = boat(class);
        let get = |s: &SimState| s.fittings.get(u);
        order(&mut s, u, Command::Report(RadioReport::Weather));
        assert_eq!(get(&s).aerial_up, oae, "{set}: a report raises the aerial");
        let muster = |s: &mut SimState| {
            order(
                s,
                u,
                Command::Fitting {
                    fitting: Fitting::CrewOnDeck,
                    up: true,
                },
            );
            assert!(get(s).crew_on_deck, "{set}: the crew come up");
        };
        muster(&mut s);
        order(&mut s, u, Command::Telegraph(EngineOrder::Slow));
        assert_eq!(get(&s).waving.is_some(), oae, "{set}: ahead slow waves");
        order(&mut s, u, Command::Telegraph(EngineOrder::Standard));
        assert!(get(&s).waving.is_none(), "{set}: standard ends the wave");
        assert_eq!(get(&s).wave_ended.is_some(), oae, "{set}");
        assert!(get(&s).crew_on_deck, "{set}: standard keeps the crew up");
        order(&mut s, u, Command::Telegraph(EngineOrder::Flank));
        assert_eq!(get(&s).crew_on_deck, !oae, "{set}: flank sends them below");
        muster(&mut s);
        order(&mut s, u, Command::SilentRunning(true));
        assert_eq!(get(&s).crew_on_deck, !oae, "{set}: silent running");
        muster(&mut s);
        order(
            &mut s,
            u,
            Command::Guns(GunCommand::Man {
                station: GunStation::Deck,
                manned: true,
            }),
        );
        assert_eq!(get(&s).crew_on_deck, !oae, "{set}: guns manned");
        muster(&mut s);
        let hit = [SimEvent {
            tick: s.tick,
            kind: SimEventKind::Damaged {
                unit: u,
                integrity: 0.9,
            },
        }];
        opensh_sim::fittings::react_to_events(&mut s, 0, &hit);
        assert_eq!(get(&s).crew_on_deck, !oae, "{set}: a hit");
        // In port: GWX's flag goes up (both harbour states), the others' stays.
        let gwx = set == "gwx";
        assert_eq!(
            has(
                FittingTarget::Fitting(Fitting::Flag),
                true,
                FittingCue::Harbour
            ),
            gwx,
            "{set}"
        );
        order(
            &mut s,
            u,
            Command::Fitting {
                fitting: Fitting::Flag,
                up: false,
            },
        );
        opensh_sim::fittings::set_harbour(&mut s, u, true);
        assert!(get(&s).in_harbour, "{set}");
        assert_eq!(get(&s).flag_up, gwx, "{set}: the flag in port");
        // Lowered in port it stays down; leaving changes nothing.
        order(
            &mut s,
            u,
            Command::Fitting {
                fitting: Fitting::Flag,
                up: false,
            },
        );
        opensh_sim::fittings::set_harbour(&mut s, u, true);
        assert!(!get(&s).flag_up, "{set}: only the arrival raises it");
        opensh_sim::fittings::set_harbour(&mut s, u, false);
        assert!(!get(&s).in_harbour && !get(&s).flag_up, "{set}");
        // A dive takes everything in.
        muster(&mut s);
        order(&mut s, u, Command::CrashDive);
        assert!(!get(&s).crew_on_deck && !get(&s).aerial_up, "{set}");
        (set, r.rules.len())
    });
    for (set, n) in results {
        println!("{set}: {n} fitting rules");
    }
}
