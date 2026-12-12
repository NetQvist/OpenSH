//! Damage control: a depth-charge near miss opens leaks the damage-control team seals; a
//! breach the pumps hold only above a depth; repair times; the team's assignment (synthetic
//! classes and crew, no original data).

use glam::DVec3;
use opensh_sim::asw::{self, DepthChargeParams};
use opensh_sim::crew::data::RosterEntry;
use opensh_sim::crew::{
    BoatLayout, Compartment, Crew, CrewCommand, CrewMember, CrewRefusal, CrewRules, CrewType,
    EfficiencyRow, FatigueRates, RankParams,
};
use opensh_sim::damage::repair::{self, REPAIR_UNIT};
use opensh_sim::damage::{BoatSystem, FloodLevel, SystemStatus};
use opensh_sim::physics::{HullDims, KNOT, Propulsion, ShipParams, SubmarineParams};
use opensh_sim::state::ClassParams;
use opensh_sim::{
    Body, Command, Order, Side, SimEvent, SimEventKind, SimState, Snapshot, UnitClass, UnitId,
    UnitKind, step,
};

/// A Type VIIC-like boat.
fn boat_class() -> UnitClass {
    let mut sub = SubmarineParams {
        ship: ShipParams {
            hull: HullDims {
                length: 67.1,
                beam: 6.2,
                draught: 4.8,
            },
            mass: 761.0e3,
            propulsion: Propulsion {
                max_speed: 17.0 * KNOT,
                ..Propulsion::default()
            },
            ..ShipParams::default()
        },
        electric: Propulsion {
            max_speed: 7.6 * KNOT,
            ..Propulsion::default()
        },
        submerged_mass: 865.0e3,
        ..SubmarineParams::default()
    };
    sub.depths.max = 220.0;
    UnitClass {
        name: "boat".into(),
        model: String::new(),
        params: ClassParams::Submarine(sub),
    }
}

/// One rank without fatigue or morale effects; a compartment with all its slots filled is
/// Normal (factor 1).
fn rules() -> CrewRules {
    let rank = RankParams {
        qual_effect: 1.0,
        fatigue_max: 1.0,
        coef_fatigue: 0.0,
        coef_morale: 0.0,
        morale_min: 0.5,
        morale_max: 0.5,
        ..RankParams::default()
    };
    CrewRules {
        ranks: vec![rank],
        efficiency: (1..=40)
            .map(|n| EfficiencyRow {
                crew: n,
                intervals: [0.5 * n as f64, 0.7 * n as f64, 1.3 * n as f64],
            })
            .collect(),
        fatigue: [FatigueRates {
            regular: [Some(0.0), Some(0.0)],
            specific: [Some(0.0), Some(0.0)],
            bad_weather: 0.0,
        }; 12],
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
    };
    Crew::new(r, layout, roster)
}

struct World {
    state: SimState,
    boat: UnitId,
    escort: UnitId,
    events: Vec<SimEvent>,
}

impl World {
    /// The player's boat with its crew at `depth` m (ordered to hold it), a neutral escort
    /// 3 km away (the launcher of the test's depth charges).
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
        let mut w = Self {
            state,
            boat,
            escort,
            events: Vec::new(),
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
        let boat = self.state.bodies[self.boat.index()].position;
        let params = DepthChargeParams {
            depth_precision: 0.0,
            ..DepthChargeParams::default()
        };
        let mut ev = Vec::new();
        asw::launch(
            &mut self.state,
            self.escort,
            boat + DVec3::new(range, 0.0, 0.0),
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
    w.near_miss(22.0);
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

/// The water level after `seconds` with a breach of `rate` m³/s (at 50 m) in the control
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
fn a_breach_is_held_shallow_but_not_below_a_depth() {
    // The pumps lose output with depth while the inflow grows: a breach of 0.03 m³/s (at
    // 50 m) against 0.05 m³/s of pumps is held down to about 65 m.
    let rate = 0.03;
    let limit = (1..400)
        .map(f64::from)
        .find(|&d| rate * repair::pressure_factor(d) > repair::pump_capacity(d, 1.0))
        .unwrap();
    eprintln!("breach of {rate} m³/s: the pumps hold it down to {limit} m");
    assert!((55.0..80.0).contains(&limit), "{limit}");
    let (shallow, shallow_lost, alive) = breach_at(30.0, rate, 900.0);
    assert!(alive);
    let (deep, deep_lost, _) = breach_at(120.0, rate, 900.0);
    eprintln!(
        "after 15 min: at 30 m flooding {shallow:.3} (uncontrolled {shallow_lost}), \
         at 120 m {deep:.3} (uncontrolled {deep_lost})"
    );
    assert!(!shallow_lost && deep_lost);
    assert!(deep > shallow);
}

/// Seconds the team takes to bring the diesels from `health` back to functional.
fn diesel_repair(health: f64, realistic: bool) -> f64 {
    let mut w = World::new(0.0);
    w.state.realism.realistic_repair_time = realistic;
    w.state
        .damage
        .set_system_health(w.boat, BoatSystem::Diesels, health);
    // The team takes its place in the first tick; the page then shows the time.
    w.run(1.0);
    let predicted = w
        .view()
        .equipment
        .iter()
        .find(|e| e.system == Some(BoatSystem::Diesels))
        .and_then(|e| e.repair_time);
    for s in 2..=40_000 {
        w.run(1.0);
        let repaired = w.count(|k| matches!(k, SimEventKind::EquipmentRepaired { .. }));
        if repaired == 2 {
            eprintln!(
                "diesels from {health}: repaired after {s} s (predicted {predicted:?}), realistic \
                 {realistic}"
            );
            return f64::from(s);
        }
    }
    panic!("diesels not repaired");
}

#[test]
fn repair_times_follow_the_damage_and_the_recovery_class() {
    // Two diesels (recovery class 3) at half health: the team works one after the other,
    // 0.5 × 3 × 20 s each at Normal (one minute for both); three times that realistic (one
    // minute per class for a whole repair, the documented stock time).
    let normal = diesel_repair(0.5, false);
    let expect = 2.0 * 0.5 * 3.0 * REPAIR_UNIT;
    assert!(
        (normal - expect).abs() < 0.05 * expect,
        "{normal} vs {expect}"
    );
    let realistic = diesel_repair(0.5, true);
    assert!(
        (realistic / normal - 3.0).abs() < 0.1,
        "{realistic} vs {normal}"
    );
    // Light damage goes faster, in proportion.
    let light = diesel_repair(0.8, false);
    assert!(light < normal * 0.5, "{light}");
}

/// The page's predicted time for the team to repair a periscope and a diesel from zero
/// health (seconds), realistic repair on, with an equipment factor.
fn whole_repairs(equipment_factor: f64) -> (f64, f64) {
    // Slots of the stock Type VII table: 0 the attack periscope (class 1), 9 a diesel (3).
    let predict = |slot: u16| {
        let mut w = World::new(0.0);
        w.state.realism.realistic_repair_time = true;
        w.state.set_tuning(opensh_sim::tuning::Tuning {
            equipment_repair_factor: equipment_factor,
            ..Default::default()
        });
        w.state.damage.set_equipment_health(w.boat, slot, 0.0);
        w.run(1.0);
        let v = w.view();
        let e = v.equipment.iter().find(|e| e.slot == slot).unwrap();
        (e.repair_time.unwrap(), v.team_power)
    };
    let (scope, p1) = predict(0);
    let (diesel, p2) = predict(9);
    // At a Normal team's rate.
    (scope * p1, diesel * p2)
}

#[test]
fn whole_repairs_take_the_documented_times() {
    // Stock: one minute per recovery class with realistic repair (the documents' 1–3 min);
    // the packs' factor 60: one and three hours.
    let (scope, diesel) = whole_repairs(1.0);
    eprintln!("stock: periscope {scope:.0} s, diesel {diesel:.0} s");
    assert!((scope - 60.0).abs() < 2.0 && (diesel - 180.0).abs() < 4.0);
    let (scope, diesel) = whole_repairs(60.0);
    eprintln!("packs: periscope {scope:.0} s, diesel {diesel:.0} s");
    assert!((scope - 3600.0).abs() < 100.0 && (diesel - 10_800.0).abs() < 300.0);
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
    // Back to automatic: the stern room's structure is the more urgent.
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
