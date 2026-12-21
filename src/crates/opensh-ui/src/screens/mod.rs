//! Screens: a small retained state machine over the layout's pages (`documentation/ui/README.md`,
//! "Screens").
//!
//! A [`Screen`] names the pages it shows (bottom to top), fills their [`UiState`] when it
//! is entered (texts, list rows, check marks, which groups show) and turns [`UiEvent`]s
//! into navigation ([`Nav`]) and [`Action`]s for the game. A [`ScreenStack`] owns the
//! screens, one `UiState` per screen, the modal message box (the layout's `Page message`
//! group) and the placed items of the last draw for hit-testing. The game feeds it
//! [`Input`]s, draws it each frame and acts on the returned actions.
//!
//! The front-end flow built on it is in [`frontend`].

pub mod academy;
pub mod advanced_realism;
pub mod career;
pub mod career_desk;
pub mod controls;
pub mod debrief;
pub mod fidelity;
pub mod frontend;
pub mod graphics;
pub mod mod_options;
pub mod museum;
pub mod own;
pub mod replays;
pub mod saves;
mod stack;
pub use stack::*;

use opensh_formats::menu::{ItemId, ItemKind};

use crate::Ui;
use crate::draw::DrawList;
use crate::hud::find;
use crate::missions::MissionEntry;
use crate::placement::Viewport;
use crate::settings::{RealismModel, Settings};
use crate::state::{Key, Placed, UiEvent, UiState};
use crate::tree::NodeIndex;

/// Input for a [`ScreenStack`], in screen pixels of the last [`ScreenStack::draw`].
#[derive(Debug, Clone, PartialEq)]
pub enum Input {
    /// Pointer moved.
    PointerMoved {
        /// x.
        x: f32,
        /// y.
        y: f32,
    },
    /// Primary button down.
    PointerDown {
        /// x.
        x: f32,
        /// y.
        y: f32,
    },
    /// Primary button up.
    PointerUp {
        /// x.
        x: f32,
        /// y.
        y: f32,
    },
    /// Secondary (right) button down.
    SecondaryDown {
        /// x.
        x: f32,
        /// y.
        y: f32,
    },
    /// Mouse wheel (positive = towards the user, scrolls down).
    Wheel {
        /// x.
        x: f32,
        /// y.
        y: f32,
        /// Lines.
        lines: i32,
    },
    /// Typed text.
    Text(String),
    /// An editing key; [`Key::Escape`] outside an edit box goes back.
    Key(Key),
    /// A key pressed, by its name in the key overrides file (`Shift+F5`, `A`; sent for
    /// every key with a name, besides [`Input::Text`] and [`Input::Key`]): the controls
    /// page's key capture ([`Screen::chord`]).
    Chord(String),
    /// Time passed (animations).
    Tick(f32),
}

/// What the player chose to start.
#[derive(Debug, Clone, PartialEq)]
pub struct MissionLaunch {
    /// The mission.
    pub mission: MissionEntry,
    /// The chosen boat of the boat list (`None`: the mission's own, e.g. an academy
    /// course, which has no list).
    pub boat: Option<crate::missions::BoatChoice>,
    /// Realism switches in effect.
    pub realism: [bool; crate::settings::REALISM_OPTIONS],
    /// An academy exam of this course (menu order; `academy::COURSES`): the game scores
    /// it when the mission ends (`academy::AcademyRules::result`).
    pub exam: Option<usize>,
    /// The academy course (menu order), training or exam: the boat's guns and the date are
    /// set as the course asks (twoteam/behaviour_spec_two_team.md 10.3 (A)).
    pub course: Option<usize>,
}

/// What the game should do.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    /// Start a single mission (also an academy course).
    StartMission(MissionLaunch),
    /// Start a career patrol from the flotilla's base.
    StartCareer(career::CareerLaunch),
    /// Return to the mission in progress (main menu "GO TO GAME").
    ResumeGame,
    /// Leave the mission in progress for good (the debriefing's "Exit To Menu"): the game
    /// ends it; the menus are on the main menu already.
    EndMission,
    /// The settings changed (applied or accepted on an options page).
    SettingsChanged(Settings),
    /// Quit (confirmed).
    Quit,
    /// A screen was entered (by name; for logs and scripted tests).
    Entered(&'static str),
    /// Save the running game under this name (the pause menu's Save; `exit`: Save and
    /// exit, the game ends after saving).
    SaveGame {
        /// The save's name (the file stem).
        name: String,
        /// Leave the game after saving.
        exit: bool,
    },
    /// Load a patrol save (SAVED MISSIONS' Load Save). The game removes the `discard`
    /// files (the later saves of the run, after the load question's yes) only once the
    /// loaded game runs; a refused load keeps every save and says why.
    LoadGame {
        /// The save to load.
        path: std::path::PathBuf,
        /// The later saves of its run to discard after a successful load.
        discard: Vec<std::path::PathBuf>,
    },
    /// Keep the running game's recording as a replay of this name (the pause menu's
    /// "Save Replay"; [`replays`]); the game goes on.
    SaveReplay {
        /// The replay's name (the file stem).
        name: String,
    },
    /// Play a replay back (the replay list's Start; [`replays::ReplayList`]), from the
    /// place its seek bar shows.
    PlayReplay {
        /// The replay.
        path: std::path::PathBuf,
        /// Where the playback begins: seconds of simulated time after the replay's start
        /// (0: its start).
        from: f64,
    },
    /// "Return to base" at the dock prompt (`debrief::Debrief::dock_prompt`): end the
    /// career patrol at the port docked at; the game resumes until the patrol ends.
    EndPatrolAtPort,
    /// The end page's "Continue mission" (`debrief::Debrief`, before its
    /// [`Action::ResumeGame`]): on a career patrol a U-tanker that is the end page's base
    /// supplies the boat.
    ContinueMission,
    /// Open a video file of the data in the system's own player (the academy's View
    /// Tutorial); OpenSH does not play videos itself. The file's real path.
    OpenVideo(std::path::PathBuf),
    /// Something chosen that OpenSH does not have yet (saved careers, multiplayer, ...).
    NotAvailable(&'static str),
    /// The controls page's new keys: per changed command (name as in the data), its keys
    /// (names as in the overrides file), `None` for the data set's own keys.
    KeysChanged(Vec<(String, Option<Vec<String>>)>),
    /// A multiplayer page's choice ([`frontend::net`]).
    Net(frontend::net::NetAction),
}

/// The data the front end works on: settings, realism presets, mission list.
#[derive(Debug, Clone, Default)]
pub struct FrontEndData {
    /// Current settings (options pages edit it).
    pub settings: Settings,
    /// Realism presets and weights of the data set.
    pub realism: RealismModel,
    /// The single missions.
    pub missions: Vec<MissionEntry>,
    /// The single-missions page's boat list ([`crate::missions::list_boats`]).
    pub boats: Vec<crate::missions::BoatChoice>,
    /// A mission is in progress (the main menu shows GO TO GAME).
    pub game_running: bool,
    /// The running mission's debriefing as it stands (missions with a script): EXIT GAME
    /// over the running mission opens it first, as the page shown on leaving a mission
    /// (`debrief::Debrief`, with "Continue mission").
    pub mission_summary: Option<debrief::DebriefModel>,
    /// An enemy has the boat detected (set by the game when its in-game menu opens): the
    /// pause menu's Exit Patrol then surrenders the boat instead of abandoning the mission
    /// ([`debrief::Leaving`]).
    pub detected: bool,
    /// The running game is a career patrol (set by the game when its in-game menu opens):
    /// the end page's headline and question form ([`debrief::Debrief::left`]).
    pub career_patrol: bool,
    /// The key bindings the controls page edits ([`controls::KeyRow`]).
    pub keys: Vec<controls::KeyRow>,
    /// The keys (their names in the key overrides file, as [`Input::Chord`] carries them)
    /// bound to the data's `Help` command: they open the help page over any screen.
    pub help_keys: Vec<String>,
    /// What the display and GPU offer the graphics page ([`graphics::DisplayCaps`]).
    pub display: graphics::DisplayCaps,
    /// The data set's optional mods for the mod options page ([`mod_options`]).
    pub mod_options: mod_options::ModOptionsData,
    /// The switches the Advanced realism page offers ([`advanced_realism`], [`fidelity`]).
    pub fidelity: fidelity::FidelityData,
    /// Where the game keeps career saves (`None`: no folder, saved careers are not offered).
    pub careers_dir: Option<std::path::PathBuf>,
    /// The folder of patrol saves (`None`: nothing to load or save).
    pub saves_dir: Option<std::path::PathBuf>,
    /// Reads the run a patrol save belongs to and when it was written (the host reads the
    /// file, [`saves::SaveMark`]): saves of one run are the ones the load and delete
    /// questions (menu strings 94 and 1778) take along when they were written after the
    /// chosen one. `None`: no relation known.
    pub save_run: Option<fn(&std::path::Path) -> Option<saves::SaveMark>>,
    /// The folder of replays (`None`: none listed, none saved; [`replays`]).
    pub replays_dir: Option<std::path::PathBuf>,
    /// The running game has a recording to keep (it is recorded, `[Replays] Record`, or is
    /// a replay played back): the pause menu's "Save Replay" saves it, else says that
    /// replays are not recorded.
    pub replay_recorded: bool,
    /// The game's career desk ([`career_desk::CareerDesk`]; `None`: the career pages show
    /// nothing saved).
    pub career_desk: Option<career_desk::DeskRef>,
    /// What the museum's 3D view shows now (`None`: nothing chosen, or the museum is not
    /// open; [`museum::MuseumView`]). The game draws it while the museum is the current
    /// screen.
    pub museum_view: Option<museum::MuseumView>,
    /// What the multiplayer pages show, set by the game ([`frontend::net::NetData`]).
    pub net: frontend::net::NetData,
}

/// The tooltip of the topmost control under the `pointer` ([`Screen::cursor_tooltips`],
/// [`crate::tooltip`]; any control, also a picture that takes no clicks, such as a
/// decoration in a personnel file): after the wait, faded, where the pointer was when it
/// came.
fn cursor_tooltip(
    ui: &mut Ui,
    placed: &[Placed],
    tip: &mut crate::tooltip::PointerTip,
    pointer: Option<(f32, f32)>,
    viewport: Viewport,
    out: &mut Vec<crate::draw::DrawCmd>,
) {
    let found = pointer.and_then(|(x, y)| {
        let p = placed.iter().rev().find(|p| {
            p.rect.contains(x, y) && crate::tooltip::has_pointer_tip(&ui.tree.layout.items[p.node])
        })?;
        let text = ui.menu_string(crate::tooltip::pointer_text(&ui.tree, p.node)?);
        let id = ui.tree.layout.items[p.node].id;
        (!text.trim().is_empty()).then_some((id, p.scale, text))
    });
    tip.hover(found.as_ref().map(|f| f.0));
    let (Some((_, scale, text)), Some(pointer)) = (found, pointer) else {
        return;
    };
    let Some((at, alpha)) = tip.show(pointer) else {
        return;
    };
    let screen = (viewport.width, viewport.height);
    ui.cursor_tooltip(&text, at, scale, screen, alpha, out);
}

/// A modal message box (the layout's `Page message` group: title, text and up to four
/// buttons on a paper sheet; observed "Are you sure?" with Yes/No).
#[derive(Debug, Clone, PartialEq)]
pub struct Dialog {
    /// Which question (passed back to the screen).
    pub tag: &'static str,
    /// Title line (may be empty).
    pub title: String,
    /// Message.
    pub text: String,
    /// Button labels, left to right (1 to 4).
    pub buttons: Vec<String>,
}

/// The tag of a message box the game shows over the menus ([`ScreenStack::tell`]); the
/// screens leave its answer alone.
pub const NOTICE: &str = "notice";

impl ScreenStack {
    /// Shows the game's message over the current screen (a message box with `title`,
    /// `text` and OK; a refused load's reason), in place of any open one. Its answer goes
    /// to the top screen under the tag [`NOTICE`].
    pub fn tell(&mut self, ui: &Ui, title: String, text: String) {
        let ok = ui.menu_string(frontend::strings::OK);
        self.open_dialog(
            ui,
            Dialog {
                tag: NOTICE,
                title,
                text,
                buttons: vec![ok],
            },
        );
    }
}

/// What a screen wants after an event.
#[derive(Debug)]
pub enum Nav {
    /// Nothing changes.
    Stay,
    /// Open a screen on top.
    Push(Box<dyn Screen>),
    /// Close this screen.
    Pop,
    /// Replace this screen.
    Replace(Box<dyn Screen>),
    /// Close every screen and open this one (e.g. the office's RETURN TO MENU).
    Root(Box<dyn Screen>),
    /// Show a message box; the answer comes back through [`Screen::dialog`].
    Ask(Dialog),
}

/// Context handed to a screen.
#[derive(Debug)]
pub struct ScreenCtx<'a> {
    /// The interface (tree, strings, textures).
    pub ui: &'a mut Ui,
    /// This screen's item state.
    pub state: &'a mut UiState,
    /// Settings, missions, realism model.
    pub data: &'a mut FrontEndData,
    /// The pages shown, bottom to top.
    pub pages: &'a [NodeIndex],
    actions: &'a mut Vec<Action>,
}

impl ScreenCtx<'_> {
    /// Emits an action for the game.
    pub fn emit(&mut self, action: Action) {
        self.actions.push(action);
    }

    /// A menu string (empty when missing), first `;` alternative.
    pub fn string(&self, id: u32) -> String {
        self.ui.menu_string(id)
    }

    /// The item of this screen's pages with `id`, if it exists in this data set.
    pub fn item(&self, id: u32) -> Option<ItemId> {
        let id = ItemId(id);
        let node = self.ui.tree.node(id)?;
        let root = self.ui.tree.nodes[node].root;
        self.pages.contains(&root).then_some(id)
    }

    /// The first item of this screen's pages showing string `text` (by `Text=`), of
    /// `kind` if given. Mods move items but keep the string ids, so menus bind by text.
    pub fn item_by_text(&self, text: u32, kind: Option<ItemKind>) -> Option<ItemId> {
        self.pages.iter().find_map(|&p| {
            self.ui.tree.subtree(p).into_iter().find_map(|n| {
                let item = &self.ui.tree.layout.items[n];
                (item.text == Some(text) && kind.is_none_or(|k| item.kind == k)).then_some(item.id)
            })
        })
    }

    /// The items of this screen's pages called `name` (case-insensitive;
    /// [`find::in_pages`] order).
    pub fn items_named<'s>(&'s self, name: &'s str) -> impl Iterator<Item = ItemId> + 's {
        let tree = &self.ui.tree;
        find::in_pages(tree, self.pages, name).map(|n| tree.layout.items[n].id)
    }

    /// The first item of this screen's pages called `name` ([`Self::items_named`]).
    pub fn item_named(&self, name: &str) -> Option<ItemId> {
        self.items_named(name).next()
    }

    /// Whether `id` is one of this screen's items called `name` ([`Self::items_named`]).
    pub fn is_named(&self, id: ItemId, name: &str) -> bool {
        self.items_named(name).any(|i| i == id)
    }

    /// Sets a text if the item exists.
    pub fn set_text(&mut self, id: Option<ItemId>, text: impl Into<String>) {
        if let Some(id) = id {
            self.state.set_text(id, text);
        }
    }

    /// Shows or hides an item if it exists.
    pub fn show(&mut self, id: Option<ItemId>, on: bool) {
        if let Some(id) = id {
            self.state.set_visible(id, on);
        }
    }
}

/// One screen of the flow.
pub trait Screen: std::fmt::Debug {
    /// Name (for logs, [`Action::Entered`] and tests).
    fn name(&self) -> &'static str;

    /// Page names, bottom to top (resolved with [`crate::tree::UiTree::find_page`];
    /// missing pages are skipped).
    fn pages(&self) -> Vec<&'static str>;

    /// Fills the state when the screen is entered (and when it shows again after the
    /// screen above it closed: `again` is then true).
    fn enter(&mut self, cx: &mut ScreenCtx<'_>, again: bool);

    /// Reacts to an item event.
    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav;

    /// The hovered item changed (for help texts).
    fn hover(&mut self, _cx: &mut ScreenCtx<'_>, _item: Option<ItemId>) {}

    /// Once per frame while the screen is on top and no message box or help page covers
    /// it: shows what work in the background finished (the mod options page's layers).
    fn tick(&mut self, _cx: &mut ScreenCtx<'_>) {}

    /// The hovered control's `ToolTipText` shows beside the pointer
    /// ([`crate::Ui::cursor_tooltip`], [`crate::tooltip`]); every screen's controls have
    /// them unless a screen turns them off.
    fn cursor_tooltips(&self) -> bool {
        true
    }

    /// The answer to a message box: the button index.
    fn dialog(&mut self, _cx: &mut ScreenCtx<'_>, _tag: &'static str, _button: usize) -> Nav {
        Nav::Stay
    }

    /// Escape in a focused edit box goes back at once instead of first leaving the box
    /// (a page whose only box is its point, such as the in-battle chat).
    fn escape_goes_back(&self) -> bool {
        false
    }

    /// Back (back button or Escape).
    fn back(&mut self, _cx: &mut ScreenCtx<'_>) -> Nav {
        Nav::Pop
    }

    /// A key pressed ([`Input::Chord`]); `Some`: the screen took it.
    fn chord(&mut self, _cx: &mut ScreenCtx<'_>, _name: &str) -> Option<Nav> {
        None
    }

    /// A pointer event before the items get it, for screens that drag things (the
    /// barracks' men). `Some`: the screen took it (the items do not see it).
    fn pointer(&mut self, _cx: &mut ScreenCtx<'_>, _event: &PointerEvent) -> Option<Nav> {
        None
    }

    /// Whether the screen is dragging something ([`Screen::pointer`]: the barracks' men)
    /// once the press has become a drag (the window shows the data's `Drag` cursor).
    fn dragging(&self) -> bool {
        false
    }
}

/// What the pointer did, for [`Screen::pointer`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerPhase {
    /// Primary button down.
    Down,
    /// Moved.
    Moved,
    /// Primary button up.
    Up,
}

/// A pointer event with the items under it ([`Screen::pointer`]).
#[derive(Debug, Clone, PartialEq)]
pub struct PointerEvent {
    /// What happened.
    pub phase: PointerPhase,
    /// Screen pixels.
    pub x: f32,
    /// Screen pixels.
    pub y: f32,
    /// The items drawn under the pointer, topmost first, each with its page's canvas →
    /// screen scale (interactive or not).
    pub under: Vec<(ItemId, f32)>,
}

/// The message box items of the layout (`Page message` group, stock ids).
pub(crate) mod message {
    /// The group.
    pub const GROUP: u32 = 0x1000_0000;
    /// Title line.
    pub const TITLE: u32 = 0x1000_0001;
    /// Message text.
    pub const TEXT: u32 = 0x64;
    /// The four buttons, left to right.
    pub const BUTTONS: [u32; 4] = [0x7, 0x8, 0x9, 0xA];
}

#[cfg(test)]
mod tests {
    use super::frontend::{MainMenu, strings};
    use super::*;
    use crate::assets::{FontStore, TextureStore};
    use crate::tree::{CanvasPolicy, UiTree};
    use opensh_formats::menu::{MenuLayout, StringTable};
    use opensh_vfs::Vfs;

    /// A synthetic layout: main menu, single-mission sub-menu and page, message box.
    const L: &str = "[Main groups and pages]\r\nGroupsNo=4\r\n1=63;Page main\r\n\
        2=1F;SelMission\r\n3=66;Page single mission\r\n4=10;Page message\r\n\r\n\
        [G63 I1]\r\nType=1027\r\nItemID=0x63000000\r\nParentID=0x0\r\nPos=0,0,0,0\r\n\
        [G63 I2]\r\nType=1032\r\nItemID=0x63000001\r\nParentID=0x63000000\r\nPos=0,768,200,40\r\nText=1\r\n\
        [G63 I3]\r\nType=1032\r\nItemID=0x63000004\r\nParentID=0x63000000\r\nPos=0,700,200,40\r\nText=4\r\n\
        [G63 I4]\r\nType=1032\r\nItemID=0x63000009\r\nParentID=0x63000000\r\nPos=0,600,200,40\r\nText=71\r\nToolTipText=1960\r\n\
        [G1F I1]\r\nType=1027\r\nItemID=0x1F000000\r\nParentID=0x0\r\nPos=0,0,0,0\r\n\
        [G1F I2]\r\nType=1032\r\nItemID=0x1F000005\r\nParentID=0x1F000000\r\nPos=0,768,200,40\r\nText=1941\r\n\
        [G1F I3]\r\nType=1032\r\nItemID=0x1F00001C\r\nParentID=0x1F000000\r\nPos=0,40,40,40\r\nName=BackB\r\n\
        [G66 I1]\r\nType=1027\r\nItemID=0x66000000\r\nParentID=0x0\r\nPos=0,0,0,0\r\n\
        [G66 I2]\r\nType=1037\r\nItemID=0x66000004\r\nParentID=0x66000000\r\nPos=600,768,300,120\r\nVisibleItems=4\r\n\
        [G66 I3]\r\nType=1029\r\nItemID=0x66000003\r\nParentID=0x66000000\r\nPos=0,768,400,400\r\nTextFlags=16\r\n\
        [G66 I4]\r\nType=1032\r\nItemID=0x66000002\r\nParentID=0x66000000\r\nPos=900,60,100,50\r\n\
        [G10 I1]\r\nType=1026\r\nItemID=0x10000000\r\nParentID=0x0\r\nPos=320,468,0,0\r\n\
        [G10 I2]\r\nType=1029\r\nItemID=0x64\r\nParentID=0x10000000\r\nPos=0,0,300,100\r\n\
        [G10 I3]\r\nType=1032\r\nItemID=0x7\r\nParentID=0x10000000\r\nPos=0,-110,64,32\r\n\
        [G10 I4]\r\nType=1032\r\nItemID=0x8\r\nParentID=0x10000000\r\nPos=70,-110,64,32\r\n\
        [G10 I5]\r\nType=1032\r\nItemID=0x9\r\nParentID=0x10000000\r\nPos=140,-110,64,32\r\n\
        [G10 I6]\r\nType=1032\r\nItemID=0xA\r\nParentID=0x10000000\r\nPos=210,-110,64,32\r\n";

    fn ui() -> Ui {
        Ui {
            vfs: Vfs::default(),
            tree: UiTree::new(MenuLayout::parse(L.as_bytes()), CanvasPolicy::Auto),
            strings: StringTable::parse(b"10=Yes\r\n11=No\r\n1960=Quit game?\r\n"),
            own: StringTable::default(),
            textures: TextureStore::default(),
            fonts: FontStore::default(),
            help: Default::default(),
        }
    }

    fn data() -> FrontEndData {
        let mission = |name: &str| MissionEntry {
            name: name.into(),
            path: format!("data/SingleMissions/English/{name}/{name}.mis"),
            briefing: format!("{name} briefing"),
            date: (1941, 5, 1),
            player_class: Some("SSTypeVIIC".into()),
            player_year: Some(1940),
            ..Default::default()
        };
        FrontEndData {
            missions: vec![mission("Alpha"), mission("Bravo")],
            ..Default::default()
        }
    }

    fn stack(ui: &mut Ui) -> ScreenStack {
        let mut s = ScreenStack::new(ui, data(), Box::new(MainMenu));
        s.draw(ui, Viewport::new(1024, 768));
        s
    }

    fn click_text(s: &mut ScreenStack, ui: &mut Ui, text: u32) -> Vec<Action> {
        s.draw(ui, Viewport::new(1024, 768));
        let id = s.item_by_text(ui, text).expect("item");
        s.click_item(ui, id).expect("on screen")
    }

    #[test]
    fn main_menu_hides_resume_and_confirms_quit() {
        let mut ui = ui();
        let mut s = stack(&mut ui);
        assert!(!s.state().unwrap().is_visible(ItemId(0x6300_0001)));
        assert!(click_text(&mut s, &mut ui, strings::EXIT).is_empty());
        assert!(s.dialog().is_some());
        // Two answers on the first two buttons; Escape answers No.
        assert_eq!(s.dialog_button(&ui, 0), Some(ItemId(0x7)));
        assert!(s.handle(&mut ui, Input::Key(Key::Escape)).is_empty());
        assert!(s.dialog().is_none());
        click_text(&mut s, &mut ui, strings::EXIT);
        s.draw(&mut ui, Viewport::new(1024, 768));
        let yes = s.dialog_button(&ui, 0).unwrap();
        // The box's fixed place (320, 300 from the bottom) and two buttons at x 63 and 129
        // from it, their tops 33 above it (twoteam/behaviour_spec_two_team.md 4.4 (A)).
        let r = s.item_rect(yes, &ui).expect("Yes drawn");
        assert_eq!((r.x, r.y, r.w, r.h), (383.0, 435.0, 64.0, 32.0));
        let no = s.dialog_button(&ui, 1).unwrap();
        assert_eq!(s.item_rect(no, &ui).map(|r| r.x), Some(449.0));
        assert_eq!(s.click_item(&mut ui, yes), Some(vec![Action::Quit]));
    }

    #[test]
    fn single_missions_list_select_and_start() {
        let mut ui = ui();
        let mut s = stack(&mut ui);
        click_text(&mut s, &mut ui, strings::SINGLE_MISSION);
        assert_eq!(s.current(), "single mission menu");
        click_text(&mut s, &mut ui, strings::SINGLE_MISSIONS);
        assert_eq!(s.current(), "single missions");
        let list = ItemId(0x6600_0004);
        let st = s.state().unwrap();
        assert_eq!(st.list(list).map(|l| l.rows.len()), Some(2));
        assert_eq!(st.selected_row(list), Some(0));
        assert_eq!(st.text(ItemId(0x6600_0003)), Some("Alpha briefing"));
        // Second row (rows are 30 px high on a 120 px list).
        s.draw(&mut ui, Viewport::new(1024, 768));
        let r = s.item_rect(list, &ui).unwrap();
        s.click_at(
            &mut ui,
            r.x + 10.0,
            r.y + r.h * 0.25 + 5.0 * r.h / 120.0 + 1.0,
        );
        assert_eq!(s.state().unwrap().selected_row(list), Some(1));
        assert_eq!(
            s.state().unwrap().text(ItemId(0x6600_0003)),
            Some("Bravo briefing")
        );
        let out = s.click_item(&mut ui, ItemId(0x6600_0002)).unwrap();
        let [Action::StartMission(l)] = &out[..] else {
            panic!("{out:?}")
        };
        assert_eq!(l.mission.name, "Bravo");
        assert_eq!(l.boat, None, "no boat list in this layout");
        // Back twice: the back button of the sub-menu, then Escape.
        s.handle(&mut ui, Input::Key(Key::Escape));
        s.draw(&mut ui, Viewport::new(1024, 768));
        s.click_item(&mut ui, ItemId(0x1F00_001C));
        assert_eq!(s.current(), "main menu");
    }

    /// A screen's control with a `ToolTipText` takes the pointer tooltip: it waits while
    /// the pointer rests there, shows at full strength after a second, and ends as the
    /// pointer leaves.
    #[test]
    fn a_screen_control_shows_its_tooltip_after_the_wait() {
        let mut ui = ui();
        let mut s = stack(&mut ui);
        let id = ItemId(0x6300_0009);
        let r = s.item_rect(id, &ui).expect("drawn");
        let (x, y) = (r.x + r.w * 0.5, r.y + r.h * 0.5);
        s.handle(&mut ui, Input::PointerMoved { x, y });
        s.draw(&mut ui, Viewport::new(1024, 768));
        assert_eq!(s.tip.item(), Some(id));
        assert!(s.tip.show((x, y)).is_none(), "not at once");
        s.handle(&mut ui, Input::Tick(1.0));
        s.draw(&mut ui, Viewport::new(1024, 768));
        assert_eq!(s.tip.show((x, y)), Some(((x, y), 1.0)));
        // A control without a text takes none.
        let quiet = s.item_rect(ItemId(0x6300_0004), &ui).expect("drawn");
        let at = (quiet.x + quiet.w * 0.5, quiet.y + quiet.h * 0.5);
        s.handle(&mut ui, Input::PointerMoved { x: at.0, y: at.1 });
        s.draw(&mut ui, Viewport::new(1024, 768));
        assert_eq!(s.tip.item(), None);
    }

    /// Three pages for the animation tests: `pa` with a button and a red bar, `pb` with a
    /// green bar, a list, a value selector and a title, and `pbg` with a blue bar, under
    /// both.
    const FADES: &str = "[Main groups and pages]\r\nGroupsNo=3\r\n1=70;Page pa\r\n2=71;Page pb\r\n3=72;Page pbg\r\n\r\n\
        [G70 I1]\r\nType=1027\r\nItemID=0x70000000\r\nParentID=0x0\r\nPos=0,0,0,0\r\n\
        [G70 I2]\r\nType=1032\r\nItemID=0x70000001\r\nParentID=0x70000000\r\nPos=0,768,200,40\r\n\
        [G70 I3]\r\nType=1039\r\nItemID=0x70000002\r\nParentID=0x70000000\r\nPos=300,768,100,20\r\nRGB=0xFF0000FF, 0x800000FF\r\n\
        [G71 I1]\r\nType=1027\r\nItemID=0x71000000\r\nParentID=0x0\r\nPos=0,0,0,0\r\n\
        [G71 I2]\r\nType=1039\r\nItemID=0x71000002\r\nParentID=0x71000000\r\nPos=300,768,100,20\r\nRGB=0x00FF00FF, 0x008000FF\r\n\
        [G71 I3]\r\nType=1037\r\nItemID=0x71000003\r\nParentID=0x71000000\r\nPos=0,600,300,120\r\nVisibleItems=4\r\n\
        [G71 I4]\r\nType=1041\r\nItemID=0x71000004\r\nParentID=0x71000000\r\nPos=400,600,200,32\r\nMaterials=12\r\nMat 8=l.tga\r\nMat 10=r.tga\r\n\
        [G71 I5]\r\nType=1029\r\nItemID=0x71000005\r\nParentID=0x71000000\r\nPos=0,700,300,30\r\nName=Title\r\nText=7\r\n\
        [G71 I6]\r\nType=1032\r\nItemID=0x71000006\r\nParentID=0x71000000\r\nPos=0,40,40,40\r\nName=BackB\r\n\
        [G72 I1]\r\nType=1027\r\nItemID=0x72000000\r\nParentID=0x0\r\nPos=0,0,0,0\r\n\
        [G72 I2]\r\nType=1039\r\nItemID=0x72000002\r\nParentID=0x72000000\r\nPos=600,768,100,20\r\nRGB=0x0000FFFF, 0x000080FF\r\n";

    const SELECTOR: ItemId = ItemId(0x7100_0004);

    #[derive(Debug)]
    struct PageA;

    impl Screen for PageA {
        fn name(&self) -> &'static str {
            "a"
        }
        fn pages(&self) -> Vec<&'static str> {
            vec!["pbg", "pa"]
        }
        fn enter(&mut self, cx: &mut ScreenCtx<'_>, _again: bool) {
            cx.state.set_slider(ItemId(0x7000_0002), 1.0);
            cx.state.set_slider(ItemId(0x7200_0002), 1.0);
        }
        fn event(&mut self, _cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
            match event {
                UiEvent::Clicked(_) => Nav::Push(Box::new(PageB)),
                _ => Nav::Stay,
            }
        }
    }

    #[derive(Debug)]
    struct PageB;

    impl Screen for PageB {
        fn name(&self) -> &'static str {
            "b"
        }
        fn pages(&self) -> Vec<&'static str> {
            vec!["pbg", "pb"]
        }
        fn enter(&mut self, cx: &mut ScreenCtx<'_>, _again: bool) {
            cx.state.set_slider(ItemId(0x7100_0002), 1.0);
            cx.state.set_slider(ItemId(0x7200_0002), 1.0);
            cx.state
                .set_rows(SELECTOR, vec!["Easy".into(), "Hard".into()]);
            cx.state.select_row(SELECTOR, Some(0), 1);
        }
        fn event(&mut self, _cx: &mut ScreenCtx<'_>, _event: &UiEvent) -> Nav {
            Nav::Stay
        }
    }

    fn fades_ui() -> Ui {
        Ui {
            vfs: Vfs::default(),
            tree: UiTree::new(MenuLayout::parse(FADES.as_bytes()), CanvasPolicy::Auto),
            strings: StringTable::parse(b"7=OPTIONS\r\n"),
            own: StringTable::default(),
            textures: TextureStore::default(),
            fonts: FontStore::default(),
            help: Default::default(),
        }
    }

    /// A bar's background drawn: (command index, alpha).
    type Bar = Option<(usize, u8)>;

    /// The bars' backgrounds drawn: (red page, green page, blue page under both).
    fn bars(s: &mut ScreenStack, ui: &mut Ui) -> (Bar, Bar, Bar) {
        let list = s.draw(ui, Viewport::new(1024, 768));
        let find = |rgb: [u8; 3]| {
            list.cmds.iter().enumerate().find_map(|(i, c)| match c {
                crate::draw::DrawCmd::Fill { color, .. } if color[..3] == rgb => {
                    Some((i, color[3]))
                }
                _ => None,
            })
        };
        (find([0x80, 0, 0]), find([0, 0x80, 0]), find([0, 0, 0x80]))
    }

    /// The alpha of the bars' backgrounds drawn: (red page, green page); the shared blue
    /// page is drawn at full under both.
    fn bar_alphas(s: &mut ScreenStack, ui: &mut Ui) -> (Option<u8>, Option<u8>) {
        let (red, green, blue) = bars(s, ui);
        let (b, alpha) = blue.expect("the shared page is drawn");
        assert_eq!(alpha, 255, "the shared page does not fade");
        for (i, _) in [red, green].into_iter().flatten() {
            assert!(i > b, "the pages drawn over the shared page");
        }
        (red.map(|r| r.1), green.map(|g| g.1))
    }

    /// The first screen shows at once; a pushed page fades in over 0.2 s while the page
    /// left fades out under it, and back the same way.
    #[test]
    fn a_pushed_page_fades_in_over_the_page_left() {
        let mut ui = fades_ui();
        let mut s = ScreenStack::new(&mut ui, FrontEndData::default(), Box::new(PageA));
        assert_eq!(bar_alphas(&mut s, &mut ui), (Some(255), None));
        s.click_item(&mut ui, ItemId(0x7000_0001));
        assert_eq!(s.current(), "b");
        assert_eq!(bar_alphas(&mut s, &mut ui), (Some(255), Some(0)));
        let (red, green, _) = bars(&mut s, &mut ui);
        assert!(
            red.unwrap().0 < green.unwrap().0,
            "the page left under the new one"
        );
        s.handle(&mut ui, Input::Tick(0.5 * PAGE_FADE_SECONDS));
        assert_eq!(bar_alphas(&mut s, &mut ui), (Some(128), Some(128)));
        s.handle(&mut ui, Input::Tick(0.5 * PAGE_FADE_SECONDS));
        assert_eq!(bar_alphas(&mut s, &mut ui), (None, Some(255)));
        assert!(s.leaving.is_none());
        // Back: the same fade the other way.
        s.handle(&mut ui, Input::Key(Key::Escape));
        assert_eq!(s.current(), "a");
        assert_eq!(bar_alphas(&mut s, &mut ui), (Some(0), Some(255)));
        s.handle(&mut ui, Input::Tick(PAGE_FADE_SECONDS));
        assert_eq!(bar_alphas(&mut s, &mut ui), (Some(255), None));
    }

    /// Input during an animation is taken at once and ends the animations: the list
    /// reveal, the typed title and the page fade jump to their end.
    #[test]
    fn input_during_an_animation_is_taken_at_once() {
        let mut ui = fades_ui();
        let mut s = ScreenStack::new(&mut ui, FrontEndData::default(), Box::new(PageA));
        s.draw(&mut ui, Viewport::new(1024, 768));
        s.click_item(&mut ui, ItemId(0x7000_0001));
        let st = s.state().unwrap();
        assert!(s.animating());
        assert_eq!(st.list_alpha(ItemId(0x7100_0003)), 0.0, "the list reveals");
        assert_eq!(
            st.shown_text(ItemId(0x7100_0005), "OPTIONS"),
            "",
            "the title types"
        );
        // The selector's arrow at once, mid-fade: its value moves on and shows scrambled.
        s.draw(&mut ui, Viewport::new(1024, 768));
        let r = s.item_rect(SELECTOR, &ui).expect("drawn");
        s.click_at(&mut ui, r.right() - 2.0, r.y + r.h * 0.5);
        let st = s.state().unwrap();
        assert_eq!(st.selected_row(SELECTOR), Some(1));
        assert_eq!(st.list_alpha(ItemId(0x7100_0003)), 1.0);
        assert_eq!(st.shown_text(ItemId(0x7100_0005), "OPTIONS"), "OPTIONS");
        assert_eq!(st.scramble_steps(SELECTOR), crate::widgets::SCRAMBLE_STEPS);
        assert!(s.leaving.is_none());
        assert_eq!(bar_alphas(&mut s, &mut ui), (None, Some(255)));
        s.handle(&mut ui, Input::Tick(1.0));
        assert_eq!(s.state().unwrap().scramble_steps(SELECTOR), 0);
        assert!(!s.animating());
    }
}
