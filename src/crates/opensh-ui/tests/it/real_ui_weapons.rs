//! The weapons screen on real data: dragging torpedoes, the red extra-reserve places, the
//! "Auto Loading" tick. Screenshots of a drag in progress in
//! `tools/local/ui-hud/<set>-weapons-drag.jpg` (repository root). Ignored by default; run
//! with `cargo test -p opensh-ui --release --test real_ui_weapons -- --ignored --nocapture`.

use crate::common::data;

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
        work: None,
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
            ..Default::default()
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
        crate::common::save_image(std::path::Path::new(path), &img).expect("shot");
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
        hud.update(&ui, m.clone());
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

/// A place at work tells its time left beside the pointer after the pointer has rested
/// on it; an idle place has no tooltip. A tube being loaded shows a stand-in picture and
/// opens no card.
#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_ui_weapons_slot_tooltips() {
    use opensh_ui::draw::{DrawCmd, DrawList, TOOLTIP_FILL, TOOLTIP_FRAME};
    use opensh_ui::hud::{SlotWork, SlotWorkKind};
    let tip_boxes = |list: &DrawList| {
        list.cmds
            .windows(2)
            .filter(|w| {
                matches!(w[0], DrawCmd::Fill { color, .. } if color[..3] == TOOLTIP_FRAME[..3])
                    && matches!(w[1], DrawCmd::Fill { color, .. } if color[..3] == TOOLTIP_FILL[..3])
            })
            .count()
    };
    let rest_on = |hud: &mut Hud, ui: &mut Ui, name: &str| {
        let (x, y) = centre(hud, ui, name);
        hud.handle(ui, &Input::PointerMoved { x, y });
        let at_once = tip_boxes(&hud.draw(ui, Viewport::new(W, H)));
        hud.handle(ui, &Input::Tick(1.0));
        let later = tip_boxes(&hud.draw(ui, Viewport::new(W, H)));
        (at_once, later)
    };
    for (label, vfs) in data::data_sets() {
        let mut ui = Ui::load(vfs, "en", CanvasPolicy::Auto).expect("layout");
        let mut hud = Hud::new(&ui);
        let mut m = model();
        let w = m.weapons.as_mut().unwrap();
        // Bow tube I is being loaded with a G7a, 1 min 20 s to go.
        w.fore_tubes[0].work = Some(SlotWork {
            kind: SlotWorkKind::Loading,
            torpedo: Some(0),
            queued: false,
            seconds_left: Some(80.0),
            stern: false,
            done: 0.3,
        });
        hud.update(&ui, m.clone());
        hud.draw(&mut ui, Viewport::new(W, H));
        hud.handle(&ui, &Input::Tick(8.0));
        assert_eq!(
            rest_on(&mut hud, &mut ui, "Torpedo4_1"),
            (0, 1),
            "[{label}] the loading tube's time"
        );
        // Away and onto an idle reserve place: nothing.
        hud.handle(&ui, &Input::PointerMoved { x: 1.0, y: 1.0 });
        hud.handle(&ui, &Input::Tick(8.0));
        assert_eq!(
            rest_on(&mut hud, &mut ui, "Torpedo6_2"),
            (0, 0),
            "[{label}] an idle place"
        );
        // A click on the loading tube opens no card.
        let (x, y) = centre(&hud, &ui, "Torpedo4_1");
        hud.handle(&ui, &Input::PointerDown { x, y });
        hud.handle(&ui, &Input::PointerUp { x, y });
        assert_eq!(hud.take_page_commands(), vec![], "[{label}]");
        // A torpedo being restowed to bow store place 3 tells its time there too.
        let w = m.weapons.as_mut().unwrap();
        w.fore_reserve_work = vec![None; w.fore_reserve.len()];
        w.fore_reserve_work[2] = Some(SlotWork {
            kind: SlotWorkKind::Arriving,
            torpedo: Some(0),
            queued: false,
            seconds_left: Some(100.0),
            stern: false,
            done: 0.2,
        });
        hud.update(&ui, m.clone());
        hud.draw(&mut ui, Viewport::new(W, H));
        hud.handle(&ui, &Input::PointerMoved { x: 1.0, y: 1.0 });
        hud.handle(&ui, &Input::Tick(8.0));
        assert_eq!(
            rest_on(&mut hud, &mut ui, "Torpedo6_3"),
            (0, 1),
            "[{label}] the restowed place's time"
        );
    }
}

/// An empty place shows the layout's empty-place outline instead of nothing; a place at
/// work draws a second picture over part of the first, growing from the left.
#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_ui_weapons_outline_and_progress() {
    use opensh_ui::draw::{DrawCmd, DrawList};
    use opensh_ui::hud::{SlotWork, SlotWorkKind};
    // The pictures drawn over bow tube I's place (its plate included).
    let on_tube = |hud: &Hud, ui: &Ui, list: &DrawList| -> Vec<DrawCmd> {
        let id = hud.item_named(ui, "Torpedo4_1").expect("tube I");
        let r = hud.item_rect(ui, id).expect("tube I drawn");
        let (x, y, w, h) = (r.x, r.y, r.w, r.h);
        list.cmds
            .iter()
            .filter(|c| {
                matches!(c, DrawCmd::Image { dst, .. }
                    if (dst.x - x).abs() < 2.0 && (dst.y - y).abs() < 2.0
                        && (dst.w - w).abs() < 2.0 && (dst.h - h).abs() < 2.0)
            })
            .cloned()
            .collect()
    };
    for (label, vfs) in data::data_sets() {
        let mut ui = Ui::load(vfs, "en", CanvasPolicy::Auto).expect("layout");
        let mut hud = Hud::new(&ui);
        let mut m = model();
        let shown = |hud: &mut Hud, ui: &mut Ui, m: &HudModel| {
            hud.update(ui, m.clone());
            let list = hud.draw(ui, Viewport::new(W, H));
            on_tube(hud, ui, &list)
        };
        let w = m.weapons.as_mut().unwrap();
        w.fore_tubes[0].torpedo = Some(0);
        let loaded = shown(&mut hud, &mut ui, &m).len();
        assert!(loaded >= 1, "[{label}]");
        let w = m.weapons.as_mut().unwrap();
        w.fore_tubes[0].torpedo = None;
        assert_eq!(
            shown(&mut hud, &mut ui, &m).len(),
            loaded,
            "[{label}] the empty tube shows its outline"
        );
        let w = m.weapons.as_mut().unwrap();
        w.fore_tubes[0].work = Some(SlotWork {
            kind: SlotWorkKind::Loading,
            torpedo: Some(0),
            queued: false,
            seconds_left: Some(80.0),
            stern: false,
            done: 0.5,
        });
        let at_work = shown(&mut hud, &mut ui, &m);
        assert_eq!(at_work.len(), loaded + 1, "[{label}] {at_work:?}");
        let Some(DrawCmd::Image { dst, clip, .. }) = at_work.last() else {
            unreachable!()
        };
        let clip = clip.expect("cut at the progress");
        assert!((clip.x - dst.x).abs() < 2.0, "[{label}] {clip:?} {dst:?}");
        assert!(
            (clip.w - dst.w * 0.5).abs() < 2.0,
            "[{label}] {clip:?} {dst:?}"
        );
        // A badly damaged bow room: its tubes show the stand-in, with no progress over it.
        let src_of = |cmds: &[DrawCmd]| {
            cmds.iter().rev().find_map(|c| match c {
                DrawCmd::Image { src, .. } => Some(*src),
                _ => None,
            })
        };
        let w = m.weapons.as_mut().unwrap();
        w.fore_tubes[0].work.as_mut().unwrap().queued = true;
        let stand_in = shown(&mut hud, &mut ui, &m);
        assert_eq!(
            stand_in.len(),
            loaded,
            "[{label}] a waiting load: no progress"
        );
        let w = m.weapons.as_mut().unwrap();
        w.fore_tubes[0].work = None;
        w.fore_tubes[0].torpedo = Some(0);
        let own = shown(&mut hud, &mut ui, &m);
        let w = m.weapons.as_mut().unwrap();
        w.room_damage = [0.7, 0.0];
        let wrecked = shown(&mut hud, &mut ui, &m);
        assert_eq!(wrecked.len(), loaded, "[{label}]");
        assert_eq!(
            src_of(&wrecked),
            src_of(&stand_in),
            "[{label}] the stand-in"
        );
        assert_ne!(src_of(&wrecked), src_of(&own), "[{label}] not the torpedo");
        let w = m.weapons.as_mut().unwrap();
        w.fore_tubes[0].work = Some(SlotWork {
            kind: SlotWorkKind::Unloading,
            torpedo: Some(0),
            queued: false,
            seconds_left: Some(80.0),
            stern: false,
            done: 0.5,
        });
        assert_eq!(
            shown(&mut hud, &mut ui, &m).len(),
            loaded,
            "[{label}] no progress on a wrecked room's tube"
        );
        println!("[{label}] outline, progress and wrecked room drawn");
    }
}
