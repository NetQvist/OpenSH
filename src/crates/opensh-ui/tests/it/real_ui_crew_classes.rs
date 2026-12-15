//! The crew page per boat type on real data: the lower row's boxes where the original's
//! crew screens of the eight stock boats put them (the observer, 2026-12-15), the short
//! boxes of the Type II, the flak as a title alone, and the fitted tower and guns drawn
//! over the cutaway as the towers' `conning_barracks_<i>.cfg` list them. Ignored by
//! default; run with `cargo test -p opensh-ui --release --test it real_ui_crew_classes --
//! --ignored`.

use crate::common::data;

use opensh_formats::ini::{Comments, Ini};
use opensh_ui::Ui;
use opensh_ui::hud::{CompartmentModel, CrewModel, Hud, HudModel, Station};
use opensh_ui::placement::Viewport;
use opensh_ui::screens::career_desk::gun_pictures;
use opensh_ui::tree::CanvasPolicy;

const W: u32 = 1024;
const H: u32 = 768;

/// Places per compartment (string order 245..256) of the four boat types: test inputs
/// after the observed crew screens (0 = no box).
const PLACES: [[usize; 12]; 4] = [
    [5, 2, 6, 7, 7, 11, 15, 7, 0, 0, 0, 11],
    [5, 2, 6, 9, 9, 15, 17, 9, 7, 3, 1, 11],
    [5, 2, 6, 9, 9, 15, 17, 13, 9, 3, 2, 11],
    [5, 2, 6, 11, 11, 13, 17, 17, 0, 0, 2, 11],
];

/// The observed lower row (title string, x, width; canvas px) of types II, VII and IX.
const OBSERVED: [&[(u32, f32, f32)]; 3] = [
    &[
        (249, 181.0, 97.0),
        (248, 280.0, 97.0),
        (252, 379.0, 97.0),
        (247, 478.0, 124.0),
        (246, 604.0, 80.0),
        (251, 686.0, 169.0),
        (250, 857.0, 133.0),
    ],
    &[
        (253, 56.0, 113.0),
        (249, 171.0, 111.0),
        (248, 284.0, 113.0),
        (252, 399.0, 113.0),
        (247, 514.0, 124.0),
        (246, 640.0, 80.0),
        (251, 722.0, 133.0),
        (250, 857.0, 133.0),
    ],
    &[
        (253, 55.0, 113.0),
        (249, 170.0, 109.0),
        (248, 281.0, 111.0),
        (252, 394.0, 147.0),
        (247, 543.0, 114.0),
        (246, 659.0, 61.0),
        (251, 722.0, 133.0),
        (250, 857.0, 133.0),
    ],
];

fn name(ui: &Ui, k: usize) -> String {
    ui.menu_string(245 + k as u32).to_ascii_lowercase()
}

fn model(ui: &Ui, boat_type: usize, tower: Option<u32>, guns: Vec<(String, u32)>) -> HudModel {
    let places = PLACES[boat_type];
    let compartments = (0..12)
        .filter(|&k| places[k] > 0)
        .map(|k| CompartmentModel {
            name: name(ui, k),
            efficiency: 0.5,
            capacity: places[k],
            ..CompartmentModel::default()
        })
        .collect();
    // The Type II lists the flak without places (its title alone, observed).
    let labels = if boat_type == 0 {
        vec![name(ui, 10)]
    } else {
        Vec::new()
    };
    HudModel {
        station: Station::Crew,
        crew: Some(CrewModel {
            boat: "U-99".into(),
            hull_integrity: 1.0,
            boat_type,
            tower,
            guns,
            labels,
            compartments,
            ..CrewModel::default()
        }),
        ..Default::default()
    }
}

#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_ui_crew_classes_lower_row() {
    data::par_data_sets(|label, vfs| {
        let mut ui = Ui::load(vfs, "en", CanvasPolicy::Auto).expect("layout");
        for (boat_type, places) in PLACES.iter().enumerate() {
            let mut hud = Hud::new(&ui);
            let m = model(&ui, boat_type, None, Vec::new());
            hud.update(&ui, m.clone());
            hud.draw(&mut ui, Viewport::new(W, H));
            let crew = m.crew.as_ref().unwrap();
            let boxes = hud.crew_boxes(&ui);
            let frame = |text: u32| {
                let n = name(&ui, (text - 245) as usize);
                let i = crew.compartments.iter().position(|c| c.name == n)?;
                boxes.iter().find(|b| b.0 == i).map(|b| b.1)
            };
            let shown = places.iter().filter(|&&p| p > 0).count();
            assert_eq!(boxes.len(), shown, "[{label}] type {boat_type}: a box each");
            // Screen px per canvas px (the bow torpedo room ends at 990 on the canvas).
            let s = frame(250).expect("bow torpedo").right() / 990.0;
            if let Some(spans) = OBSERVED.get(boat_type) {
                for &(text, x, w) in spans.iter() {
                    let f = frame(text)
                        .unwrap_or_else(|| panic!("[{label}] type {boat_type}: box {text}"));
                    assert!(
                        (f.x / s - x).abs() < 1.0 && (f.w / s - w).abs() < 1.0,
                        "[{label}] type {boat_type}: box {text} at {f:?}, observed {x} + {w}"
                    );
                }
            }
            // The bow rooms: two rows in the Type II (short boxes), three in the others.
            let bow = frame(250).expect("bow torpedo").h / s;
            let tall = frame(251).expect("bow quarters").h / s;
            if boat_type == 0 {
                assert!(bow < 110.0 && tall < 110.0, "[{label}] II short boxes");
            } else {
                assert!(
                    tall > 150.0,
                    "[{label}] type {boat_type}: bow quarters tall"
                );
            }
        }
    });
}

#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_ui_crew_classes_tower_and_guns() {
    data::par_data_sets(|label, vfs| {
        let basic = Ini::parse(
            &vfs.read("data/Cfg/Basic.cfg").expect("Basic.cfg"),
            Comments::Inline,
        );
        let mut ui = Ui::load(vfs, "en", CanvasPolicy::Auto).expect("layout");
        let mut towers = 0;
        for tower in 0u32.. {
            let path = format!("data/Menu/cfg/game/conning_barracks_{tower}.cfg");
            let Ok(bytes) = ui.vfs.read(&path) else {
                break;
            };
            let file = Ini::parse(&bytes, Comments::Inline);
            let ct = file.section("CT").expect("[CT]");
            let mat = ct.get("Mat 0").expect("tower picture").trim().to_string();
            let pos: Vec<f32> = ct
                .get("Pos")
                .expect("Pos")
                .split(',')
                .map(|v| v.trim().parse().unwrap())
                .collect();
            // The tower's own guns (its `[CONING_TYPE<i>]` positions).
            let section = basic.section(&format!("CONING_TYPE{tower}"));
            let guns: Vec<(String, u32)> = ["M01", "A01", "A02", "S01", "S02", "S03"]
                .iter()
                .filter_map(|p| {
                    let g = section?.get_i64(p)?;
                    Some((p.to_string(), u32::try_from(g).ok()?))
                })
                .collect();
            let boat_type = section
                .and_then(|s| s.get_i64("SubType0"))
                .map_or(1, |t| t as usize)
                .min(3);
            let expected = 1 + gun_pictures(&ui.vfs, Some(tower), &guns)
                .iter()
                .filter(|g| g.1.is_some())
                .count();
            let mut hud = Hud::new(&ui);
            hud.update(&ui, model(&ui, boat_type, Some(tower), guns.clone()));
            hud.draw(&mut ui, Viewport::new(W, H));
            let drawn = hud.crew_tower(&ui);
            assert_eq!(
                drawn.len(),
                expected,
                "[{label}] tower {tower}: the tower and its guns {guns:?}: {drawn:?}"
            );
            let r = drawn
                .iter()
                .find(|(p, _)| p.eq_ignore_ascii_case(&mat))
                .map(|d| d.1)
                .unwrap_or_else(|| panic!("[{label}] tower {tower}: {mat} drawn: {drawn:?}"));
            // The tower at its file's y-up position, measured from the bow torpedo room
            // (both y-up: the same on every page canvas).
            let boxes = hud.crew_boxes(&ui);
            let bow = boxes
                .iter()
                .map(|b| b.1)
                .fold(None::<opensh_ui::tree::Rect>, |a, b| {
                    Some(a.map_or(b, |a| if b.right() > a.right() { b } else { a }))
                });
            let bow = bow.expect("boxes");
            let s = bow.w / 133.0;
            let (top, left) = ((768.0 - pos[1]) * s, bow.right() - (990.0 - pos[0]) * s);
            // The bow torpedo room's top is y-up 425 (343 top-down on the stock canvas).
            let top = bow.y - (343.0 * s - top);
            assert!(
                (r.x - left).abs() < 2.0 && (r.y - top).abs() < 2.0,
                "[{label}] tower {tower} at {r:?}, its file {pos:?}"
            );
            towers += 1;
        }
        assert!(towers >= 13, "[{label}] {towers} towers");
        // Without a fit nothing is drawn over the cutaway.
        let mut hud = Hud::new(&ui);
        hud.update(&ui, model(&ui, 1, None, Vec::new()));
        hud.draw(&mut ui, Viewport::new(W, H));
        assert!(hud.crew_tower(&ui).is_empty(), "[{label}] no fit, no tower");
    });
}

/// The six squares at the bottom right of the crew page (`CrewIcon.tga`, stock only; the
/// mods dropped them): where the observer's crew screens show them (2026-12-15: three
/// across from x 731 and 40 px apart, rows at y 521 and 561, 32 px), surfaced the two
/// submerged arrangements in their disabled look and the rest normal; dived the surfaced
/// ones disabled.
#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_ui_crew_classes_item_squares() {
    data::par_data_sets(|label, vfs| {
        let mut ui = Ui::load(vfs, "en", CanvasPolicy::Auto).expect("layout");
        for dived in [false, true] {
            let mut hud = Hud::new(&ui);
            let mut m = model(&ui, 1, None, Vec::new());
            if dived {
                m.unavailable = vec![Station::Bridge];
            }
            hud.update(&ui, m);
            hud.draw(&mut ui, Viewport::new(W, H));
            let mut squares = hud.crew_presets(&ui);
            if label != "stock" {
                assert!(squares.is_empty(), "[{label}] no squares: {squares:?}");
                continue;
            }
            squares.sort_by_key(|s| s.0);
            let tips: Vec<u32> = squares.iter().map(|s| s.0).collect();
            assert_eq!(tips, (423..=428).collect::<Vec<_>>(), "[{label}]");
            for (k, &(tip, r, slot)) in squares.iter().enumerate() {
                let (x, y) = (731.0 + 40.0 * (k % 3) as f32, 521.0 + 40.0 * (k / 3) as f32);
                assert!(
                    (r.x - x).abs() < 1.0 && (r.y - y).abs() < 1.0 && (r.w - 32.0).abs() < 1.0,
                    "[{label}] square {tip} at {r:?}, observed {x}, {y}"
                );
                let off = if dived {
                    tip >= 426
                } else {
                    tip == 424 || tip == 425
                };
                assert_eq!(
                    slot,
                    usize::from(!off),
                    "[{label}] square {tip}, dived {dived}"
                );
            }
        }
    });
}
