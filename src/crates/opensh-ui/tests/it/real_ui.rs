//! Real-data tests for the 2D interface. Ignored by default; run with
//! `cargo test -p opensh-ui --release -- --ignored --nocapture real_ui`.

use crate::common::data;

use crate::common::data::data_sets;
use opensh_ui::placement::{PageMode, Viewport, has_backdrop};
use opensh_ui::state::UiState;
use opensh_ui::tree::{Canvas, CanvasPolicy};
use opensh_ui::{Ui, raster};

/// Every listed page lays out and draws at 16:9 and 4:3; counts canvases and modes.
#[test]
#[ignore]
fn real_ui_all_pages() {
    for (label, vfs) in data_sets() {
        let t = std::time::Instant::now();
        let mut ui = Ui::load(vfs, "en", CanvasPolicy::Auto).expect("layout");
        let pages: Vec<usize> = ui.tree.page_list().map(|(n, _)| n).collect();
        let wide = pages
            .iter()
            .filter(|&&p| ui.tree.canvas(p) == Canvas::WIDE)
            .count();
        let hud = pages
            .iter()
            .filter(|&&p| PageMode::for_page(&ui.tree, p) == PageMode::Hud)
            .count();
        let backdrops = pages.iter().filter(|&&p| has_backdrop(&ui.tree, p)).count();
        let (mut cmds, mut placed) = (0, 0);
        for &p in &pages {
            for vp in [Viewport::new(1920, 1080), Viewport::new(1024, 768)] {
                let list = ui.draw(&[p], vp, &UiState::default(), &Default::default());
                cmds += list.cmds.len();
                placed += list.placed.len();
                for c in &list.placed {
                    assert!(c.rect.w.is_finite() && c.rect.h.is_finite(), "[{label}]");
                }
            }
        }
        println!(
            "[{label}] {} pages: {wide} on 1920x1080, {hud} HUD, {backdrops} with backdrop; \
             {cmds} draw commands, {placed} placed items, {:?}",
            pages.len(),
            t.elapsed()
        );
        assert_eq!(pages.len(), 87, "[{label}]");
        assert_eq!(hud, 8, "[{label}] HUD page names resolve");
        // One canvas per layout: every page of the packs' 1920x1080 layouts.
        let expected_wide = match label {
            "stock" => 0,
            _ => 87,
        };
        assert_eq!(wide, expected_wide, "[{label}]");
        // The main menu draws text and its background page draws a bitmap.
        let main = ui.tree.find_page("main").unwrap();
        let bg = ui.tree.find_page("background").unwrap();
        let list = ui.draw(
            &[bg, main],
            Viewport::new(640, 360),
            &UiState::default(),
            &Default::default(),
        );
        let img = raster::rasterize(&list, &ui.textures, 640, 360, [0, 0, 0, 255]);
        let lit = img.pixels.chunks_exact(4).filter(|p| p[0] > 40).count();
        assert!(lit > 640 * 360 / 10, "[{label}] main menu renders");
    }
}

/// Survey: per `Display` mode, item size against the cropped texture size (prints only).
#[test]
#[ignore]
fn real_ui_display_survey() {
    use std::collections::BTreeMap;
    for (label, vfs) in data_sets() {
        let mut ui = Ui::load(vfs, "en", CanvasPolicy::Auto).expect("layout");
        let mut stats: BTreeMap<u32, BTreeMap<&'static str, usize>> = BTreeMap::new();
        let mut examples: BTreeMap<u32, Vec<String>> = BTreeMap::new();
        for i in 0..ui.tree.layout.items.len() {
            let item = ui.tree.layout.items[i].clone();
            let Some(d) = item.display else { continue };
            let Some(r) = ui.tree.nodes[i].rect else {
                continue;
            };
            for m in item.materials.iter().flatten() {
                if m.path.to_ascii_lowercase().ends_with(".bik") {
                    continue;
                }
                let Some(t) = ui.textures.load(&ui.vfs, &m.path) else {
                    continue;
                };
                let tex = ui.textures.get(t).unwrap();
                let (tw, th) = (tex.width() as f32, tex.height() as f32);
                let (cw, ch) = m
                    .crop
                    .map_or((tw, th), |c| (c[2].abs() * tw, c[3].abs() * th));
                let cls = if (cw - r.w).abs() < 1.5 && (ch - r.h).abs() < 1.5 {
                    "equal"
                } else if cw >= r.w && ch >= r.h {
                    "src bigger"
                } else if cw <= r.w && ch <= r.h {
                    "src smaller"
                } else {
                    "mixed"
                };
                *stats.entry(d).or_default().entry(cls).or_default() += 1;
                let ex = examples.entry(d).or_default();
                if ex.len() < 14 {
                    let name = m.path.rsplit(['/', '\\']).next().unwrap_or("").to_string();
                    ex.push(
                        format!(
                            "{} {:?} {:?} item {}x{} tex {}x{} crop {:?} -> {cls}",
                            item.id,
                            item.kind,
                            item.name.as_deref().unwrap_or(""),
                            r.w,
                            r.h,
                            tw,
                            th,
                            m.crop,
                        ) + &format!(" {name}"),
                    );
                }
                break;
            }
        }
        println!("[{label}] {stats:?}");
        for (d, ex) in examples {
            if d == 0 || d == 2 {
                continue;
            }
            println!("[{label}] Display {d}:");
            for e in ex {
                println!("    {e}");
            }
        }
    }
}

/// Survey: `TextFlags` by kind with box sizes, `|` markup codes and format specifiers in
/// the strings (prints only).
#[test]
#[ignore]
fn real_ui_text_survey() {
    use std::collections::BTreeMap;
    for (label, vfs) in data_sets() {
        let ui = Ui::load(vfs, "en", CanvasPolicy::Auto).expect("layout");
        let mut flags: BTreeMap<(u32, String), (usize, f32, f32)> = BTreeMap::new();
        let mut ex: BTreeMap<u32, Vec<String>> = BTreeMap::new();
        for (i, item) in ui.tree.layout.items.iter().enumerate() {
            let Some(f) = item.text_flags else { continue };
            let r = ui.tree.nodes[i].rect.unwrap_or_default();
            let e = flags
                .entry((f, format!("{:?}", item.kind)))
                .or_insert((0, 0.0, 0.0));
            e.0 += 1;
            e.1 = e.1.max(r.h);
            e.2 += r.h;
            if f & !7 != 0 {
                let v = ex.entry(f & !7).or_default();
                if v.len() < 8 {
                    let text = item.text.and_then(|t| ui.strings.get(t)).unwrap_or("");
                    let text: String = text.chars().take(50).collect();
                    v.push(format!(
                        "{} {:?} {:?} {}x{} {:?}",
                        item.id,
                        item.kind,
                        item.name.as_deref().unwrap_or(""),
                        r.w,
                        r.h,
                        text
                    ));
                }
            }
        }
        for ((f, k), (n, maxh, sumh)) in &flags {
            println!(
                "[{label}] flags 0x{f:X} {k}: {n} items, max h {maxh}, mean h {:.0}",
                sumh / *n as f32
            );
        }
        for (f, v) in ex {
            println!("[{label}] high bits 0x{f:X}:");
            for e in v {
                println!("    {e}");
            }
        }
        let mut codes: BTreeMap<String, usize> = BTreeMap::new();
        let mut code_ex: BTreeMap<String, String> = BTreeMap::new();
        let mut fmts: BTreeMap<String, usize> = BTreeMap::new();
        for id in 0..6000u32 {
            let Some(s) = ui.strings.get(id) else {
                continue;
            };
            let b: Vec<char> = s.chars().collect();
            for (j, c) in b.iter().enumerate() {
                if *c == '|' {
                    let next = b.get(j + 1).copied();
                    let key = match next {
                        Some(n)
                            if n.is_ascii_uppercase()
                                && b.get(j + 2).is_none_or(|c| !c.is_ascii_lowercase()) =>
                        {
                            format!("|{n}")
                        }
                        Some('|') => "||".into(),
                        Some(_) => "|text".into(),
                        None => "| end".into(),
                    };
                    *codes.entry(key.clone()).or_default() += 1;
                    code_ex.entry(key).or_insert_with(|| {
                        format!("{id}: {}", s.chars().take(90).collect::<String>())
                    });
                }
                if *c == '%' {
                    let spec: String = b[j..].iter().take(8).collect::<String>();
                    let end = spec
                        .char_indices()
                        .skip(1)
                        .find(|(_, c)| c.is_ascii_alphabetic() || *c == '%')
                        .map_or(spec.len(), |(k, c)| k + c.len_utf8());
                    *fmts.entry(spec[..end].to_string()).or_default() += 1;
                }
            }
        }
        println!("[{label}] markup: {codes:?}");
        for (k, e) in code_ex {
            println!("    {k} e.g. {e}");
        }
        println!("[{label}] formats: {fmts:?}");
    }
}

/// The main menu's scrolling text lies on the paper strip at the bottom of the main page
/// (the strip ends at the 1024th canvas pixel, whatever the page's canvas) and is clipped
/// to it, on every data set, window size and scroll time.
#[test]
#[ignore]
fn real_ui_ticker_in_strip() {
    use opensh_app::profile::{ProfileId, ProfileSettings};
    use opensh_ui::draw::DrawCmd;
    use opensh_ui::placement::PagePlacement;
    for (label, vfs) in data_sets() {
        let mut ui = Ui::load(vfs, "en", CanvasPolicy::Auto).expect("layout");
        // The pages the profile puts back on the stock canvas, as the front end does.
        let id = match label {
            "stock" => ProfileId::Stock,
            "oae" => ProfileId::Oae,
            _ => ProfileId::Gwx,
        };
        let stock_pages = ProfileSettings::built_in(id)
            .get_list("UI", "StockPages")
            .map(|r| r.value)
            .unwrap_or_default();
        assert!(ui.tree.recentre_stock_pages(&stock_pages).is_empty());
        let pages: Vec<usize> = ["background", "main", "fore"]
            .iter()
            .map(|q| ui.tree.find_page(q).expect("page"))
            .collect();
        for (w, h) in [(1024, 768), (1280, 720), (1920, 1080), (2560, 1080)] {
            let vp = Viewport::new(w, h);
            let main = PagePlacement::new(&ui.tree, pages[1], vp, &Default::default());
            let strip_right = main.content.x + 1024.0 * main.scale;
            let mut shown = false;
            for t in [0.5, 5.0, 12.0, 40.0] {
                let mut state = UiState::default();
                state.tick(t);
                let list = ui.draw(&pages, vp, &state, &Default::default());
                for cmd in &list.cmds {
                    let DrawCmd::Image {
                        dst,
                        clip: Some(clip),
                        ..
                    } = cmd
                    else {
                        continue;
                    };
                    // The ticker's clip is the only one in these pages' bottom band.
                    if clip.y < main.content.y + 0.9 * main.content.h {
                        continue;
                    }
                    let eps = 0.5;
                    assert!(clip.x >= main.content.x - eps, "[{label} {w}x{h}] {clip:?}");
                    assert!(
                        clip.right() <= strip_right + eps,
                        "[{label} {w}x{h}] {clip:?}"
                    );
                    assert!(
                        clip.bottom() <= main.content.bottom() + eps,
                        "[{label} {w}x{h}] {clip:?}"
                    );
                    // Visible part of the glyph: inside the clip by construction.
                    let vis_w = dst.right().min(clip.right()) - dst.x.max(clip.x);
                    shown |=
                        vis_w > 0.0 && dst.y >= clip.y - eps && dst.bottom() <= clip.bottom() + eps;
                }
            }
            assert!(shown, "[{label} {w}x{h}] no ticker glyph on the strip");
        }
    }
}

/// The main menu as the game shows it (no mission running: GO TO GAME hidden): the entries
/// do not overlap, the version label lies inside the main page, on every data set and
/// window size. Screenshots go to `tools/local/ui/menu-main/<set>-<w>x<h>.jpg`.
#[test]
#[ignore]
fn real_ui_main_menu_entries_and_version() {
    use opensh_ui::placement::PagePlacement;
    use opensh_ui::screens::ScreenStack;
    use opensh_ui::screens::frontend::{MainMenu, strings};
    for (label, vfs) in data_sets() {
        let fe = data::front_end_data(&vfs, "en");
        let mut ui = Ui::load(vfs, "en", CanvasPolicy::Auto).expect("layout");
        let main_page = ui.tree.find_page("main").expect("main page");
        let stack = ScreenStack::new(&mut ui, fe, Box::new(MainMenu));
        let mut stack = stack;
        for (w, h) in [(1024, 768), (1280, 720), (1920, 1080)] {
            let vp = Viewport::new(w, h);
            let list = stack.draw(&mut ui, vp);
            let content = PagePlacement::new(&ui.tree, main_page, vp, &Default::default()).content;
            let screen = opensh_ui::tree::Rect::new(0.0, 0.0, w as f32, h as f32);
            let entries: Vec<(u32, opensh_ui::tree::Rect)> = [
                strings::GO_TO_GAME,
                strings::ACADEMY,
                strings::CAREER,
                strings::SINGLE_MISSION,
                strings::MULTIPLAYER,
                strings::MUSEUM,
                strings::OPTIONS,
                strings::CREDITS,
                strings::EXIT,
            ]
            .into_iter()
            .filter_map(|t| {
                let id = stack.item_by_text(&ui, t)?;
                let r = stack.item_rect(id, &ui)?;
                // Mods park unused entries off screen.
                let inside =
                    r.x >= 0.0 && r.y >= 0.0 && r.right() <= screen.w && r.bottom() <= screen.h;
                inside.then_some((t, r))
            })
            .collect();
            assert!(
                entries.len() >= 6,
                "[{label} {w}x{h}] {} entries",
                entries.len()
            );
            for (i, (ta, a)) in entries.iter().enumerate() {
                for (tb, b) in &entries[i + 1..] {
                    let overlap = a.right().min(b.right()) > a.x.max(b.x) + 0.5
                        && a.bottom().min(b.bottom()) > a.y.max(b.y) + 0.5;
                    assert!(
                        !overlap,
                        "[{label} {w}x{h}] entries {ta} and {tb} overlap: {a:?} {b:?}"
                    );
                }
            }
            let version = stack.item_named(&ui, "Version").expect("version label");
            let v = stack.item_rect(version, &ui).expect("version label placed");
            let eps = 0.5;
            assert!(
                v.x >= content.x - eps
                    && v.y >= content.y - eps
                    && v.right() <= content.right() + eps
                    && v.bottom() <= content.bottom() + eps,
                "[{label} {w}x{h}] version label {v:?} outside the page {content:?}"
            );
            let img = raster::rasterize(&list, &ui.textures, w, h, [0, 0, 0, 255]);
            let dir = data::repo_root().join("tools/local/ui/menu-main");
            std::fs::create_dir_all(&dir).expect("output folder");
            crate::common::save_image(&dir.join(format!("{label}-{w}x{h}.jpg")), &img)
                .expect("screenshot");
        }
    }
}

/// A page's background (`Back`, the page-sized picture) fills the page's canvas in every
/// set: 1024x768 in stock, 1920x1080 on the mods' pages, which lay out on the wide canvas.
#[test]
#[ignore]
fn real_ui_page_backgrounds_fill_their_canvas() {
    for (label, vfs) in data_sets() {
        let ui = Ui::load(vfs, "en", CanvasPolicy::Auto).expect("layout");
        let pages: Vec<usize> = ui.tree.page_list().map(|(n, _)| n).collect();
        let mut backs = 0;
        for p in pages {
            let canvas = ui.tree.canvas(p);
            for n in ui.tree.subtree(p) {
                let item = &ui.tree.layout.items[n];
                if item.name.as_deref() != Some("Back") {
                    continue;
                }
                let Some(r) = ui.tree.nodes[n].rect else {
                    continue;
                };
                backs += 1;
                let (w, h) = (r.w, r.h);
                let expected = if label == "stock" {
                    Canvas::STOCK
                } else {
                    Canvas::WIDE
                };
                assert_eq!((w, h), (expected.width, expected.height), "[{label}] {n}");
                assert_eq!(canvas, expected, "[{label}] page of item {n}");
            }
        }
        assert!(backs >= 7, "[{label}] {backs} backgrounds");
    }
}

/// OAE's navigation map carries pull-out handles (invisible handles whose templates lie
/// beyond the screen's edge, a sliver showing): all are found from the layout and bound,
/// and a click on each pulls its group by its pull and the next click pushes it back.
/// Stock and GWX have none.
#[test]
#[ignore]
fn real_ui_map_handles() {
    use opensh_ui::hud::slides::SlideKind;
    use opensh_ui::hud::{Hud, HudModel, Station};
    use opensh_ui::screens::Input;
    use opensh_ui::tree::Rect;
    data::par_data_sets(|label, vfs| {
        let mut ui = Ui::load(vfs, "en", CanvasPolicy::Auto).expect("layout");
        let mut hud = Hud::new(&ui);
        let mut pulls: Vec<_> = hud
            .slides()
            .list
            .iter()
            .filter(|s| s.kind == SlideKind::Click)
            .cloned()
            .collect();
        // In file order: front-most first (a clicked one comes to the front).
        pulls.sort_by_key(|s| s.node);
        println!("[{label}] {} pull-out handles", pulls.len());
        if label != "oae" {
            assert!(pulls.is_empty(), "[{label}] none: {pulls:?}");
            return;
        }
        assert_eq!(pulls.len(), 8, "[{label}] {pulls:?}");
        hud.update(
            &ui,
            HudModel {
                station: Station::NavigationMap,
                ..Default::default()
            },
        );
        // The packs' canvas at its own size: one screen pixel per layout pixel.
        let view = Viewport::new(1920, 1080);
        let screen = Rect::new(0.0, 0.0, 1920.0, 1080.0);
        hud.draw(&mut ui, view);
        // A point on the handle's part on the screen that no pull-out in front of it covers
        // (OAE's map templates overlap along the top edge): those earlier in the file, and
        // those clicked before, which came to the front.
        let spot = |hud: &Hud, ui: &Ui, node: usize, r: Rect| {
            let on = r
                .intersect(&screen)
                .expect("the handle shows on the screen");
            let covers: Vec<Rect> = pulls
                .iter()
                .filter(|o| o.node < node)
                .flat_map(|o| ui.tree.subtree(o.node))
                .filter_map(|n| hud.item_rect(ui, ui.tree.layout.items[n].id))
                .collect();
            (0..16)
                .flat_map(|i| (0..4).map(move |j| (i, j)))
                .map(|(i, j)| {
                    (
                        on.x + on.w * (i as f32 + 0.5) / 16.0,
                        on.y + on.h * (j as f32 + 0.5) / 4.0,
                    )
                })
                .find(|&(x, y)| !covers.iter().any(|c| c.contains(x, y)))
                .expect("an uncovered spot")
        };
        let click = |hud: &mut Hud, ui: &mut Ui, (x, y): (f32, f32)| {
            hud.handle(ui, &Input::PointerDown { x, y });
            hud.handle(ui, &Input::PointerUp { x, y });
            hud.draw(ui, view);
        };
        for s in &pulls {
            assert!(s.pull != (0.0, 0.0), "[{label}] {s:?}");
            let shut = hud.item_rect(&ui, s.id).expect("placed");
            let at = spot(&hud, &ui, s.node, shut);
            click(&mut hud, &mut ui, at);
            let open = hud.item_rect(&ui, s.id).expect("placed");
            let moved = (open.x - shut.x, open.y - shut.y);
            println!("[{label}] {:?}: pulled by {moved:?}", s.id);
            assert!(
                (moved.0 - s.pull.0).abs() < 0.5 && (moved.1 - s.pull.1).abs() < 0.5,
                "[{label}] {:?}: {moved:?} against {:?}",
                s.id,
                s.pull
            );
            let at = spot(&hud, &ui, s.node, open);
            click(&mut hud, &mut ui, at);
            let back = hud.item_rect(&ui, s.id).expect("placed");
            assert!(
                (back.x - shut.x).abs() < 0.5 && (back.y - shut.y).abs() < 0.5,
                "[{label}] {:?}: back at {back:?}, was {shut:?}",
                s.id
            );
        }
    });
}
