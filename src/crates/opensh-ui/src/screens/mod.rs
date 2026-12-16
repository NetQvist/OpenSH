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
pub mod career;
pub mod career_desk;
pub mod controls;
pub mod debrief;
pub mod frontend;
pub mod graphics;
pub mod mod_options;
pub mod museum;
pub mod own;
pub mod replays;
pub mod saves;

use opensh_formats::menu::{ItemId, ItemKind};

use crate::Ui;
use crate::draw::{DrawCmd, DrawList};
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
    /// Load a patrol save (SAVED MISSIONS' Load Save).
    LoadGame(std::path::PathBuf),
    /// Keep the running game's recording as a replay of this name (the pause menu's
    /// "Save Replay"; [`replays`]); the game goes on.
    SaveReplay {
        /// The replay's name (the file stem).
        name: String,
    },
    /// Play a replay back (the replay list's Start; [`replays::ReplayList`]).
    PlayReplay(std::path::PathBuf),
    /// "Return to base" at the dock prompt (`debrief::Debrief::dock_prompt`): end the
    /// career patrol at the port docked at; the game resumes until the patrol ends.
    EndPatrolAtPort,
    /// Something chosen that OpenSH does not have yet (saved careers, multiplayer, ...).
    NotAvailable(&'static str),
    /// The controls page's new keys: per changed command (name as in the data), its keys
    /// (names as in the overrides file), `None` for the data set's own keys.
    KeysChanged(Vec<(String, Option<Vec<String>>)>),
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
    /// The key bindings the controls page edits ([`controls::KeyRow`]).
    pub keys: Vec<controls::KeyRow>,
    /// The keys (their names in the key overrides file, as [`Input::Chord`] carries them)
    /// bound to the data's `Help` command: they open the help page over any screen.
    pub help_keys: Vec<String>,
    /// What the display and GPU offer the graphics page ([`graphics::DisplayCaps`]).
    pub display: graphics::DisplayCaps,
    /// The data set's optional mods for the mod options page ([`mod_options`]).
    pub mod_options: mod_options::ModOptionsData,
    /// Where the game keeps career saves (`None`: no folder, saved careers are not offered).
    pub careers_dir: Option<std::path::PathBuf>,
    /// The folder of patrol saves (`None`: nothing to load or save).
    pub saves_dir: Option<std::path::PathBuf>,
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
}

/// The hovered item's tooltip beside the `pointer` ([`Screen::cursor_tooltips`]).
fn cursor_tooltip(
    ui: &mut Ui,
    placed: &[Placed],
    hovered: Option<ItemId>,
    pointer: Option<(f32, f32)>,
    viewport: Viewport,
    out: &mut Vec<crate::draw::DrawCmd>,
) {
    let (Some(id), Some(at)) = (hovered, pointer) else {
        return;
    };
    let Some(p) = placed
        .iter()
        .rev()
        .find(|p| ui.tree.layout.items[p.node].id == id)
    else {
        return;
    };
    let Some(tip) = ui.tree.layout.items[p.node].tooltip_text else {
        return;
    };
    let text = ui.menu_string(tip);
    if text.trim().is_empty() {
        return;
    }
    let scale = p.scale;
    ui.cursor_tooltip(&text, at, scale, (viewport.width, viewport.height), out);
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

    /// The hovered item's `ToolTipText` shows beside the pointer
    /// ([`crate::Ui::cursor_tooltip`]; observed on the office's hotspots).
    fn cursor_tooltips(&self) -> bool {
        false
    }

    /// The answer to a message box: the button index.
    fn dialog(&mut self, _cx: &mut ScreenCtx<'_>, _tag: &'static str, _button: usize) -> Nav {
        Nav::Stay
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

/// The help page shown over a screen (the key table's `Help` in the front end's contexts).
#[derive(Debug)]
struct HelpOverlay {
    view: crate::hud::help::HelpView,
    state: UiState,
}

#[derive(Debug)]
struct Entry {
    screen: Box<dyn Screen>,
    state: UiState,
    pages: Vec<NodeIndex>,
}

/// The screens on screen: a stack (the top one is shown and gets input) plus an optional
/// message box.
#[derive(Debug)]
pub struct ScreenStack {
    stack: Vec<Entry>,
    dialog: Option<(Dialog, UiState)>,
    /// The help page over the top screen (and its message box), if open.
    help: Option<HelpOverlay>,
    placed: Vec<Placed>,
    hovered: Option<ItemId>,
    /// The pointer's last position (screen pixels), for tooltips.
    pointer: Option<(f32, f32)>,
    /// Data the screens edit.
    pub data: FrontEndData,
}

impl ScreenStack {
    /// A stack with `root` entered.
    pub fn new(ui: &mut Ui, data: FrontEndData, root: Box<dyn Screen>) -> ScreenStack {
        let mut s = ScreenStack {
            stack: Vec::new(),
            dialog: None,
            help: None,
            placed: Vec::new(),
            hovered: None,
            pointer: None,
            data,
        };
        let mut actions = Vec::new();
        s.push(ui, root, &mut actions);
        s
    }

    /// The name of the screen on top.
    pub fn current(&self) -> &'static str {
        self.stack.last().map_or("", |e| e.screen.name())
    }

    /// The open message box, if any.
    pub fn dialog(&self) -> Option<&Dialog> {
        self.dialog.as_ref().map(|(d, _)| d)
    }

    /// The pages drawn (bottom to top), the message box group last.
    pub fn pages(&self, ui: &Ui) -> Vec<NodeIndex> {
        let mut pages = self.stack.last().map_or(Vec::new(), |e| e.pages.clone());
        if self.dialog.is_some()
            && let Some(n) = ui.tree.node(ItemId(message::GROUP))
        {
            pages.push(n);
        }
        if let Some(n) = self.help.as_ref().and_then(|h| h.view.page) {
            pages.push(n);
        }
        pages
    }

    /// The help page is open over the screen.
    pub fn help_open(&self) -> bool {
        self.help.is_some()
    }

    /// Opens the data's help page over the screen (and its message box), on its first
    /// section; the page closes with its Close button, Escape or the help key again. Does
    /// nothing when the layout has no help page or it is open.
    pub fn open_help(&mut self, ui: &Ui) {
        if self.help.is_some() || self.stack.is_empty() {
            return;
        }
        let mut hot = std::collections::HashMap::new();
        let mut view = crate::hud::help::HelpView::bind(&ui.tree, &mut hot);
        let Some(page) = view.page else {
            return;
        };
        let mut state = Self::fresh_state(ui, &[page]);
        view.show(ui, &mut state, 1);
        self.help = Some(HelpOverlay { view, state });
        self.placed.clear();
    }

    /// The text the help page's list shows (for scripted input and tests).
    pub fn help_text(&self, list: ItemId) -> Option<String> {
        self.help
            .as_ref()
            .and_then(|h| h.state.text(list).map(str::to_string))
    }

    fn is_help_key(&self, chord: &str) -> bool {
        self.data.help_keys.iter().any(|k| k == chord)
    }

    /// Input while the help page is open: it takes everything; its section buttons choose
    /// a section, Close, Escape and the help key close it.
    fn handle_help(&mut self, ui: &Ui, input: Input) {
        let help_key = matches!(&input, Input::Chord(name) if self.is_help_key(name));
        let Some(h) = self.help.as_mut() else {
            return;
        };
        let group = h.view.page;
        let placed: Vec<Placed> = self
            .placed
            .iter()
            .filter(|p| Some(ui.tree.nodes[p.node].root) == group)
            .copied()
            .collect();
        let tree = &ui.tree;
        let clicked = match input {
            Input::PointerMoved { x, y } => {
                h.state.pointer_moved(tree, &placed, x, y);
                None
            }
            Input::PointerDown { x, y } => {
                h.state.pointer_pressed(tree, &placed, x, y);
                None
            }
            Input::PointerUp { x, y } => match h.state.pointer_released(tree, &placed, x, y) {
                Some(UiEvent::Clicked(id)) => Some(id),
                _ => None,
            },
            Input::Wheel { x, y, lines } => {
                h.state.wheel(tree, &placed, x, y, lines);
                None
            }
            Input::Key(Key::Escape) => h.view.close,
            Input::Chord(_) if help_key => h.view.close,
            _ => None,
        };
        let Some(id) = clicked else {
            return;
        };
        if Some(id) == h.view.close {
            self.help = None;
            self.placed.clear();
        } else if let Some(&(_, n)) = h.view.sections.iter().find(|(i, _)| *i == id) {
            h.view.show(ui, &mut h.state, n);
        }
    }

    /// The top screen's item state (for tests and debugging).
    pub fn state(&self) -> Option<&UiState> {
        self.stack.last().map(|e| &e.state)
    }

    fn resolve_pages(ui: &Ui, screen: &dyn Screen) -> Vec<NodeIndex> {
        screen
            .pages()
            .into_iter()
            .filter_map(|p| {
                let n = ui.tree.find_page(p);
                if n.is_none() {
                    tracing::warn!(page = p, "ui: screen page missing");
                }
                n
            })
            .collect()
    }

    fn fresh_state(ui: &Ui, pages: &[NodeIndex]) -> UiState {
        let mut state = UiState::default();
        for &p in pages {
            state.hide_modal_groups(&ui.tree, p);
            // The selection marker (`Sel`, an orange frame) is moved by the engine onto
            // the item in focus; it starts hidden (ours).
            for n in ui.tree.subtree(p) {
                let item = &ui.tree.layout.items[n];
                if item
                    .name
                    .as_deref()
                    .is_some_and(|n| n.trim().eq_ignore_ascii_case("sel"))
                {
                    state.set_visible(item.id, false);
                }
            }
        }
        state
    }

    fn push(&mut self, ui: &mut Ui, screen: Box<dyn Screen>, actions: &mut Vec<Action>) {
        let pages = Self::resolve_pages(ui, screen.as_ref());
        let state = Self::fresh_state(ui, &pages);
        self.stack.push(Entry {
            screen,
            state,
            pages,
        });
        self.enter_top(ui, false, actions);
    }

    fn enter_top(&mut self, ui: &mut Ui, again: bool, actions: &mut Vec<Action>) {
        let Some(e) = self.stack.last_mut() else {
            return;
        };
        let mut cx = ScreenCtx {
            ui,
            state: &mut e.state,
            data: &mut self.data,
            pages: &e.pages,
            actions,
        };
        e.screen.enter(&mut cx, again);
        if !again {
            actions.push(Action::Entered(e.screen.name()));
        }
        self.placed.clear();
    }

    fn apply(&mut self, ui: &mut Ui, nav: Nav, actions: &mut Vec<Action>) {
        match nav {
            Nav::Stay => {}
            Nav::Push(s) => self.push(ui, s, actions),
            Nav::Pop => {
                if self.stack.len() > 1 {
                    self.stack.pop();
                    self.enter_top(ui, true, actions);
                }
            }
            Nav::Replace(s) => {
                self.stack.pop();
                self.push(ui, s, actions);
            }
            Nav::Root(s) => {
                self.stack.clear();
                self.push(ui, s, actions);
            }
            Nav::Ask(d) => self.open_dialog(ui, d),
        }
    }

    fn open_dialog(&mut self, ui: &Ui, d: Dialog) {
        let mut state = UiState::default();
        state.set_text(ItemId(message::TITLE), d.title.clone());
        state.set_text(ItemId(message::TEXT), d.text.clone());
        let slots = dialog_slots(ui, d.buttons.len());
        for (i, &b) in message::BUTTONS.iter().enumerate() {
            let label = slots
                .iter()
                .position(|&s| s == i)
                .and_then(|k| d.buttons.get(k));
            match label {
                Some(l) => state.set_text(ItemId(b), l.clone()),
                None => state.set_visible(ItemId(b), false),
            }
        }
        if ui.tree.node(ItemId(message::GROUP)).is_none() {
            tracing::warn!("ui: no message box group in the layout");
        }
        self.dialog = Some((d, state));
        self.placed.clear();
    }

    fn with_top<R>(
        &mut self,
        ui: &mut Ui,
        actions: &mut Vec<Action>,
        f: impl FnOnce(&mut dyn Screen, &mut ScreenCtx<'_>) -> R,
    ) -> Option<R> {
        let e = self.stack.last_mut()?;
        let mut cx = ScreenCtx {
            ui,
            state: &mut e.state,
            data: &mut self.data,
            pages: &e.pages,
            actions,
        };
        Some(f(e.screen.as_mut(), &mut cx))
    }

    /// Feeds one input; returns the actions for the game.
    pub fn handle(&mut self, ui: &mut Ui, input: Input) -> Vec<Action> {
        let mut actions = Vec::new();
        if let Input::Tick(dt) = input {
            if let Some(e) = self.stack.last_mut() {
                e.state.tick(dt);
            }
            return actions;
        }
        if self.help.is_some() {
            self.handle_help(ui, input);
            return actions;
        }
        if let Input::Chord(name) = &input
            && self.dialog.is_some()
        {
            if self.is_help_key(name) {
                self.open_help(ui);
            }
            return actions;
        }
        if self.dialog.is_some() {
            self.handle_dialog(ui, input, &mut actions);
            return actions;
        }
        if let Input::Chord(name) = &input {
            if let Some(nav) = self
                .with_top(ui, &mut actions, |s, cx| s.chord(cx, name))
                .flatten()
            {
                self.apply(ui, nav, &mut actions);
            } else if self.is_help_key(name) {
                // A key no screen used: the table's `Help` opens the help page.
                self.open_help(ui);
            }
            return actions;
        }
        let pointer = match input {
            Input::PointerDown { x, y } => Some((PointerPhase::Down, x, y)),
            Input::PointerMoved { x, y } => Some((PointerPhase::Moved, x, y)),
            Input::PointerUp { x, y } => Some((PointerPhase::Up, x, y)),
            _ => None,
        };
        if let Some((_, x, y)) = pointer {
            self.pointer = Some((x, y));
        }
        if let Some((phase, x, y)) = pointer {
            let event = PointerEvent {
                phase,
                x,
                y,
                under: self
                    .placed
                    .iter()
                    .rev()
                    .filter(|p| p.rect.contains(x, y))
                    .map(|p| (ui.tree.layout.items[p.node].id, p.scale))
                    .collect(),
            };
            let taken = self
                .with_top(ui, &mut actions, |s, cx| s.pointer(cx, &event))
                .flatten();
            if let Some(nav) = taken {
                self.apply(ui, nav, &mut actions);
                return actions;
            }
        }
        let placed = std::mem::take(&mut self.placed);
        let event = {
            let Some(e) = self.stack.last_mut() else {
                return actions;
            };
            let tree = &ui.tree;
            let st = &mut e.state;
            match &input {
                Input::PointerMoved { x, y } => st.pointer_moved(tree, &placed, *x, *y),
                Input::PointerDown { x, y } => st.pointer_pressed(tree, &placed, *x, *y),
                Input::PointerUp { x, y } => st.pointer_released(tree, &placed, *x, *y),
                Input::Wheel { x, y, lines } => st.wheel(tree, &placed, *x, *y, *lines),
                Input::Text(t) => st.text_input(tree, t),
                Input::Key(Key::Escape) if st.focus.is_none() => {
                    self.placed = placed;
                    let nav = self
                        .with_top(ui, &mut actions, |s, cx| s.back(cx))
                        .unwrap_or(Nav::Stay);
                    self.apply(ui, nav, &mut actions);
                    return actions;
                }
                Input::Key(k) => st.key(*k),
                Input::Tick(_) | Input::Chord(_) => None,
            }
        };
        self.placed = placed;
        let hovered = self.stack.last().and_then(|e| e.state.hovered);
        if hovered != self.hovered {
            self.hovered = hovered;
            self.with_top(ui, &mut actions, |s, cx| s.hover(cx, hovered));
        }
        if let Some(ev) = event {
            let is_back = matches!(ev, UiEvent::Clicked(id) if is_back_button(ui, id));
            let nav = self
                .with_top(ui, &mut actions, |s, cx| {
                    if is_back {
                        s.back(cx)
                    } else {
                        s.event(cx, &ev)
                    }
                })
                .unwrap_or(Nav::Stay);
            self.apply(ui, nav, &mut actions);
        }
        actions
    }

    fn handle_dialog(&mut self, ui: &mut Ui, input: Input, actions: &mut Vec<Action>) {
        let Some(group) = ui.tree.node(ItemId(message::GROUP)) else {
            // No message box in this layout: answer with the first button.
            if let Some((d, _)) = self.dialog.take() {
                let nav = self
                    .with_top(ui, actions, |s, cx| s.dialog(cx, d.tag, 0))
                    .unwrap_or(Nav::Stay);
                self.apply(ui, nav, actions);
            }
            return;
        };
        // Only the message box takes the pointer while it is open.
        let placed: Vec<Placed> = self
            .placed
            .iter()
            .filter(|p| ui.tree.nodes[p.node].root == group)
            .copied()
            .collect();
        let Some((d, st)) = self.dialog.as_mut() else {
            return;
        };
        let slots = dialog_slots(ui, d.buttons.len());
        let tree = &ui.tree;
        let answer = match input {
            Input::PointerMoved { x, y } => {
                st.pointer_moved(tree, &placed, x, y);
                None
            }
            Input::PointerDown { x, y } => {
                st.pointer_pressed(tree, &placed, x, y);
                None
            }
            Input::PointerUp { x, y } => match st.pointer_released(tree, &placed, x, y) {
                Some(UiEvent::Clicked(id)) => message::BUTTONS
                    .iter()
                    .position(|&b| b == id.0)
                    .and_then(|i| slots.iter().position(|&s| s == i)),
                _ => None,
            },
            // Escape answers with the last button ("No").
            Input::Key(Key::Escape) => d.buttons.len().checked_sub(1),
            _ => None,
        };
        let Some(answer) = answer else {
            return;
        };
        let tag = d.tag;
        self.dialog = None;
        self.placed.clear();
        let nav = self
            .with_top(ui, actions, |s, cx| s.dialog(cx, tag, answer))
            .unwrap_or(Nav::Stay);
        self.apply(ui, nav, actions);
    }

    /// Draws the current screen (and message box) for `viewport`; keeps the placed items
    /// for the next inputs.
    pub fn draw(&mut self, ui: &mut Ui, viewport: Viewport) -> DrawList {
        let pages = self.pages(ui);
        let Some(top) = self.stack.last() else {
            return DrawList::default();
        };
        let mut list = ui.draw(
            &pages[..top.pages.len()],
            viewport,
            &top.state,
            &Default::default(),
        );
        if self.dialog.is_none() && self.help.is_none() && top.screen.cursor_tooltips() {
            cursor_tooltip(
                ui,
                &list.placed,
                top.state.hovered,
                self.pointer,
                viewport,
                &mut list.cmds,
            );
        }
        let mut next = top.pages.len();
        if let Some((_, st)) = &self.dialog {
            let mut d = ui.draw(&pages[next..=next], viewport, st, &Default::default());
            centre_dialog(ui, &mut d, viewport);
            list.cmds.append(&mut d.cmds);
            list.placed.append(&mut d.placed);
            next += 1;
        }
        if let Some(h) = &self.help {
            let mut d = ui.draw(&pages[next..], viewport, &h.state, &Default::default());
            list.cmds.append(&mut d.cmds);
            list.placed.append(&mut d.placed);
        }
        self.placed = list.placed.clone();
        list
    }

    /// An item of the shown pages (message box included) by string id (`Text=`), for
    /// scripted input.
    pub fn item_by_text(&self, ui: &Ui, text: u32) -> Option<ItemId> {
        self.pages(ui).into_iter().find_map(|p| {
            ui.tree.subtree(p).into_iter().find_map(|n| {
                let item = &ui.tree.layout.items[n];
                (item.text == Some(text)).then_some(item.id)
            })
        })
    }

    /// An item of the shown pages by name (case-insensitive), for scripted input. Buttons,
    /// radios and check boxes come first, groups (containers, not click targets) last
    /// (`Page Uboat` names its tab radios, their panels' groups and a picture alike).
    pub fn item_named(&self, ui: &Ui, name: &str) -> Option<ItemId> {
        let rank = |k: ItemKind| match k {
            ItemKind::Button | ItemKind::Radio | ItemKind::CheckBox => 0,
            ItemKind::Group => 2,
            _ => 1,
        };
        let pages = self.pages(ui);
        let items = &ui.tree.layout.items;
        (0..3).find_map(|want: u8| {
            find::in_pages(&ui.tree, &pages, name)
                .find(|&n| rank(items[n].kind) == want)
                .map(|n| items[n].id)
        })
    }

    /// The message box's button `i` (0-based among the shown answers), for scripted input.
    pub fn dialog_button(&self, ui: &Ui, i: usize) -> Option<ItemId> {
        let (d, _) = self.dialog.as_ref()?;
        let slot = *dialog_slots(ui, d.buttons.len()).get(i)?;
        Some(ItemId(message::BUTTONS[slot]))
    }

    /// The screen rectangle of an item from the last draw.
    pub fn item_rect(&self, id: ItemId, ui: &Ui) -> Option<crate::tree::Rect> {
        self.placed
            .iter()
            .rev()
            .find(|p| ui.tree.layout.items[p.node].id == id)
            .map(|p| p.rect)
    }

    /// The screen rectangle centre of an item from the last draw (for scripted input).
    pub fn item_center(&self, id: ItemId, ui: &Ui) -> Option<(f32, f32)> {
        self.placed
            .iter()
            .rev()
            .find(|p| ui.tree.layout.items[p.node].id == id)
            .map(|p| (p.rect.x + p.rect.w * 0.5, p.rect.y + p.rect.h * 0.5))
    }

    /// Clicks an item of the last draw (pointer down and up at its centre); `None` when
    /// it was not drawn.
    pub fn click_item(&mut self, ui: &mut Ui, id: ItemId) -> Option<Vec<Action>> {
        let (x, y) = self.item_center(id, ui)?;
        self.click_at(ui, x, y)
    }

    /// Clicks at a screen point (moves there first).
    pub fn click_at(&mut self, ui: &mut Ui, x: f32, y: f32) -> Option<Vec<Action>> {
        let mut out = self.handle(ui, Input::PointerMoved { x, y });
        out.extend(self.handle(ui, Input::PointerDown { x, y }));
        out.extend(self.handle(ui, Input::PointerUp { x, y }));
        Some(out)
    }
}

/// The message-box button slots used for `n` answers: two answers take the middle
/// buttons, otherwise from the left (ours).
pub(crate) fn dialog_slots(ui: &Ui, n: usize) -> Vec<usize> {
    // Buttons the layout places (the mods position only the first two).
    let usable: Vec<usize> = (0..message::BUTTONS.len())
        .filter(|&i| {
            ui.tree
                .node(ItemId(message::BUTTONS[i]))
                .is_some_and(|node| ui.tree.nodes[node].rect.is_some())
        })
        .collect();
    if usable.len() < message::BUTTONS.len() {
        return usable.into_iter().take(n).collect();
    }
    // All four placed (stock): fewer answers use the middle ones (ours).
    match n {
        1 => vec![1],
        2 => vec![1, 2],
        3 => vec![0, 1, 2],
        _ => vec![0, 1, 2, 3],
    }
}

/// The back button of a page: an item named `BackB` (every stock sub-page has one, a
/// left-pointing arrow at the bottom left; observed).
fn is_back_button(ui: &Ui, id: ItemId) -> bool {
    ui.tree.node(id).is_some_and(|n| {
        ui.tree.layout.items[n]
            .name
            .as_deref()
            .is_some_and(|s| s.trim().eq_ignore_ascii_case("backb"))
    })
}

/// Moves a drawn message box to the centre of the viewport. The box's layout position is
/// near the centre of the stock canvas; the mods' larger canvases leave it off centre or
/// partly off screen, so OpenSH centres it (ours).
pub(crate) fn centre_dialog(ui: &Ui, list: &mut DrawList, viewport: Viewport) {
    let items = &ui.tree.layout.items;
    let mut bounds: Option<(f32, f32, f32, f32)> = None;
    for p in &list.placed {
        if items[p.node].id.0 == message::GROUP || p.rect.w <= 0.0 || p.rect.h <= 0.0 {
            continue;
        }
        let r = p.rect;
        bounds = Some(match bounds {
            None => (r.x, r.y, r.x + r.w, r.y + r.h),
            Some((a, b, c, d)) => (a.min(r.x), b.min(r.y), c.max(r.x + r.w), d.max(r.y + r.h)),
        });
    }
    let Some((x0, y0, x1, y1)) = bounds else {
        return;
    };
    let dx = (viewport.width - (x1 - x0)) * 0.5 - x0;
    let dy = (viewport.height - (y1 - y0)) * 0.5 - y0;
    let shift = |r: &mut crate::tree::Rect| {
        r.x += dx;
        r.y += dy;
    };
    for cmd in &mut list.cmds {
        match cmd {
            DrawCmd::Image { dst, clip, .. } => {
                shift(dst);
                if let Some(c) = clip {
                    shift(c);
                }
            }
            DrawCmd::Rotated {
                dst, pivot, clip, ..
            } => {
                shift(dst);
                pivot[0] += dx;
                pivot[1] += dy;
                if let Some(c) = clip {
                    shift(c);
                }
            }
            DrawCmd::Fill { dst, .. } => shift(dst),
            DrawCmd::ExtendEdges { content } => shift(content),
        }
    }
    for p in &mut list.placed {
        shift(&mut p.rect);
    }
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
        [G63 I4]\r\nType=1032\r\nItemID=0x63000009\r\nParentID=0x63000000\r\nPos=0,600,200,40\r\nText=71\r\n\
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
        // Two answers on the middle buttons; Escape answers No.
        assert_eq!(s.dialog_button(&ui, 0), Some(ItemId(0x8)));
        assert!(s.handle(&mut ui, Input::Key(Key::Escape)).is_empty());
        assert!(s.dialog().is_none());
        click_text(&mut s, &mut ui, strings::EXIT);
        s.draw(&mut ui, Viewport::new(1024, 768));
        let yes = s.dialog_button(&ui, 0).unwrap();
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
}
