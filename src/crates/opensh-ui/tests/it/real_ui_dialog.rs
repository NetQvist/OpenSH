//! The leave-mission question and the results page after it on real data, every set, at
//! 16:9 and 4:3: the message box's parts lie inside its frame, uncut, the box at its fixed
//! place (its group at 320, 300 of the 1024 × 768 layout counted from the bottom, whatever
//! the layout's `Pos`: GWX's is the canvas origin; twoteam/behaviour_spec_two_team.md 4.4
//! "The question box" (A)), and no two text lines of the results page share a place (the
//! crew lines and the headline once did).

use std::collections::HashSet;

use crate::common::data;

use opensh_formats::menu::ItemId;
use opensh_ui::Ui;
use opensh_ui::draw::{DrawCmd, DrawList};
use opensh_ui::placement::Viewport;
use opensh_ui::screens::debrief::{Debrief, DebriefModel, Leaving, ObjectiveState};
use opensh_ui::screens::saves::{PauseMenu, strings};
use opensh_ui::screens::{Screen, ScreenStack};
use opensh_ui::state::UiState;
use opensh_ui::tree::{CanvasPolicy, Rect};

const SIZES: [(u32, u32); 2] = [(1920, 1080), (1024, 768)];
/// The message box's group and frame (stock ids, kept by the packs).
const GROUP: u32 = 0x1000_0000;
const FRAME: u32 = 0x1000_0002;

/// What an image command shows on screen (its destination cut by its clip).
fn shown(cmd: &DrawCmd) -> Option<(Rect, Rect)> {
    match cmd {
        DrawCmd::Image { dst, clip, .. } => {
            let vis = match clip {
                Some(c) => dst.intersect(c)?,
                None => *dst,
            };
            Some((*dst, vis))
        }
        _ => None,
    }
}

fn inside(r: &Rect, outer: &Rect, tol: f32) -> bool {
    r.x >= outer.x - tol
        && r.y >= outer.y - tol
        && r.right() <= outer.right() + tol
        && r.bottom() <= outer.bottom() + tol
}

#[test]
fn real_ui_dialog_leave_question_lies_inside_its_frame() {
    data::par_data_sets(|label, vfs| {
        let mut base = data::front_end_data(&vfs, "en");
        base.game_running = true;
        let mut ui = Ui::load(vfs, "en", CanvasPolicy::Auto).expect("layout");
        let Some(group) = ui.tree.node(ItemId(GROUP)) else {
            panic!("[{label}] no message box");
        };
        for detected in [false, true] {
            for (w, h) in SIZES {
                let vp = Viewport::new(w, h);
                let data = opensh_ui::screens::FrontEndData {
                    detected,
                    ..base.clone()
                };
                let mut s = ScreenStack::new(&mut ui, data, Box::new(PauseMenu::default()));
                s.draw(&mut ui, vp);
                let exit = s.item_by_text(&ui, strings::EXIT).expect("Exit Patrol");
                s.click_item(&mut ui, exit).expect("Exit Patrol on screen");
                let st = s.dialog_state().expect("the question").clone();
                let list = ui.draw(&[group], vp, &st, &Default::default());
                let frame = list
                    .placed
                    .iter()
                    .find(|p| ui.tree.layout.items[p.node].id == ItemId(FRAME))
                    .map(|p| p.rect)
                    .unwrap_or_else(|| panic!("[{label}] the frame is drawn"));
                let what = format!("[{label}] {w}x{h} detected {detected}");
                // At its fixed place: the frame from x 300 of the 1024 × 768 area, which is
                // the middle of the box's canvas (the packs' canvas is 1920 × 1080; the canvas
                // scaled and centred on the screen), its bottom at most 10 lines under the
                // group's point (stock and OAE 468, GWX 478).
                let canvas = ui.tree.canvas(group);
                let scale = (w as f32 / canvas.width).min(h as f32 / canvas.height);
                let (ox, oy) = (
                    (w as f32 - canvas.width * scale) * 0.5,
                    (h as f32 - canvas.height * scale) * 0.5,
                );
                let (ax, ay) = (
                    ((canvas.width - 1024.0) * 0.5).max(0.0),
                    ((canvas.height - 768.0) * 0.5).max(0.0),
                );
                let cx = frame.x + frame.w * 0.5;
                assert!(
                    (frame.x - (ox + (ax + 300.0) * scale)).abs() <= 1.5,
                    "{what}: frame {frame:?} not at x 300 on {canvas:?}"
                );
                let bottom = (frame.bottom() - oy) / scale - ay;
                assert!(
                    (467.0..=479.0).contains(&bottom),
                    "{what}: frame {frame:?} bottom at {bottom}"
                );
                let mut n = 0;
                for cmd in &list.cmds {
                    let Some((dst, vis)) = shown(cmd) else {
                        continue;
                    };
                    n += 1;
                    assert!(
                        inside(&vis, &frame, 1.5),
                        "{what}: {vis:?} outside {frame:?}"
                    );
                    // Nothing is cut: the frame shows its four edges, the title its glyphs.
                    assert!(
                        (vis.w - dst.w).abs() < 0.5 && (vis.h - dst.h).abs() < 0.5,
                        "{what}: {dst:?} cut to {vis:?}"
                    );
                }
                assert!(n > 4, "{what}: the box draws ({n} images)");
                // The two answers at x 63 and 129 from the group's point: centred under the
                // box.
                let answers: Vec<Rect> = [0, 1]
                    .iter()
                    .filter_map(|&i| s.dialog_button(&ui, i))
                    .filter_map(|id| {
                        list.placed
                            .iter()
                            .find(|p| ui.tree.layout.items[p.node].id == id)
                            .map(|p| p.rect)
                    })
                    .collect();
                assert_eq!(answers.len(), 2, "{what}: Yes and No");
                let row = (answers[0].x + answers[1].right()) * 0.5;
                assert!(
                    (row - cx).abs() <= frame.w * 0.02,
                    "{what}: answers centred at {row}, the box at {cx}"
                );
            }
        }
    });
}

/// A mission's summary with every line filled.
fn summary() -> DebriefModel {
    DebriefModel {
        title: "Torpedo Course".into(),
        accomplished: false,
        ended: false,
        objectives: vec![
            (
                "Sink the coastal merchants".into(),
                true,
                ObjectiveState::Incomplete,
            ),
            (
                "Sink the large cargo".into(),
                true,
                ObjectiveState::Incomplete,
            ),
            (
                "Sink the small tanker".into(),
                false,
                ObjectiveState::Incomplete,
            ),
            (
                "Sink all the merchant ships".into(),
                false,
                ObjectiveState::Incomplete,
            ),
        ],
        numbers: [0; 6],
        crew: [(42, 0, 0), (42, 0, 0)],
        left: None,
        lost: None,
    }
}

/// Key of an image command (what and where it draws).
fn key(cmd: &DrawCmd) -> Option<String> {
    match cmd {
        DrawCmd::Image { texture, dst, .. } => Some(format!(
            "{texture:?} {:.1} {:.1} {:.1} {:.1}",
            dst.x, dst.y, dst.w, dst.h
        )),
        _ => None,
    }
}

/// The text lines an item draws: its glyphs (the commands that are not in `blank`)
/// grouped by their top into line boxes.
fn lines(list: &DrawList, blank: &HashSet<String>) -> Vec<Rect> {
    let mut out: Vec<Rect> = Vec::new();
    for cmd in &list.cmds {
        let (Some(k), Some((_, r))) = (key(cmd), shown(cmd)) else {
            continue;
        };
        if blank.contains(&k) {
            continue;
        }
        match out.iter_mut().find(|l| (l.y - r.y).abs() < 1.0) {
            Some(l) => {
                let (x0, x1) = (l.x.min(r.x), l.right().max(r.right()));
                let (y0, y1) = (l.y.min(r.y), l.bottom().max(r.bottom()));
                *l = Rect::new(x0, y0, x1 - x0, y1 - y0);
            }
            None => out.push(r),
        }
    }
    out
}

#[test]
fn real_ui_dialog_results_lines_do_not_overlap() {
    data::par_data_sets(|label, vfs| {
        let mut data = data::front_end_data(&vfs, "en");
        data.game_running = true;
        let mut ui = Ui::load(vfs, "en", CanvasPolicy::Auto).expect("layout");
        // A single mission's page and a career's question form (the crew lines and "Mission
        // Summary" 200 units higher, no objectives).
        for ((w, h), career) in SIZES.into_iter().flat_map(|s| [(s, false), (s, true)]) {
            let vp = Viewport::new(w, h);
            let page = Debrief::left(Some(summary()), Leaving::Abandon, career);
            let pages = page.pages();
            let s = ScreenStack::new(&mut ui, data.clone(), Box::new(page));
            let st = s.state().expect("the page").clone();
            let roots: Vec<_> = pages
                .iter()
                .filter_map(|p| {
                    (0..ui.tree.nodes.len()).find(|&n| {
                        ui.tree.nodes[n].parent.is_none()
                            && ui.tree.layout.items[n]
                                .name
                                .as_deref()
                                .is_some_and(|x| x.eq_ignore_ascii_case(p))
                    })
                })
                .collect();
            assert_eq!(roots.len(), 1, "[{label}] the results page");
            let texts: Vec<ItemId> = ui
                .tree
                .subtree(roots[0])
                .into_iter()
                .map(|n| &ui.tree.layout.items[n])
                .filter(|i| i.font.is_some())
                .map(|i| i.id)
                .collect();
            let only = |keep: Option<ItemId>| {
                let mut st: UiState = st.clone();
                for &id in &texts {
                    if Some(id) != keep {
                        st.set_text(id, String::new());
                    }
                }
                st
            };
            let blank_list = ui.draw(&roots, vp, &only(None), &Default::default());
            let blank: HashSet<String> = blank_list.cmds.iter().filter_map(key).collect();
            let mut all: Vec<(ItemId, Rect)> = Vec::new();
            for &id in &texts {
                let list = ui.draw(&roots, vp, &only(Some(id)), &Default::default());
                all.extend(lines(&list, &blank).into_iter().map(|r| (id, r)));
            }
            assert!(all.len() > 15, "[{label}] the page's lines ({})", all.len());
            for (i, (a, ra)) in all.iter().enumerate() {
                for (b, rb) in &all[i + 1..] {
                    if a == b {
                        continue;
                    }
                    let overlap = ra.intersect(rb).is_some_and(|o| o.w > 1.0 && o.h > 1.0);
                    assert!(
                        !overlap,
                        "[{label}] {w}x{h} career {career}: {a} {ra:?} and {b} {rb:?} share a place"
                    );
                }
            }
        }
    });
}
