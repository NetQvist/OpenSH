//! The weapons screen on real data: dragging torpedoes, the red extra-reserve places, the
//! "Auto Loading" tick; and two optic pages' parts: the observation periscope's opening
//! (GWX's from its frame picture's alpha) and the profile's stopwatch items. Screenshots
//! of a drag in progress in `tools/local/ui-hud/<set>-weapons-drag.jpg` (repository
//! root). Ignored by default; run with
//! `cargo test -p opensh-ui --release --test real_ui_weapons -- --ignored --nocapture`.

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

/// The observation periscope's opening in every set, at 1920 × 1080: GWX's page has no lens
/// item, so the opening is the see-through hole of its frame picture (a lens cut flat at
/// the top and bottom, the field the circle's width); the view shows through it and the
/// frame round it is art. Stills in `tools/local/ui-hud/<set>-obs-periscope.png`.
#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_ui_weapons_observation_periscope_opening() {
    const BG: [u8; 4] = [255, 0, 255, 255];
    let dir = data::repo_root().join("tools/local/ui-hud");
    std::fs::create_dir_all(&dir).expect("output folder");
    data::par_data_sets(|label, vfs| {
        let mut ui = Ui::load(vfs, "en", CanvasPolicy::Auto).expect("layout");
        let mut hud = Hud::new(&ui);
        hud.update(
            &ui,
            HudModel {
                station: Station::ObsPeriscope,
                periscope_raised: true,
                periscope_cover: Some(1.0),
                ..Default::default()
            },
        );
        let list = hud.draw(&mut ui, Viewport::new(W, H));
        let img = raster::rasterize(&list, &ui.textures, W, H, BG);
        let path = dir.join(format!("{label}-obs-periscope.png"));
        crate::common::save_image(&path, &img).expect("still");
        let view = hud
            .view_area(&ui)
            .unwrap_or_else(|| panic!("[{label}] no observation periscope opening"));
        let v = view.rect;
        println!(
            "[{label}] opening {:.0},{:.0} {:.0}x{:.0}, circular {}, field {:.0} ({})",
            v.x,
            v.y,
            v.w,
            v.h,
            view.circular,
            view.field,
            path.display()
        );
        assert!(
            v.w > W as f32 * 0.2 && v.h > H as f32 * 0.2,
            "[{label}] opening too small: {v:?}"
        );
        assert!(
            v.x >= 0.0 && v.y >= 0.0 && v.right() <= W as f32 && v.bottom() <= H as f32,
            "[{label}] opening off screen: {v:?}"
        );
        if label == "gwx" {
            assert!(
                !view.circular && v.w > v.h * 1.1,
                "[{label}] a flat-cut lens: {v:?}"
            );
            assert!(
                (view.field - v.w / 2.0).abs() < 1.0,
                "[{label}] field {}",
                view.field
            );
        }
        let px = |x: f32, y: f32| {
            let (x, y) = (
                x.clamp(0.0, W as f32 - 1.0) as u32,
                y.clamp(0.0, H as f32 - 1.0) as u32,
            );
            let k = ((y * W + x) * 4) as usize;
            [img.pixels[k], img.pixels[k + 1], img.pixels[k + 2]]
        };
        // The view (the magenta clear colour, maybe under tinted glass) inside; art outside.
        let see_through = |[r, g, b]: [u8; 3]| r > 40 && b > 40 && g < r / 2;
        let (cx, cy) = (v.x + v.w * 0.5, v.y + v.h * 0.5);
        let inside = (0..8)
            .filter(|i| {
                let a = (22.5 + 45.0 * *i as f32).to_radians();
                see_through(px(cx + a.sin() * v.w * 0.3, cy - a.cos() * v.h * 0.3))
            })
            .count();
        assert!(
            inside >= 6,
            "[{label}] the view shows at {inside} of 8 points"
        );
        let outside = [
            (v.x - 0.05 * v.w, cy),
            (v.right() + 0.05 * v.w, cy),
            (cx, v.y - 0.05 * v.h),
            (cx, v.bottom() + 0.05 * v.h),
        ]
        .into_iter()
        .filter(|&(x, y)| {
            (0.0..W as f32).contains(&x) && (0.0..H as f32).contains(&y) && see_through(px(x, y))
        })
        .count();
        assert!(
            outside <= 1,
            "[{label}] the view shows round the opening ({outside})"
        );
    });
}

/// The profile's stopwatch items (`[OPTICS] StopwatchItem`): stock names none; each pack
/// names the speed sheet's "Start chrono" item of its attack and observation periscope
/// pages, and a click on it (the sheet open) works the stopwatch.
#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_ui_weapons_stopwatch_items() {
    use opensh_app::profile::{ProfileId, ProfileSettings};
    use opensh_formats::menu::{ItemId, ItemKind};
    data::par_data_sets(|label, vfs| {
        let id = ProfileId::parse(label).expect("profile");
        let settings = ProfileSettings::load(id, None);
        let ids: Vec<ItemId> = settings
            .get_list("OPTICS", "StopwatchItem")
            .map(|r| r.value)
            .unwrap_or_default()
            .iter()
            .map(|v| {
                let hex = v.trim().trim_start_matches("0x").trim_start_matches("0X");
                ItemId(u32::from_str_radix(hex, 16).expect("a hex item id"))
            })
            .collect();
        if label == "stock" {
            assert!(ids.is_empty(), "[{label}] {ids:?}");
            return;
        }
        assert_eq!(ids.len(), 2, "[{label}] {ids:?}");
        let mut ui = Ui::load(vfs, "en", CanvasPolicy::Auto).expect("layout");
        let mut hud = Hud::new(&ui);
        assert_eq!(hud.bind_stopwatch_items(&ui, &ids), 2, "[{label}]");
        for item in ids {
            let station = match item.page() {
                0x26 => Station::AttackPeriscope,
                0x2B => Station::ObsPeriscope,
                p => panic!("[{label}] {item:?} on page {p:#04X}"),
            };
            let tree = &ui.tree;
            let node = tree
                .node(item)
                .unwrap_or_else(|| panic!("[{label}] {item:?}"));
            assert_eq!(
                tree.layout.items[node].name.as_deref().map(str::trim),
                Some("Start chrono"),
                "[{label}] {item:?}"
            );
            // The speed sheet opens with its button among the solution's rows.
            let sheet_button = tree
                .layout
                .items
                .iter()
                .find(|it| {
                    it.id.page() == item.page()
                        && it.kind == ItemKind::Button
                        && it.name.as_deref().map(str::trim) == Some("Speed")
                })
                .map(|it| it.id)
                .unwrap_or_else(|| panic!("[{label}] {station:?}: no speed sheet button"));
            let model = HudModel {
                station,
                ..Default::default()
            };
            let click = |hud: &mut Hud, ui: &mut Ui, id: ItemId| {
                hud.update(ui, model.clone());
                hud.draw(ui, Viewport::new(W, H));
                let r = hud
                    .item_rect(ui, id)
                    .unwrap_or_else(|| panic!("[{label}] {station:?}: {id:?} drawn"));
                let (x, y) = (r.x + r.w * 0.5, r.y + r.h * 0.5);
                hud.handle(ui, &Input::PointerMoved { x, y });
                hud.handle(ui, &Input::PointerDown { x, y });
                hud.handle(ui, &Input::PointerUp { x, y });
                hud.take_page_commands()
            };
            click(&mut hud, &mut ui, sheet_button);
            assert_eq!(
                click(&mut hud, &mut ui, item),
                vec![PageCommand::Chronometer],
                "[{label}] {station:?}"
            );
        }
    });
}
