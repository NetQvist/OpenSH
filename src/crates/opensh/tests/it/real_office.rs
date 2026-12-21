//! The career office and the new-career chart on the three data sets (`#[ignore]`;
//! `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX`): the chart marks the year's bases
//! and flotillas by the profile's `[CAREER CHART]` projection (stock checked against the
//! observed 1939 chart), the office's and the desk's hotspots show their tooltips beside
//! the pointer once it has rested there past the tooltip's wait. Headless stills in `tools/local/office/<set>-*.png` (repository root).
//! Run with `python tools/test.py area office`.

use opensh::menu::{FrontEnd, MenuStep, MenuTarget, realism_model};
use opensh_formats::menu::ItemId;
use opensh_ui::draw::{DrawCmd, DrawList};
use opensh_ui::screens::Input;
use opensh_vfs::Vfs;

fn open(var: &str) -> Option<(FrontEnd, (u32, u32))> {
    let root = opensh_testkit::data_root(var)?;
    let vfs = Vfs::new([root.clone()]).expect("data root");
    let model = realism_model(&vfs);
    let id = opensh::profile::SetRules::detect(&vfs).profile;
    let front = FrontEnd::open(&[root], opensh::config::defaults(&model), model, false, id)
        .expect("front end");
    // The page's own canvas: stock 1024x768, the packs' career pages 1920x1080.
    let size = if var == "OPENSH_DATA" {
        (1024, 768)
    } else {
        (1920, 1080)
    };
    Some((front, size))
}

fn click(front: &mut FrontEnd, t: MenuTarget, size: (u32, u32)) {
    front
        .step(&MenuStep::Click(t.clone()), size.0, size.1)
        .unwrap_or_else(|e| panic!("{t:?}: {e:#}"));
}

fn shot(front: &mut FrontEnd, size: (u32, u32), name: &str) -> DrawList {
    let list = front.draw(size.0, size.1);
    let img =
        opensh_ui::raster::rasterize(&list, &front.ui.textures, size.0, size.1, [0, 0, 0, 255]);
    let dir = opensh_testkit::repo_root().join("tools/local/office");
    std::fs::create_dir_all(&dir).expect("output folder");
    opensh_app::image_io::save_image(&dir.join(format!("{name}.png")), &img).expect("still");
    list
}

/// The visible chart circles' centres (screen pixels).
fn circles(front: &mut FrontEnd, size: (u32, u32)) -> Vec<(f32, f32)> {
    let _ = front.draw(size.0, size.1);
    let ids: Vec<ItemId> = (0..front.ui.tree.layout.items.len())
        .filter(|&n| {
            let it = &front.ui.tree.layout.items[n];
            it.name.as_deref() == Some("Fl1")
                && it.kind == opensh_formats::menu::ItemKind::BitmapArray
                && (it.id.0 >> 24) == 0x64
        })
        .map(|n| front.ui.tree.layout.items[n].id)
        .collect();
    ids.into_iter()
        .filter_map(|id| front.stack.item_center(id, &front.ui))
        .collect()
}

fn hover(front: &mut FrontEnd, size: (u32, u32), name: &str) -> (f32, f32) {
    let _ = front.draw(size.0, size.1);
    let id = front
        .stack
        .item_named(&front.ui, name)
        .unwrap_or_else(|| panic!("no {name}"));
    let (x, y) = front.stack.item_center(id, &front.ui).expect("drawn");
    front.handle(Input::PointerMoved { x, y });
    (x, y)
}

/// Rests the pointer where [`hover`] put it: a draw records the control under it, then the
/// time passes the tooltip's wait and fade-in (`opensh_ui::tooltip`, 0.5 + 0.2 s; it stays
/// until 7.5 s).
fn rest(front: &mut FrontEnd, size: (u32, u32)) {
    let _ = front.draw(size.0, size.1);
    front.handle(Input::Tick(1.0));
}

/// Checks that `tip` carries the pointer tooltip `plain` lacks: the layout's `Tool tip`
/// group, drawn as its `Tip box` picture's pieces (one box, from the box's texture,
/// nine-sliced) followed by its `Tip text` glyphs (pictures from the font inside the box).
fn assert_tooltip(front: &mut FrontEnd, plain: &DrawList, tip: &DrawList, label: &str) {
    assert!(
        front.ui.tooltip_boxes(plain).is_empty(),
        "{label}: no tooltip before the rest"
    );
    let boxes = front.ui.tooltip_boxes(tip);
    assert_eq!(boxes.len(), 1, "{label}: one tooltip box");
    let corner = boxes[0].0;
    let (start, texture) = tip
        .cmds
        .iter()
        .enumerate()
        .find_map(|(i, c)| match c {
            DrawCmd::Image { texture, dst, .. } if *dst == corner => Some((i, *texture)),
            _ => None,
        })
        .expect("the box's corner piece");
    // The box's pieces, then the text's glyphs within the box.
    let mut frame = corner;
    let mut pieces = 0;
    let mut glyphs = 0;
    for c in &tip.cmds[start..] {
        let DrawCmd::Image {
            texture: t, dst, ..
        } = c
        else {
            break;
        };
        if *t == texture && glyphs == 0 {
            pieces += 1;
            let (x1, y1) = (
                (frame.x + frame.w).max(dst.x + dst.w),
                (frame.y + frame.h).max(dst.y + dst.h),
            );
            frame.x = frame.x.min(dst.x);
            frame.y = frame.y.min(dst.y);
            frame.w = x1 - frame.x;
            frame.h = y1 - frame.y;
        } else if *t != texture && frame.contains(dst.x + dst.w / 2.0, dst.y + dst.h / 2.0) {
            glyphs += 1;
        } else {
            break;
        }
    }
    println!("{label}: tooltip {pieces} box pieces, {glyphs} text glyphs, box {frame:?}");
    assert_eq!(pieces, 9, "{label}: the tip box's nine pieces");
    assert!(glyphs > 0, "{label}: the tip text");
}

#[test]
#[ignore]
fn real_office_chart_markers_and_tooltips() {
    for (var, label) in [
        ("OPENSH_DATA", "stock"),
        ("OPENSH_DATA_OAE", "oae"),
        ("OPENSH_DATA_GWX", "gwx"),
    ] {
        let Some((mut front, size)) = open(var) else {
            eprintln!("skipped: {var} not set");
            continue;
        };
        // CAREER, Accept, NEW CAREER.
        click(&mut front, MenuTarget::Text(3), size);
        click(&mut front, MenuTarget::Text(212), size);
        click(&mut front, MenuTarget::Id(0x0300_0001), size);
        assert_eq!(front.stack.current(), "new career", "{label}");
        shot(&mut front, size, &format!("{label}-new-career-first-year"));
        let c = circles(&mut front, size);
        println!("{label}: first year's base circles {c:?}");
        assert!(!c.is_empty(), "{label}: bases marked");
        for &(x, y) in &c {
            assert!(
                x > 0.0 && y > 0.0 && x < size.0 as f32 && y < size.1 as f32,
                "{label}: on screen"
            );
        }
        if label == "stock" {
            // The observed 1939 chart (canvas = screen at 1024x768): Kiel (919, 348), Wilhelmshaven (882, 367).
            assert_eq!(c.len(), 2, "stock 1939: two bases");
            for obs in [(919.0, 348.0), (882.0, 367.0)] {
                let d = c
                    .iter()
                    .map(|p| ((p.0 - obs.0).powi(2) + (p.1 - obs.1).powi(2)).sqrt())
                    .fold(f32::MAX, f32::min);
                assert!(d < 12.0, "stock: a circle within 12 px of {obs:?} ({d:.1})");
            }
        }
        // The next year: the year list's right end steps it.
        let _ = front.draw(size.0, size.1);
        let year = ItemId(0x6400_0009);
        let next = front.stack.item_rect(year, &front.ui).and_then(|r| {
            let n = front.ui.tree.node(year)?;
            opensh_ui::widgets::list(&front.ui.tree.layout.items[n], r, 1.0).next
        });
        if let Some(r) = next {
            let (x, y) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
            let _ = front.stack.click_at(&mut front.ui, x, y);
            shot(&mut front, size, &format!("{label}-new-career-next-year"));
            let c2 = circles(&mut front, size);
            println!("{label}: next year's base circles {c2:?}");
            if label == "stock" {
                assert_eq!(c2.len(), 3, "stock 1940: Brest, Lorient, St. Nazaire");
            }
        }
        // Start: the office; the wall map's tooltip.
        click(&mut front, MenuTarget::Text(4010), size);
        assert_eq!(front.stack.current(), "career office", "{label}");
        let plain = front.draw(size.0, size.1);
        hover(&mut front, size, "Mission");
        rest(&mut front, size);
        let tip = shot(&mut front, size, &format!("{label}-office-mission-tooltip"));
        assert_tooltip(&mut front, &plain, &tip, label);
        // The desk: TRANSFER on the telephone.
        click(&mut front, MenuTarget::Name("Logs".into()), size);
        assert_eq!(front.stack.current(), "logs", "{label}");
        let plain = front.draw(size.0, size.1);
        hover(&mut front, size, "Transfer");
        rest(&mut front, size);
        let tip = shot(&mut front, size, &format!("{label}-logs-transfer-tooltip"));
        assert_tooltip(&mut front, &plain, &tip, &format!("{label} TRANSFER"));
    }
}
