//! The front-end flow on the original pages (`notes/observed/ui/front-end-menus.md`,
//! `notes/observed/career/career-menus.md`): main menu → single mission sub-menu → single missions (list,
//! briefing, boat, realism) → start; options with language, video and sound pages; the
//! difficulty (realism) page; credits; quit confirmation. The Naval Academy is in
//! [`super::academy`], the career set-up in [`super::career`], the museum in
//! [`super::museum`]; multiplayer shows its first page as a stub with a working back
//! button.
//!
//! Items are found by their string id (`Text=`) where they have one, else by name or stock
//! item id: the mods move and renumber some items but keep the string ids.

use opensh_formats::language;
use opensh_formats::menu::{ItemId, ItemKind};

use super::{Action, Dialog, MissionLaunch, Nav, Screen, ScreenCtx};
use crate::format::{Arg, format};
use crate::hud::find;
use crate::settings::{
    AudioSettings, LANGUAGE_CODES, Preset, REALISM_HELP, REALISM_LABEL, REALISM_OPTIONS, Settings,
};
use crate::state::UiEvent;

mod missions;
mod options;
mod settings;

pub use missions::*;
pub use options::*;
pub use settings::*;

/// Menu string ids used by the flow (stock string table; the mods keep them).
pub mod strings {
    /// GO TO GAME.
    pub const GO_TO_GAME: u32 = 1;
    /// NAVAL ACADEMY.
    pub const ACADEMY: u32 = 2;
    /// CAREER.
    pub const CAREER: u32 = 3;
    /// SINGLE MISSION.
    pub const SINGLE_MISSION: u32 = 4;
    /// MULTIPLAYER.
    pub const MULTIPLAYER: u32 = 5;
    /// MUSEUM.
    pub const MUSEUM: u32 = 6;
    /// OPTIONS.
    pub const OPTIONS: u32 = 7;
    /// Yes.
    pub const YES: u32 = 10;
    /// OK.
    pub const OK: u32 = 12;
    /// Cancel.
    pub const CANCEL: u32 = 88;
    /// Reset default action (in-game options).
    pub const RESET_DEFAULT_ACTION: u32 = 3034;
    /// Options (the in-game options' button to the full settings, ours).
    pub const FULL_OPTIONS: u32 = 1928;
    /// No.
    pub const NO: u32 = 11;
    /// Previous (the settings pages' value buttons).
    pub const PREVIOUS: u32 = 4021;
    /// Next (the settings pages' value buttons).
    pub const NEXT: u32 = 4022;
    /// EXIT GAME.
    pub const EXIT: u32 = 71;
    /// CREDITS.
    pub const CREDITS: u32 = 1944;
    /// SINGLE MISSIONS (sub-menu entry).
    pub const SINGLE_MISSIONS: u32 = 1941;
    /// SAVED MISSIONS.
    pub const SAVED_MISSIONS: u32 = 1943;
    /// Quit game?
    pub const QUIT_QUESTION: u32 = 1960;
    /// Realism %d%%.
    pub const REALISM_FMT: u32 = 1969;
    /// Change Realism.
    pub const CHANGE_REALISM: u32 = 1968;
    /// LOAD.
    pub const LOAD: u32 = 1450;
    /// Apply changes.
    pub const APPLY: u32 = 958;
    /// Video settings.
    pub const VIDEO: u32 = 957;
    /// Sound settings.
    pub const SOUND: u32 = 950;
    /// Music (sound page check box).
    pub const MUSIC: u32 = 512;
    /// Event Camera.
    pub const EVENT_CAMERA: u32 = 1930;
    /// Full Screen.
    pub const FULL_SCREEN: u32 = 1931;
    /// Synchronized.
    pub const SYNCHRONIZED: u32 = 1932;
    /// Texture Quality High.
    pub const HIGH_TEXTURES: u32 = 1934;
    /// First language names (voices, keyboard, texts).
    pub const VOICES: u32 = 1871;
    /// Keyboard languages.
    pub const KEYBOARD: u32 = 1881;
    /// Text languages.
    pub const TEXTS: u32 = 1901;
    /// EASY (then NORMAL, HARD, REALISTIC).
    pub const EASY: u32 = 2302;
    /// ACCEPT.
    pub const ACCEPT: u32 = 2370;
    /// Are you sure? (difficulty page).
    pub const SURE: u32 = 2375;
}

/// Sets `"<rank>: <name>"` on the top bar of porthole pages: the static text with
/// string 0 (empty) at the top left of the page (observed main menu).
pub(crate) fn profile_line(cx: &mut ScreenCtx<'_>) {
    let Some(line) = profile_text(cx) else {
        return;
    };
    let ids: Vec<ItemId> = cx
        .pages
        .iter()
        .flat_map(|&pg| cx.ui.tree.subtree(pg))
        .filter(|&n| {
            let item = &cx.ui.tree.layout.items[n];
            item.kind == ItemKind::StaticText
                && item.text == Some(0)
                && cx.ui.tree.nodes[n]
                    .rect
                    .is_some_and(|r| r.x < 20.0 && r.y < 20.0)
        })
        .map(|n| cx.ui.tree.layout.items[n].id)
        .collect();
    for id in ids {
        cx.state.set_text(id, line.clone());
    }
}

/// `"<rank>: <name>"` of the profile (observed "Lieutenant Jr.: Player"); without a rank
/// the data's first rank (menu string 170); `None` without a name.
pub(crate) fn profile_text(cx: &ScreenCtx<'_>) -> Option<String> {
    let p = &cx.data.settings.profile;
    if p.name.is_empty() {
        return None;
    }
    let rank = if p.rank.is_empty() {
        cx.string(super::career::office_strings::RANKS)
    } else {
        p.rank.clone()
    };
    Some(if rank.is_empty() {
        p.name.clone()
    } else {
        format!("{rank}: {}", p.name)
    })
}

/// The string id an item shows.
pub(crate) fn text_of(cx: &ScreenCtx<'_>, id: ItemId) -> Option<u32> {
    cx.ui
        .tree
        .node(id)
        .and_then(|n| cx.ui.tree.layout.items[n].text)
}

/// A child of `parent` named `name` ([`find::child`]).
fn child_named(cx: &ScreenCtx<'_>, parent: ItemId, name: &str) -> Option<ItemId> {
    let tree = &cx.ui.tree;
    find::child(tree, tree.node(parent)?, name).map(|c| tree.layout.items[c].id)
}

/// The main menu: the porthole scene, the menu entries, the ticker.
#[derive(Debug, Default)]
pub struct MainMenu;

impl Screen for MainMenu {
    fn name(&self) -> &'static str {
        "main menu"
    }

    fn pages(&self) -> Vec<&'static str> {
        vec!["background", "main", "fore"]
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, _again: bool) {
        // GO TO GAME only with a mission in progress (observed menu without it; ours).
        let go = cx.item_by_text(strings::GO_TO_GAME, Some(ItemKind::Button));
        cx.show(go, cx.data.game_running);
        // No back button on the main menu (observed).
        let back: Vec<ItemId> = cx.items_named("BackB").collect();
        for id in back {
            cx.state.set_visible(id, false);
        }
        let version = cx.item_named("Version");
        cx.set_text(version, format!("OpenSH {}", env!("CARGO_PKG_VERSION")));
        profile_line(cx);
    }

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        let UiEvent::Clicked(id) = event else {
            return Nav::Stay;
        };
        match text_of(cx, *id) {
            Some(strings::GO_TO_GAME) => {
                cx.emit(Action::ResumeGame);
                Nav::Stay
            }
            Some(strings::SINGLE_MISSION) => Nav::Push(Box::new(SingleMissionMenu)),
            // Over a running game the options are the in-game options dialog (the
            // observer, 2026-12-12: the Esc menu's options hold "Reset default action").
            Some(strings::OPTIONS) if cx.data.game_running => Nav::Push(Box::new(GameOptions)),
            Some(strings::OPTIONS) => Nav::Push(Box::new(Options::default())),
            Some(strings::CREDITS) => Nav::Push(Box::new(Credits)),
            Some(strings::ACADEMY) => Nav::Push(Box::new(super::academy::AcademyMenu)),
            // CAREER opens the profiles page first (observed).
            Some(strings::CAREER) => Nav::Push(Box::new(super::career::Profiles::default())),
            Some(strings::MULTIPLAYER) => stub(cx, "multiplayer", &["Net Main"]),
            Some(strings::MUSEUM) => Nav::Push(Box::new(super::museum::Museum::default())),
            // Over a running mission with a script, leaving goes through its summary first
            // (the observed page shown on leaving a mission; *ours*: reached by EXIT GAME).
            Some(strings::EXIT) if cx.data.game_running && cx.data.mission_summary.is_some() => {
                let model = cx.data.mission_summary.clone().unwrap_or_default();
                Nav::Push(Box::new(super::debrief::Debrief::new(model)))
            }
            Some(strings::EXIT) => Nav::Ask(Dialog {
                tag: "quit",
                title: String::new(),
                text: cx.string(strings::QUIT_QUESTION),
                buttons: vec![cx.string(strings::YES), cx.string(strings::NO)],
            }),
            _ => Nav::Stay,
        }
    }

    fn dialog(&mut self, cx: &mut ScreenCtx<'_>, tag: &'static str, button: usize) -> Nav {
        if tag == "quit" && button == 0 {
            cx.emit(Action::Quit);
        }
        Nav::Stay
    }

    fn back(&mut self, _cx: &mut ScreenCtx<'_>) -> Nav {
        Nav::Stay
    }
}

fn stub(cx: &mut ScreenCtx<'_>, name: &'static str, pages: &[&'static str]) -> Nav {
    cx.emit(Action::NotAvailable(name));
    Nav::Push(Box::new(Stub {
        name,
        pages: pages.to_vec(),
    }))
}

/// A page OpenSH does not drive yet: shown as laid out, back returns.
#[derive(Debug)]
pub struct Stub {
    /// Screen name.
    pub name: &'static str,
    /// The pages, back to front.
    pub pages: Vec<&'static str>,
}

impl Screen for Stub {
    fn name(&self) -> &'static str {
        self.name
    }

    fn pages(&self) -> Vec<&'static str> {
        self.pages.clone()
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, _again: bool) {
        profile_line(cx);
    }

    fn event(&mut self, _cx: &mut ScreenCtx<'_>, _event: &UiEvent) -> Nav {
        Nav::Stay
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Ui;
    use crate::assets::{FontStore, TextureStore};
    use crate::hud::{SpottedKind, SpottingChoice};
    use crate::placement::Viewport;
    use crate::screens::{FrontEndData, Input, ScreenStack};
    use crate::state::{Interaction, Key};
    use crate::tree::{CanvasPolicy, UiTree};
    use opensh_formats::menu::{MenuLayout, StringTable};
    use opensh_vfs::Vfs;

    /// The main menu's OPTIONS and the in-game options dialog (stock ids and positions).
    const L: &str = "[Main groups and pages]\r\nGroupsNo=4\r\n1=63;Page main\r\n\
        2=3D;Page Ingame Options\r\n3=6C;Page settings\r\n4=1D;Page video settings\r\n\r\n\
        [G6C I1]\r\nType=1027\r\nItemID=0x6C000000\r\nParentID=0x0\r\nPos=0,0,0,0\r\n\
        [G6C I2]\r\nType=1041\r\nItemID=0x6C000001\r\nParentID=0x6C000000\r\nPos=50,600,300,40\r\nName=Texts list\r\n\
        [G6C I3]\r\nType=1041\r\nItemID=0x6C000002\r\nParentID=0x6C000000\r\nPos=50,500,300,40\r\nName=Voices list\r\n\
        [G6C I4]\r\nType=1032\r\nItemID=0x6C000003\r\nParentID=0x6C000000\r\nPos=50,400,300,40\r\nText=957\r\n\
        [G1D I1]\r\nType=1027\r\nItemID=0x1D000000\r\nParentID=0x0\r\nPos=0,0,0,0\r\n\
        [G1D I2]\r\nType=1033\r\nItemID=0x1D000010\r\nParentID=0x1D000000\r\nPos=50,600,300,40\r\nText=1932\r\n\
        [G1D I3]\r\nType=1033\r\nItemID=0x1D000011\r\nParentID=0x1D000000\r\nPos=50,500,300,40\r\nText=1931\r\n\
        [G63 I1]\r\nType=1027\r\nItemID=0x63000000\r\nParentID=0x0\r\nPos=0,0,0,0\r\n\
        [G63 I2]\r\nType=1032\r\nItemID=0x63000007\r\nParentID=0x63000000\r\nPos=0,500,200,40\r\nText=7\r\n\
        [G3D I1]\r\nType=1027\r\nItemID=0x3D000000\r\nParentID=0x0\r\nPos=0,0,0,0\r\n\
        [G3D I2]\r\nType=1026\r\nItemID=0x3D030000\r\nParentID=0x3D000000\r\nPos=374,519,568,385\r\nName=Dialog Box\r\n\
        [G3D I3]\r\nType=1032\r\nItemID=0x3D030002\r\nParentID=0x3D030000\r\nPos=353,-312,150,30\r\nName=Btn Ok\r\nText=12\r\n\
        [G3D I4]\r\nType=1026\r\nItemID=0x3D020000\r\nParentID=0x3D030000\r\nPos=19,-134,529,140\r\nName=Multiplayer options\r\n\
        [G3D I5]\r\nType=1026\r\nItemID=0x3D010000\r\nParentID=0x3D030000\r\nPos=19,-19,529,110\r\nName=Game options\r\n\
        [G3D I6]\r\nType=1032\r\nItemID=0x3D010001\r\nParentID=0x3D010000\r\nPos=45,-58,250,30\r\nName=Reset default\r\nText=3034\r\n";

    fn ui() -> Ui {
        Ui {
            vfs: Vfs::default(),
            tree: UiTree::new(MenuLayout::parse(L.as_bytes()), CanvasPolicy::Auto),
            strings: StringTable::parse(b"7=OPTIONS\r\n12=OK\r\n3034=Reset default action\r\n"),
            own: StringTable::default(),
            textures: TextureStore::default(),
            fonts: FontStore::default(),
            help: Default::default(),
        }
    }

    #[test]
    fn in_game_options_reset_defaults_and_open_the_full_settings() {
        let mut ui = ui();
        let mut data = FrontEndData {
            game_running: true,
            ..Default::default()
        };
        data.settings
            .spotting
            .set(SpottedKind::Warship, Some(SpottingChoice::Dive));
        data.settings
            .spotting
            .set(SpottedKind::Aircraft, Some(SpottingChoice::Maintain));
        let mut s = ScreenStack::new(&mut ui, data, Box::new(MainMenu));
        let vp = Viewport::new(1024, 768);
        s.draw(&mut ui, vp);
        s.click_item(&mut ui, ItemId(0x6300_0007));
        assert_eq!(s.current(), "game options");
        assert!(!s.state().unwrap().is_visible(ItemId(0x3D02_0000)));
        s.draw(&mut ui, vp);
        let out = s
            .click_item(&mut ui, ItemId(0x3D01_0001))
            .expect("on screen");
        let [Action::SettingsChanged(set)] = &out[..] else {
            panic!("{out:?}")
        };
        assert!(
            SpottedKind::ALL
                .iter()
                .all(|&k| set.spotting.get(k).is_none())
        );
        // The added "Options" button: right of the reset button, opening the full
        // settings with what cannot change mid-mission greyed (not hidden).
        s.draw(&mut ui, vp);
        let reset = s.item_rect(ItemId(0x3D01_0001), &ui).expect("reset");
        let full = s
            .item_rect(ItemId(FULL_OPTIONS_BUTTON), &ui)
            .expect("added");
        assert!(full.x > reset.x + reset.w && (full.y - reset.y).abs() < 0.5);
        s.click_item(&mut ui, ItemId(FULL_OPTIONS_BUTTON));
        assert_eq!(s.current(), "options");
        let st = s.state().unwrap();
        assert_eq!(st.interaction(ItemId(0x6C00_0001)), Interaction::Disabled);
        assert!(st.is_visible(ItemId(0x6C00_0001)));
        assert_ne!(st.interaction(ItemId(0x6C00_0002)), Interaction::Disabled);
        s.draw(&mut ui, vp);
        s.click_item(&mut ui, ItemId(0x6C00_0003));
        assert_eq!(s.current(), "video settings");
        let st = s.state().unwrap();
        assert_eq!(st.interaction(ItemId(0x1D00_0010)), Interaction::Disabled);
        assert_ne!(st.interaction(ItemId(0x1D00_0011)), Interaction::Disabled);
        // Back to the dialog, then OK closes it.
        s.handle(&mut ui, Input::Key(Key::Escape));
        s.handle(&mut ui, Input::Key(Key::Escape));
        assert_eq!(s.current(), "game options");
        s.draw(&mut ui, vp);
        s.click_item(&mut ui, ItemId(0x3D03_0002));
        assert_eq!(s.current(), "main menu");
    }

    #[test]
    fn full_settings_from_the_main_menu_are_not_greyed() {
        let mut ui = ui();
        let mut s = ScreenStack::new(&mut ui, FrontEndData::default(), Box::new(MainMenu));
        let vp = Viewport::new(1024, 768);
        s.draw(&mut ui, vp);
        s.click_item(&mut ui, ItemId(0x6300_0007));
        assert_eq!(s.current(), "options");
        let st = s.state().unwrap();
        assert_ne!(st.interaction(ItemId(0x6C00_0001)), Interaction::Disabled);
        assert!(ui.tree.node(ItemId(FULL_OPTIONS_BUTTON)).is_none());
    }
}
