//! The officers' asked status reports: the weapons officer's tube report and his damage
//! report, the watch officer's damage report (the data's `WP_Report_tubes_status`,
//! `WP_Report_damage`, `WA_Report_damage`; no set gives them a key or a menu entry, the
//! remapping page binds them). What each report covers is *ours*: the original's are not
//! observed.

use opensh_sim::damage::SystemStatus;
use opensh_sim::snapshot::{PlayerView, Snapshot};
use opensh_sim::weapons::TubeView;

use super::EventLog;
use crate::speech::{Report, Role, TubeState, equipment_group};

pub use opensh_player::reports::StatusReport;

/// Damage share of a compartment it is reported from (the damage page's "Minor" starts at
/// 1 %, `damage::DamageLevel`).
const COMPARTMENT_REPORTED: f64 = 0.01;
/// Hull integrity below which the hull is reported damaged.
const HULL_REPORTED: f64 = 0.99;

/// The reports of an asked status report, in the order said: the tubes in index order; the
/// equipment in the data's order, one line per group of the data's voice lines (the bow
/// tubes' slots are one), its worst state; with nothing to report, "No damage to repair".
pub fn status_reports(p: &PlayerView, ask: StatusReport) -> Vec<Report> {
    match ask {
        StatusReport::Tubes => p
            .tubes
            .iter()
            .map(|t| Report::TubeStatus {
                tube: t.index,
                state: tube_state(t),
            })
            .collect(),
        StatusReport::WeaponsDamage => {
            let v = equipment_reports(p, |role| role == Some(Role::WeaponsOfficer));
            or_no_damage(v, false)
        }
        StatusReport::Damage => {
            let mut v = Vec::new();
            if let Some(d) = p.damage.as_ref()
                && d.hull < HULL_REPORTED
            {
                v.push(Report::HullDamaged);
            }
            for (i, c) in p.compartments.iter().enumerate() {
                let Ok(i) = u8::try_from(i) else { break };
                if c.destroyed {
                    v.push(Report::CompartmentDestroyed(i));
                } else if c.damage >= COMPARTMENT_REPORTED {
                    v.push(Report::CompartmentDamaged(i));
                }
            }
            // The zones outside the pressure hull (tower, deck casing, flak) by their
            // structure, with their location index.
            if let Some(d) = p.damage.as_ref() {
                for l in &d.locations {
                    let Some(i) =
                        opensh_sim::damage::equipment::outer_index(l.location).and_then(|o| {
                            u8::try_from(opensh_sim::damage::BOAT_COMPARTMENTS.len() + o).ok()
                        })
                    else {
                        continue;
                    };
                    if l.structure >= COMPARTMENT_REPORTED {
                        v.push(Report::CompartmentDamaged(i));
                    }
                }
            }
            let worst = p
                .compartments
                .iter()
                .filter_map(|c| super::observe::flooding_line(c.flooding, c.leaking))
                .max();
            if let Some(level) = worst {
                v.push(Report::Flooding(level));
            }
            v.extend(equipment_reports(p, |_| true));
            or_no_damage(v, true)
        }
    }
}

/// A tube's state: a reload under way (running or stopped) is loading; else loaded is
/// ready, else empty.
fn tube_state(t: &TubeView) -> TubeState {
    if t.reload_seconds > 0.0 {
        TubeState::Loading
    } else if t.loaded.is_some() {
        TubeState::Ready
    } else {
        TubeState::Empty
    }
}

/// One report per damaged group of equipment whose officer `whose` accepts (`None`: an item
/// without a voice line, reported alone by its own name).
fn equipment_reports(p: &PlayerView, whose: impl Fn(Option<Role>) -> bool) -> Vec<Report> {
    let Some(d) = p.damage.as_ref() else {
        return Vec::new();
    };
    // (group, first slot, worst status) in the data's order.
    let mut groups: Vec<(Result<&'static str, u16>, u16, SystemStatus)> = Vec::new();
    for e in &d.equipment {
        let line = equipment_group(e.slot);
        if !whose(line.map(|(r, _)| r)) {
            continue;
        }
        let key = line.map(|(_, phrase)| phrase).ok_or(e.slot);
        match groups.iter_mut().find(|(k, _, _)| *k == key) {
            Some(g) => g.2 = worse(g.2, e.status),
            None => groups.push((key, e.slot, e.status)),
        }
    }
    groups
        .into_iter()
        .filter(|(_, _, s)| *s != SystemStatus::Functional)
        .map(|(_, slot, s)| Report::Equipment {
            slot,
            destroyed: s == SystemStatus::Destroyed,
        })
        .collect()
}

/// The worse of two equipment states.
fn worse(a: SystemStatus, b: SystemStatus) -> SystemStatus {
    let rank = |s| match s {
        SystemStatus::Functional => 0,
        SystemStatus::Damaged => 1,
        SystemStatus::NotWorking => 2,
        SystemStatus::Destroyed => 3,
    };
    if rank(b) > rank(a) { b } else { a }
}

/// `v`, or the officer's "No damage to repair" when it is empty.
fn or_no_damage(v: Vec<Report>, watch: bool) -> Vec<Report> {
    if v.is_empty() {
        vec![Report::NoDamage { watch }]
    } else {
        v
    }
}

impl EventLog {
    /// An officer's status report the captain asked for ([`status_reports`]): every line
    /// is logged and said, even one said moments ago (the asked report is whole).
    pub fn status_report(&mut self, snapshot: &Snapshot, ask: StatusReport) {
        let Some(p) = snapshot.player.as_ref() else {
            return;
        };
        for r in status_reports(p, ask) {
            self.report_asked(snapshot.tick, r);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_sim::damage::CompartmentView;
    use opensh_sim::damage::repair::{BoatDamageView, EquipmentView};

    fn tube(index: u8, loaded: bool, reload: f64) -> TubeView {
        TubeView {
            index,
            loaded: loaded.then(|| "G7e".to_string()),
            reload_seconds: reload,
            ..TubeView::default()
        }
    }

    #[test]
    fn tube_report_says_each_tube() {
        let p = PlayerView {
            tubes: vec![tube(0, true, 0.0), tube(1, true, 30.0), tube(2, false, 0.0)],
            ..PlayerView::default()
        };
        let v = status_reports(&p, StatusReport::Tubes);
        let states: Vec<_> = v
            .iter()
            .map(|r| match r {
                Report::TubeStatus { tube, state } => (*tube, *state),
                _ => panic!("{r:?}"),
            })
            .collect();
        assert_eq!(
            states,
            [
                (0, TubeState::Ready),
                (1, TubeState::Loading),
                (2, TubeState::Empty)
            ]
        );
    }

    #[test]
    fn damage_reports_group_and_fall_back() {
        let item = |slot, status| EquipmentView {
            slot,
            name: String::new(),
            name_string: 451 + u32::from(slot),
            location: opensh_sim::crew::Compartment::BowTorpedo,
            health: 0.5,
            status,
            system: None,
            repair_time: None,
        };
        let mut p = PlayerView::default();
        assert_eq!(
            status_reports(&p, StatusReport::WeaponsDamage),
            [Report::NoDamage { watch: false }]
        );
        p.damage = Some(BoatDamageView {
            hull: 1.0,
            integrity: 1.0,
            flooding: 0.0,
            crush_depth: None,
            locations: Vec::new(),
            equipment: vec![
                item(14, SystemStatus::Damaged),
                item(35, SystemStatus::Destroyed),
                item(9, SystemStatus::NotWorking),
                item(24, SystemStatus::Functional),
            ],
            team_at: None,
            team_order: None,
            team_power: 1.0,
            pumping: false,
            pump_capacity: 0.0,
            inflow: 0.0,
            uncontrolled: false,
            estimate_step: None,
        });
        // The bow tubes are one group at their worst; the diesel is the chief's.
        assert_eq!(
            status_reports(&p, StatusReport::WeaponsDamage),
            [Report::Equipment {
                slot: 14,
                destroyed: true
            }]
        );
        p.compartments = vec![CompartmentView {
            name: "x",
            flooding: 0.5,
            damage: 0.2,
            leaking: true,
            destroyed: false,
        }];
        assert_eq!(
            status_reports(&p, StatusReport::Damage),
            [
                Report::CompartmentDamaged(0),
                Report::Flooding(1),
                Report::Equipment {
                    slot: 14,
                    destroyed: true
                },
                Report::Equipment {
                    slot: 9,
                    destroyed: false
                },
            ]
        );
        // The deck casing's own structure is reported by its location index.
        let casing = opensh_sim::damage::repair::LocationView {
            location: opensh_sim::crew::Compartment::DeckGun,
            hull_index: None,
            damage: 0.2,
            structure: 0.2,
            level: opensh_sim::damage::DamageLevel::of(0.2),
            flooding: 0.0,
            flood_level: opensh_sim::damage::FloodLevel::None,
            leaking: false,
            destroyed: false,
            accessible: true,
            repair_time: None,
            estimate: None,
            clock: None,
            flood_time: None,
            recovery_time: None,
            team: false,
        };
        p.damage.as_mut().unwrap().locations = vec![casing];
        assert!(status_reports(&p, StatusReport::Damage).contains(&Report::CompartmentDamaged(9)));
    }

    /// A room's flooding call by its fill: 592 with any water, 593 from 35 %, 594 from 60 %
    /// (twoteam/behaviour_spec_two_team.md 6.14 (A)); nothing while dry.
    #[test]
    fn flooding_calls_follow_a_rooms_fill() {
        use super::super::observe::flooding_line;
        assert_eq!(flooding_line(0.0, true), None);
        assert_eq!(flooding_line(0.001, true), Some(0));
        assert_eq!(flooding_line(0.1, false), Some(0));
        assert_eq!(flooding_line(0.34, false), Some(0));
        assert_eq!(flooding_line(0.35, false), Some(1));
        assert_eq!(flooding_line(0.59, false), Some(1));
        assert_eq!(flooding_line(0.6, false), Some(2));
    }
}
