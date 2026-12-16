//! Real-data group `real_officer_reports`: the weapons and watch officers' commands with no
//! key in any set (`documentation/ui/officer-orders.md`, "Commands without a menu entry"),
//! with the sound man's and the tube door's:
//! each set's keyboard file names them and the key table gives each its function; the tube
//! and damage reports on the slice's Type VIIC, with the set's strings. `#[ignore]`; roots
//! from `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX`. Run from `src/` with
//! `cargo test -p opensh --release --test it real_officer_reports -- --ignored --nocapture`.

use opensh::keymap::{GunKey, KeyOp, Resolved, command_resolved};
use opensh::station_eye::FlakSeat;
use opensh_gamesound::events::{StatusReport, status_reports};
use opensh_gamesound::messages::Messages;
use opensh_gamesound::speech::{Report, TubeState};
use opensh_sim::{SimEvent, Snapshot, mission, step};
use opensh_testkit::par_sets;

/// The commands and what the key table makes of them.
fn expected() -> Vec<(&'static str, KeyOp)> {
    vec![
        ("WP_Report_tubes_status", KeyOp::Status(StatusReport::Tubes)),
        (
            "WP_Report_damage",
            KeyOp::Status(StatusReport::WeaponsDamage),
        ),
        ("WA_Report_damage", KeyOp::Status(StatusReport::Damage)),
        ("WP_Compute_solution", KeyOp::ComputeSolution),
        ("Activate_deckgun", KeyOp::Gun(GunKey::Activate(None))),
        (
            "Activate_flakgun",
            KeyOp::Gun(GunKey::Activate(Some(FlakSeat::Main))),
        ),
        (
            "Activate_A01gun",
            KeyOp::Gun(GunKey::Activate(Some(FlakSeat::A01))),
        ),
        (
            "Activate_A02gun",
            KeyOp::Gun(GunKey::Activate(Some(FlakSeat::A02))),
        ),
        ("Deactivate_gun", KeyOp::Gun(GunKey::Deactivate)),
        ("Gun_manual_mode", KeyOp::Gun(GunKey::ManualMode)),
        ("Activate_hydrophone", KeyOp::HydrophoneStation(Some(true))),
        (
            "Deactivate_hydrophone",
            KeyOp::HydrophoneStation(Some(false)),
        ),
        ("Toggle_hydrophone", KeyOp::HydrophoneStation(None)),
        ("Toggle_open_close_torpedo_tube", KeyOp::SelectedTubeDoor),
        ("Estimate_range_to_contact", KeyOp::SonarRange(false)),
        ("Precise_range_to_contact", KeyOp::SonarRange(true)),
    ]
}

/// Bow tube slot (`[SUBMARINE14]`) and the command room's hull index.
const BOW_TUBES: u16 = 14;
const COMMAND_ROOM: usize = 4;

#[test]
#[ignore]
fn real_officer_reports_commands_and_reports() {
    par_sets(|label, vfs| {
        let bytes = vfs.read("data/Cfg/Commands_en.cfg").expect("keyboard file");
        let file = opensh_formats::text::decode_cp1252(&bytes).to_ascii_lowercase();
        for (name, op) in expected() {
            assert!(
                file.contains(&format!("name={}", name.to_ascii_lowercase())),
                "{label}: {name} not in the keyboard file"
            );
            assert_eq!(
                command_resolved(name),
                Some(Resolved::Op(op)),
                "{label}: {name}"
            );
        }
        // The watch officer's "engage target": both guns, fire at will.
        assert!(
            file.contains("name=wa_engage_target"),
            "{label}: WA_Engage_target"
        );
        let Some(Resolved::Orders(engage)) = command_resolved("WA_Engage_target") else {
            panic!("{label}: WA_Engage_target");
        };
        assert_eq!(engage.len(), 4, "{label}: {engage:?}");
        assert!(file.contains("name=watch_crew"), "{label}: Watch_crew");
        assert!(
            matches!(command_resolved("Watch_crew"), Some(Resolved::Orders(o)) if o.len() == 1),
            "{label}: Watch_crew"
        );
        let m = Messages::load(vfs, "en");
        let mut s = mission::slice_scenario(vfs, 1).expect("slice").state;
        let boat = s.player().expect("player boat");
        let snap = Snapshot::capture(&s);
        let p = snap.player.as_ref().expect("player view");
        // Tubes: one line per tube, each with the set's text.
        let tubes = status_reports(p, StatusReport::Tubes);
        assert_eq!(tubes.len(), p.tubes.len(), "{label}");
        assert!(!tubes.is_empty(), "{label}");
        for r in &tubes {
            let Report::TubeStatus { tube, state } = r else {
                panic!("{label}: {r:?}");
            };
            let text = r.text(&m);
            println!("{label}: {text}");
            assert!(text.starts_with("WE: Tube "), "{label}: {text}");
            let word = match state {
                TubeState::Ready => "ready",
                TubeState::Loading => "loading",
                TubeState::Empty => "empty",
            };
            assert!(
                text.contains(&format!("{} {word}", tube + 1)),
                "{label}: {text}"
            );
        }
        // Damage: nothing at the start; then the bow tubes and the command room.
        for ask in [StatusReport::WeaponsDamage, StatusReport::Damage] {
            let v = status_reports(p, ask);
            assert!(matches!(v[..], [Report::NoDamage { .. }]), "{label}: {v:?}");
            println!("{label}: {}", v[0].text(&m));
        }
        s.damage.set_equipment_health(boat, BOW_TUBES, 0.5);
        s.damage.set_compartment_damage(boat, COMMAND_ROOM, 0.3);
        let mut ev: Vec<SimEvent> = Vec::new();
        step(&mut s, &[], &mut ev);
        let snap = Snapshot::capture(&s);
        let p = snap.player.as_ref().expect("player view");
        let weapons = status_reports(p, StatusReport::WeaponsDamage);
        let texts: Vec<String> = weapons.iter().map(|r| r.text(&m)).collect();
        println!("{label}: weapons officer {texts:?}");
        assert!(
            weapons
                .iter()
                .any(|r| matches!(r, Report::Equipment { slot, .. } if *slot == BOW_TUBES)),
            "{label}: {weapons:?}"
        );
        assert!(
            weapons.iter().all(|r| r.utterance().is_some()),
            "{label}: every weapons line is voiced"
        );
        let all = status_reports(p, StatusReport::Damage);
        let texts: Vec<String> = all.iter().map(|r| r.text(&m)).collect();
        println!("{label}: watch officer {texts:?}");
        assert!(
            all.contains(&Report::CompartmentDamaged(COMMAND_ROOM as u8)),
            "{label}: {all:?}"
        );
        assert!(
            all.iter()
                .any(|r| matches!(r, Report::Equipment { slot, .. } if *slot == BOW_TUBES)),
            "{label}: {all:?}"
        );
    });
}
