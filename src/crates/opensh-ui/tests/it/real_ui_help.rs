//! The help page and the credits page on real data (`documentation/ui/screens/help-credits.md`, "Help
//! page" and "Credits"): in every set the help file has its sections, every section button
//! of `Page help` names a section the file has and shows it, Close closes the page, and
//! every string the two pages show resolves; the credits page's scroll rolls OpenSH's own
//! credits through its box. Stills in `tools/local/credits/<set>-*.png` (repository root).

use crate::common::data;

use opensh_formats::menu::ItemId;
use opensh_ui::hud::Hud;
use opensh_ui::hud::help::{CLOSE, TITLE};
use opensh_ui::placement::Viewport;
use opensh_ui::screens::frontend::{CREDITS_SCROLL, Credits, strings as front};
use opensh_ui::screens::{Input, ScreenStack, own};
use opensh_ui::tree::CanvasPolicy;
use opensh_ui::{Ui, raster};

const W: u32 = 1024;
const H: u32 = 768;

fn save(list: &opensh_ui::draw::DrawList, ui: &Ui, name: &str) {
    let img = raster::rasterize(list, &ui.textures, W, H, [40, 46, 52, 255]);
    let dir = data::repo_root().join("tools/local/credits");
    std::fs::create_dir_all(&dir).expect("output folder");
    crate::common::save_image(&dir.join(format!("{name}.png")), &img).expect("still");
}

fn click(hud: &mut Hud, ui: &Ui, id: ItemId) {
    let r = hud.item_rect(ui, id).expect("placed");
    let (x, y) = (r.x + r.w * 0.5, r.y + r.h * 0.5);
    hud.handle(ui, &Input::PointerMoved { x, y });
    hud.handle(ui, &Input::PointerDown { x, y });
    hud.handle(ui, &Input::PointerUp { x, y });
}

#[test]
#[ignore]
fn real_ui_help_pages() {
    data::par_data_sets(|label, vfs| {
        for lang in ["en", "de"] {
            let mut ui = Ui::load(vfs.clone(), lang, CanvasPolicy::Auto).expect("layout");
            let help = ui.help.clone();
            assert!(help.tab > 0.0, "[{label} {lang}] tab length");
            assert!(!help.sections.is_empty(), "[{label} {lang}] sections");
            for s in &help.sections {
                assert!(!s.title.is_empty(), "[{label} {lang}] section title");
                assert!(!s.lines.is_empty(), "[{label} {lang}] {} lines", s.title);
            }
            assert!(!ui.menu_string(TITLE).is_empty(), "[{label} {lang}] title");
            let mut hud = Hud::new(&ui);
            assert!(hud.has_help(), "[{label}] Page help");
            let (buttons, close) = hud.help_buttons();
            // A button for every section of the file: the layout's (stock 4, the packs 8) and
            // the one added for GWX's ninth English section.
            assert_eq!(
                buttons.len(),
                help.sections.len(),
                "[{label}] section buttons"
            );
            let close = close.expect("Close");
            let item = |id: ItemId| {
                let n = ui.tree.node(id).expect("node");
                ui.tree.layout.items[n].clone()
            };
            // GWX's close is an icon; the others say CLOSE.
            if let Some(t) = item(close).text {
                assert_eq!(t, CLOSE, "[{label}] close label");
                assert!(!ui.menu_string(t).is_empty(), "[{label} {lang}] {t}");
            }
            for &(id, n) in &buttons {
                assert!(n <= help.sections.len(), "[{label} {lang}] section {n}");
                let Some(text) = item(id).text else {
                    // The added button: the section's own title, no string 3959.
                    assert!(n > 8, "[{label} {lang}] only the ninth lacks a string");
                    assert!(ui.strings.get(TITLE + n as u32).is_none());
                    hud.set_help(&ui, true);
                    assert_eq!(
                        hud.state().text(id),
                        Some(help.sections[n - 1].title.as_str())
                    );
                    hud.set_help(&ui, false);
                    continue;
                };
                assert_eq!(text, TITLE + n as u32, "[{label}] label of section {n}");
                assert!(!ui.menu_string(text).is_empty(), "[{label} {lang}] {text}");
            }
            hud.set_help(&ui, true);
            assert!(hud.help_open() && hud.help_section() == 1);
            let viewport = Viewport::new(W, H);
            let list = hud.draw(&mut ui, viewport);
            if lang == "en" {
                save(&list, &ui, &format!("{label}-help-1"));
            }
            let list_item = {
                let page = ui.tree.find_page("Page help").expect("page");
                opensh_ui::hud::find::id(&ui.tree, page, "Help list").expect("Help list")
            };
            for &(id, n) in buttons.iter().rev() {
                click(&mut hud, &ui, id);
                assert_eq!(hud.help_section(), n, "[{label} {lang}] section {n} shown");
                let shown = hud.state().text(list_item).unwrap_or("").to_string();
                assert_eq!(shown, help.sections[n - 1].lines.join("|"), "[{label}] {n}");
                let list = hud.draw(&mut ui, viewport);
                if lang == "en" || n == 1 {
                    save(&list, &ui, &format!("{label}-{lang}-help-{n}"));
                }
            }
            click(&mut hud, &ui, close);
            assert!(!hud.help_open(), "[{label}] closed");
        }
    });
}

/// The help page opens over a front-end screen on the table's `Help` key and closes again;
/// its buttons choose the sections (every set, English: GWX's ninth included).
#[test]
#[ignore]
fn real_ui_help_over_the_museum() {
    use opensh_ui::screens::museum::Museum;
    data::par_data_sets(|label, vfs| {
        let mut ui = Ui::load(vfs, "en", CanvasPolicy::Auto).expect("layout");
        let mut data = data::front_end_data(&ui.vfs, "en");
        data.help_keys = vec!["F1".to_string()];
        let mut s = ScreenStack::new(&mut ui, data, Box::new(Museum::default()));
        s.draw(&mut ui, Viewport::new(W, H));
        assert!(!s.help_open());
        s.handle(&mut ui, Input::Chord("F2".into()));
        assert!(!s.help_open(), "[{label}] another key");
        s.handle(&mut ui, Input::Chord("F1".into()));
        assert!(s.help_open(), "[{label}] F1 opens the help page");
        let list = s.draw(&mut ui, Viewport::new(W, H));
        let page = ui.tree.find_page("Page help").expect("page");
        let list_item = opensh_ui::hud::find::id(&ui.tree, page, "Help list").expect("list");
        let (buttons, _) = {
            let hud = Hud::new(&ui);
            hud.help_buttons()
        };
        assert_eq!(buttons.len(), ui.help.sections.len(), "[{label}]");
        save(&list, &ui, &format!("{label}-museum-help-1"));
        // Every section's button shows its text.
        for &(id, n) in buttons.iter().rev() {
            let rect = s.item_rect(id, &ui).expect("button placed");
            eprintln!("[{label}] button {n}: {rect:?}");
            let (x, y) = (rect.x + rect.w * 0.5, rect.y + rect.h * 0.5);
            for input in [
                Input::PointerMoved { x, y },
                Input::PointerDown { x, y },
                Input::PointerUp { x, y },
            ] {
                s.handle(&mut ui, input);
            }
            let shown = s.help_text(list_item).unwrap_or_default();
            assert_eq!(
                shown,
                ui.help.sections[n - 1].lines.join("|"),
                "[{label}] {n}"
            );
            let list = s.draw(&mut ui, Viewport::new(W, H));
            if n == buttons.len() {
                save(&list, &ui, &format!("{label}-museum-help-{n}"));
            }
        }
        s.handle(&mut ui, Input::Chord("F1".into()));
        assert!(!s.help_open(), "[{label}] F1 closes it");
        s.handle(&mut ui, Input::Chord("F1".into()));
        s.handle(&mut ui, Input::Key(opensh_ui::state::Key::Escape));
        assert!(!s.help_open(), "[{label}] Escape closes it");
        assert_eq!(s.current(), "museum", "[{label}] still on the museum");
    });
}

#[test]
#[ignore]
fn real_ui_help_credits() {
    data::par_data_sets(|label, vfs| {
        for lang in ["en", "de"] {
            let mut ui = Ui::load(vfs.clone(), lang, CanvasPolicy::Auto).expect("layout");
            assert!(
                !ui.menu_string(front::CREDITS).is_empty(),
                "[{label}] CREDITS"
            );
            let ours = ui.menu_string(own::CREDITS);
            assert!(ours.contains("OpenSH"), "[{label} {lang}] own credits");
            let data = data::front_end_data(&ui.vfs, lang);
            let mut s = ScreenStack::new(&mut ui, data, Box::new(Credits));
            assert_eq!(s.current(), "credits");
            let id = ItemId(CREDITS_SCROLL);
            assert_eq!(s.state().and_then(|st| st.text(id)), Some(ours.as_str()));
            s.draw(&mut ui, Viewport::new(W, H));
            let rect = s.item_rect(id, &ui).expect("scroll placed");
            // At the start the text is still below the box; a few seconds later it is in it.
            let glyphs_in = |list: &opensh_ui::draw::DrawList| {
                list.cmds
                    .iter()
                    .filter(|c| match c {
                        opensh_ui::draw::DrawCmd::Image {
                            dst,
                            clip: Some(clip),
                            ..
                        } => {
                            (clip.x - rect.x).abs() < 0.5
                                && (clip.bottom() - rect.bottom()).abs() < 0.5
                                && dst.y < rect.bottom()
                                && dst.bottom() > rect.y
                        }
                        _ => false,
                    })
                    .count()
            };
            let start = s.draw(&mut ui, Viewport::new(W, H));
            assert_eq!(
                glyphs_in(&start),
                0,
                "[{label}] nothing in the box at first"
            );
            s.handle(&mut ui, Input::Tick(12.0));
            let later = s.draw(&mut ui, Viewport::new(W, H));
            save(&later, &ui, &format!("{label}-{lang}-credits"));
            assert!(
                glyphs_in(&later) > 20,
                "[{label} {lang}] the credits roll in"
            );
        }
    });
}
