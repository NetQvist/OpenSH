//! Real-data tests of the game modes' screens (`documentation/game/front-end.md`,
//! "Naval academy" and "Museum"): the museum catalogue and page, the academy rules and certificate, on every
//! configured data set. Run from `src/` with
//! `cargo test -p opensh-ui --release --test it -- --ignored --nocapture real_ui_modes`.

use opensh_formats::menu::ItemId;
use opensh_ui::Ui;
use opensh_ui::placement::Viewport;
use opensh_ui::screens::ScreenStack;
use opensh_ui::screens::academy::{AcademyMenu, AcademyRules, ExamResult, Grade};
use opensh_ui::screens::museum::{self, Category, Museum, MuseumCatalog};
use opensh_ui::tree::CanvasPolicy;

use crate::common::data::{self, data_sets};

/// Every set's museum: countries, categories and classes with a model; the observed
/// lists of the stock game (`notes/observed/ui/museum.md`) hold: the German U-boats (eight
/// types, the VIIC from 1940), the American warships with the Bogue escort carrier from
/// 1942, the Norwegian list with the Flower corvette; Info texts in English.
#[test]
#[ignore]
fn real_ui_modes_museum_catalogue() {
    for (label, vfs) in data_sets() {
        let t = std::time::Instant::now();
        let c = MuseumCatalog::load(&vfs, "en");
        let names: Vec<&str> = c.nations.iter().map(|n| n.name.as_str()).collect();
        println!(
            "{label}: {} countries, {} classes in {:.1?}: {names:?}",
            c.nations.len(),
            c.class_count(),
            t.elapsed()
        );
        assert!(c.nations.len() >= 15, "{label}");
        // Grouped by roster folder, in its listing order (case-insensitive); props without a
        // museum log (icebergs) are not shown, the mods' logged "Environmental" exhibits are.
        let mut sorted = names.clone();
        sorted.sort_by_key(|n| n.to_lowercase());
        assert_eq!(names, sorted, "{label}: roster folder order");
        let icebergs: Vec<&str> = c
            .nations
            .iter()
            .flat_map(|n| &n.categories)
            .flat_map(|c| &c.classes)
            .map(|k| k.class.as_str())
            .filter(|k| k.to_ascii_lowercase().starts_with("iceberg"))
            .collect();
        assert!(
            icebergs.is_empty(),
            "{label}: no log, not shown: {icebergs:?}"
        );
        if label != "stock" {
            let env = c.nations.iter().find(|n| n.name == "Environmental");
            assert!(env.is_some(), "{label}: the logged floating dock and tug");
        }
        for n in &c.nations {
            for cat in &n.categories {
                assert!(!cat.classes.is_empty());
                for k in &cat.classes {
                    assert!(vfs.exists(&k.model), "{label}: {}", k.model);
                    assert!(!k.years.is_empty() && !k.name.is_empty());
                }
            }
        }
        let german = c
            .nations
            .iter()
            .find(|n| n.name == "German")
            .expect("German");
        let boats = german
            .categories
            .iter()
            .find(|c| c.category == Category::UBoats)
            .expect("German U-boats");
        let rows: Vec<(&str, &[i32])> = boats
            .classes
            .iter()
            .map(|k| (k.name.as_str(), k.years.as_slice()))
            .collect();
        println!("{label}: German U-boats {rows:?}");
        assert!(boats.classes.len() >= 8, "{label}");
        let american = c.nations.iter().find(|n| n.name == "American").expect("US");
        let order: Vec<Category> = american.categories.iter().map(|c| c.category).collect();
        println!("{label}: American categories {order:?}");
        let warships = &american.categories[0];
        assert_eq!(warships.category, Category::Warships, "{label}");
        let ships: Vec<&str> = warships.classes.iter().map(|k| k.name.as_str()).collect();
        println!("{label}: American warships {ships:?}");
        if label == "stock" {
            let vii = boats
                .classes
                .iter()
                .find(|k| k.class.eq_ignore_ascii_case("SSTypeVIIC"))
                .expect("VIIC");
            assert_eq!(vii.years, (1940..=1945).collect::<Vec<_>>());
            let bogue = warships
                .classes
                .iter()
                .find(|k| k.class.eq_ignore_ascii_case("CVEBogue"))
                .expect("Bogue");
            assert_eq!(bogue.name, "Bogue Escort Carrier");
            assert_eq!(bogue.years, vec![1942, 1943, 1944, 1945]);
            assert_eq!(ships[0], "Bogue Escort Carrier", "observed first row");
            let british = c.nations.iter().find(|n| n.name == "British").unwrap();
            let first: Vec<&str> = british.categories[0].classes[..10]
                .iter()
                .map(|k| k.name.as_str())
                .collect();
            println!("{label}: British warships {first:?}");
            assert_eq!(first[0], "King George V Battleship");
            assert_eq!(first[7], "Auxiliary Cruiser", "after the light cruisers");
            let norway = c.nations.iter().find(|n| n.name == "Norway").unwrap();
            let cats: Vec<Category> = norway.categories.iter().map(|c| c.category).collect();
            assert_eq!(cats, vec![Category::Warships, Category::Merchants]);
            let info = museum::info_text(&vfs, &vii.folder, "en");
            println!("{label}: VIIC info {info}");
            assert!(info.contains("Displacement"), "{label}");
        }
    }
}

/// The academy rules of every set (`notes/content/rules/career.md`, "[NAVAL_ACADEMY]"):
/// five courses of four rising levels, the bonus 1000; the navigation course passes with
/// its first leg (100) and is Excellent with all four (500).
#[test]
#[ignore]
fn real_ui_modes_academy_rules() {
    for (label, vfs) in data_sets() {
        let r = AcademyRules::load(&vfs);
        println!(
            "{label}: levels {:?}, bonus {}, sides {:?}",
            r.levels, r.bonus, r.side_multiplier
        );
        assert_eq!(r.levels.len(), 5, "{label}");
        for l in &r.levels {
            assert!(l.windows(2).all(|w| w[0] < w[1]), "{label}: rising {l:?}");
        }
        assert_eq!(r.bonus, 1000.0, "{label}");
        let grades: Vec<Grade> = [100.0, 200.0, 350.0, 500.0, 99.0]
            .map(|s| r.grade(0, s))
            .to_vec();
        assert_eq!(
            grades,
            vec![
                Grade::Satisfactory,
                Grade::Average,
                Grade::Average,
                Grade::Excellent,
                Grade::NotSatisfactory
            ],
            "{label}"
        );
        if label == "stock" {
            assert_eq!(r.levels[4], [200.0, 550.0, 700.0, 1645.0]);
            assert_eq!(r.side_multiplier, [-1.0, 1.0, -10.0]);
        }
    }
}

/// The NAVAL ACADEMY page shows the profile's results on the certificate: graded courses
/// in their grade's words, the others "No exam yet"; the museum page fills its five
/// columns and publishes a model to draw (the first country's first warship).
#[test]
#[ignore]
fn real_ui_modes_certificate_and_museum_page() {
    for (label, vfs) in data_sets() {
        let mut fe = data::front_end_data(&vfs, "en");
        let profile = fe.settings.profile.name.clone();
        let good = ExamResult {
            grade: Grade::Excellent,
            score: 500.0,
        };
        fe.settings.academy.record(&profile, 0, good);
        let mut ui = Ui::load(vfs, "en", CanvasPolicy::Auto).expect("layout");
        let mut stack = ScreenStack::new(&mut ui, fe.clone(), Box::new(AcademyMenu));
        let _ = stack.draw(&mut ui, Viewport::new(1920, 1080));
        let st = stack.state().unwrap();
        let line = |i: u32| st.text(ItemId(0x0B00_0016 + i)).unwrap_or("").to_string();
        println!(
            "{label}: certificate {:?}",
            (0..5).map(line).collect::<Vec<_>>()
        );
        let string = |id: u32| ui.strings.get(id).unwrap_or("").to_string();
        assert_eq!(line(0), string(1414), "{label}");
        assert_eq!(line(4), string(1410), "{label}");

        let first = MuseumCatalog::load(&ui.vfs, "en").nations[0].categories[0].category;
        let mut stack = ScreenStack::new(&mut ui, fe, Box::new(Museum::default()));
        let _ = stack.draw(&mut ui, Viewport::new(1920, 1080));
        let st = stack.state().unwrap();
        for id in [0x0C00_0006, 0x0C00_0001, 0x0C00_000A, 0x0C00_0003] {
            let l = st.list(ItemId(id)).expect("list filled");
            assert!(!l.rows.is_empty(), "{label}: list {id:#x}");
        }
        let info = st.text(ItemId(0x0C00_0021)).unwrap_or("");
        let view = stack.data.museum_view.clone().expect("a model to show");
        println!(
            "{label}: museum opens on {view:?}; info {} chars",
            info.len()
        );
        assert_eq!(view.category, first, "{label}: opens on the first rows");
        assert!(ui.vfs.exists(&view.model), "{label}");
        let rect = stack
            .item_rect(museum::view_item(), &ui)
            .expect("view area");
        assert!(rect.h > 300.0 && rect.w > 800.0, "{label}: {rect:?}");
    }
}

/// Every course's manual of every set and language is read, and each page fits the page's
/// `ManualText` box (wrapped in its font, clipped otherwise).
#[test]
#[ignore]
fn real_ui_modes_academy_manuals_fit() {
    use opensh_ui::draw::wrap_lines;
    use opensh_ui::screens::academy::load_course;
    for (label, vfs) in data_sets() {
        let mut ui = Ui::load(vfs, "en", CanvasPolicy::Auto).expect("layout");
        let item = ui
            .tree
            .layout
            .items
            .iter()
            .find(|i| i.id == ItemId(0x1900_0007))
            .expect("ManualText");
        let pos = item.pos.expect("ManualText position");
        let (w, h, font_id) = (pos.w, pos.h, item.font.unwrap_or(0));
        let font = ui
            .fonts
            .load(&ui.vfs, &ui.tree.layout, &mut ui.textures, font_id)
            .cloned()
            .expect("font");
        let rows = (h / font.line_height).floor() as usize;
        for lang in ["en", "de", "fr"] {
            for course in 0..5 {
                let c = load_course(&ui.vfs, course, lang, &|t| {
                    wrap_lines(&font, t, w, true).len() <= rows
                });
                // OAE's Naval Artillery manual is a file with no entry (17 bytes).
                let empty = !ui
                    .vfs
                    .read(&format!(
                        "data/NavalAcademy/{}/NavalAcademyManual_en.log",
                        c.folder
                    ))
                    .is_ok_and(|b| opensh_formats::search::contains(&b, b"EntryText"));
                assert!(
                    c.manual.is_empty() == empty,
                    "{label} {lang} course {course}"
                );
                for (n, page) in c.manual.iter().enumerate() {
                    let lines = wrap_lines(&font, page, w, true).len();
                    println!("{label} {lang} c{course} p{n}: {lines}/{rows} lines");
                    assert!(
                        lines <= rows,
                        "{label} {lang} c{course} p{n}: {lines}>{rows}"
                    );
                }
            }
        }
    }
}
