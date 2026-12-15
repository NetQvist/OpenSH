//! The crew screen's damage-control team panel on real data: the title's hammer badge,
//! the panel's swinging hammer while the team works, and the dark fills of the
//! compartment boxes against the observer's crew screens (2026-12-15). Stills in
//! `tools/local/team/<set>-*.png` (repository root). Ignored by default; run with
//! `cargo test -p opensh-ui --release --test it real_ui_crew_team -- --ignored`.

use crate::common::data;

use opensh_formats::menu::ItemId;
use opensh_ui::draw::{DrawCmd, DrawList};
use opensh_ui::hud::{CompartmentModel, CrewModel, DamageModel, Hud, HudModel, Station};
use opensh_ui::placement::Viewport;
use opensh_ui::tree::{CanvasPolicy, Rect};
use opensh_ui::{Ui, raster};

const W: u32 = 1024;
const H: u32 = 768;

/// The team title's badge (`QBig.tga` cell) and the title, the panel's hammer
/// (`ciocan.tga`).
const BADGE: ItemId = ItemId(0x6700_031B);
const TITLE: ItemId = ItemId(0x6700_0061);
const HAMMER: ItemId = ItemId(0x6700_0325);
/// The panel below the compartment row (a `BB00` swatch, `TexFmt=0x5`).
const LOWER_PANEL: ItemId = ItemId(0x6700_0043);

fn name(ui: &Ui, k: u32) -> String {
    ui.strings
        .get(245 + k)
        .unwrap_or("")
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase()
}

/// A Type VII's crew page (places as observed) with its damage page; `team` where the
/// damage-control team works.
fn model(ui: &Ui, team: Option<u8>) -> HudModel {
    let places = [5, 2, 6, 9, 9, 15, 17, 9, 7, 3, 1, 11];
    let compartments = (0..12u32)
        .map(|k| CompartmentModel {
            name: name(ui, k),
            efficiency: 0.5,
            capacity: places[k as usize],
            ..CompartmentModel::default()
        })
        .collect();
    HudModel {
        station: Station::Crew,
        crew: Some(CrewModel {
            boat: "U-99 TypeVIIC".into(),
            hull_integrity: 1.0,
            boat_type: 1,
            compartments,
            ..CrewModel::default()
        }),
        damage: Some(DamageModel {
            boat_type: 1,
            team,
            team_available: true,
            team_power: 1.0,
            ..DamageModel::default()
        }),
        ..Default::default()
    }
}

fn save(img: &opensh_render::RgbaImage, label: &str, name: &str) {
    let dir = data::repo_root().join("tools/local/team");
    std::fs::create_dir_all(&dir).expect("output folder");
    opensh_app::image_io::save_image(&dir.join(format!("{label}-{name}.png")), img).expect("still");
}

fn near(a: Rect, b: Rect) -> bool {
    (a.x - b.x).abs() < 1.0
        && (a.y - b.y).abs() < 1.0
        && (a.w - b.w).abs() < 1.0
        && (a.h - b.h).abs() < 1.0
}

/// The turn of the rotated picture drawn at `r`.
fn turn(list: &DrawList, r: Rect) -> Option<f32> {
    list.cmds.iter().find_map(|c| match c {
        DrawCmd::Rotated { dst, degrees, .. } if near(*dst, r) => Some(*degrees),
        _ => None,
    })
}

/// The title's hammer badge where the layout puts it (left of "damage control team",
/// as on the observer's screens); the panel's hammer hidden while the team is idle, shown
/// at the layout's place and swinging while it works. Stills idle and at work.
#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_ui_crew_team_hammer() {
    data::par_data_sets(|label, vfs| {
        let mut ui = Ui::load(vfs, "en", CanvasPolicy::Auto).expect("layout");
        let mut hud = Hud::new(&ui);
        hud.update(&ui, model(&ui, None));
        let list = hud.draw(&mut ui, Viewport::new(W, H));
        save(
            &raster::rasterize(&list, &ui.textures, W, H, [40, 60, 72, 255]),
            label,
            "crew-idle",
        );
        // Left of the title at its height (stock: at the observed place, 55, 9).
        let badge = hud.item_rect(&ui, BADGE).expect("the title's badge");
        let title = hud.item_rect(&ui, TITLE).expect("the team's title");
        assert!(
            badge.x + badge.w <= title.x + 1.0
                && badge.y < title.y + title.h
                && title.y < badge.y + badge.h,
            "[{label}] badge at {badge:?}, title {title:?}"
        );
        if label == "stock" {
            assert!(
                (badge.x - 55.0).abs() < 1.0 && (badge.y - 9.0).abs() < 1.0,
                "[{label}] badge at {badge:?}"
            );
        }
        assert!(
            hud.item_rect(&ui, HAMMER).is_none(),
            "[{label}] no hammer with the team idle"
        );
        hud.update(&ui, model(&ui, Some(5)));
        hud.tick(0.2);
        let list = hud.draw(&mut ui, Viewport::new(W, H));
        save(
            &raster::rasterize(&list, &ui.textures, W, H, [40, 60, 72, 255]),
            label,
            "crew-repair",
        );
        let r = hud
            .item_rect(&ui, HAMMER)
            .expect("the hammer while the team works");
        assert!(
            label != "stock" || near(r, Rect::new(291.0, 92.0, 32.0, 64.0)),
            "[{label}] hammer at {r:?}"
        );
        let a = turn(&list, r).expect("the hammer turned");
        hud.tick(0.4);
        let list = hud.draw(&mut ui, Viewport::new(W, H));
        let b = turn(&list, r).expect("the hammer turned");
        assert!(
            (a - b).abs() > 10.0,
            "[{label}] the hammer swings: {a} -> {b}"
        );
        hud.update(&ui, model(&ui, None));
        hud.draw(&mut ui, Viewport::new(W, H));
        assert!(hud.item_rect(&ui, HAMMER).is_none(), "[{label}] idle again");
    });
}

/// The dark `BB00` panels (black, `TexFmt=0x5`: alpha in 4 bits) let `1 - round(15 a) /
/// 15` of the page's background through: in stock (alpha 127, 7/15) 8/15, as the
/// observer's eight crew screens read them (2026-12-15: 0.533 of the background, not the
/// 0.502 of alpha 127/255).
#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_ui_crew_team_box_fills() {
    data::par_data_sets(|label, vfs| {
        let mut ui = Ui::load(vfs, "en", CanvasPolicy::Auto).expect("layout");
        let mut hud = Hud::new(&ui);
        hud.update(&ui, model(&ui, None));
        let list = hud.draw(&mut ui, Viewport::new(W, H));
        let r = hud.item_rect(&ui, LOWER_PANEL).expect("the lower panel");
        let mut bare = list.clone();
        bare.cmds
            .retain(|c| !matches!(c, DrawCmd::Image { dst, .. } if near(*dst, r)));
        assert_eq!(bare.cmds.len() + 1, list.cmds.len(), "[{label}] one swatch");
        let with = raster::rasterize(&list, &ui.textures, W, H, [0, 0, 0, 255]);
        let without = raster::rasterize(&bare, &ui.textures, W, H, [0, 0, 0, 255]);
        let (mut a, mut b) = (0.0f64, 0.0f64);
        for y in (r.y + 20.0) as u32..(r.y + 60.0) as u32 {
            for x in (r.x + 20.0) as u32..(r.x + 120.0) as u32 {
                let k = ((y * W + x) * 4) as usize;
                for c in 0..3 {
                    a += f64::from(with.pixels[k + c]);
                    b += f64::from(without.pixels[k + c]);
                }
            }
        }
        let file = opensh_ui::assets::material_file(
            ui.tree.layout.items[ui.tree.node(LOWER_PANEL).expect("panel")].materials[0]
                .as_ref()
                .expect("its picture")
                .path
                .as_str(),
        );
        let texture = opensh_ui::assets::decode_tga(
            ui.vfs
                .read(&opensh_vfs::normalise(file))
                .expect("the swatch"),
        )
        .expect("decoded");
        let alpha = f64::from(texture.rgba[3]);
        let expected = 1.0 - (alpha * 15.0 / 255.0).round() / 15.0;
        if label == "stock" {
            assert_eq!(expected, 8.0 / 15.0, "[{label}] alpha {alpha}");
        }
        let share = a / b;
        assert!(
            (share - expected).abs() < 0.01,
            "[{label}] the panel lets {share:.3} of the background through, {expected:.3} expected"
        );
    });
}
