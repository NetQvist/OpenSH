//! The damage page on real data: the four boat types' damage cfgs parse, the crew
//! screen's overlay templates bind, a damaged Type VII draws its compartment, flooding and
//! equipment overlays from the cfg, a click on the small silhouette sends the team, and the
//! countdowns and the icons beside them are placed. A screenshot per data set goes to
//! `tools/local/ui-hud/<set>-damage-crew.png` (repository root). Ignored by default; run
//! with `cargo test -p opensh-ui --release --test real_ui_damage -- --ignored --nocapture`.

use crate::common::data;

use opensh_ui::draw::DrawCmd;
use opensh_ui::hud::damage::{BOAT_TYPES, DamageLayout, cfg_path};
use opensh_ui::hud::{
    CompartmentModel, CrewModel, DamageCommand, DamageCompartmentModel, DamageModel,
    DamageSystemModel, Hud, HudModel, Station,
};
use opensh_ui::placement::Viewport;
use opensh_ui::screens::Input;
use opensh_ui::tree::CanvasPolicy;
use opensh_ui::{Ui, raster};

const W: u32 = 1920;
const H: u32 = 1080;

#[test]
#[ignore]
fn real_ui_damage_cfgs_parse() {
    for (label, vfs) in data::data_sets() {
        for t in 0..BOAT_TYPES {
            let bytes = vfs.read(&cfg_path(t)).expect("damage cfg");
            let l = DamageLayout::parse_bytes(&bytes);
            println!(
                "[{label}] damage_{t}: {} compartments, {} icons, {} flooding, {} equipment \
                 sprites, clocks {}/{}, clock icons {}/{}",
                l.compartments.len(),
                l.icons.len(),
                l.flooding.len(),
                l.systems.len(),
                l.repair_clocks.len(),
                l.flood_clocks.len(),
                l.repair_icons.len(),
                l.flood_icons.len()
            );
            // Types II and XXI show seven locations (the II has no stern torpedo room).
            let n = if t == 0 || t == 3 { 7 } else { 8 };
            assert!(l.compartments.len() >= n, "[{label}] {t}");
            assert!(l.icons.len() >= n && l.flooding.len() >= n, "[{label}] {t}");
            assert!(l.systems.len() >= 20, "[{label}] {t}");
            // Every clock has its icon place beside it.
            assert!(
                l.repair_icons.len() >= n && l.flood_icons.len() >= n,
                "[{label}] {t}: clock icons"
            );
            for (clocks, icons) in [
                (&l.repair_clocks, &l.repair_icons),
                (&l.flood_clocks, &l.flood_icons),
            ] {
                for k in clocks.keys() {
                    assert!(icons.contains_key(k), "[{label}] {t}: icon of clock {k}");
                }
            }
            for s in l.compartments.values().chain(l.icons.values()) {
                assert_eq!(s.pictures.len(), 11, "[{label}] {t}");
            }
            // The pictures exist (a few mod paths point at art the set lacks: reported).
            let paths: Vec<&str> = l
                .compartments
                .values()
                .chain(l.icons.values())
                .chain(l.flooding.values())
                .chain(
                    l.systems
                        .values()
                        .flat_map(|s| s.variants.iter().map(|v| &v.1)),
                )
                .flat_map(|s| s.pictures.iter().map(|p| p.path.as_str()))
                .collect();
            let missing: Vec<&str> = paths.iter().copied().filter(|p| !vfs.exists(p)).collect();
            if !missing.is_empty() {
                println!("[{label}] damage_{t}: missing pictures {missing:?}");
            }
            assert!(
                missing.len() * 10 <= paths.len(),
                "[{label}] {t} {missing:?}"
            );
        }
    }
}

fn model() -> HudModel {
    let c = |name: &str| CompartmentModel {
        name: name.into(),
        efficiency: 1.0,
        crew: vec![1, 1],
        ..CompartmentModel::default()
    };
    let d = |id: u8, level: u8, flooding: f32| DamageCompartmentModel {
        id,
        level,
        flooding,
        repair_time: (level > 0).then_some(754.0),
        clock_time: (level > 0).then_some(754.0),
        flood_time: (flooding > 0.0).then_some(1300.0),
        destroyed: false,
        ..DamageCompartmentModel::default()
    };
    HudModel {
        station: Station::Crew,
        crew: Some(CrewModel {
            date: "May 1, 1941".into(),
            boat: "U-99 TypeVIIB".into(),
            hull_integrity: 0.8,
            boat_type: 1,
            tower: None,
            guns: Vec::new(),
            labels: Vec::new(),
            compartments: vec![
                c("command room"),
                c("diesel engines"),
                c("damage control team"),
            ],
        }),
        damage: Some(DamageModel {
            boat_type: 1,
            compartments: vec![d(2, 1, 0.0), d(3, 3, 0.4), d(8, 2, 0.1)],
            systems: vec![
                DamageSystemModel {
                    slot: 9,
                    status: 2,
                    health: 0.2,
                    fitted: None,
                    ..DamageSystemModel::default()
                },
                DamageSystemModel {
                    slot: 19,
                    status: 1,
                    health: 0.6,
                    fitted: None,
                    ..DamageSystemModel::default()
                },
            ],
            team: Some(3),
            team_order: None,
            team_available: true,
            team_power: 1.0,
            estimate_hours: false,
        }),
        ..HudModel::default()
    }
}

#[test]
#[ignore]
fn real_ui_damage_page() {
    for (label, vfs) in data::data_sets() {
        let mut ui = Ui::load(vfs, "en", CanvasPolicy::Auto).expect("layout");
        let mut hud = Hud::new(&ui);
        let m = model();
        hud.update(&ui, m.clone());
        let list = hud.draw(&mut ui, Viewport::new(W, H));
        // The overlays draw the cfg's pictures (`comp-7`, `fludin-7`, `ssistem`).
        let drawn: Vec<String> = list
            .cmds
            .iter()
            .filter_map(|c| match c {
                DrawCmd::Image { texture, .. } => ui.textures.get(*texture).map(|t| t.path.clone()),
                _ => None,
            })
            .map(|p| p.to_ascii_lowercase())
            .collect();
        for want in ["comp-7", "fludin-7", "repar7_1", "ssistem", "icons"] {
            assert!(
                drawn.iter().any(|p| p.contains(want)),
                "[{label}] {want} not drawn"
            );
        }
        let img = raster::rasterize(&list, &ui.textures, W, H, [40, 60, 72, 255]);
        let dir = data::repo_root().join("tools/local/ui-hud");
        std::fs::create_dir_all(&dir).expect("output folder");
        crate::common::save_image(&dir.join(format!("{label}-damage-crew.png")), &img)
            .expect("screenshot");
        // A click on the stern torpedo room of the small silhouette sends the team there.
        let icon = opensh_formats::menu::ItemId(0x27A6_0009);
        let r = hud.item_rect(&ui, icon).expect("repair icon drawn");
        let (x, y) = (r.x + r.w * 0.5, r.y + r.h * 0.5);
        for i in [
            Input::PointerMoved { x, y },
            Input::PointerDown { x, y },
            Input::PointerUp { x, y },
        ] {
            hud.handle(&ui, &i);
        }
        assert_eq!(
            hud.take_damage_commands(),
            vec![DamageCommand::AssignTeam(Some(8))],
            "[{label}]"
        );
        // The icons beside the clocks: the command room repairs (no water), the diesel
        // room repairs and floods; the radio room has no clock, so no icon.
        let icon = |low: u32| hud.item_rect(&ui, opensh_formats::menu::ItemId(0x6700_0000 | low));
        assert!(icon(0x36A).is_some(), "[{label}] command room repair icon");
        assert!(
            icon(0x37A).is_none(),
            "[{label}] command room flooding icon"
        );
        assert!(
            icon(0x36B).is_some() && icon(0x37B).is_some(),
            "[{label}] diesels"
        );
        assert!(
            icon(0x369).is_none() && icon(0x379).is_none(),
            "[{label}] radio room"
        );
        let clocks = hud.damage_clocks(&ui, Viewport::new(W, H));
        println!("[{label}] clocks: {clocks:?}");
        assert!(clocks.iter().any(|c| c.text == "12:34" && !c.flooding));
        assert!(clocks.iter().any(|c| c.flooding));
        assert!(clocks.iter().all(|c| c.rect.x > 0.0 && c.rect.y > 0.0));
        // Placed like the overlays: inside the drawn cutaway.
        let cut = hud
            .item_rect(&ui, opensh_formats::menu::ItemId(0x27A1_0001))
            .expect("cutaway drawn");
        assert!(
            clocks
                .iter()
                .all(|c| c.rect.x >= cut.x && c.rect.right() <= cut.right() + 1.0),
            "[{label}] {cut:?}"
        );
    }
}

/// The damage team's silhouette panel (`0x67000329`, `Repar*.tga`): stock and OAE give it
/// `MatFlags=0x0`, so its pictures load opaque (the transparent ground shows its light
/// colour, as on the observer's crew screens, 2026-12-15); GWX sets the alpha bit and keeps
/// the alpha.
#[test]
#[ignore]
fn real_ui_damage_silhouette_panel_opacity() {
    use opensh_formats::menu::ItemId;
    use opensh_ui::assets::OPAQUE_PREFIX;
    data::par_data_sets(|label, vfs| {
        let mut ui = Ui::load(vfs, "en", CanvasPolicy::Auto).expect("layout");
        let n = ui.tree.node(ItemId(0x6700_0329)).expect("silhouette panel");
        let item = &ui.tree.layout.items[n];
        let opaque = item.mat_flags.is_some_and(|f| f & 1 == 0);
        assert_eq!(
            opaque,
            label != "gwx",
            "[{label}] MatFlags {:?}",
            item.mat_flags
        );
        let paths: Vec<String> = item
            .materials
            .iter()
            .flatten()
            .map(|m| m.path.clone())
            .collect();
        assert!(!paths.is_empty(), "[{label}]");
        for p in paths {
            assert_eq!(p.starts_with(OPAQUE_PREFIX), opaque, "[{label}] {p}");
            let id = ui
                .textures
                .load(&ui.vfs, &p)
                .unwrap_or_else(|| panic!("[{label}] {p}"));
            let t = ui.textures.get(id).expect("texture");
            let min = t.levels[0]
                .pixels
                .chunks_exact(4)
                .map(|px| px[3])
                .min()
                .unwrap_or(0);
            if opaque {
                assert_eq!(min, 255, "[{label}] {p}: opaque");
            } else {
                assert!(min < 255, "[{label}] {p}: keeps its alpha");
            }
        }
    });
}

/// Every boat type with every location damaged and taking water and every piece of
/// equipment damaged.
fn all_damaged(boat_type: usize) -> HudModel {
    let mut m = model();
    if let Some(c) = m.crew.as_mut() {
        c.boat_type = boat_type;
    }
    m.damage = Some(DamageModel {
        boat_type,
        compartments: (0..=10u8)
            .map(|id| DamageCompartmentModel {
                id,
                level: 1 + id % 3,
                flooding: if (1..=8).contains(&id) { 0.6 } else { 0.0 },
                repair_time: Some(754.0),
                clock_time: Some(754.0),
                flood_time: (1..=8).contains(&id).then_some(1300.0),
                destroyed: false,
                ..DamageCompartmentModel::default()
            })
            .collect(),
        systems: (0..64u16)
            .map(|slot| DamageSystemModel {
                slot,
                status: 1,
                health: 0.5,
                fitted: None,
                ..DamageSystemModel::default()
            })
            .collect(),
        team: Some(3),
        team_order: None,
        team_available: true,
        team_power: 1.0,
        estimate_hours: false,
    });
    m
}

/// The damage overlays sit on the cutaway on every set, boat type and screen shape: the
/// compartment and flooding overlays and the countdowns inside the drawn cutaway, the
/// equipment marks on it or at most a strip's height above (masts), the repair icons on the small silhouette.
/// OAE's and GWX's crew pages are on the 1920 × 1080 canvas while the damage cfgs are
/// y-up on the 768-high one (the observer, 2026-12-18: OAE's overlays drew at the page's
/// top). Stills go to `tools/local/ui-hud/crewdamage/<set>-type<t>-<w>x<h>.png`.
#[test]
#[ignore]
fn real_ui_damage_overlays_on_the_cutaway() {
    use opensh_formats::menu::ItemId;
    let dir = data::repo_root().join("tools/local/ui-hud/crewdamage");
    std::fs::create_dir_all(&dir).expect("output folder");
    data::par_data_sets(|label, vfs| {
        let mut ui = Ui::load(vfs, "en", CanvasPolicy::Auto).expect("layout");
        for (w, h) in [(1920, 1080), (1440, 1080)] {
            for t in 0..BOAT_TYPES {
                let mut hud = Hud::new(&ui);
                let m = all_damaged(t);
                hud.update(&ui, m.clone());
                let list = hud.draw(&mut ui, Viewport::new(w, h));
                let img = raster::rasterize(&list, &ui.textures, w, h, [40, 60, 72, 255]);
                crate::common::save_image(&dir.join(format!("{label}-type{t}-{w}x{h}.png")), &img)
                    .expect("still");
                let what = format!("[{label}] type {t} {w}x{h}");
                let cut = hud
                    .item_rect(&ui, ItemId(0x27A1_0001))
                    .unwrap_or_else(|| panic!("{what}: cutaway drawn"));
                // Equipment marks may stand above the strip (masts; the Type XXI's
                // `[SUBS25]` lies wholly above it on every set): within a strip's height
                // over it.
                let inside = |r: &opensh_ui::tree::Rect, mast: bool| {
                    let top = if mast { cut.y - cut.h } else { cut.y };
                    r.x >= cut.x - 1.0
                        && r.right() <= cut.right() + 1.0
                        && r.y >= top - 1.0
                        && r.bottom() <= cut.bottom() + 1.0
                };
                let mut seen = 0;
                for (base, mast) in [
                    (0x27A5_0000u32, false),
                    (0x27A7_0000, false),
                    (0x27A8_0000, true),
                ] {
                    for low in 1..=64u32 {
                        if let Some(r) = hud
                            .item_rect(&ui, ItemId(base | low))
                            .filter(|r| r.w >= 1.0 && r.h >= 1.0)
                        {
                            seen += 1;
                            assert!(
                                inside(&r, mast),
                                "{what}: {:#x} at {r:?}, cutaway {cut:?}",
                                base | low
                            );
                        }
                    }
                }
                assert!(seen >= 14, "{what}: {seen} overlays drawn");
                // The icons beside the clocks, on the cutaway.
                let mut icons = 0;
                for low in (0x369..=0x370u32).chain(0x379..=0x380) {
                    if let Some(r) = hud.item_rect(&ui, ItemId(0x6700_0000 | low)) {
                        icons += 1;
                        assert!(inside(&r, false), "{what}: icon {low:#x} at {r:?}");
                    }
                }
                let rooms = if t == 0 || t == 3 { 7 } else { 8 };
                assert!(icons >= 2 * rooms, "{what}: {icons} clock icons drawn");
                let clocks = hud.damage_clocks(&ui, Viewport::new(w, h));
                assert!(!clocks.is_empty(), "{what}: clocks");
                for c in &clocks {
                    assert!(
                        inside(&c.rect, false),
                        "{what}: clock {c:?}, cutaway {cut:?}"
                    );
                }
                // The repair icons on the small silhouette.
                let sil = hud
                    .item_rect(&ui, ItemId(0x6700_0329))
                    .unwrap_or_else(|| panic!("{what}: silhouette drawn"));
                for low in 1..=11u32 {
                    if let Some(r) = hud.item_rect(&ui, ItemId(0x27A6_0000 | low)) {
                        assert!(
                            r.x >= sil.x - 1.0
                                && r.right() <= sil.right() + 1.0
                                && r.y >= sil.y - 1.0
                                && r.bottom() <= sil.bottom() + 1.0,
                            "{what}: icon {low} at {r:?}, silhouette {sil:?}"
                        );
                    }
                }
            }
        }
    });
}
