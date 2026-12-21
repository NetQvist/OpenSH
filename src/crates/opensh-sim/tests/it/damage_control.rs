//! Damage control: a depth-charge near miss opens leaks the damage-control team seals; a
//! breach the crew holds only up to its clearing pace; repair times at the crew bar; the
//! team's assignment and its placement (synthetic classes and crew, no game data).

use glam::DVec3;
use opensh_sim::asw::{self, DepthChargeParams};
use opensh_sim::crew::data::RosterEntry;
use opensh_sim::crew::{
    BoatLayout, Compartment, Crew, CrewCommand, CrewMember, CrewRefusal, CrewRules, CrewType,
    EfficiencyRow, FatigueRates, RankParams,
};
use opensh_sim::damage::repair;
use opensh_sim::damage::{BoatSystem, FloodLevel, SystemStatus};
use opensh_sim::state::ClassParams;
use opensh_sim::{
    Body, Command, EngineOrder, Order, Side, SimEvent, SimEventKind, SimState, Snapshot, UnitClass,
    UnitId, UnitKind, step,
};

/// A Type VIIC-like boat (the shared one) rated to 220 m, with the stock VIIC hull's own
/// crush values (`.zon`: 346 m, `CrashSpeed` 2 over 250 hit points).
fn boat_class() -> UnitClass {
    let mut class = crate::common::boat_class();
    if let ClassParams::Submarine(sub) = &mut class.params {
        sub.depths.max = 220.0;
        sub.hull_crush = Some(opensh_sim::physics::HullCrush {
            depth: 346.0,
            speed: 2.0,
            hit_points: 250.0,
        });
    }
    class
}

/// One rank without fatigue or morale effects; a compartment with all its places filled
/// reads a full bar (its effect at the row's `Interval3`, level High).
fn rules() -> CrewRules {
    let rank = RankParams {
        qual_effect: 1.0,
        fatigue_max: 1.0,
        // No fatigue or morale effect: each keeps the full worth
        // (twoteam/crew_spec_two_team.md 3.1).
        coef_fatigue: 1.0,
        coef_morale: 1.0,
        morale_min: 0.5,
        morale_max: 0.5,
        ..RankParams::default()
    };
    CrewRules {
        ranks: vec![rank],
        efficiency: (1..=40)
            .map(|n| EfficiencyRow {
                crew: n,
                intervals: [0.5 * n as f64, 0.7 * n as f64, n as f64],
            })
            .collect(),
        fatigue: [FatigueRates {
            regular: [Some(0.0), Some(0.0)],
            specific: [Some(0.0), Some(0.0)],
            bad_weather: 0.0,
        }; 12],
        exposure: Default::default(),
    }
}

const SLOTS: [u32; 12] = [4, 2, 3, 4, 4, 4, 30, 10, 2, 3, 4, 4];

/// Every working compartment and the damage-control team full; guns empty.
fn crew() -> Crew {
    let r = rules();
    let mut roster = Vec::new();
    for c in Compartment::ALL {
        let n = match c {
            Compartment::DeckGun | Compartment::Flak | Compartment::SternQuarters => 0,
            Compartment::BowQuarters => 10,
            _ => SLOTS[c.id()],
        };
        for _ in 0..n {
            roster.push(RosterEntry {
                member: CrewMember::new("m", CrewType::Sailor, 0, &r.rank(0)),
                compartment: c.id() as i64,
            });
        }
    }
    let layout = BoatLayout {
        type_index: 1,
        label: "VII".into(),
        capacity: SLOTS,
        labels: Vec::new(),
    };
    Crew::new(r, layout, roster)
}

struct World {
    state: SimState,
    boat: UnitId,
    escort: UnitId,
    events: Vec<SimEvent>,
    /// The team is sent to the command room once its damage is set ([`pump_repair`]).
    send_team: bool,
}

impl World {
    /// The player's boat with its crew at `depth` m (ordered to hold it), a neutral escort
    /// 3 km away (the launcher of the test's depth charges). The extra `auto_repair_team`
    /// is on: the team goes to the damage by itself, as a player would send it (cleared in
    /// the tests of the default placement).
    fn new(depth: f64) -> Self {
        let mut state = SimState::new(7);
        let b = state.add_class(boat_class());
        let e = state.add_class(asw::stand_in_escort_class());
        let boat = state.spawn(
            "boat",
            UnitKind::Submarine,
            Side::Axis,
            b,
            true,
            Body {
                position: DVec3::new(0.0, -depth, 0.0),
                ..Body::default()
            },
        );
        let escort = state.spawn(
            "escort",
            UnitKind::Ship,
            // Neutral: it does not hunt the boat (the tests drop its charges by hand).
            Side::Neutral,
            e,
            false,
            Body {
                position: DVec3::new(-3000.0, 0.0, 0.0),
                ..Body::default()
            },
        );
        state.crew.assign(boat, crew());
        // The stock VIIC's hull record (*data*: armour 25, 250 hit points): the bar a blow
        // must reach, for the hull and, the compartments' own `Armor Level` being -1, for
        // them too (twoteam/behaviour_spec_two_team.md 6.5 (A), round 5).
        state.damage.set_hull_armour(
            boat,
            opensh_sim::damage::equipment::HullArmour {
                level: 25.0,
                factor: 4.0,
                hit_points: 250.0,
            },
        );
        state
            .fidelity
            .set(opensh_sim::fidelity::Switch::AutoRepairTeam, true);
        let mut w = Self {
            state,
            boat,
            escort,
            events: Vec::new(),
            send_team: false,
        };
        if depth > 0.0 {
            w.order(Command::Depth(depth + 4.8));
        }
        w
    }

    fn order(&mut self, command: Command) {
        let o = Order {
            unit: self.boat,
            command,
        };
        step(&mut self.state, &[o], &mut self.events);
    }

    /// A crew order; the refusal, if any.
    fn crew_order(&mut self, command: CrewCommand) -> Option<CrewRefusal> {
        self.order(Command::Crew(command));
        self.state.crew.get(self.boat).unwrap().last_refusal()
    }

    fn run(&mut self, seconds: f64) {
        for _ in 0..(seconds * 20.0).round() as u64 {
            step(&mut self.state, &[], &mut self.events);
        }
    }

    fn view(&self) -> repair::BoatDamageView {
        Snapshot::capture(&self.state)
            .player
            .unwrap()
            .damage
            .unwrap()
    }

    /// A depth charge `range` m to the side of the boat, set to its depth.
    fn near_miss(&mut self, range: f64) {
        self.near_miss_at(DVec3::new(range, 0.0, 0.0));
    }

    /// The stock charge set to the boat's depth, `offset` from its centre.
    fn near_miss_at(&mut self, offset: DVec3) {
        let boat = self.state.bodies[self.boat.index()].position;
        // The stock charge at its mean effect (200 of 170–230), so runs differ only by
        // distance.
        let params = DepthChargeParams {
            depth_precision: 0.0,
            damage: opensh_sim::guns::AmmoDamage {
                min_effect: 200.0,
                max_effect: 200.0,
                ..asw::STOCK_DEPTH_CHARGE_DAMAGE
            },
            ..DepthChargeParams::default()
        };
        let mut ev = Vec::new();
        asw::launch(
            &mut self.state,
            self.escort,
            boat + offset,
            -boat.y,
            &params,
            0,
            &mut ev,
        );
        self.events.extend(ev);
    }

    fn count(&self, f: impl Fn(&SimEventKind) -> bool) -> usize {
        self.events.iter().filter(|e| f(&e.kind)).count()
    }

    fn leaking(&self) -> bool {
        self.state
            .damage
            .compartment_views(self.boat)
            .iter()
            .any(|c| c.leaking)
    }
}

/// Seconds from a near miss at 60 m until the last leak is sealed (`None`: still leaking
/// after three hours), with the events.
fn seal_after_near_miss(team: bool) -> (Option<f64>, World) {
    let mut w = World::new(60.0);
    w.run(5.0);
    if !team {
        assert_eq!(
            w.crew_order(CrewCommand::ToQuarters(Compartment::DamageControl)),
            None
        );
    }
    // Abreast the control room, about 8 m from the hull: close enough to hole the
    // compartments nearest it (a hole floods once it passes the zone's Critic Flotation, the
    // observer, 2026-12-13), short of serious damage (each room takes its whole share of the
    // blow, twoteam/behaviour_spec_two_team.md 6.5 (A), round 9, so 6 m holes three rooms
    // past what this boat at 60 m can carry). Off the stern quarters, which this crew leaves
    // empty, so the local crews have men where the holes are.
    w.near_miss_at(DVec3::new(11.0, 0.0, -8.0));
    let start = w.state.tick.seconds();
    // The charge sinks and explodes.
    let mut hit = false;
    for _ in 0..120 {
        w.run(1.0);
        if w.count(|k| matches!(k, SimEventKind::Leak { .. })) > 0 {
            hit = true;
            break;
        }
    }
    assert!(hit, "no leak from the near miss");
    for _ in 0..3 * 3600 {
        w.run(1.0);
        assert!(w.state.units[w.boat.index()].alive, "boat lost");
        let leaks = w.count(|k| matches!(k, SimEventKind::Leak { .. }));
        let sealed = w.count(|k| matches!(k, SimEventKind::LeakStopped { .. }));
        if sealed >= leaks && !w.leaking() {
            return (Some(w.state.tick.seconds() - start), w);
        }
    }
    (None, w)
}

#[test]
fn a_near_miss_opens_leaks_that_the_team_seals_first() {
    let (team, w) = seal_after_near_miss(true);
    let team = team.expect("leaks sealed by the team");
    let leaks = w.count(|k| matches!(k, SimEventKind::Leak { .. }));
    let sealed = w.count(|k| matches!(k, SimEventKind::LeakStopped { .. }));
    let moved: Vec<_> = w
        .events
        .iter()
        .filter_map(|e| match e.kind {
            SimEventKind::RepairTeamMoved { location, .. } => Some(location),
            _ => None,
        })
        .collect();
    let damaged = w.count(|k| matches!(k, SimEventKind::EquipmentDamaged { .. }));
    eprintln!(
        "near miss: {leaks} leaks sealed in {team:.0} s by the team ({sealed} LeakStopped), \
         team moves {moved:?}, {damaged} equipment status changes, flooding {:.3}",
        w.state.damage.flooding(w.boat)
    );
    assert!(leaks >= 1 && sealed == leaks, "{leaks} {sealed}");
    assert!(moved.first().is_some_and(|m| m.is_some()), "{moved:?}");
    // The local crews alone take longer.
    let (local, _) = seal_after_near_miss(false);
    eprintln!("without the team: {local:?} s");
    assert!(local.is_none_or(|l| l > team * 1.3), "{local:?} vs {team}");
}

/// `n` depth charges `distance` m from the side of the hull of a boat at 60 m, one a
/// second; (alive ten minutes later, integrity after the last, leak events).
fn charges_at(distance: f64, n: usize) -> (bool, f64, usize) {
    // At 30 m: a hull left at about 0.15 by one close charge has an effective crush depth
    // of about 60 m and wears from about 42 m (twoteam/diving_spec_two_team.md 8.2, 8.3
    // (A)), so at the observer's 60 m she would be lost where the observer's boat was not
    // (open).
    let mut w = World::new(30.0);
    w.run(5.0);
    // The stock VIIC's hull record (*data*: armour 25, 250 hit points): its armour is the
    // bar a blow must reach (twoteam/diving_spec_two_team.md 8.2 (A)).
    let hull = opensh_sim::damage::equipment::HullArmour {
        level: 25.0,
        factor: 4.0,
        hit_points: 250.0,
    };
    w.state.damage.set_hull_armour(w.boat, hull);
    let beam = 6.2;
    // Abeam the middle of the fourth compartment: each compartment takes the blow at the
    // nearest point of its own box (twoteam/behaviour_spec_two_team.md 6.5 (A), round 7), so
    // a charge abeam a bulkhead strikes both rooms as hard (the observer: one landing between
    // two compartments can lose her).
    let seg = 67.1 / 8.0;
    let along = -67.1 / 2.0 + 3.5 * seg;
    // All launched before the first goes off (they sink for 20 s), so each meets the boat
    // at the depth it was set to.
    for _ in 0..n {
        w.near_miss_at(DVec3::new(distance + beam / 2.0, 0.0, -along));
        w.run(1.0);
    }
    w.run(30.0);
    // The captain gets way on and surfaces: a badly damaged hull no longer holds the depth
    // it was hit at (`DamageState::crush_depth`). Heavy with the leaks and slow on a half
    // battery, she needs the emergency blow: an ordinary surfacing order blows nothing
    // deeper than about 20 m (twoteam/diving_spec_two_team.md 5.1, 5.2 (A)), and on the
    // planes alone she sinks about 0.4 m/s past her crush depth.
    w.order(Command::Telegraph(EngineOrder::Standard));
    w.order(Command::Depth(0.0));
    w.order(Command::BlowBallast);
    let structure = w
        .state
        .damage
        .compartment_views(w.boat)
        .iter()
        .map(|c| 1.0 - c.damage)
        .fold(1.0, f64::min);
    let integrity = w.state.damage.integrity(w.boat);
    w.run(600.0);
    let leaks = w.count(|k| matches!(k, SimEventKind::Leak { .. }));
    eprintln!(
        "{n} at {distance} m: integrity {integrity:.2} after the last, weakest compartment \
         {structure:.2}, {leaks} leaks; alive 10 min later {}",
        w.state.units[w.boat.index()].alive
    );
    (w.state.units[w.boat.index()].alive, integrity, leaks)
}

/// Depth charges against a boat: one within about 4–5 m takes
/// about 170–230 of a hull's 250 points and two lose the boat; three at 8 m finish it;
/// a dozen at 20 m leave it untouched. At 8 m a charge does 0.60 of its blow
/// (1 / s²), 101–137 of the 250 hit
/// points, every one clearing the stock hull's armour bar of 100,
/// so two break about a quarter of hulls outright and leave the rest at 0–0.19.
#[test]
fn depth_charges_by_distance() {
    // The hull keeps 0.08–0.32. With each compartment taking
    // the blow at the nearest point of its own box the two
    // neighbours 4.2 m along take about 0.7 of it, over the bar, and the three holed rooms
    // lose a boat at 30 m within ten minutes; whether she lives after one charge at
    // 4–5 m is not asserted.
    let (_, one_close, _) = charges_at(4.5, 1);
    assert!((0.05..=0.35).contains(&one_close), "{one_close}");
    let (two_close_alive, ..) = charges_at(4.5, 2);
    assert!(!two_close_alive, "two charges at 4.5 m lose the boat");
    let (_, two_at_8, _) = charges_at(8.0, 2);
    assert!((0.0..0.2).contains(&two_at_8), "{two_at_8}");
    let (three_at_8_alive, ..) = charges_at(8.0, 3);
    assert!(!three_at_8_alive, "three charges at 8 m finish the boat");
    let (alive, far, leaks) = charges_at(20.0, 12);
    assert!(alive && far >= 0.999 && leaks == 0, "{far} {leaks}");
}

#[test]
fn flooding_reports_rise_with_the_water() {
    let mut w = World::new(40.0);
    w.state.damage.add_leak(w.boat, 4, 0.05);
    w.run(120.0);
    let levels: Vec<FloodLevel> = w
        .events
        .iter()
        .filter_map(|e| match e.kind {
            SimEventKind::FloodingChanged {
                compartment: 4,
                level,
                ..
            } => Some(level),
            _ => None,
        })
        .collect();
    eprintln!("flooding levels in the command room: {levels:?}");
    assert_eq!(levels.first(), Some(&FloodLevel::Leaking));
    assert!(levels.windows(2).all(|p| p[1] > p[0]));
    let view = w.view();
    let room = view
        .locations
        .iter()
        .find(|l| l.location == Compartment::CommandRoom)
        .unwrap();
    assert!(room.leaking && room.team, "{room:?}");
}

/// The water level after `seconds` with a scripted breach of `rate` m³/s in the control
/// room at `depth`, and whether the crew reported it out of control.
fn breach_at(depth: f64, rate: f64, seconds: f64) -> (f64, bool, bool) {
    let mut w = World::new(depth);
    w.run(5.0);
    w.state.damage.add_breach(w.boat, 4, rate);
    w.run(seconds);
    let reported = w.count(|k| matches!(k, SimEventKind::FloodingUncontrolled { .. })) > 0;
    (
        w.state.damage.flooding(w.boat),
        reported,
        w.state.units[w.boat.index()].alive,
    )
}

#[test]
fn a_breach_is_held_by_the_crew_up_to_its_clearing_pace() {
    // The crew clears a room at its repair pace (a whole room in 150 s), at any depth: a
    // small breach is held (twoteam/behaviour_spec_two_team.md 6.15 (A)), a huge one is
    // reported out of control and the water wins.
    let (small, small_lost, alive) = breach_at(120.0, 0.03, 600.0);
    assert!(alive);
    let (big, big_lost, _) = breach_at(120.0, 5.0, 600.0);
    eprintln!("after 10 min: small {small:.3} ({small_lost}), huge {big:.3} ({big_lost})");
    assert!(!small_lost && big_lost);
    assert!(big > small);
}

/// The crew clears flood water at the repair pace, whatever the pumps do: a tenth-flooded
/// room in about 15 s, even on a flat battery (twoteam/behaviour_spec_two_team.md 6.15 (A)).
#[test]
fn the_crew_clears_the_water_not_the_pumps() {
    let mut w = World::new(30.0);
    w.run(5.0);
    let reserve = w.state.damage.reserve_buoyancy(w.boat);
    w.state.damage.add_water(w.boat, 4, 0.1 * reserve);
    w.state.physics.set_battery(w.boat, 0.0);
    let room = |w: &World| {
        w.view()
            .locations
            .into_iter()
            .find(|l| l.location == Compartment::CommandRoom)
            .unwrap()
    };
    let before = room(&w);
    let clock = before.recovery_time.expect("the page's clock");
    assert!(
        (clock
            - before.flooding
                * 150.0
                * if w.state.realism.realistic_repair_time {
                    2.0
                } else {
                    1.0
                })
        .abs()
            < 1e-6,
        "{clock} for {}",
        before.flooding
    );
    w.run(clock + 2.0);
    let after = room(&w);
    assert!(after.flooding < 1e-6, "{after:?}");
}

#[test]
fn a_breach_the_crew_holds_is_under_control() {
    // Held: under control while the crew clears the water as fast as it comes in.
    let mut w = World::new(30.0);
    w.run(5.0);
    assert!(!w.state.damage.flooding_unchecked(w.boat));
    w.state.damage.add_breach(w.boat, 4, 0.03);
    w.run(900.0);
    assert!(!w.state.damage.flooding_unchecked(w.boat));
    // Beyond the crew's clearing pace: reported out of control (once, as it starts).
    let (_, lost, _) = breach_at(120.0, 5.0, 60.0);
    assert!(lost);
}

/// Slot of the main pump (command room, three men in [`crew`]).
const PUMP: u16 = 7;

/// A repair set-up: a surfaced boat, realistic repair on or off, an equipment factor;
/// the damage-control team in the quarters unless `team` (then sent to the command
/// room once there is work: an undamaged place is refused); `dead` of the command room's
/// three men killed.
fn repair_world(realistic: bool, factor: f64, team: bool, dead: usize) -> World {
    let mut w = World::new(0.0);
    w.state.realism.realistic_repair_time = realistic;
    w.state.set_tuning(opensh_sim::tuning::Tuning {
        equipment_repair_factor: factor,
        ..Default::default()
    });
    if team {
        w.send_team = true;
    } else {
        assert_eq!(
            w.crew_order(CrewCommand::ToQuarters(Compartment::DamageControl)),
            None
        );
    }
    let crew = w.state.crew.get_mut(w.boat).unwrap();
    for m in crew
        .members_in(Compartment::CommandRoom)
        .into_iter()
        .take(dead)
    {
        crew.kill(m);
    }
    w
}

/// The main pump from `1 − damage` health: (the page's estimate one tick after the hit,
/// the seconds until "repaired" when `run`, else `None`).
fn pump_repair(w: &mut World, damage: f64, run: bool) -> (Option<f64>, Option<f64>) {
    w.state
        .damage
        .set_equipment_health(w.boat, PUMP, 1.0 - damage);
    if w.send_team {
        assert_eq!(
            w.crew_order(CrewCommand::Repair(Some(Compartment::CommandRoom))),
            None
        );
    } else {
        w.run(0.05);
    }
    let estimate = w
        .view()
        .equipment
        .iter()
        .find(|e| e.slot == PUMP)
        .and_then(|e| e.repair_time);
    if !run {
        return (estimate, None);
    }
    let start = w.state.tick.seconds();
    let limit = estimate.map_or(600.0, |e| e * 1.5 + 10.0);
    while w.state.tick.seconds() - start < limit {
        w.run(0.5);
        if w.count(|k| matches!(k, SimEventKind::EquipmentRepaired { slot: PUMP, .. })) > 0 {
            return (estimate, Some(w.state.tick.seconds() - start + 0.05));
        }
    }
    (estimate, None)
}

fn close(a: f64, b: f64, tolerance: f64) -> bool {
    (a - b).abs() <= tolerance * b
}

/// The observer's table (2026-12-12): equipment repaired by a full fresh compartment crew,
/// stock, realistic repair off: ~15 s at 10 %, ~45 s at 30 %, ~1¾ min at 70 %, ~2½ min at
/// 95 %; realistic repair on: twice that. The page's estimate and the run agree (the run
/// within one whole-second work step). The pace is linear (twoteam/
/// damage_control_spec_two_team.md 5.1 (A)): 142.5 s at 95 %.
#[test]
fn equipment_repairs_follow_the_owners_table() {
    for (damage, off) in [(0.1, 15.0), (0.3, 45.0), (0.7, 105.0), (0.95, 142.5)] {
        for (realistic, factor) in [(false, 1.0), (true, 2.0)] {
            let mut w = repair_world(realistic, 1.0, false, 0);
            let (estimate, took) = pump_repair(&mut w, damage, true);
            let (estimate, took) = (estimate.unwrap(), took.unwrap());
            eprintln!(
                "pump at {:.0} % damage, realistic {realistic}: estimate {estimate:.1} s, \
                 repaired after {took:.1} s",
                damage * 100.0
            );
            assert!(close(estimate, off * factor, 0.01), "{estimate}");
            assert!(
                close(took, off * factor, 0.03) || (took - off * factor).abs() <= 1.05,
                "{took}"
            );
        }
    }
}

/// The packs' the patch settings file factor (60) stretches equipment repairs only: the pump at 30 %
/// takes 45 min (1½ h realistic), the command room's structure at 30 % still 45 s.
#[test]
fn the_pack_factor_stretches_equipment_repairs_only() {
    let mut w = repair_world(false, 60.0, false, 0);
    let (estimate, _) = pump_repair(&mut w, 0.3, false);
    assert!(close(estimate.unwrap(), 45.0 * 60.0, 0.01), "{estimate:?}");
    let mut w = repair_world(true, 60.0, false, 0);
    let (estimate, _) = pump_repair(&mut w, 0.3, false);
    assert!(close(estimate.unwrap(), 90.0 * 60.0, 0.01), "{estimate:?}");
    // Structure: the command room (hull index 4) at 30 %, the factor 60 in force.
    let mut w = repair_world(false, 60.0, false, 0);
    w.state.damage.set_compartment_damage(w.boat, 4, 0.3);
    let start = w.state.tick.seconds();
    let mut took = None;
    for _ in 0..200 {
        w.run(0.5);
        if w.count(|k| matches!(k, SimEventKind::CompartmentRepaired { compartment: 4, .. })) > 0 {
            took = Some(w.state.tick.seconds() - start);
            break;
        }
    }
    let took = took.expect("structure repaired");
    eprintln!("command room structure from 30 % with the pack factor: {took:.1} s");
    assert!(close(took, 45.0, 0.03), "{took}");
}

/// The compartment's crew sets the pace in proportion: two of three men ×1.5; one man alone
/// is fewer than the two a place needs (twoteam/damage_control_spec_two_team.md 4.2 (A)):
/// no repair, as none; the team sent there speeds it up on top.
#[test]
fn crew_strength_and_the_team_set_the_pace() {
    let base = pump_repair(&mut repair_world(false, 1.0, false, 0), 0.3, false)
        .0
        .unwrap();
    let two = pump_repair(&mut repair_world(false, 1.0, false, 1), 0.3, false)
        .0
        .unwrap();
    let one = pump_repair(&mut repair_world(false, 1.0, false, 2), 0.3, false).0;
    eprintln!("pump at 30 %: full crew {base:.1} s, two of three {two:.1} s, one {one:?}");
    assert!(close(two, base * 1.5, 0.01) && one.is_none());
    // Unmanned: no estimate and no progress.
    let mut w = repair_world(false, 1.0, false, 3);
    let (estimate, _) = pump_repair(&mut w, 0.3, false);
    assert_eq!(estimate, None);
    w.run(120.0);
    assert!((w.state.damage.equipment_health(w.boat, PUMP) - 0.7).abs() < 1e-9);
    // The team on top: faster than the crew alone, and it repairs in an unmanned room.
    let team = pump_repair(&mut repair_world(false, 1.0, true, 0), 0.3, false)
        .0
        .unwrap();
    let team_alone = pump_repair(&mut repair_world(false, 1.0, true, 3), 0.3, false)
        .0
        .unwrap();
    eprintln!("with the team: {team:.1} s; the team alone: {team_alone:.1} s");
    assert!(team < base * 0.75 && team_alone.is_finite());
    let (_, took) = pump_repair(&mut repair_world(false, 1.0, true, 0), 0.3, true);
    assert!(close(took.unwrap(), team, 0.05), "{took:?} vs {team}");
}

/// Destroyed parts are not repaired at sea (they wait for port), in any set.
#[test]
fn destroyed_parts_wait_for_port() {
    for factor in [1.0, 60.0] {
        let mut w = repair_world(false, factor, true, 0);
        // Slot 24, the deck gun, is `Destructible`: zero health destroys it.
        w.state.damage.set_equipment_health(w.boat, 24, 0.0);
        w.run(600.0);
        let v = w.view();
        let gun = v.equipment.iter().find(|e| e.slot == 24).unwrap();
        assert_eq!(gun.status, SystemStatus::Destroyed);
        assert_eq!((gun.health, gun.repair_time), (0.0, None));
    }
}

/// The page's estimate: the packs round it up to whole hours (even a short job reads one
/// hour); stock shows it as it is.
#[test]
fn pack_estimates_are_whole_hours() {
    assert_eq!(repair::shown_estimate(40.0, Some(3600.0)), 3600.0);
    assert_eq!(repair::shown_estimate(3600.0, Some(3600.0)), 3600.0);
    assert_eq!(repair::shown_estimate(3601.0, Some(3600.0)), 7200.0);
    assert_eq!(repair::shown_estimate(40.0, None), 40.0);
    // On the page: the command room's time to nothing (structure at 60 %: 90 s) in the info
    // text, rounded by the set; its clock ends at the room's `Critic Flotation`, sooner.
    for (step, shown) in [(None, 90.0), (Some(3600.0), 3600.0)] {
        let mut w = repair_world(false, 60.0, false, 0);
        w.state.set_tuning(opensh_sim::tuning::Tuning {
            equipment_repair_factor: 60.0,
            repair_estimate_step: step,
            ..Default::default()
        });
        w.state.damage.set_compartment_damage(w.boat, 4, 0.6);
        w.run(0.05);
        let v = w.view();
        let room = v
            .locations
            .iter()
            .find(|l| l.location == Compartment::CommandRoom)
            .unwrap();
        eprintln!(
            "{step:?}: clock {:?}, shown {:?}",
            room.repair_time, room.estimate
        );
        assert!(close(room.repair_time.unwrap(), 90.0, 0.01));
        assert!(close(room.estimate.unwrap(), shown, 0.01));
        assert!(room.clock.unwrap() < room.repair_time.unwrap());
        assert_eq!(v.estimate_step, step);
    }
}

#[test]
fn the_player_assigns_the_team_and_some_places_wait_for_the_surface() {
    let mut w = World::new(40.0);
    w.run(2.0);
    w.state
        .damage
        .set_system_health(w.boat, BoatSystem::Diesels, 0.4);
    w.state.damage.set_compartment_damage(w.boat, 0, 0.5);
    // Outside the hull while submerged: refused.
    assert_eq!(
        w.crew_order(CrewCommand::Repair(Some(Compartment::DeckGun))),
        Some(CrewRefusal::Submerged)
    );
    assert_eq!(
        w.crew_order(CrewCommand::Repair(Some(Compartment::DieselEngines))),
        None
    );
    w.run(1.0);
    assert_eq!(w.view().team_at, Some(Compartment::DieselEngines));
    assert_eq!(w.view().team_order, Some(Compartment::DieselEngines));
    // Back to automatic (the extra `auto_repair_team`): the stern room's structure is the
    // more urgent.
    assert_eq!(w.crew_order(CrewCommand::Repair(None)), None);
    w.run(1.0);
    assert_eq!(w.view().team_at, Some(Compartment::SternTorpedo));
    // Status of a damaged diesel and of a destroyed deck gun.
    w.state.damage.set_equipment_health(w.boat, 24, 0.0);
    let v = w.view();
    let gun = v.equipment.iter().find(|e| e.slot == 24).unwrap();
    assert_eq!(gun.status, SystemStatus::Destroyed);
    assert_eq!(gun.repair_time, None);
    let diesel = v.equipment.iter().find(|e| e.slot == 9).unwrap();
    assert_eq!(diesel.status, SystemStatus::Damaged);
    assert_eq!(diesel.name_string, 451 + 9);
}

/// The damage-control team's and the crew's refusals with the data's lines: nothing to
/// repair (41, also where only destroyed items are), a flooded compartment or quarters
/// (381 / 380), a destroyed one (416), dead or wounded men to the team (409 / 410), and
/// no live man in the team (504).
#[test]
fn repair_refusals_follow_the_data_lines() {
    let mut w = World::new(40.0);
    w.run(2.0);
    let repair = |w: &mut World, c| w.crew_order(CrewCommand::Repair(Some(c)));
    // Nothing damaged there.
    assert_eq!(
        repair(&mut w, Compartment::DieselEngines),
        Some(CrewRefusal::NoDamageToRepair)
    );
    // Only a destroyed item (the stern tubes, `Destructible`): it waits for port.
    w.state.damage.set_equipment_health(w.boat, 18, 0.0);
    assert_eq!(
        repair(&mut w, Compartment::SternTorpedo),
        Some(CrewRefusal::NoDamageToRepair)
    );
    // A flooded bow quarters: neither the team nor men go in.
    w.state.damage.add_breach(w.boat, 6, 2.0);
    for _ in 0..600 {
        w.run(1.0);
        if w.view().locations.iter().any(|l| {
            l.location == Compartment::BowQuarters && l.flooding >= repair::INACCESSIBLE_FLOODING
        }) {
            break;
        }
    }
    assert_eq!(
        repair(&mut w, Compartment::BowQuarters),
        Some(CrewRefusal::QuartersFlooded)
    );
    assert_eq!(
        w.crew_order(CrewCommand::MoveCompartment {
            from: Compartment::BowTorpedo,
            to: Compartment::BowQuarters
        }),
        Some(CrewRefusal::QuartersFlooded)
    );
    // A destroyed compartment.
    w.state.damage.destroy_compartment(w.boat, 2);
    assert_eq!(
        repair(&mut w, Compartment::DieselEngines),
        Some(CrewRefusal::CompartmentDestroyed)
    );
    assert_eq!(
        w.crew_order(CrewCommand::Man(Compartment::DieselEngines)),
        Some(CrewRefusal::CompartmentDestroyed)
    );
    // Dead and wounded men to the team.
    let crew = w.state.crew.get_mut(w.boat).unwrap();
    let torpedo = crew.members_in(Compartment::BowTorpedo);
    let (dead, wounded) = (torpedo[0], torpedo[1]);
    crew.kill(dead);
    crew.members[usize::from(wounded)].health = opensh_sim::crew::Health::Wounded;
    for (m, want) in [
        (dead, CrewRefusal::DeadToRepairTeam),
        (wounded, CrewRefusal::WoundedToRepairTeam),
    ] {
        assert_eq!(
            w.crew_order(CrewCommand::MoveMember {
                member: m,
                to: Compartment::DamageControl
            }),
            Some(want)
        );
    }
    // No live man in the team: refused where there is work.
    let crew = w.state.crew.get_mut(w.boat).unwrap();
    for m in crew.members_in(Compartment::DamageControl) {
        crew.kill(m);
    }
    w.state
        .damage
        .set_system_health(w.boat, BoatSystem::Hydrophone, 0.5);
    assert_eq!(
        repair(&mut w, Compartment::RadioRoom),
        Some(CrewRefusal::NoRepairTeam)
    );
}

/// One stock charge 5.5 m abeam the middle of the diesel room of a boat at 30 m (the mean
/// charge, 200: 0.85 of the room there; at 4.5 m it would make the room whole, as about half
/// the stock charges at 4–5 m do, twoteam/behaviour_spec_two_team.md 6.5 (A), round 9),
/// answered at once with a blow, flank speed and the planes up (one room badly holed at
/// 4–5 m):
/// the diesel room is badly holed and part-floods before the team stops it, the far ends stay
/// dry, and she rises steadily and surfaces heavy (about 7 minutes). The neighbours, whose
/// boxes' nearest points lie about 7 m from the charge, take about 0.7 of its blow, over the
/// bar, and leak too (three rooms leak, the neighbours slowly).
#[test]
fn one_close_charge_answered_at_once_surfaces_heavy() {
    const DIESELS: usize = 2;
    // At 30 m, above the shrunken crush depth's wear (see `charges_at`).
    let mut w = World::new(30.0);
    w.run(5.0);
    let seg = 67.1 / 8.0;
    let along = -67.1 / 2.0 + (DIESELS as f64 + 0.5) * seg;
    // The boat heads north (forward is −z); the charge 5.5 m off her side (beam 6.2 m).
    w.near_miss_at(DVec3::new(5.5 + 3.1, 0.0, -along));
    let leaked = |w: &World| w.count(|k| matches!(k, SimEventKind::Leak { .. })) > 0;
    for _ in 0..30 * 20 {
        if leaked(&w) {
            break;
        }
        w.run(0.05);
    }
    assert!(leaked(&w), "the charge holed nothing");
    let boat = w.boat;
    w.order(Command::Telegraph(EngineOrder::Flank));
    w.order(Command::BlowBallast);
    let start = w.state.bodies[boat.index()].depth();
    let mut deepest = start;
    let mut surfaced = None;
    // The water's peaks: the room's men clear it while the hole still leaks, so it never
    // stands high (twoteam/damage_control_spec_two_team.md 5.5).
    let (mut peak_main, mut peak_heavy) = (0.0f64, 0.0f64);
    for s in 1..=900 {
        w.run(1.0);
        let depth = w.state.bodies[boat.index()].depth();
        deepest = deepest.max(depth);
        peak_main = peak_main.max(w.state.damage.compartment_views(boat)[DIESELS].flooding);
        peak_heavy = peak_heavy.max(w.state.damage.flooding(boat));
        if depth < 1.5 {
            surfaced = Some(s);
            break;
        }
    }
    let rooms = w.state.damage.compartment_views(boat);
    let leaks: Vec<usize> = w
        .events
        .iter()
        .filter_map(|e| match e.kind {
            SimEventKind::Leak { compartment, .. } => Some(usize::from(compartment)),
            _ => None,
        })
        .collect();
    let fills: Vec<String> = rooms.iter().map(|r| format!("{:.2}", r.flooding)).collect();
    let heavy = w.state.damage.flooding(boat);
    eprintln!(
        "surfaced after {surfaced:?} s (from {start:.1} m, deepest {deepest:.1} m), flooding \
         {heavy:.2} of the reserve, compartments {fills:?}, leaks {leaks:?}"
    );
    assert!(w.state.units[boat.index()].alive);
    assert!(surfaced.is_some(), "she did not surface");
    assert!(
        deepest < start + 5.0,
        "she sank to {deepest:.1} m before rising"
    );
    // One compartment took water: the diesel room (a little: its men clear it at once).
    let main = peak_main;
    assert!((0.0005..0.9).contains(&main), "{main}");
    // Leaks only in the neighbours too (their boxes' nearest points lie about 6 m from the
    // charge: a blow of about 0.7 of
    // the charge, over the bar; they leak slowly); the rest dry.
    let others: Vec<usize> = leaks.iter().copied().filter(|&c| c != DIESELS).collect();
    assert!(others.len() <= 2, "{leaks:?}");
    assert!(
        others.iter().all(|&c| c.abs_diff(DIESELS) == 1),
        "{leaks:?}"
    );
    for (c, r) in rooms.iter().enumerate() {
        if c.abs_diff(DIESELS) > 1 {
            assert!(
                r.flooding < 0.5 * main,
                "{c}: {:.2} vs {main:.2}",
                r.flooding
            );
        }
    }
    // Some water came aboard, well short of the loss.
    assert!(
        (0.0003..0.8).contains(&peak_heavy),
        "{peak_heavy} (end {heavy})"
    );
}

/// One charge 8 m off the hull of the player's boat at 60 m, with "Realistic
/// vulnerability" on or off: (hull damage share, worst compartment damage share, each
/// item's damage share).
fn shock_with(vulnerable: bool, player: bool) -> (f64, f64, Vec<f64>) {
    shock_in(vulnerable, player, true)
}

/// [`shock_with`] with the OpenSH extra `realistic_damage_factors` on or off.
fn shock_in(vulnerable: bool, player: bool, extra: bool) -> (f64, f64, Vec<f64>) {
    let mut w = World::new(60.0);
    w.state.realism.realistic_vulnerability = vulnerable;
    w.state
        .fidelity
        .set(opensh_sim::fidelity::Switch::RealisticDamageFactors, extra);
    w.state.units[w.boat.index()].player = player;
    w.state.refresh_player();
    w.run(5.0);
    w.near_miss(8.0 + 3.1);
    // Read at the blast, before the crews start on it.
    for _ in 0..60 * 20 {
        w.run(0.05);
        if w.count(|k| matches!(k, SimEventKind::Damaged { .. })) > 0 {
            break;
        }
    }
    let hull = 1.0 - repair::view(&w.state, w.boat).expect("view").hull;
    let rooms = w.state.damage.compartment_views(w.boat);
    let room = rooms.iter().map(|c| c.damage).fold(0.0, f64::max);
    let items = w
        .state
        .damage
        .equipment(w.boat)
        .iter()
        .map(|e| 1.0 - w.state.damage.equipment_health(w.boat, e.slot))
        .collect();
    (hull, room, items)
}

/// "Realistic vulnerability" (string 2344, "Damage taken by the submarine will be more
/// severe") with the OpenSH extra `realistic_damage_factors` on multiplies what a hit does to
/// the player's boat by `damage::REALISTIC_VULNERABILITY`: the hull, the compartments and
/// their equipment; a boat that is not the player's takes the same either way. Without the
/// extra (Faithful) the switch changes nothing.
#[test]
fn realistic_vulnerability_makes_the_players_damage_more_severe() {
    let k = opensh_sim::damage::REALISTIC_VULNERABILITY;
    let off = shock_with(false, true);
    let on = shock_with(true, true);
    eprintln!("8 m charge: off {off:?}, on {on:?}");
    assert!(off.0 > 0.0 && off.1 > 0.0, "{off:?}");
    assert!((on.0 - k * off.0).abs() < 1e-6, "hull {on:?} {off:?}");
    assert!(
        (on.1 - (k * off.1).min(1.0)).abs() < 1e-6,
        "compartment {on:?} {off:?}"
    );
    // Every item takes at least as much, the lightly hurt ones k times as much (worse
    // damage may wreck an item outright).
    let mut scaled = 0;
    for (a, b) in off.2.iter().zip(&on.2) {
        assert!(*b >= *a - 1e-9, "equipment {a} {b}");
        // (The men's repairs start in the tick of the blast: a hair off.)
        if *a > 0.0 && (b - k * a).abs() < 1e-3 {
            scaled += 1;
        }
    }
    assert!(scaled >= 1, "{off:?} {on:?}");
    // Another boat (not the player's) is not touched by the switch.
    assert_eq!(shock_with(true, false), shock_with(false, false));
    // In Faithful the switch only counts toward the realism percentage.
    assert_eq!(shock_in(true, true, false), shock_in(false, true, false));
    assert_eq!(shock_in(false, true, false), off);
}

/// The tower's, the deck casing's and the flak's own structure (`Zones.cfg` `TowerWatch`,
/// `DeckGun`, `Flak`): shown on the page, repaired only by men posted there (the observed
/// "Forward Deck" stayed damaged with nobody on the casing), reported by location index
/// (8 tower, 9 casing, 10 flak), not worked on submerged.
#[test]
fn the_tower_casing_and_flak_are_repaired_by_the_men_posted_there() {
    let mut w = repair_world(false, 1.0, false, 0);
    w.run(1.0);
    let boat = w.boat;
    for at in [Compartment::Bridge, Compartment::DeckGun, Compartment::Flak] {
        w.state.damage.set_location_damage(boat, at, 0.4);
        assert!((w.state.damage.location_damage(boat, at) - 0.4).abs() < 1e-12);
    }
    let v = w.view();
    for at in [Compartment::Bridge, Compartment::DeckGun, Compartment::Flak] {
        let l = v.locations.iter().find(|l| l.location == at).unwrap();
        assert!((l.structure - 0.4).abs() < 1e-12, "{at:?}");
        assert!(l.damage >= 0.4);
        assert_eq!(l.repair_time.is_some(), at == Compartment::Bridge, "{at:?}");
    }
    // The bridge watch repairs the tower in the basic time (0.4: 60 s); the empty casing
    // and flak wait.
    let repaired = |w: &World, index: u8| {
        w.count(|k| matches!(k, SimEventKind::CompartmentRepaired { compartment, .. } if *compartment == index))
    };
    w.run(65.0);
    assert_eq!(repaired(&w, 8), 1);
    assert_eq!((repaired(&w, 9), repaired(&w, 10)), (0, 0));
    assert!((w.state.damage.location_damage(boat, Compartment::DeckGun) - 0.4).abs() < 1e-12);
    // The deck-gun crew, once at the gun, repairs the casing.
    assert_eq!(w.crew_order(CrewCommand::Man(Compartment::DeckGun)), None);
    w.run(120.0);
    assert_eq!(repaired(&w, 9), 1);
    assert_eq!(repaired(&w, 10), 0);
    // Submerged nobody works outside.
    let mut d = World::new(40.0);
    d.run(2.0);
    d.state
        .damage
        .set_location_damage(d.boat, Compartment::Bridge, 0.2);
    d.run(60.0);
    assert!((d.state.damage.location_damage(d.boat, Compartment::Bridge) - 0.2).abs() < 1e-12);
}

/// Without an order the team stays where it is sent and nowhere else: by default nothing
/// places it; an order sends it, `Repair(None)` leaves it idle again.
#[test]
fn no_automatic_team_placement_by_default() {
    let mut w = World::new(40.0);
    w.state
        .fidelity
        .clear(opensh_sim::fidelity::Switch::AutoRepairTeam);
    w.run(2.0);
    w.state
        .damage
        .set_system_health(w.boat, BoatSystem::Diesels, 0.4);
    w.state.damage.set_compartment_damage(w.boat, 0, 0.5);
    w.run(2.0);
    assert_eq!(w.view().team_at, None);
    assert_eq!(
        w.count(|k| matches!(k, SimEventKind::RepairTeamMoved { .. })),
        0
    );
    assert_eq!(
        w.crew_order(CrewCommand::Repair(Some(Compartment::DieselEngines))),
        None
    );
    w.run(1.0);
    assert_eq!(w.view().team_at, Some(Compartment::DieselEngines));
    assert_eq!(w.crew_order(CrewCommand::Repair(None)), None);
    w.run(1.0);
    assert_eq!(w.view().team_at, None);
}

/// The pace is 0.4 of the crew bar per minute, 0.2 with realistic repair: the bar is the
/// crew page's, the men's worth (here halved by fatigue, `CoefFatigue` 0.5 at fatigue 1)
/// over the row's `Interval3`, capped at 1. The main pump at 30 %: 45 s at a full bar,
/// 90 s at half (realistic repair on: 90 s and 180 s).
#[test]
fn repairs_follow_the_crew_bar_with_realistic_repair_on_and_off() {
    for (realistic, slow) in [(false, 1.0), (true, 2.0)] {
        for (fatigue, bar) in [(0.0, 1.0), (1.0, 0.5)] {
            let mut w = repair_world(realistic, 1.0, false, 0);
            let crew = w.state.crew.get_mut(w.boat).unwrap();
            crew.rules.ranks[0].coef_fatigue = 0.5;
            for m in crew.members_in(Compartment::CommandRoom) {
                crew.members[usize::from(m)].fatigue = fatigue;
            }
            let (estimate, took) = pump_repair(&mut w, 0.3, true);
            let read = w.view();
            let shown = Snapshot::capture(&w.state)
                .player
                .unwrap()
                .crew
                .unwrap()
                .compartments
                .into_iter()
                .find(|c| c.compartment == Compartment::CommandRoom)
                .unwrap()
                .bar;
            let (estimate, took) = (estimate.unwrap(), took.unwrap());
            eprintln!(
                "realistic {realistic}, bar {bar}: estimate {estimate:.1} s, took {took:.1} s, \
                 crew page bar {shown:.2}, team {:?}",
                read.team_at
            );
            let want = 45.0 * slow / bar;
            assert!(close(estimate, want, 0.01), "{estimate} vs {want}");
            assert!(
                (took - want).abs() <= 0.03 * want + 1.05,
                "{took} vs {want}"
            );
            assert!((shown - bar).abs() < 1e-9, "{shown}");
        }
    }
}

/// A station's men gain no fatigue while its damage share plus its `RegularFactor` is above
/// one half; the other stations tire as usual (silent running holds the repairs).
#[test]
fn the_men_of_a_badly_damaged_room_gain_no_fatigue() {
    let mut w = World::new(40.0);
    w.run(2.0);
    w.order(Command::SilentRunning(true));
    {
        let crew = w.state.crew.get_mut(w.boat).unwrap();
        for c in [Compartment::BowTorpedo, Compartment::CommandRoom] {
            crew.rules.fatigue[c.id()] = FatigueRates {
                regular: [Some(0.01), Some(0.01)],
                specific: [Some(0.03), Some(0.03)],
                bad_weather: 0.02,
            };
        }
    }
    // The bow torpedo room (hull index 7) at 0.6.
    w.state.damage.set_compartment_damage(w.boat, 7, 0.6);
    w.run(600.0);
    let crew = w.state.crew.get(w.boat).unwrap();
    let fatigue = |c: Compartment| crew.members[usize::from(crew.members_in(c)[0])].fatigue;
    eprintln!(
        "after 10 min dived: bow room {:.4}, command room {:.4}",
        fatigue(Compartment::BowTorpedo),
        fatigue(Compartment::CommandRoom)
    );
    assert_eq!(fatigue(Compartment::BowTorpedo), 0.0);
    // Submerged the bad-weather term applies: 0.03 + 0.02 per 10 minutes.
    assert!((fatigue(Compartment::CommandRoom) - 0.05).abs() < 1e-3);
}
