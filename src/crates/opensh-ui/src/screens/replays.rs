//! Replays in the front end (`documentation/game/replays.md`, "In the menus"): the data's
//! replay list page (`Page Replay`: a list box, Delete and Start, the title "REPLAY"),
//! reached from the SINGLE MISSION menu by an added "REPLAY" entry (*ours*: no page of the
//! data leads to it), and the pause menu's "Save Replay" (string 1921, an added copy of its
//! buttons; [`super::saves::PauseMenu`]).
//!
//! The game does the reading, writing and playing ([`Action::PlayReplay`],
//! [`Action::SaveReplay`]); the replays are the `*.replay` files of
//! [`super::FrontEndData::replays_dir`], newest first.

use std::path::Path;

use opensh_formats::menu::{Item, ItemId, ItemKind};

use super::frontend::{profile_line, strings as front, text_of};
use super::saves::{SavedPatrol, list_files};
use super::{Action, Dialog, Nav, Screen, ScreenCtx};
use crate::state::UiEvent;

/// Menu strings of the replay pages and messages (stock string table; the mods keep them).
pub mod strings {
    /// "REPLAY": the list page's title, and the label of the entry to it.
    pub const REPLAY: u32 = 1452;
    /// "Delete" (the list page).
    pub const DELETE: u32 = 1971;
    /// "Start" (the list page).
    pub const START: u32 = 4010;
    /// "Save Replay" (the pause menu's added entry).
    pub const SAVE_REPLAY: u32 = 1921;
    /// "Delete replay?".
    pub const DELETE_QUESTION: u32 = 1972;
    /// "Overwrite replay?".
    pub const OVERWRITE: u32 = 2047;
    /// "Replay saved successfully!".
    pub const SAVED: u32 = 3024;
    /// "Replay save failed!".
    pub const FAILED: u32 = 3025;
}

/// File extension of replays (as the game writes them).
pub const EXTENSION: &str = "replay";

/// Ids of the items OpenSH adds (*ours*; free in every set's layout).
pub mod ids {
    /// The SINGLE MISSION menu's "REPLAY" entry (under SAVED MISSIONS).
    pub const ENTRY: u32 = 0x1F00_00F1;
    /// The pause menu's "Save Replay" (under Exit Patrol).
    pub const SAVE: u32 = 0x1A01_00F1;
}

/// The replays of `dir`, newest first.
pub fn list_replays(dir: &Path) -> Vec<SavedPatrol> {
    list_files(dir, EXTENSION)
}

/// A copy of the button showing `text` as item `id` (no name, no tooltip).
fn button_copy(cx: &ScreenCtx<'_>, text: u32, id: u32) -> Option<Item> {
    let template = cx.item_by_text(text, Some(ItemKind::Button))?;
    let mut copy = cx.ui.tree.layout.items[cx.ui.tree.node(template)?].clone();
    copy.id = ItemId(id);
    copy.name = None;
    copy.tooltip_text = None;
    Some(copy)
}

/// Adds the SINGLE MISSION menu's "REPLAY" entry (once per interface): a copy of SAVED
/// MISSIONS one row under it (the step from SINGLE MISSIONS to it). Not when the data set's
/// replay page has no place on the screen (GWX empties it).
pub(super) fn add_entry(cx: &mut ScreenCtx<'_>) {
    if cx.ui.tree.node(ItemId(ids::ENTRY)).is_some() || !page_usable(cx) {
        return;
    }
    let y = |t: u32| {
        let id = cx.item_by_text(t, Some(ItemKind::Button))?;
        Some(cx.ui.tree.layout.items[cx.ui.tree.node(id)?].pos?.y)
    };
    let (Some(above), Some(below)) = (y(front::SINGLE_MISSIONS), y(front::SAVED_MISSIONS)) else {
        return;
    };
    let Some(mut copy) = button_copy(cx, front::SAVED_MISSIONS, ids::ENTRY) else {
        return;
    };
    copy.text = Some(strings::REPLAY);
    if let Some(p) = copy.pos.as_mut() {
        p.y = below + (below - above);
    }
    if let Some(n) = cx.ui.tree.push_item(copy) {
        cx.ui.tree.bring_to_front(n);
    }
}

/// Whether the layout's replay list page has its list box placed.
fn page_usable(cx: &ScreenCtx<'_>) -> bool {
    let tree = &cx.ui.tree;
    tree.find_page("Page Replay").is_some_and(|p| {
        tree.subtree(p).into_iter().any(|n| {
            let item = &tree.layout.items[n];
            item.kind == ItemKind::ListBox && item.pos.is_some()
        })
    })
}

/// Adds the pause menu's "Save Replay" (once per interface): a copy of Exit Patrol under
/// the lowest button of its column, as far below it as Exit Patrol is below Continue less
/// a button's height (the column's gap).
pub(super) fn add_save_button(cx: &mut ScreenCtx<'_>, (continue_text, exit_text): (u32, u32)) {
    if cx.ui.tree.node(ItemId(ids::SAVE)).is_some() {
        return;
    }
    let Some(exit) = cx.item_by_text(exit_text, Some(ItemKind::Button)) else {
        return;
    };
    let tree = &cx.ui.tree;
    let Some(node) = tree.node(exit) else {
        return;
    };
    let exit_item = &tree.layout.items[node];
    let Some(pe) = exit_item.pos else {
        return;
    };
    let gap = cx
        .item_by_text(continue_text, Some(ItemKind::Button))
        .and_then(|c| tree.layout.items[tree.node(c)?].pos)
        .map_or(5.0, |pc| (pc.y - pe.y - pc.h).abs());
    let parent = exit_item.parent;
    let bottom = tree
        .layout
        .items
        .iter()
        .filter(|i| i.kind == ItemKind::Button && i.parent == parent)
        .filter_map(|i| i.pos.map(|p| p.y - p.h))
        .fold(pe.y - pe.h, f32::min);
    let Some(mut copy) = button_copy(cx, exit_text, ids::SAVE) else {
        return;
    };
    copy.text = Some(strings::SAVE_REPLAY);
    if let Some(p) = copy.pos.as_mut() {
        p.y = bottom - gap;
    }
    // In front of the column's pictures, as the buttons are (stock's picture under it).
    if let Some(n) = cx.ui.tree.push_item(copy) {
        cx.ui.tree.bring_to_front(n);
    }
}

/// The replay list (`Page Replay`).
#[derive(Debug, Default)]
pub struct ReplayList {
    replays: Vec<SavedPatrol>,
    selected: usize,
}

impl ReplayList {
    fn list(&mut self, cx: &mut ScreenCtx<'_>) {
        self.replays = cx
            .data
            .replays_dir
            .as_deref()
            .map(list_replays)
            .unwrap_or_default();
        self.selected = self.selected.min(self.replays.len().saturating_sub(1));
        let rows = if self.replays.is_empty() {
            vec![cx.string(super::saves::strings::NOTHING)]
        } else {
            self.replays.iter().map(|s| s.name.clone()).collect()
        };
        if let Some(list) = list_box(cx) {
            cx.state.set_rows(list, rows);
            let row = (!self.replays.is_empty()).then_some(self.selected);
            cx.state.select_row(list, row, 1);
        }
    }

    /// The replay chosen, if any.
    pub fn selected(&self) -> Option<&SavedPatrol> {
        self.replays.get(self.selected)
    }
}

/// The page's list box.
fn list_box(cx: &ScreenCtx<'_>) -> Option<ItemId> {
    cx.pages.iter().find_map(|&p| {
        cx.ui.tree.subtree(p).into_iter().find_map(|n| {
            let item = &cx.ui.tree.layout.items[n];
            (item.kind == ItemKind::ListBox).then_some(item.id)
        })
    })
}

impl Screen for ReplayList {
    fn name(&self) -> &'static str {
        "replays"
    }

    fn pages(&self) -> Vec<&'static str> {
        vec!["background", "Page Replay"]
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, _again: bool) {
        profile_line(cx);
        self.list(cx);
    }

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        match *event {
            UiEvent::Selected { row, .. } => {
                self.selected = row.min(self.replays.len().saturating_sub(1));
                Nav::Stay
            }
            UiEvent::Clicked(id) => match text_of(cx, id) {
                Some(strings::START) => {
                    if let Some(r) = self.replays.get(self.selected) {
                        cx.emit(Action::PlayReplay(r.path.clone()));
                    }
                    Nav::Stay
                }
                Some(strings::DELETE) if !self.replays.is_empty() => Nav::Ask(Dialog {
                    tag: "delete replay",
                    title: String::new(),
                    text: cx.string(strings::DELETE_QUESTION),
                    buttons: vec![cx.string(front::YES), cx.string(front::NO)],
                }),
                _ if cx.is_named(id, "BackB") => Nav::Pop,
                _ => Nav::Stay,
            },
            _ => Nav::Stay,
        }
    }

    fn dialog(&mut self, cx: &mut ScreenCtx<'_>, tag: &'static str, button: usize) -> Nav {
        if tag == "delete replay"
            && button == 0
            && let Some(r) = self.replays.get(self.selected)
        {
            if let Err(e) = std::fs::remove_file(&r.path) {
                tracing::warn!("deleting {}: {e}", r.path.display());
            }
            self.list(cx);
        }
        Nav::Stay
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Ui;
    use crate::assets::{FontStore, TextureStore};
    use crate::placement::Viewport;
    use crate::screens::frontend::SingleMissionMenu;
    use crate::screens::saves::PauseMenu;
    use crate::screens::{FrontEndData, ScreenStack};
    use crate::tree::{CanvasPolicy, UiTree};
    use opensh_formats::menu::{MenuLayout, StringTable};

    /// The single-mission menu, the replay page, the pause page and the message box as the
    /// stock layout has them (ids, kinds, strings, positions; authored).
    const L: &str = "[Main groups and pages]\r\nGroupsNo=4\r\n1=1F;Page SelMission\r\n\
        2=1B;Page Replay\r\n3=1A;Page SaveInGame\r\n4=10;Page message\r\n\r\n\
        [G1F I1]\r\nType=1027\r\nItemID=0x1F000000\r\nParentID=0x0\r\nPos=0,0,0,0\r\n\
        [G1F I2]\r\nType=1032\r\nItemID=0x1F000005\r\nParentID=0x1F000000\r\nPos=80,448,400,40\r\nText=1941\r\n\
        [G1F I3]\r\nType=1032\r\nItemID=0x1F000002\r\nParentID=0x1F000000\r\nPos=80,408,530,40\r\nText=1943\r\n\
        [G1B I1]\r\nType=1027\r\nItemID=0x1B000000\r\nParentID=0x0\r\nPos=0,0,0,0\r\n\
        [G1B I2]\r\nName=BackB\r\nType=1031\r\nItemID=0x1B00001C\r\nParentID=0x1B000000\r\nPos=6,48,40,41\r\n\
        [G1B I3]\r\nType=1037\r\nItemID=0x1B000004\r\nParentID=0x1B000000\r\nPos=622,622,294,399\r\nVisibleItems=12\r\n\
        [G1B I4]\r\nType=1032\r\nItemID=0x1B000001\r\nParentID=0x1B000000\r\nPos=693,79,80,43\r\nText=1971\r\n\
        [G1B I5]\r\nType=1032\r\nItemID=0x1B000002\r\nParentID=0x1B000000\r\nPos=851,80,80,43\r\nText=4010\r\n\
        [G1A I1]\r\nType=1027\r\nItemID=0x1A000000\r\nParentID=0x0\r\nPos=0,0,0,0\r\n\
        [G1A I2]\r\nName=Edit grp\r\nType=1026\r\nItemID=0x1A020000\r\nParentID=0x1A000000\r\nPos=397,497,438,349\r\n\
        [G1A I3]\r\nName=NameEdit\r\nType=1035\r\nItemID=0x1A020008\r\nParentID=0x1A020000\r\nPos=34,-60,250,35\r\nText=0\r\n\
        [G1A I4]\r\nName=OK\r\nType=1032\r\nItemID=0x1A020009\r\nParentID=0x1A020000\r\nPos=298,-52,140,52\r\nText=12\r\n\
        [G1A I5]\r\nName=NameList\r\nType=1037\r\nItemID=0x1A02000A\r\nParentID=0x1A020000\r\nPos=36,-122,343,178\r\nVisibleItems=5\r\n\
        [G1A I6]\r\nName=Options grp\r\nType=1026\r\nItemID=0x1A010000\r\nParentID=0x1A000000\r\nPos=50,766,255,766\r\n\
        [G1A I7]\r\nType=1032\r\nItemID=0x1A010003\r\nParentID=0x1A010000\r\nPos=5,-266,400,40\r\nText=1925\r\n\
        [G1A I8]\r\nType=1032\r\nItemID=0x1A010002\r\nParentID=0x1A010000\r\nPos=5,-221,400,40\r\nText=1924\r\n\
        [G1A I9]\r\nType=1032\r\nItemID=0x1A010004\r\nParentID=0x1A010000\r\nPos=5,-354,400,80\r\nText=1926\r\n\
        [G10 I1]\r\nType=1026\r\nItemID=0x10000000\r\nParentID=0x0\r\nPos=320,468,0,0\r\n\
        [G10 I2]\r\nType=1029\r\nItemID=0x64\r\nParentID=0x10000000\r\nPos=0,0,300,100\r\n\
        [G10 I3]\r\nType=1032\r\nItemID=0x7\r\nParentID=0x10000000\r\nPos=0,-110,64,32\r\n\
        [G10 I4]\r\nType=1032\r\nItemID=0x8\r\nParentID=0x10000000\r\nPos=70,-110,64,32\r\n";

    const S: &[u8] = b"10=Yes\r\n11=No\r\n12=OK\r\n157=Nothing to load.\r\n1452=REPLAY\r\n\
        1921=Save Replay\r\n1924=Continue\r\n1925=Exit Patrol\r\n1941=SINGLE MISSIONS\r\n\
        1943=SAVED MISSIONS\r\n1971=Delete\r\n1972=Delete replay?\r\n2047=Overwrite replay?\r\n\
        4010=Start\r\n";

    fn ui() -> Ui {
        Ui {
            vfs: opensh_vfs::Vfs::default(),
            tree: UiTree::new(MenuLayout::parse(L.as_bytes()), CanvasPolicy::Auto),
            strings: StringTable::parse(S),
            own: StringTable::parse(b"90846=Replays are not recorded.\r\n"),
            textures: TextureStore::default(),
            fonts: FontStore::default(),
            help: Default::default(),
        }
    }

    fn temp_dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("opensh-ui-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn the_list_plays_and_deletes_replays_reached_from_single_mission() {
        let dir = temp_dir("replays");
        for n in ["game-1", "Kept"] {
            std::fs::write(dir.join(format!("{n}.replay")), "x").unwrap();
        }
        std::fs::write(dir.join("other.patrol"), "x").unwrap();
        let mut ui = ui();
        let vp = Viewport::new(1024, 768);
        let data = FrontEndData {
            replays_dir: Some(dir.clone()),
            ..Default::default()
        };
        let mut s = ScreenStack::new(&mut ui, data, Box::new(SingleMissionMenu));
        s.draw(&mut ui, vp);
        // The added entry: under SAVED MISSIONS, one row down, its height.
        let saved = s
            .item_rect(ItemId(0x1F00_0002), &ui)
            .expect("saved missions");
        let entry = s
            .item_rect(ItemId(ids::ENTRY), &ui)
            .expect("the REPLAY entry");
        assert!(
            (entry.y - saved.y - saved.h).abs() < 1.0,
            "{entry:?} under {saved:?}"
        );
        s.click_item(&mut ui, ItemId(ids::ENTRY));
        assert_eq!(s.current(), "replays");
        s.draw(&mut ui, vp);
        let st = s.state().unwrap();
        let rows = &st.list(ItemId(0x1B00_0004)).expect("rows").rows;
        assert_eq!(rows.len(), 2, "replays only: {rows:?}");
        let out = s.click_item(&mut ui, ItemId(0x1B00_0002)).expect("Start");
        let Some(Action::PlayReplay(path)) = out.first() else {
            panic!("no PlayReplay: {out:?}");
        };
        assert_eq!(path.extension().and_then(|e| e.to_str()), Some("replay"));
        // Delete asks, Yes removes the file.
        s.click_item(&mut ui, ItemId(0x1B00_0001));
        assert_eq!(s.dialog().map(|d| d.text.as_str()), Some("Delete replay?"));
        s.draw(&mut ui, vp);
        let yes = s.dialog_button(&ui, 0).expect("Yes");
        s.click_item(&mut ui, yes);
        assert!(!path.exists());
        assert_eq!(list_replays(&dir).len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_replay_names_the_recording_or_says_it_is_off() {
        let dir = temp_dir("save-replay");
        std::fs::write(dir.join("Replay 1.replay"), "x").unwrap();
        let mut ui = ui();
        let vp = Viewport::new(1024, 768);
        // Recording off: a message, nothing saved.
        let data = FrontEndData {
            game_running: true,
            replays_dir: Some(dir.clone()),
            ..Default::default()
        };
        let mut s = ScreenStack::new(&mut ui, data, Box::new(PauseMenu::default()));
        s.draw(&mut ui, vp);
        // Under the column's lowest button (Save and exit), the column's gap apart.
        let last = s
            .item_rect(ItemId(0x1A01_0004), &ui)
            .expect("Save and exit");
        let save = s.item_rect(ItemId(ids::SAVE), &ui).expect("Save Replay");
        assert!(
            (save.y - last.y - last.h - 5.0).abs() < 1.0,
            "{save:?} under {last:?}"
        );
        let out = s.click_item(&mut ui, ItemId(ids::SAVE)).expect("on screen");
        assert!(out.is_empty());
        assert_eq!(
            s.dialog().map(|d| d.text.as_str()),
            Some("Replays are not recorded.")
        );
        // Recording on: the name box lists the replays; a taken name asks first.
        let data = FrontEndData {
            game_running: true,
            replays_dir: Some(dir.clone()),
            replay_recorded: true,
            ..Default::default()
        };
        let mut s = ScreenStack::new(&mut ui, data, Box::new(PauseMenu::default()));
        s.draw(&mut ui, vp);
        s.click_item(&mut ui, ItemId(ids::SAVE));
        let st = s.state().unwrap();
        assert!(st.is_visible(ItemId(0x1A02_0000)), "the name box");
        assert_eq!(st.list(ItemId(0x1A02_000A)).map(|l| l.rows.len()), Some(1));
        assert_eq!(st.text(ItemId(0x1A02_0008)), Some("Replay 2"));
        s.draw(&mut ui, vp);
        let out = s.click_item(&mut ui, ItemId(0x1A02_0009)).expect("OK");
        assert_eq!(
            out,
            vec![Action::SaveReplay {
                name: "Replay 2".into()
            }]
        );
        s.click_item(&mut ui, ItemId(ids::SAVE));
        // The listed replay's row puts its name in the box.
        s.draw(&mut ui, vp);
        let list = s.item_rect(ItemId(0x1A02_000A), &ui).expect("the list");
        s.click_at(&mut ui, list.x + 10.0, list.y + list.h / 10.0);
        assert_eq!(
            s.state().unwrap().text(ItemId(0x1A02_0008)),
            Some("Replay 1")
        );
        s.draw(&mut ui, vp);
        let out = s.click_item(&mut ui, ItemId(0x1A02_0009)).expect("OK");
        assert!(out.is_empty());
        assert_eq!(
            s.dialog().map(|d| d.text.as_str()),
            Some("Overwrite replay?")
        );
        s.draw(&mut ui, vp);
        let yes = s.dialog_button(&ui, 0).expect("Yes");
        let out = s.click_item(&mut ui, yes).expect("answer");
        assert_eq!(
            out,
            vec![Action::SaveReplay {
                name: "Replay 1".into()
            }]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
