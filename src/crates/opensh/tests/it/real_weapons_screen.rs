//! The weapons screen's model on the real data (`#[ignore]`, `OPENSH_DATA`,
//! `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX`): the slice boat's tubes, reserves and external
//! containers by torpedo type, and the card strings they open (menu strings 622 + type).

use std::path::PathBuf;

use opensh::game_hud;
use opensh::session::{load_scenario, open_vfs};
use opensh_sim::Snapshot;
use opensh_ui::hud::{TubeLamp, TubeModel};

fn root(var: &str) -> Option<PathBuf> {
    let root = PathBuf::from(std::env::var_os(var)?);
    Some(if root.is_relative() {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(root)
    } else {
        root
    })
}

#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_weapons_screen_slice_boat() {
    let mut any = false;
    for var in ["OPENSH_DATA", "OPENSH_DATA_OAE", "OPENSH_DATA_GWX"] {
        let Some(r) = root(var) else {
            eprintln!("{var} not set; skipped");
            continue;
        };
        any = true;
        let vfs = open_vfs(&[r]).unwrap();
        let scenario = load_scenario(&vfs, None, "slice", 1).unwrap();
        let snap = Snapshot::capture(&scenario.state);
        let p = snap.player.as_ref().unwrap();
        let lamps: Vec<TubeModel> = p
            .tubes
            .iter()
            .map(|t| TubeModel {
                stern: t.stern,
                lamp: if t.loaded.is_some() {
                    TubeLamp::Ready
                } else {
                    TubeLamp::Empty
                },
                torpedo: t.loaded.clone(),
                torpedo_type: None,
            })
            .collect();
        let w = game_hud::weapons_model(p, &lamps, 1, None);
        println!("{var}: {w:?}");
        // Every loaded tube names its torpedo type; the type II medium boat carries bow
        // and stern tubes and a bow reserve.
        assert_eq!(
            w.fore_tubes.len() + w.aft_tubes.len(),
            p.tubes.len(),
            "{var}"
        );
        for (t, v) in p.tubes.iter().zip(w.fore_tubes.iter().chain(&w.aft_tubes)) {
            assert_eq!(t.loaded.is_some(), v.torpedo.is_some(), "{var}: {t:?}");
        }
        assert!(
            !w.fore_tubes.is_empty() && !w.fore_reserve.is_empty(),
            "{var}"
        );
        // Drawn on the weapons page: a picture per loaded tube and stowed torpedo.
        let ui_vfs = open_vfs(&[root(var).unwrap()]).unwrap();
        let mut ui =
            opensh_ui::Ui::load(ui_vfs, "en", opensh_ui::tree::CanvasPolicy::Auto).expect("layout");
        let mut hud = opensh_ui::hud::Hud::new(&ui);
        let model = opensh_ui::hud::HudModel {
            weapons: Some(w.clone()),
            ..Default::default()
        };
        hud.update(&ui, model.clone());
        let list = hud.draw(&mut ui, opensh_ui::placement::Viewport::new(1024, 768));
        let drawn = |name: &str| {
            let id = hud.item_named(&ui, name);
            list.placed
                .iter()
                .any(|p| Some(ui.tree.layout.items[p.node].id) == id)
        };
        for name in [
            "Torpedo4_1",
            "Torpedo6_1",
            "Torpedo3",
            "Torpedo5",
            "Torpedo1",
            "Torpedo2",
        ] {
            assert!(drawn(name), "{var}: {name} not drawn");
            let pos = |n: &str| {
                let id = hud.item_named(&ui, n);
                list.placed
                    .iter()
                    .position(|p| Some(ui.tree.layout.items[p.node].id) == id)
            };
            let back = format!("Back{name}");
            let rect = |i: Option<usize>| i.map(|i| list.placed[i].rect);
            println!(
                "{var}: {name} {:?}, plate {:?}",
                rect(pos(name)),
                rect(pos(&back))
            );
        }
        // The cards: one menu string per type, `|` separating the lines.
        let strings = opensh_ui::assets::load_strings(&vfs, "en");
        for t in w.fore_tubes.iter().filter_map(|t| t.torpedo) {
            let card = strings.get(622 + u32::from(t)).unwrap_or("");
            assert!(card.contains('|'), "{var}: type {t}: {card:?}");
        }
    }
    if !any {
        eprintln!("no data set; skipped");
    }
}

/// The refusal texts of the weapons page and the deck gun, and the tick's label.
#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_weapons_screen_strings() {
    use opensh_gamesound::messages::{Messages, id};
    for var in ["OPENSH_DATA", "OPENSH_DATA_OAE", "OPENSH_DATA_GWX"] {
        let Some(r) = root(var) else {
            eprintln!("{var} not set; skipped");
            continue;
        };
        let vfs = open_vfs(&[r]).unwrap();
        let m = Messages::load(&vfs);
        let deck = m.text(id::DECK_ROUGH, "");
        let flak = m.text(id::FLAK_ROUGH, "");
        let transfer = m.text(id::TRANSFER_NOT_POSSIBLE, "");
        println!("{var}: {deck:?} / {flak:?} / {transfer:?}");
        assert!(deck.starts_with("Cannot man the deck gun!"), "{var}");
        assert!(deck.contains("too rough"), "{var}");
        assert!(flak.starts_with("Cannot man the flak gun!"), "{var}");
        assert_eq!(transfer, "Transfer not possible!", "{var}");
        let strings = opensh_ui::assets::load_strings(&vfs, "en");
        let tick = strings.get(29).unwrap_or("");
        println!("{var}: tick {tick:?}");
    }
}
