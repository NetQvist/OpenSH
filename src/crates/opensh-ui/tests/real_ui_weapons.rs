//! The weapons screen on real data: dragging torpedoes, the red extra-reserve places, the
//! "Auto Loading" tick. Screenshots of a drag in progress in
//! `tools/local/ui-hud/<set>-weapons-drag.jpg` (repository root). Ignored by default; run
//! with `cargo test -p opensh-ui --release --test real_ui_weapons -- --ignored --nocapture`.

#[path = "common/data.rs"]
#[allow(dead_code)]
mod data;

use opensh_ui::hud::weapons::WeaponGroup;
use opensh_ui::hud::{Hud, HudModel, PageCommand, Station, TubeLamp, WeaponsModel, WeaponsTube};
use opensh_ui::placement::Viewport;
use opensh_ui::screens::Input;
use opensh_ui::tree::CanvasPolicy;
use opensh_ui::{Ui, raster};

const W: u32 = 1920;
const H: u32 = 1080;

/// A VIIC-like boat: bow tube I empty, 4 G7a reserves + 2 G7e extras, deck containers.
fn model() -> HudModel {
    let tube = |t: Option<u8>| WeaponsTube {
        torpedo: t,
        lamp: if t.is_some() {
            TubeLamp::Ready
        } else {
            TubeLamp::Empty
        },
    };
    HudModel {
        station: Station::CommandRoom,
        weapons: Some(WeaponsModel {
            boat_type: 1,
            auto_loading: true,
            fore_tubes: vec![tube(None), tube(Some(0)), tube(Some(0)), tube(Some(2))],
            aft_tubes: vec![tube(Some(2))],
            fore_reserve: vec![Some(0), Some(0), Some(0), Some(0), Some(2), Some(2)],
            aft_reserve: vec![Some(0)],
            fore_external: vec![Some(0)],
            aft_external: vec![Some(0)],
            fore_extra: 2,
            card: None,
        }),
        ..Default::default()
    }
}

fn centre(hud: &Hud, ui: &Ui, name: &str) -> (f32, f32) {
    let id = hud.item_named(ui, name).unwrap_or_else(|| panic!("{name}"));
    let r = hud
        .item_rect(ui, id)
        .unwrap_or_else(|| panic!("{name} drawn"));
    (r.x + r.w * 0.5, r.y + r.h * 0.5)
}

/// Drags from one item to another; `shot` saves the screen mid-way.
fn drag(hud: &mut Hud, ui: &mut Ui, from: &str, to: &str, shot: Option<&str>) {
    let (x0, y0) = centre(hud, ui, from);
    let (x1, y1) = centre(hud, ui, to);
    hud.handle(ui, &Input::PointerMoved { x: x0, y: y0 });
    hud.handle(ui, &Input::PointerDown { x: x0, y: y0 });
    let (xm, ym) = ((x0 + x1) * 0.5, (y0 + y1) * 0.5);
    hud.handle(ui, &Input::PointerMoved { x: xm, y: ym });
    assert!(hud.weapon_drag().is_some(), "dragging from {from}");
    if let Some(path) = shot {
        let list = hud.draw(ui, Viewport::new(W, H));
        let img = raster::rasterize(&list, &ui.textures, W, H, [40, 60, 72, 255]);
        opensh_app::image_io::save_image(std::path::Path::new(path), &img).expect("shot");
    }
    hud.handle(ui, &Input::PointerMoved { x: x1, y: y1 });
    hud.handle(ui, &Input::PointerUp { x: x1, y: y1 });
    assert!(hud.weapon_drag().is_none());
    hud.draw(ui, Viewport::new(W, H));
}

#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_ui_weapons_drag() {
    let dir = data::repo_root().join("tools/local/ui-hud");
    std::fs::create_dir_all(&dir).expect("output folder");
    for (label, vfs) in data::data_sets() {
        let mut ui = Ui::load(vfs, "en", CanvasPolicy::Auto).expect("layout");
        let mut hud = Hud::new(&ui);
        let m = model();
        hud.update(&ui, &m);
        hud.draw(&mut ui, Viewport::new(W, H));
        // A normal reserve (slot 1, place 0) onto the empty bow tube I.
        let shot = dir.join(format!("{label}-weapons-drag.jpg"));
        drag(&mut hud, &mut ui, "Torpedo6_1", "Torpedo4_1", shot.to_str());
        let c = hud.take_page_commands();
        assert_eq!(
            c,
            vec![PageCommand::MoveTorpedo {
                from: (WeaponGroup::ForeReserve, 0),
                to: (WeaponGroup::ForeTubes, 0),
            }],
            "[{label}]"
        );
        // The first red place (slot 6, beside the "Extra Reserves" label) is place 4.
        drag(&mut hud, &mut ui, "Torpedo6_6", "Torpedo4_1", None);
        assert_eq!(
            hud.take_page_commands(),
            vec![PageCommand::MoveTorpedo {
                from: (WeaponGroup::ForeReserve, 4),
                to: (WeaponGroup::ForeTubes, 0),
            }],
            "[{label}]"
        );
        // Slot 5 holds no place on this boat (four normal places): the red row is apart.
        let w = m.weapons.as_ref().unwrap();
        assert_eq!(WeaponGroup::ForeReserve.place(w, 4), None);
        assert!(WeaponGroup::ForeReserve.extra(w, 11));
        // A press without moving is a click: the card.
        let (x, y) = centre(&hud, &ui, "Torpedo6_2");
        hud.handle(&ui, &Input::PointerDown { x, y });
        hud.handle(&ui, &Input::PointerUp { x, y });
        assert_eq!(
            hud.take_page_commands(),
            vec![PageCommand::TorpedoCard(Some(0))]
        );
        // The tick.
        let (x, y) = centre(&hud, &ui, "AutoLoading");
        hud.handle(&ui, &Input::PointerMoved { x, y });
        hud.handle(&ui, &Input::PointerDown { x, y });
        hud.handle(&ui, &Input::PointerUp { x, y });
        assert_eq!(
            hud.take_page_commands(),
            vec![PageCommand::ToggleAutoLoading],
            "[{label}]"
        );
        println!("[{label}] drag shot {}", shot.display());
    }
}
