//! The crew page on real data: men in their compartments with the empty places, the
//! wounded and the dead marked (the figure sheet's cells), a man dragged from one
//! compartment to another and a click on a dead man asking to bury the dead; the
//! needs-rest marks and a man's file in the panel below the row. Screenshots in
//! `tools/local/game/crewlife/<set>-crew-page*.jpg` (repository root). Ignored by default;
//! run with `cargo test -p opensh-ui --release --test it real_ui_crew -- --ignored`.

use crate::common::data;

use opensh_ui::hud::{
    CompartmentModel, CrewModel, Hud, HudModel, LOOK_EMPTY, Officer, PageCommand, Station,
    crew_look,
};
use opensh_ui::placement::Viewport;
use opensh_ui::screens::Input;
use opensh_ui::screens::career_desk::ManView;
use opensh_ui::tree::CanvasPolicy;
use opensh_ui::{Ui, raster};

const W: u32 = 1600;
const H: u32 = 900;

/// A medium boat: diesels, command room, quarters with a wounded and a dead man, bow room
/// (compartments every set's page names the same way).
fn model() -> HudModel {
    let sailor = crew_look(false, false, false);
    let officer = crew_look(true, false, false);
    let c = |name: &str, capacity: usize, men: &[(u16, usize, bool)]| CompartmentModel {
        name: name.into(),
        efficiency: 0.6,
        crew: men.iter().map(|m| m.1).collect(),
        members: men.iter().map(|m| m.0).collect(),
        dead: men.iter().map(|m| m.2).collect(),
        officers: Vec::new(),
        // Badges: the diesel officer and the bow room's man (in the seats: none shown),
        // a machinist and a medic.
        badges: men
            .iter()
            .map(|m| match m.0 {
                10 => Some(4),
                11 => Some(5),
                40 => Some(6),
                32 => Some(7),
                _ => None,
            })
            .collect(),
        capacity,
        ..CompartmentModel::default()
    };
    HudModel {
        station: Station::Crew,
        crew: Some(CrewModel {
            date: "May 1, 1941".into(),
            boat: "U-99 TypeVIIB".into(),
            hull_integrity: 0.9,
            boat_type: 1,
            tower: None,
            guns: Vec::new(),
            labels: Vec::new(),
            compartments: vec![
                c(
                    "diesel engines",
                    9,
                    &[
                        (10, officer, false),
                        (11, sailor, false),
                        (12, sailor, false),
                    ],
                ),
                c(
                    "command room",
                    6,
                    &[(1, officer, false), (2, officer, false), (3, sailor, false)],
                ),
                c(
                    "bow quarters",
                    17,
                    &[
                        (30, crew_look(false, true, false), false),
                        (31, crew_look(false, false, true), true),
                        (32, sailor, false),
                    ],
                ),
                c("bow torpedo", 15, &[(40, sailor, false)]),
            ],
        }),
        ..Default::default()
    }
}

/// A Type VII's whole crew page as the observed one (`[SUBMARINE1]` capacities): the top
/// row (damage-control team, flak, bridge, deck casing) and the compartments below with
/// the stern torpedo room; one man at the deck casing, the flak and the team empty.
fn full_model(ui: &Ui) -> HudModel {
    let sailor = crew_look(false, false, false);
    let officer = crew_look(true, false, false);
    let mut id = 0u16;
    // The layout's compartment names (strings 245..256; the sets spell them differently).
    let mut c = |k: u32, capacity: usize, men: usize, efficiency: f32| {
        let name = ui
            .strings
            .get(245 + k)
            .unwrap_or("")
            .split(';')
            .next()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        let crew: Vec<usize> = (0..men)
            .map(|k| {
                if k == 0 && capacity > 3 {
                    officer
                } else {
                    sailor
                }
            })
            .collect();
        let members = (0..men)
            .map(|_| {
                id += 1;
                id
            })
            .collect();
        CompartmentModel {
            name,
            efficiency,
            crew,
            members,
            dead: vec![false; men],
            officers: Vec::new(),
            badges: Vec::new(),
            capacity,
            ..CompartmentModel::default()
        }
    };
    // In string order: the model's index is the string's less 245.
    let compartments = vec![
        c(0, 5, 4, 0.9),
        c(1, 2, 2, 0.8),
        c(2, 6, 6, 0.8),
        c(3, 9, 7, 0.7),
        c(4, 9, 0, 0.0),
        c(5, 15, 9, 0.6),
        c(6, 17, 10, 0.5),
        c(7, 9, 0, 0.0),
        c(8, 7, 5, 0.6),
        c(9, 3, 1, 0.3),
        c(10, 1, 0, 0.0),
        c(11, 11, 0, 0.0),
    ];
    HudModel {
        station: Station::Crew,
        crew: Some(CrewModel {
            date: "May 1, 1941".into(),
            boat: "U-99 TypeVIIC".into(),
            hull_integrity: 1.0,
            boat_type: 1,
            tower: None,
            guns: Vec::new(),
            labels: Vec::new(),
            compartments,
        }),
        ..Default::default()
    }
}

/// The top row and the stern torpedo room as the engine places them, and men dragged to
/// the flak, the deck casing, the bridge and the damage-control team and back below.
#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_ui_crew_top_row() {
    data::par_data_sets(|label, vfs| {
        let mut ui = Ui::load(vfs, "en", CanvasPolicy::Auto).expect("layout");
        let mut hud = Hud::new(&ui);
        let m = full_model(&ui);
        hud.update(&ui, m.clone());
        shot(&mut hud, &mut ui, label, "crew-page-full");
        let crew = m.crew.as_ref().unwrap();
        let index = |name: &str| {
            [
                "bridge",
                "sonar radio",
                "command room",
                "diesel engines",
                "electric engines",
                "bow torpedo",
                "bow quarters",
                "stern quarters",
                "stern torpedo",
                "deck casing",
                "flak",
                "damage control team",
            ]
            .iter()
            .position(|&n| n == name)
            .unwrap()
        };
        let boxes = hud.crew_boxes(&ui);
        let frame = |name: &str| {
            boxes
                .iter()
                .find(|b| b.0 == index(name))
                .map(|b| b.1)
                .unwrap_or_else(|| panic!("[{label}] a {name} box"))
        };
        for b in &boxes {
            println!(
                "[{label}] {:<20} {:>6.1} {:>6.1} {:>6.1} x {:>5.1}",
                crew.compartments[b.0].name, b.1.x, b.1.y, b.1.w, b.1.h
            );
        }
        assert_eq!(boxes.len(), 12, "[{label}] every compartment has a box");
        // The engine's boxes: flak one place, the casing three (observed 40 and 80 px).
        let (flak, casing, bridge) = (frame("flak"), frame("deck casing"), frame("bridge"));
        assert!(
            (casing.w / flak.w - 2.0).abs() < 0.01,
            "[{label}] {flak:?} {casing:?}"
        );
        assert!(
            (flak.y - casing.y).abs() < 0.5 && flak.y > bridge.y,
            "[{label}]"
        );
        // The stern torpedo room opens the lower row; the stern boxes share its left part
        // up to the command room in about equal widths (observed 111..113 px).
        let (st, el, di, sq, cr) = (
            frame("stern torpedo"),
            frame("electric engines"),
            frame("diesel engines"),
            frame("stern quarters"),
            frame("command room"),
        );
        assert!(
            st.x < el.x && el.x < di.x && di.x < sq.x && sq.right() < cr.x,
            "[{label}]"
        );
        for b in [el, di, sq] {
            assert!(
                (b.y - st.y).abs() < 0.5 && (b.w - st.w).abs() < st.w * 0.03,
                "[{label}] {b:?}"
            );
        }
        let men = hud.crew_figures(&ui);
        println!("[{label}] full crew page: {} men placed", men.len());
        for (ci, c) in crew.compartments.iter().enumerate() {
            for k in 0..c.crew.len() {
                if !men.iter().any(|(m, _)| *m == (ci, k)) {
                    println!("[{label}] missing {} {k}", c.name);
                }
            }
        }
        assert_eq!(men.len(), 44, "[{label}] every man has a place");
        let at = |c: usize, k: usize| {
            men.iter()
                .find(|(m, _)| *m == (c, k))
                .map(|(_, r)| centre(*r))
                .unwrap_or_else(|| panic!("[{label}] man {c}/{k} shown"))
        };
        // A man shown in the stern torpedo room's box.
        let (sx, sy) = at(index("stern torpedo"), 4);
        assert!(
            st.contains(sx, sy),
            "[{label}] stern torpedo man in his box"
        );
        let mut drag = |hud: &mut Hud, from: (f32, f32), to: (f32, f32)| {
            for i in [
                Input::PointerMoved {
                    x: from.0,
                    y: from.1,
                },
                Input::PointerDown {
                    x: from.0,
                    y: from.1,
                },
                Input::PointerMoved {
                    x: (from.0 + to.0) * 0.5,
                    y: (from.1 + to.1) * 0.5,
                },
                Input::PointerMoved { x: to.0, y: to.1 },
                Input::PointerUp { x: to.0, y: to.1 },
            ] {
                hud.handle(&ui, &i);
            }
            hud.draw(&mut ui, Viewport::new(W, H));
            hud.take_page_commands()
        };
        let quarters = index("bow quarters");
        let sailor = crew.compartments[quarters].members[3];
        for to in ["flak", "deck casing", "bridge", "damage control team"] {
            assert_eq!(
                drag(&mut hud, at(quarters, 3), centre(frame(to))),
                [PageCommand::MoveCrewman {
                    member: sailor,
                    to: crew.compartments[index(to)].name.clone()
                }],
                "[{label}] to the {to}"
            );
        }
        // An empty place of the casing takes him too; the gunner goes back below.
        let casing_i = index("deck casing");
        let empty = (casing.x + casing.w * 0.5 + 10.0, casing.y + casing.h * 0.5);
        assert_eq!(
            drag(&mut hud, at(quarters, 3), empty),
            [PageCommand::MoveCrewman {
                member: sailor,
                to: crew.compartments[casing_i].name.clone()
            }],
            "[{label}] to an empty casing place"
        );
        assert_eq!(
            drag(&mut hud, at(casing_i, 0), centre(frame("bow quarters"))),
            [PageCommand::MoveCrewman {
                member: crew.compartments[casing_i].members[0],
                to: crew.compartments[quarters].name.clone()
            }],
            "[{label}] back below"
        );
        // Mid-drag still for the stills.
        let (x0, y0) = at(quarters, 3);
        let (x1, y1) = centre(casing);
        hud.handle(&ui, &Input::PointerMoved { x: x0, y: y0 });
        hud.handle(&ui, &Input::PointerDown { x: x0, y: y0 });
        hud.handle(&ui, &Input::PointerMoved { x: x1, y: y1 });
        hud.update(&ui, m.clone());
        shot(&mut hud, &mut ui, label, "crew-page-full-drag");
        hud.handle(&ui, &Input::PointerUp { x: x1, y: y1 });
    });
}

/// Each man's qualification badge at his figure's feet (the layout's `QSmall` partner of
/// the figure, 8 px right and 29.5 down; observed one badge per figure), none on a
/// portrait seat.
#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_ui_crew_badges_at_the_figures_feet() {
    data::par_data_sets(|label, vfs| {
        let mut ui = Ui::load(vfs, "en", CanvasPolicy::Auto).expect("layout");
        let mut hud = Hud::new(&ui);
        hud.update(&ui, model());
        hud.draw(&mut ui, Viewport::new(W, H));
        shot(&mut hud, &mut ui, label, "crew-page-badges");
        let figures = hud.crew_figures(&ui);
        let mut badges = hud.crew_badges(&ui);
        badges.sort_by_key(|b| b.0);
        println!("[{label}] badges {badges:?}");
        let cells: Vec<((usize, usize), usize)> = badges.iter().map(|b| (b.0, b.1)).collect();
        assert_eq!(cells, [((0, 1), 5), ((2, 2), 7)], "[{label}]");
        for (man, _, r) in &badges {
            let f = figures
                .iter()
                .find(|f| f.0 == *man)
                .map(|f| f.1)
                .expect("his figure");
            let s = f.w / 16.0;
            assert!(
                (r.x - f.x - 8.0 * s).abs() < 1.5 && (r.y - f.y - 29.5 * s).abs() < 1.5,
                "[{label}] badge {r:?} at the feet of {f:?}"
            );
        }
    });
}

/// The needs-rest marks: the layout's red mark at the top right of each tired man's
/// figure (11 px right, level with the top) or seat (26 px), none for the others; a man
/// pointed at puts his file in the panel below the row, a title pointed at takes it back.
#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_ui_crew_needs_rest_marks_and_file() {
    data::par_data_sets(|label, vfs| {
        let mut ui = Ui::load(vfs, "en", CanvasPolicy::Auto).expect("layout");
        let mut hud = Hud::new(&ui);
        let mut m = model();
        let crew = m.crew.as_mut().expect("crew");
        for c in &mut crew.compartments {
            c.needs_rest = c
                .members
                .iter()
                .map(|&i| matches!(i, 10 | 12 | 32))
                .collect();
            c.files = c
                .members
                .iter()
                .map(|&i| ManView {
                    id: u32::from(i),
                    name: format!("Man {i}"),
                    rank_string: 160,
                    bars: [0.3, 0.05, 0.8, 0.0],
                    ..ManView::default()
                })
                .collect();
        }
        hud.update(&ui, m.clone());
        hud.draw(&mut ui, Viewport::new(W, H));
        shot(&mut hud, &mut ui, label, "crew-page-needs-rest");
        let figures = hud.crew_figures(&ui);
        let mut marks = hud.crew_marks(&ui);
        marks.sort_by_key(|k| k.0);
        println!("[{label}] marks {marks:?}");
        let men: Vec<(usize, usize)> = marks.iter().map(|k| k.0).collect();
        assert_eq!(men, [(0, 0), (0, 2), (2, 2)], "[{label}]");
        for (man, r) in &marks {
            let f = figures
                .iter()
                .find(|f| f.0 == *man)
                .map(|f| f.1)
                .expect("his figure");
            let s = r.h / 20.0;
            let dx = if f.w > 20.0 * s { 26.0 } else { 11.0 };
            assert!(
                (r.x - f.x - dx * s).abs() < 1.5 && (r.y - f.y).abs() < 1.5,
                "[{label}] mark {r:?} at the top right of {f:?}"
            );
            assert!((r.w - 6.0 * s).abs() < 0.5, "[{label}] {r:?}");
        }
        // Point at the bow room's third man: his file in the panel.
        let (x, y) = figures
            .iter()
            .find(|f| f.0 == (2, 2))
            .map(|f| centre(f.1))
            .expect("man 32");
        hud.handle(&ui, &Input::PointerMoved { x, y });
        hud.update(&ui, m.clone());
        hud.draw(&mut ui, Viewport::new(W, H));
        assert_eq!(hud.crew_file_man(), Some(32), "[{label}]");
        let text = hud.crew_description().unwrap_or_default();
        assert!(
            text.starts_with("Man 32|") && text.contains("Endurance: 5 %"),
            "[{label}] {text}"
        );
        shot(&mut hud, &mut ui, label, "crew-page-file");
        // A title pointed at gives the panel back to the compartment.
        let (_, r, _) = hud.crew_titles(&ui)[0];
        let (x, y) = centre(r);
        hud.handle(&ui, &Input::PointerMoved { x, y });
        hud.update(&ui, m);
        hud.draw(&mut ui, Viewport::new(W, H));
        assert_eq!(hud.crew_file_man(), None, "[{label}]");
        assert!(
            !hud.crew_description()
                .unwrap_or_default()
                .starts_with("Man "),
            "[{label}]"
        );
    });
}

fn shot(hud: &mut Hud, ui: &mut Ui, label: &str, name: &str) {
    let list = hud.draw(ui, Viewport::new(W, H));
    let img = raster::rasterize(&list, &ui.textures, W, H, [40, 60, 72, 255]);
    let dir = data::repo_root().join("tools/local/game/crewlife");
    std::fs::create_dir_all(&dir).expect("output folder");
    crate::common::save_image(&dir.join(format!("{label}-{name}.jpg")), &img).expect("screenshot");
}

fn centre(r: opensh_ui::tree::Rect) -> (f32, f32) {
    (r.x + r.w * 0.5, r.y + r.h * 0.5)
}

/// The top stations' titles: under the pointer one lights up and the panel below shows
/// its title and description; a double click mans it from the quarters (the observer,
/// 2026-12-13, screenshots).
#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_ui_crew_title_double_click() {
    data::par_data_sets(|label, vfs| {
        let mut ui = Ui::load(vfs, "en", CanvasPolicy::Auto).expect("layout");
        let mut hud = Hud::new(&ui);
        let m = full_model(&ui);
        hud.update(&ui, m.clone());
        hud.draw(&mut ui, Viewport::new(W, H));
        let names: Vec<String> = m
            .crew
            .as_ref()
            .unwrap()
            .compartments
            .iter()
            .map(|c| c.name.clone())
            .collect();
        assert_eq!(
            hud.crew_description(),
            None,
            "[{label}] the panel starts empty"
        );
        let titles = hud.crew_titles(&ui);
        assert_eq!(titles.len(), 12, "[{label}] every box has its title");
        let title = |k: usize| {
            let t = titles.iter().find(|t| t.0 == k).expect("title");
            centre(t.1)
        };
        let descriptions: Vec<String> = (0..12)
            .map(|k| {
                ui.strings
                    .get(180 + k)
                    .unwrap_or("")
                    .chars()
                    .take(30)
                    .collect()
            })
            .collect();
        // 0 bridge, 10 flak, 9 deck casing (the model's order is the strings').
        for (k, still) in [
            (0usize, "crew-page-title-bridge"),
            (10, "crew-page-title-flak"),
        ] {
            let (x, y) = title(k);
            hud.handle(&ui, &Input::PointerMoved { x, y });
            hud.update(&ui, m.clone());
            hud.draw(&mut ui, Viewport::new(W, H));
            let lit: Vec<usize> = hud
                .crew_titles(&ui)
                .iter()
                .filter(|t| t.2)
                .map(|t| t.0)
                .collect();
            assert_eq!(lit, [k], "[{label}] the title under the pointer lights up");
            let text = hud.crew_description().expect("the description panel");
            println!("[{label}] {}: {text:.60}", names[k]);
            assert!(
                text.to_ascii_lowercase().starts_with(&names[k]) && text.contains(&descriptions[k]),
                "[{label}] {text}"
            );
            for i in [
                Input::PointerDown { x, y },
                Input::PointerUp { x, y },
                Input::PointerDown { x, y },
                Input::PointerUp { x, y },
            ] {
                hud.handle(&ui, &i);
            }
            assert_eq!(
                hud.take_page_commands(),
                [PageCommand::ManStation(names[k].clone())],
                "[{label}] a double click mans the station"
            );
            hud.update(&ui, m.clone());
            hud.draw(&mut ui, Viewport::new(W, H));
            // The pressed room stays selected (its check box ticked), not lit.
            assert_eq!(hud.crew_selected_title(&ui), Some(k), "[{label}]");
            shot(&mut hud, &mut ui, label, still);
        }
        // Two slow clicks are no double click.
        let (x, y) = title(9);
        for i in [
            Input::PointerDown { x, y },
            Input::PointerUp { x, y },
            Input::Tick(1.0),
            Input::PointerDown { x, y },
            Input::PointerUp { x, y },
        ] {
            hud.handle(&ui, &i);
        }
        assert!(hud.take_page_commands().is_empty(), "[{label}] slow clicks");
    });
}

/// Officers moved off their posts: their portraits in the bottom bar show the disabled
/// picture and open nothing (the observer, 2026-12-13, screenshot).
#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_ui_crew_officers_away() {
    use opensh_ui::state::Interaction;
    data::par_data_sets(|label, vfs| {
        let mut ui = Ui::load(vfs, "en", CanvasPolicy::Auto).expect("layout");
        let mut hud = Hud::new(&ui);
        let mut m = full_model(&ui);
        hud.update(&ui, m.clone());
        hud.select_officer(Some(Officer::ChiefEngineer));
        let away = [Officer::ChiefEngineer, Officer::Navigator, Officer::Weapons];
        m.officers_away = away.to_vec();
        hud.update(&ui, m.clone());
        assert_eq!(
            hud.officer(),
            None,
            "[{label}] the away officer's row closes"
        );
        for o in [
            Officer::ChiefEngineer,
            Officer::Navigator,
            Officer::Weapons,
            Officer::Sonar,
            Officer::Radio,
            Officer::Watch,
        ] {
            let b = hud.officer_button(o).expect("officer button");
            let disabled = hud.state().interaction(b) == Interaction::Disabled;
            assert_eq!(disabled, away.contains(&o), "[{label}] {o:?}");
        }
        hud.select_officer(None);
        shot(&mut hud, &mut ui, label, "crew-page-officers-away");
        // A click on the CE's portrait opens nothing.
        let ce = hud.officer_button(Officer::ChiefEngineer).unwrap();
        let rect = hud.item_rect(&ui, ce).expect("the CE's portrait drawn");
        let (x, y) = centre(rect);
        for i in [Input::PointerDown { x, y }, Input::PointerUp { x, y }] {
            hud.handle(&ui, &i);
        }
        assert_eq!(hud.officer(), None, "[{label}] the CE's orders stay shut");
        m.officers_away.clear();
        hud.update(&ui, m.clone());
        for i in [Input::PointerDown { x, y }, Input::PointerUp { x, y }] {
            hud.handle(&ui, &i);
        }
        assert_eq!(
            hud.officer(),
            Some(Officer::ChiefEngineer),
            "[{label}] back at his post"
        );
    });
}

/// An order row shows its full entries whatever the boat has fitted (the observer,
/// 2026-12-14: the officer refuses the order aloud, no empty rows; `crate::hud` has no
/// equipment in its model).
#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_ui_crew_officer_row_full_without_its_gun() {
    data::par_data_sets(|label, vfs| {
        let mut ui = Ui::load(vfs, "en", CanvasPolicy::Auto).expect("layout");
        let mut hud = Hud::new(&ui);
        let m = full_model(&ui);
        hud.update(&ui, m.clone());
        hud.select_officer(Some(Officer::Watch));
        hud.update(&ui, m.clone());
        hud.draw(&mut ui, Viewport::new(W, H));
        let category = hud.item_named(&ui, "&>WA Deck guns").expect("category");
        let rect = hud.item_rect(&ui, category).expect("category drawn");
        let (x, y) = centre(rect);
        for i in [Input::PointerDown { x, y }, Input::PointerUp { x, y }] {
            hud.handle(&ui, &i);
        }
        hud.update(&ui, m);
        hud.draw(&mut ui, Viewport::new(W, H));
        assert!(hud.popup().is_some(), "[{label}] the row opens");
        let fire = hud.item_named(&ui, "&DGuns Fire at will").expect("entry");
        assert!(
            hud.item_rect(&ui, fire).is_some(),
            "[{label}] its entries shown"
        );
    });
}

#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_ui_crew_drag_and_bury() {
    data::par_data_sets(|label, vfs| {
        let mut ui = Ui::load(vfs, "en", CanvasPolicy::Auto).expect("layout");
        let mut hud = Hud::new(&ui);
        let m = model();
        hud.update(&ui, m.clone());
        shot(&mut hud, &mut ui, label, "crew-page");
        let men = hud.crew_figures(&ui);
        println!("[{label}] crew page: {} men placed", men.len());
        assert_eq!(men.len(), 10, "[{label}] every man has a place");
        let at = |c: usize, k: usize| {
            men.iter()
                .find(|(m, _)| *m == (c, k))
                .map(|(_, r)| centre(*r))
                .unwrap_or_else(|| panic!("[{label}] man {c}/{k} shown"))
        };
        // Drag the second diesel man onto a man of the command room.
        let (x0, y0) = at(0, 1);
        let (x1, y1) = at(1, 2);
        hud.handle(&ui, &Input::PointerMoved { x: x0, y: y0 });
        hud.handle(&ui, &Input::PointerDown { x: x0, y: y0 });
        hud.handle(
            &ui,
            &Input::PointerMoved {
                x: (x0 + x1) * 0.5,
                y: (y0 + y1) * 0.5,
            },
        );
        assert_eq!(hud.crew_drag().map(|d| d.0), Some((0, 1)), "[{label}]");
        hud.update(&ui, m);
        shot(&mut hud, &mut ui, label, "crew-page-drag");
        hud.handle(&ui, &Input::PointerMoved { x: x1, y: y1 });
        hud.handle(&ui, &Input::PointerUp { x: x1, y: y1 });
        assert!(hud.crew_drag().is_none());
        assert_eq!(
            hud.take_page_commands(),
            [PageCommand::MoveCrewman {
                member: 11,
                to: "command room".into()
            }],
            "[{label}]"
        );
        hud.draw(&mut ui, Viewport::new(W, H));
        // Dropped back on his own box: nothing.
        let (x2, y2) = at(0, 2);
        for i in [
            Input::PointerDown { x: x0, y: y0 },
            Input::PointerMoved { x: x2, y: y2 },
            Input::PointerUp { x: x2, y: y2 },
        ] {
            hud.handle(&ui, &i);
        }
        assert!(hud.take_page_commands().is_empty(), "[{label}]");
        // A click on a living man does nothing; on the dead one the page asks "Bury dead
        // crew?": No closes it, Yes buries.
        let click = |hud: &mut Hud, ui: &mut Ui, (x, y): (f32, f32)| {
            hud.handle(ui, &Input::PointerMoved { x, y });
            hud.handle(ui, &Input::PointerDown { x, y });
            hud.handle(ui, &Input::PointerUp { x, y });
            hud.draw(ui, Viewport::new(W, H));
            hud.take_page_commands()
        };
        assert!(click(&mut hud, &mut ui, at(2, 0)).is_empty(), "[{label}]");
        assert!(hud.bury_question(&ui).is_empty(), "[{label}] no question");
        assert!(
            click(&mut hud, &mut ui, at(2, 1)).is_empty(),
            "[{label}] asks first"
        );
        let buttons = hud.bury_question(&ui);
        assert_eq!(buttons.len(), 2, "[{label}] Yes and No");
        shot(&mut hud, &mut ui, label, "crew-page-bury");
        // While it is open the page takes no clicks.
        assert!(click(&mut hud, &mut ui, at(0, 1)).is_empty(), "[{label}]");
        assert!(
            click(&mut hud, &mut ui, centre(buttons[1])).is_empty(),
            "[{label}] No"
        );
        assert!(hud.bury_question(&ui).is_empty(), "[{label}] closed");
        assert!(click(&mut hud, &mut ui, at(2, 1)).is_empty(), "[{label}]");
        let yes = hud.bury_question(&ui)[0];
        assert_eq!(
            click(&mut hud, &mut ui, centre(yes)),
            [PageCommand::BuryDead],
            "[{label}] Yes"
        );
    });
}

#[test]
fn looks_follow_the_figure_sheet() {
    assert_eq!(crew_look(true, false, false), 0);
    assert_eq!(crew_look(false, false, false), 2);
    assert_eq!(crew_look(false, true, false), 6);
    assert_eq!(crew_look(true, true, true), 8);
    assert_eq!(LOOK_EMPTY, 12);
}
