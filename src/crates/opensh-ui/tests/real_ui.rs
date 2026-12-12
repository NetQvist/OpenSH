//! Real-data tests for the 2D interface (ADR 0004). Ignored by default; run with
//! `cargo test -p opensh-ui --release -- --ignored --nocapture real_ui`.

use std::path::{Path, PathBuf};

use opensh_ui::placement::{PageMode, Viewport, has_backdrop};
use opensh_ui::state::UiState;
use opensh_ui::tree::{Canvas, CanvasPolicy};
use opensh_ui::{Ui, raster};
use opensh_vfs::Vfs;

/// The configured data sets as (label, VFS). Empty (with a message) if none is set.
fn data_sets() -> Vec<(&'static str, Vfs)> {
    let mut out = Vec::new();
    for (label, var) in [
        ("stock", "OPENSH_DATA"),
        ("oae", "OPENSH_DATA_OAE"),
        ("gwx", "OPENSH_DATA_GWX"),
    ] {
        if let Some(root) = std::env::var_os(var) {
            let mut root = PathBuf::from(root);
            if root.is_relative() {
                root = Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../..")
                    .join(root);
            }
            out.push((label, Vfs::new([root]).expect("data root readable")));
        }
    }
    if out.is_empty() {
        eprintln!("skipped: set OPENSH_DATA (and optionally OPENSH_DATA_OAE/_GWX)");
    }
    out
}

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
        let expected_wide = match label {
            "stock" => 0,
            "oae" => 63,
            _ => 59,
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
