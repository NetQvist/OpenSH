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

/// The SINGLE MISSION sub-menu: SINGLE MISSIONS and SAVED MISSIONS (observed), and
/// OpenSH's REPLAY entry under them to the data's replay list (`super::replays`).
#[derive(Debug, Default)]
pub struct SingleMissionMenu;

impl Screen for SingleMissionMenu {
    fn name(&self) -> &'static str {
        "single mission menu"
    }

    fn pages(&self) -> Vec<&'static str> {
        vec!["background", "SelMission"]
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, _again: bool) {
        super::replays::add_entry(cx);
        profile_line(cx);
    }

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        let UiEvent::Clicked(id) = event else {
            return Nav::Stay;
        };
        match text_of(cx, *id) {
            Some(super::replays::strings::REPLAY) => {
                Nav::Push(Box::new(super::replays::ReplayList::default()))
            }
            Some(strings::SINGLE_MISSIONS) => Nav::Push(Box::new(SingleMissions::default())),
            Some(strings::SAVED_MISSIONS) => {
                Nav::Push(Box::new(super::saves::LoadSaves::default()))
            }
            _ => Nav::Stay,
        }
    }
}

/// Stock ids of the single-missions page.
mod sm {
    pub const MISSIONS: u32 = 0x6600_0004;
    pub const BOATS: u32 = 0x6600_0006;
    pub const BRIEFING: u32 = 0x6600_0003;
    pub const START: u32 = 0x6600_0002;
}

/// The single-missions page: mission list, briefing, boat list, realism, start.
#[derive(Debug, Default)]
pub struct SingleMissions {
    mission: usize,
}

impl SingleMissions {
    fn missions_list(cx: &ScreenCtx<'_>) -> Option<ItemId> {
        cx.item(sm::MISSIONS)
    }

    fn boats_list(cx: &ScreenCtx<'_>) -> Option<ItemId> {
        cx.item_named("SubmarineList")
            .or_else(|| cx.item(sm::BOATS))
    }

    fn visible(cx: &ScreenCtx<'_>, id: ItemId) -> usize {
        cx.ui
            .tree
            .node(id)
            .and_then(|n| crate::widgets::key_f32(&cx.ui.tree.layout.items[n], "VisibleItems"))
            .unwrap_or(1.0) as usize
    }

    /// Shows the chosen mission: briefing and boat choices.
    fn show_mission(&mut self, cx: &mut ScreenCtx<'_>) {
        let Some(m) = cx.data.missions.get(self.mission).cloned() else {
            return;
        };
        cx.set_text(cx.item(sm::BRIEFING), m.briefing.clone());
        if let Some(b) = cx.item(sm::BRIEFING) {
            cx.state.set_scroll(b, 0);
        }
        // The boat list: every boat version of the data in every year it has a fit for
        // (`missions::list_boats`); the mission's boat in its year chosen, scrolled to the
        // bottom of the list's window (observed). A mission without a player boat offers
        // none.
        if let Some(list) = Self::boats_list(cx) {
            let default = m
                .player_class
                .as_deref()
                .and_then(|c| crate::missions::default_boat(&cx.data.boats, c, m.date.0));
            let rows = if m.player_class.is_some() {
                cx.data.boats.iter().map(|b| b.label()).collect()
            } else {
                Vec::new()
            };
            cx.state.set_rows(list, rows);
            let v = Self::visible(cx, list);
            cx.state.select_row(list, Some(0), v);
            cx.state.select_row(list, default, v);
        }
    }

    fn show_realism(cx: &mut ScreenCtx<'_>) {
        let pct = cx.data.realism.percentage(&cx.data.settings.realism);
        let template = cx.string(strings::REALISM_FMT);
        let id = cx.item_named("Realism");
        cx.set_text(id, format(&template, &[Arg::from(pct)]));
    }
}

impl Screen for SingleMissions {
    fn name(&self) -> &'static str {
        "single missions"
    }

    fn pages(&self) -> Vec<&'static str> {
        vec!["single mission"]
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, again: bool) {
        Self::show_realism(cx);
        if again {
            return;
        }
        // LOAD belongs to the saved-missions variant of the page (ours).
        let load = cx.item_by_text(strings::LOAD, Some(ItemKind::Button));
        cx.show(load, false);
        if let Some(list) = Self::missions_list(cx) {
            let rows = cx.data.missions.iter().map(|m| m.name.clone()).collect();
            cx.state.set_rows(list, rows);
            let v = Self::visible(cx, list);
            cx.state
                .select_row(list, (!cx.data.missions.is_empty()).then_some(0), v);
        }
        self.mission = 0;
        self.show_mission(cx);
    }

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        match *event {
            UiEvent::Selected { item, row } if Some(item) == Self::missions_list(cx) => {
                self.mission = row;
                self.show_mission(cx);
                Nav::Stay
            }
            UiEvent::Clicked(id) if text_of(cx, id) == Some(strings::CHANGE_REALISM) => {
                Nav::Push(Box::new(Realism::default()))
            }
            UiEvent::Clicked(id) if Some(id) == cx.item(sm::START) => {
                let Some(mission) = cx.data.missions.get(self.mission).cloned() else {
                    return Nav::Stay;
                };
                let boat = Self::boats_list(cx)
                    .and_then(|l| cx.state.selected_row(l))
                    .and_then(|r| cx.data.boats.get(r).cloned())
                    .filter(|_| mission.player_class.is_some());
                cx.emit(Action::StartMission(MissionLaunch {
                    mission,
                    boat,
                    realism: cx.data.settings.realism,
                    exam: None,
                }));
                Nav::Stay
            }
            _ => Nav::Stay,
        }
    }
}

/// The OPTIONS page: three language selectors, links to video and sound, apply, and
/// OpenSH's "Controls", "Graphics" and "Mod options" buttons to its key remapping page
/// ([`super::controls`]), graphics page ([`super::graphics`]) and mod options page
/// ([`super::mod_options`], only when the data set has optional mods).
#[derive(Debug, Default)]
pub struct Options {
    edit: Option<Settings>,
    /// The languages each selector offers (texts, voices, keyboard): those the set has.
    offered: [Vec<&'static str>; 3],
}

impl Options {
    fn selectors(cx: &ScreenCtx<'_>) -> [(Option<ItemId>, u32); 3] {
        let named = |n: &str| cx.item_named(n);
        [
            (named("Texts list"), strings::TEXTS),
            (named("Voices list"), strings::VOICES),
            (named("Keyb list"), strings::KEYBOARD),
        ]
    }
}

impl Screen for Options {
    fn name(&self) -> &'static str {
        "options"
    }

    fn pages(&self) -> Vec<&'static str> {
        vec!["background", "Page settings"]
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, _again: bool) {
        profile_line(cx);
        // OpenSH's controls page (ours: the original has no key remapping).
        super::controls::add_open_button(cx);
        super::controls::show_items(cx, false);
        let label = cx.string(super::own::CONTROLS_BUTTON);
        cx.state
            .set_text(ItemId(super::controls::OPEN_BUTTON), label);
        // OpenSH's graphics page (ours: graphics settings of our own renderer).
        super::graphics::add_open_button(cx);
        super::graphics::show_items(cx, false);
        let label = cx.string(super::own::GRAPHICS_BUTTON);
        cx.state
            .set_text(ItemId(super::graphics::OPEN_BUTTON), label);
        // OpenSH's mod options page (ours: the original's packs bring their own launcher).
        super::mod_options::add_open_button(cx);
        super::mod_options::show_items(cx, false);
        let settings = cx.data.settings.clone();
        let codes = [
            &settings.languages.text,
            &settings.languages.voice,
            &settings.languages.keyboard,
        ];
        // Only the languages the set has (a set without any: all three, as before).
        let vfs = &cx.ui.vfs;
        self.offered = [
            opensh_assets::language::text_languages(vfs),
            opensh_assets::language::voice_languages(vfs),
            opensh_assets::language::keyboard_languages(vfs),
        ]
        .map(|l| {
            if l.is_empty() {
                LANGUAGE_CODES.to_vec()
            } else {
                l
            }
        });
        for (((id, first), code), offered) in Self::selectors(cx)
            .into_iter()
            .zip(codes)
            .zip(&self.offered)
        {
            let Some(id) = id else { continue };
            let rows = offered
                .iter()
                .filter_map(|c| LANGUAGE_CODES.iter().position(|l| l == c))
                .map(|i| cx.string(first + i as u32))
                .collect();
            cx.state.set_rows(id, rows);
            // A language the set lacks shows as the one used instead: English, else the
            // first offered.
            let sel = [language::code(code), Some(language::ENGLISH)]
                .into_iter()
                .flatten()
                .find_map(|c| offered.iter().position(|o| *o == c))
                .unwrap_or(0);
            cx.state.select_row(id, Some(sel), 1);
        }
        // Mid-mission the text language is greyed: the HUD's texts are loaded at the
        // mission's start (the voice language changes at once; the keyboard's is stored).
        if let Some(id) = Self::selectors(cx)[0].0 {
            cx.state.set_enabled(id, !cx.data.game_running);
        }
        self.edit = Some(settings);
    }

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        match *event {
            UiEvent::Selected { item, row } => {
                let sel = Self::selectors(cx);
                let Some(slot) = sel.iter().position(|(id, _)| *id == Some(item)) else {
                    return Nav::Stay;
                };
                let Some(code) = self.offered[slot].get(row).map(|c| c.to_string()) else {
                    return Nav::Stay;
                };
                if let Some(e) = self.edit.as_mut() {
                    let l = &mut e.languages;
                    *[&mut l.text, &mut l.voice, &mut l.keyboard][slot] = code;
                }
                Nav::Stay
            }
            UiEvent::Clicked(id) if id.0 == super::controls::OPEN_BUTTON => {
                Nav::Push(Box::new(super::controls::Controls::default()))
            }
            UiEvent::Clicked(id) if id.0 == super::graphics::OPEN_BUTTON => {
                Nav::Push(Box::new(super::graphics::Graphics::default()))
            }
            UiEvent::Clicked(id) if id.0 == super::mod_options::OPEN_BUTTON => {
                Nav::Push(Box::new(super::mod_options::ModOptions::default()))
            }
            UiEvent::Clicked(id) => match text_of(cx, id) {
                Some(strings::VIDEO) => Nav::Push(Box::new(Video::default())),
                Some(strings::SOUND) => Nav::Push(Box::new(Sound::default())),
                Some(strings::APPLY) => {
                    if let Some(e) = &self.edit {
                        let mut s = cx.data.settings.clone();
                        s.languages = e.languages.clone();
                        cx.data.settings = s.clone();
                        cx.emit(Action::SettingsChanged(s));
                    }
                    Nav::Stay
                }
                _ => Nav::Stay,
            },
            _ => Nav::Stay,
        }
    }
}

/// The in-game options dialog (the layout's `Page Ingame Options`: `Game options` with the
/// button "Reset default action", `Multiplayer options` with two check boxes, OK and
/// Cancel), over the porthole scene: what OPTIONS opens while a mission runs (as the
/// original; the observer, 2026-12-12). "Reset default action" wipes the contact dialog's
/// saved answers for every kind at once (`[Spotting]`); OK and Cancel close it. The
/// multiplayer group is hidden (no multiplayer; ours). OpenSH adds one button the layout
/// lacks, "Options" ([`FULL_OPTIONS_BUTTON`], beside the reset button, styled like it),
/// opening the full settings ([`Options`]) with what cannot change mid-mission greyed.
#[derive(Debug, Default)]
pub struct GameOptions;

/// Item id of the added "Options" button (free in the three data sets).
pub const FULL_OPTIONS_BUTTON: u32 = 0x3D01_0002;

impl GameOptions {
    /// Adds the "Options" button under `Game options`, a copy of the reset button moved
    /// to its right (once per interface).
    fn add_full_options(cx: &mut ScreenCtx<'_>) {
        let tree = &cx.ui.tree;
        if tree.node(ItemId(FULL_OPTIONS_BUTTON)).is_some() {
            return;
        }
        let Some(reset) = cx.item_by_text(strings::RESET_DEFAULT_ACTION, Some(ItemKind::Button))
        else {
            return;
        };
        let Some(node) = tree.node(reset) else {
            return;
        };
        let mut item = tree.layout.items[node].clone();
        item.id = ItemId(FULL_OPTIONS_BUTTON);
        item.name = Some("Full options".into());
        item.text = Some(strings::FULL_OPTIONS);
        item.tooltip_text = None;
        if let Some(p) = item.pos.as_mut() {
            p.x += p.w + 10.0;
            p.w = p.w.min(200.0);
        }
        cx.ui.tree.push_item(item);
    }
}

impl Screen for GameOptions {
    fn name(&self) -> &'static str {
        "game options"
    }

    fn pages(&self) -> Vec<&'static str> {
        vec!["background", "Page Ingame Options"]
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, _again: bool) {
        Self::add_full_options(cx);
        let options: Vec<ItemId> = cx.items_named("Multiplayer options").collect();
        for id in options {
            cx.state.set_visible(id, false);
        }
    }

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        let UiEvent::Clicked(id) = event else {
            return Nav::Stay;
        };
        if id.0 == FULL_OPTIONS_BUTTON {
            return Nav::Push(Box::new(Options::default()));
        }
        match text_of(cx, *id) {
            Some(strings::RESET_DEFAULT_ACTION) => {
                let mut s = cx.data.settings.clone();
                s.spotting = Default::default();
                cx.data.settings = s.clone();
                cx.emit(Action::SettingsChanged(s));
                Nav::Stay
            }
            Some(strings::OK | strings::CANCEL) => Nav::Pop,
            _ => Nav::Stay,
        }
    }
}

/// VIDEO SETTINGS: four check boxes and the particle-density slider.
#[derive(Debug, Default)]
pub struct Video {
    edit: crate::settings::VideoSettings,
}

/// Stock ids of the slider's end buttons on the video page (our reading: they step the
/// value down and up).
const SLIDER_DOWN: u32 = 0x1D00_0002;
const SLIDER_UP: u32 = 0x1D00_0005;

impl Video {
    fn slider(cx: &ScreenCtx<'_>) -> Option<ItemId> {
        cx.pages.iter().find_map(|&p| {
            cx.ui.tree.subtree(p).into_iter().find_map(|n| {
                let i = &cx.ui.tree.layout.items[n];
                (i.kind == ItemKind::Slider).then_some(i.id)
            })
        })
    }

    fn show_value(&self, cx: &mut ScreenCtx<'_>) {
        if let Some(s) = Self::slider(cx) {
            cx.state
                .set_slider(s, self.edit.particle_density as f32 / 100.0);
        }
        let val = cx.item_named("Val");
        cx.set_text(val, self.edit.particle_density.to_string());
    }

    fn boxes(&mut self) -> [(u32, &mut bool); 4] {
        [
            (strings::EVENT_CAMERA, &mut self.edit.event_camera),
            (strings::FULL_SCREEN, &mut self.edit.full_screen),
            (strings::SYNCHRONIZED, &mut self.edit.vsync),
            (strings::HIGH_TEXTURES, &mut self.edit.high_textures),
        ]
    }
}

impl Screen for Video {
    fn name(&self) -> &'static str {
        "video settings"
    }

    fn pages(&self) -> Vec<&'static str> {
        vec!["background", "video settings"]
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, _again: bool) {
        profile_line(cx);
        self.edit = cx.data.settings.video.clone();
        let marks: Vec<(u32, bool)> = self.boxes().map(|(t, v)| (t, *v)).into();
        for (text, on) in marks {
            if let Some(id) = cx.item_by_text(text, Some(ItemKind::CheckBox)) {
                cx.state.set_selected(id, on);
            }
        }
        // Mid-mission the switches that need the renderer set up again (vertical sync,
        // texture quality) are greyed; event camera and full screen change at once.
        for text in [strings::SYNCHRONIZED, strings::HIGH_TEXTURES] {
            if let Some(id) = cx.item_by_text(text, Some(ItemKind::CheckBox)) {
                cx.state.set_enabled(id, !cx.data.game_running);
            }
        }
        self.show_value(cx);
    }

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        match *event {
            UiEvent::Toggled(id, on) => {
                let text = text_of(cx, id);
                for (t, v) in self.boxes() {
                    if Some(t) == text {
                        *v = on;
                    }
                }
            }
            UiEvent::SliderChanged { fraction, .. } => {
                self.edit.particle_density = (fraction * 100.0).round() as u32;
                self.show_value(cx);
            }
            UiEvent::Clicked(id) if id.0 == SLIDER_DOWN || id.0 == SLIDER_UP => {
                let d = &mut self.edit.particle_density;
                *d = if id.0 == SLIDER_UP {
                    (*d + 1).min(100)
                } else {
                    d.saturating_sub(1)
                };
                self.show_value(cx);
            }
            UiEvent::Clicked(id) if text_of(cx, id) == Some(strings::APPLY) => {
                cx.data.settings.video = self.edit.clone();
                cx.emit(Action::SettingsChanged(cx.data.settings.clone()));
            }
            _ => {}
        }
        Nav::Stay
    }
}

/// SOUND SETTINGS: music on/off and four volume knobs.
#[derive(Debug, Default)]
pub struct Sound {
    edit: AudioSettings,
}

/// The knob groups of the sound page, by name.
const KNOBS: [&str; 4] = ["General", "Music", "FX", "Speech"];
/// Knob travel: fraction 0 at -135 degrees, full level at +135 (ours; the observed knobs
/// at 0 dB point to the lower right).
const KNOB_RANGE: (f32, f32) = (-135.0, 135.0);

impl Sound {
    fn level(&mut self, k: usize) -> &mut f32 {
        match k {
            0 => &mut self.edit.general,
            1 => &mut self.edit.music_volume,
            2 => &mut self.edit.fx,
            _ => &mut self.edit.speech,
        }
    }

    /// (knob, value text) of the group.
    fn knob(cx: &ScreenCtx<'_>, k: usize) -> (Option<ItemId>, Option<ItemId>) {
        let group = cx.pages.iter().find_map(|&p| {
            cx.ui.tree.subtree(p).into_iter().find_map(|n| {
                let i = &cx.ui.tree.layout.items[n];
                (i.kind == ItemKind::Group
                    && i.name
                        .as_deref()
                        .is_some_and(|s| s.trim().eq_ignore_ascii_case(KNOBS[k])))
                .then_some(i.id)
            })
        });
        let Some(g) = group else {
            return (None, None);
        };
        (child_named(cx, g, "Value"), child_named(cx, g, "ValNum"))
    }

    fn show(&mut self, cx: &mut ScreenCtx<'_>, k: usize) {
        let f = *self.level(k);
        let (knob, text) = Self::knob(cx, k);
        if let Some(knob) = knob {
            cx.state
                .set_angle(knob, KNOB_RANGE.0 + (KNOB_RANGE.1 - KNOB_RANGE.0) * f);
        }
        cx.set_text(text, format!("{}db", AudioSettings::db(f)));
    }
}

impl Screen for Sound {
    fn name(&self) -> &'static str {
        "sound settings"
    }

    fn pages(&self) -> Vec<&'static str> {
        vec!["background", "audio settings"]
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, _again: bool) {
        self.edit = cx.data.settings.audio.clone();
        if let Some(id) = cx.item_by_text(strings::MUSIC, Some(ItemKind::CheckBox)) {
            cx.state.set_selected(id, self.edit.music);
        }
        for k in 0..KNOBS.len() {
            self.show(cx, k);
        }
    }

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        match *event {
            UiEvent::Toggled(id, on) if text_of(cx, id) == Some(strings::MUSIC) => {
                self.edit.music = on;
            }
            UiEvent::DialTurned { item, degrees } => {
                for k in 0..KNOBS.len() {
                    if Self::knob(cx, k).0 == Some(item) {
                        let f = ((degrees - KNOB_RANGE.0) / (KNOB_RANGE.1 - KNOB_RANGE.0))
                            .clamp(0.0, 1.0);
                        *self.level(k) = f;
                        self.show(cx, k);
                    }
                }
            }
            UiEvent::Clicked(id) if text_of(cx, id) == Some(strings::APPLY) => {
                cx.data.settings.audio = self.edit.clone();
                cx.emit(Action::SettingsChanged(cx.data.settings.clone()));
            }
            _ => {}
        }
        Nav::Stay
    }
}

/// DIFFICULTY SETTINGS: 17 realism switches, four presets, the percentage, accept.
#[derive(Debug, Default)]
pub struct Realism {
    switches: [bool; REALISM_OPTIONS],
}

impl Realism {
    fn option(cx: &ScreenCtx<'_>, k: usize) -> Option<ItemId> {
        cx.item_by_text(REALISM_LABEL + k as u32, Some(ItemKind::CheckBox))
    }

    fn show(&self, cx: &mut ScreenCtx<'_>) {
        for k in 0..REALISM_OPTIONS {
            if let Some(id) = Self::option(cx, k) {
                cx.state.set_selected(id, self.switches[k]);
            }
        }
        let pct = cx.data.realism.percentage(&self.switches);
        // The value under REALISM (stock item; its own string is `0;min`).
        let id = cx.item(0x6E00_0003);
        cx.set_text(id, format!("{pct} %"));
    }

    fn description(cx: &ScreenCtx<'_>) -> Option<ItemId> {
        cx.item_named("Description")
    }
}

impl Screen for Realism {
    fn name(&self) -> &'static str {
        "difficulty settings"
    }

    fn pages(&self) -> Vec<&'static str> {
        vec!["gameplay settings"]
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, _again: bool) {
        self.switches = cx.data.settings.realism;
        // The help box starts empty (observed).
        let d = Self::description(cx);
        cx.set_text(d, "");
        self.show(cx);
    }

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        match *event {
            UiEvent::Toggled(id, on) => {
                if let Some(k) = (0..REALISM_OPTIONS).find(|&k| Self::option(cx, k) == Some(id)) {
                    self.switches[k] = on;
                    self.show(cx);
                }
                Nav::Stay
            }
            UiEvent::Clicked(id) => {
                let text = text_of(cx, id);
                // ACCEPT asks first; Yes keeps the switches and leaves (observed).
                if text == Some(strings::ACCEPT) {
                    return Nav::Ask(Dialog {
                        tag: "accept",
                        title: String::new(),
                        text: cx.string(strings::SURE),
                        buttons: vec![cx.string(strings::YES), cx.string(strings::NO)],
                    });
                }
                // A preset ticks its boxes at once (observed: no question).
                let preset = match text.and_then(|t| t.checked_sub(strings::EASY)) {
                    Some(0) => Preset::Easy,
                    Some(1) => Preset::Normal,
                    Some(2) => Preset::Hard,
                    Some(3) => Preset::Realistic,
                    _ => return Nav::Stay,
                };
                self.switches = cx.data.realism.preset(preset);
                self.show(cx);
                Nav::Stay
            }
            _ => Nav::Stay,
        }
    }

    fn hover(&mut self, cx: &mut ScreenCtx<'_>, item: Option<ItemId>) {
        let k = item.and_then(|id| (0..REALISM_OPTIONS).find(|&k| Self::option(cx, k) == Some(id)));
        let text = k.map_or(String::new(), |k| cx.string(REALISM_HELP + k as u32));
        let d = Self::description(cx);
        cx.set_text(d, text);
    }

    fn dialog(&mut self, cx: &mut ScreenCtx<'_>, tag: &'static str, button: usize) -> Nav {
        if tag == "accept" && button == 0 {
            cx.data.settings.realism = self.switches;
            cx.emit(Action::SettingsChanged(cx.data.settings.clone()));
            return Nav::Pop;
        }
        Nav::Stay
    }
}

/// CREDITS: the porthole scene and the page's animated scroll (`Scroll`, kind `1043`),
/// rolling OpenSH's own credits ([`super::own::CREDITS`]) up through its box
/// (one line per [`crate::draw::ANIM_SCROLL_LINE_SECONDS`], fading at the box's edges). The data's credits file (`credits.crd`) is not
/// readable (`notes/formats/crd.md`), so its text is not shown.
#[derive(Debug, Default)]
pub struct Credits;

/// The credits page's scroll item (every set).
pub const CREDITS_SCROLL: u32 = 0x1E00_0002;

impl Screen for Credits {
    fn name(&self) -> &'static str {
        "credits"
    }

    fn pages(&self) -> Vec<&'static str> {
        vec!["background", "Credits"]
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, _again: bool) {
        let scroll = cx.item_named("Scroll").or_else(|| cx.item(CREDITS_SCROLL));
        let text = cx.string(super::own::CREDITS);
        cx.set_text(scroll, text);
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
