//! The contact dialog ("automatic target spotting"; `documentation/ui/hud/contact-dialog.md`, "Contact
//! dialog"): when a contact first comes into sight the original shows a modal box over the
//! station, "`<TYPE>` SPOTTED!" with three answers (engage, maintain current orders, dive to
//! periscope depth) and a "Set as default action" tick box. Observed by an agent playing
//! the original stock game (2026-12-12): no key works until a line is clicked, the box
//! stays up indefinitely (12 minutes) and the game runs on behind it.
//!
//! Data: the HUD page's group `Group automatic target spotting` (`Message box` with the
//! buttons `Engage`, `Maintain orders`, `Dive`, the check box `Always` and the title text
//! `Message`; a full-screen `Bkgr capture` layer), menu strings 2670–2678 (the file's
//! comment calls them "Automatic target spotting", in a fixed order). The game decides
//! when to open it and what the answers do ([`SpottingAnswer`]).

use opensh_formats::menu::ItemId;

use super::find;
use crate::Ui;
use crate::state::UiState;
use crate::tree::{NodeIndex, UiTree};

/// The layout group of the dialog (a modal group of the HUD page).
pub const GROUP: &str = "Group automatic target spotting";
/// Menu string of the first answer (`Engage target!`); the others follow.
pub const ANSWER_STRING: u32 = 2670;
/// Menu string of the first title (`WARSHIP SPOTTED!`); the kinds follow in
/// [`SpottedKind::ALL`] order.
pub const TITLE_STRING: u32 = 2673;
/// Menu string of the tick box (`Set as default action`).
pub const DEFAULT_STRING: u32 = 2678;

/// What was spotted (the order of strings 2673–2677).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SpottedKind {
    /// A warship.
    Warship,
    /// A merchant.
    Merchant,
    /// A submarine.
    Submarine,
    /// An aircraft.
    Aircraft,
    /// A land unit.
    GroundUnit,
}

impl SpottedKind {
    /// Every kind in string order.
    pub const ALL: [SpottedKind; 5] = [
        SpottedKind::Warship,
        SpottedKind::Merchant,
        SpottedKind::Submarine,
        SpottedKind::Aircraft,
        SpottedKind::GroundUnit,
    ];

    /// Index 0..5 (string order).
    pub fn index(self) -> usize {
        self as usize
    }

    /// The title's menu string.
    pub fn title_string(self) -> u32 {
        TITLE_STRING + self.index() as u32
    }
}

/// The dialog's answers (the order of strings 2670–2672).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SpottingChoice {
    /// "Engage target!".
    Engage,
    /// "Maintain current orders!".
    Maintain,
    /// "Dive to periscope depth!".
    Dive,
}

impl SpottingChoice {
    /// Every answer in string order.
    pub const ALL: [SpottingChoice; 3] = [
        SpottingChoice::Engage,
        SpottingChoice::Maintain,
        SpottingChoice::Dive,
    ];

    /// The answer's menu string.
    pub fn string(self) -> u32 {
        ANSWER_STRING + self as u32
    }

    /// The layout name of its button.
    fn button(self) -> &'static str {
        match self {
            SpottingChoice::Engage => "Engage",
            SpottingChoice::Maintain => "Maintain orders",
            SpottingChoice::Dive => "Dive",
        }
    }
}

/// The player's answer ([`super::Hud::take_spotting_answers`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpottingAnswer {
    /// What the dialog was about.
    pub kind: SpottedKind,
    /// The line clicked.
    pub choice: SpottingChoice,
    /// "Set as default action" was ticked: give this answer for this kind at once from now
    /// on (the box still asks; `opensh::spotting`).
    pub set_default: bool,
}

/// The dialog's items and state.
#[derive(Debug, Default)]
pub(crate) struct SpottingDialog {
    group: Option<ItemId>,
    message_box: Option<ItemId>,
    title: Option<ItemId>,
    check: Option<ItemId>,
    buttons: Vec<(ItemId, SpottingChoice)>,
    open: Option<SpottedKind>,
    answers: Vec<SpottingAnswer>,
}

/// A click on the dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SpottingHot {
    /// An answer line.
    Answer(SpottingChoice),
    /// The tick box.
    Default,
}

impl SpottingDialog {
    /// Binds the group under the HUD page (nothing when the layout lacks it).
    pub(crate) fn bind(tree: &UiTree, page: NodeIndex) -> Self {
        let Some(node) = find::node(tree, page, GROUP) else {
            return Self::default();
        };
        let f = |name: &str| find::id(tree, node, name);
        Self {
            group: Some(tree.layout.items[node].id),
            message_box: f("Message box"),
            title: f("Message"),
            check: f("Always"),
            buttons: SpottingChoice::ALL
                .into_iter()
                .filter_map(|c| f(c.button()).map(|id| (id, c)))
                .collect(),
            open: None,
            answers: Vec::new(),
        }
    }

    /// Whether the layout has the dialog.
    pub(crate) fn bound(&self) -> bool {
        self.group.is_some() && !self.buttons.is_empty()
    }

    /// The clickable items: (item, what a click does).
    pub(crate) fn hot(&self) -> Vec<(ItemId, SpottingHot)> {
        self.buttons
            .iter()
            .map(|&(id, c)| (id, SpottingHot::Answer(c)))
            .chain(self.check.map(|id| (id, SpottingHot::Default)))
            .collect()
    }

    pub(crate) fn open(&self) -> Option<SpottedKind> {
        self.open
    }

    /// Opens the dialog for `kind` (the tick box starts clear); replaces an open one.
    pub(crate) fn show(&mut self, kind: SpottedKind, state: &mut UiState) {
        self.open = Some(kind);
        if let Some(c) = self.check {
            state.set_selected(c, false);
        }
    }

    /// Ticks or clears the open dialog's "Set as default action".
    pub(crate) fn set_ticked(&mut self, on: bool, state: &mut UiState) {
        if let (Some(_), Some(c)) = (self.open, self.check) {
            state.set_selected(c, on);
        }
    }

    /// Closes it without an answer.
    pub(crate) fn close(&mut self) {
        self.open = None;
    }

    /// A click on one of its items.
    pub(crate) fn click(&mut self, hot: SpottingHot, state: &mut UiState) {
        let Some(kind) = self.open else {
            return;
        };
        match hot {
            SpottingHot::Default => {
                if let Some(c) = self.check {
                    let on = !state.is_selected(c);
                    state.set_selected(c, on);
                }
            }
            SpottingHot::Answer(choice) => {
                let set_default = self.check.is_some_and(|c| state.is_selected(c));
                self.answers.push(SpottingAnswer {
                    kind,
                    choice,
                    set_default,
                });
                self.open = None;
            }
        }
    }

    pub(crate) fn take_answers(&mut self) -> Vec<SpottingAnswer> {
        std::mem::take(&mut self.answers)
    }

    /// The shift that centres the box on the group's full-screen area, as stock's data has it
    /// exactly; the packs' layouts leave it up and to the left on their taller canvas (*ours*
    /// for them).
    fn centring(&self, tree: &UiTree) -> Option<(ItemId, (f32, f32))> {
        let screen = tree.nodes[tree.node(self.group?)?].rect?;
        let id = self.message_box?;
        let at = tree.nodes[tree.node(id)?].rect?;
        let dx = screen.x + (screen.w - at.w) * 0.5 - at.x;
        let dy = screen.y + (screen.h - at.h) * 0.5 - at.y;
        Some((id, (dx.round(), dy.round())))
    }

    /// Shows or hides the group, centres the box and sets the title (every update).
    pub(crate) fn apply(&self, ui: &Ui, state: &mut UiState) {
        let Some(group) = self.group else {
            return;
        };
        state.set_visible(group, self.open.is_some());
        if let Some((id, shift)) = self.centring(&ui.tree) {
            state.set_offset(id, Some(shift));
        }
        if let (Some(kind), Some(t)) = (self.open, self.title) {
            state.set_text(t, ui.menu_string(kind.title_string()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::{FontStore, TextureStore};
    use crate::hud::Hud;
    use crate::placement::Viewport;
    use crate::screens::Input;
    use crate::tree::CanvasPolicy;
    use opensh_formats::menu::{MenuLayout, StringTable};
    use opensh_vfs::Vfs;

    /// A synthetic HUD page with the dialog group (full screen, so hidden at bind) and a
    /// station button under it; positions as in the stock 1024×768 layout.
    const L: &str = "[Main groups and pages]\r\nGroupsNo=1\r\n1=3F;Page layout\r\n\r\n\
        [G3F I1]\r\nType=1027\r\nItemID=0x3F000000\r\nParentID=0x0\r\nPos=0,0,0,0\r\nName=Page layout\r\n\
        [G3F I2]\r\nType=1032\r\nItemID=0x3F000010\r\nParentID=0x3F000000\r\nPos=300,500,100,40\r\nName=Other\r\n\
        [G3F I3]\r\nType=1026\r\nItemID=0x3F330000\r\nParentID=0x3F000000\r\nPos=0,768,1024,768\r\nName=Group automatic target spotting\r\n\
        [G3F I4]\r\nType=1030\r\nItemID=0x3F3300FF\r\nParentID=0x3F330000\r\nPos=0,0,1024,768\r\nName=Bkgr capture\r\n\
        [G3F I5]\r\nType=1026\r\nItemID=0x3F340000\r\nParentID=0x3F330000\r\nPos=287,-234,450,300\r\nName=Message box\r\n\
        [G3F I6]\r\nType=1029\r\nItemID=0x3F340001\r\nParentID=0x3F340000\r\nPos=0,-2,450,90\r\nName=Message\r\nText=2673\r\n\
        [G3F I7]\r\nType=1032\r\nItemID=0x3F340002\r\nParentID=0x3F340000\r\nPos=65,-120,320,30\r\nName=Engage\r\nText=2670\r\n\
        [G3F I8]\r\nType=1032\r\nItemID=0x3F340003\r\nParentID=0x3F340000\r\nPos=65,-160,320,30\r\nName=Maintain orders\r\nText=2671\r\n\
        [G3F I9]\r\nType=1032\r\nItemID=0x3F340004\r\nParentID=0x3F340000\r\nPos=65,-200,320,30\r\nName=Dive\r\nText=2672\r\n\
        [G3F I10]\r\nType=1033\r\nItemID=0x3F340005\r\nParentID=0x3F340000\r\nPos=65,-247,322,43\r\nName=Always\r\nText=2678\r\n";

    fn ui() -> Ui {
        Ui {
            vfs: Vfs::default(),
            tree: UiTree::new(MenuLayout::parse(L.as_bytes()), CanvasPolicy::Auto),
            strings: StringTable::parse(
                b"2670=Engage target!\r\n2673=WARSHIP SPOTTED!\r\n2674=MERCHANT SPOTTED!\r\n",
            ),
            own: StringTable::default(),
            textures: TextureStore::default(),
            fonts: FontStore::default(),
            help: Default::default(),
        }
    }

    fn click(hud: &mut Hud, ui: &mut Ui, id: u32) -> bool {
        hud.draw(ui, Viewport::new(1024, 768));
        let r = hud.item_rect(ui, ItemId(id)).expect("placed");
        let (x, y) = (r.x + r.w * 0.5, r.y + r.h * 0.5);
        hud.handle(ui, &Input::PointerDown { x, y }) | hud.handle(ui, &Input::PointerUp { x, y })
    }

    #[test]
    fn strings_follow_the_data_order() {
        assert_eq!(SpottedKind::Merchant.title_string(), 2674);
        assert_eq!(SpottedKind::GroundUnit.title_string(), 2677);
        assert_eq!(SpottingChoice::Dive.string(), 2672);
    }

    #[test]
    fn modal_until_a_line_is_clicked() {
        let mut ui = ui();
        let mut hud = Hud::new(&ui);
        assert!(hud.spotting_bound());
        assert!(
            !hud.state().is_visible(ItemId(0x3F33_0000)),
            "hidden at start"
        );
        hud.show_spotting(&ui, SpottedKind::Merchant);
        assert_eq!(hud.spotting(), Some(SpottedKind::Merchant));
        assert!(hud.state().is_visible(ItemId(0x3F33_0000)));
        assert_eq!(
            hud.state().text(ItemId(0x3F34_0001)),
            Some("MERCHANT SPOTTED!")
        );
        // Keys, wheel and clicks elsewhere are swallowed; the dialog stays.
        assert!(hud.handle(&ui, &Input::Key(crate::state::Key::Escape)));
        assert!(click(&mut hud, &mut ui, 0x3F00_0010));
        assert!(hud.take_commands().is_empty());
        assert_eq!(hud.spotting(), Some(SpottedKind::Merchant));
        assert!(hud.take_spotting_answers().is_empty());
        // Tick the box, then answer.
        assert!(click(&mut hud, &mut ui, 0x3F34_0005));
        assert!(hud.state().is_selected(ItemId(0x3F34_0005)));
        assert!(click(&mut hud, &mut ui, 0x3F34_0004));
        assert_eq!(
            hud.take_spotting_answers(),
            vec![SpottingAnswer {
                kind: SpottedKind::Merchant,
                choice: SpottingChoice::Dive,
                set_default: true,
            }]
        );
        assert_eq!(hud.spotting(), None);
        hud.update(&ui, hud.model().clone());
        assert!(!hud.state().is_visible(ItemId(0x3F33_0000)));
    }

    #[test]
    fn each_line_answers_and_the_box_starts_clear() {
        let mut ui = ui();
        let mut hud = Hud::new(&ui);
        for (id, choice) in [
            (0x3F34_0002, SpottingChoice::Engage),
            (0x3F34_0003, SpottingChoice::Maintain),
        ] {
            hud.show_spotting(&ui, SpottedKind::Warship);
            assert!(!hud.state().is_selected(ItemId(0x3F34_0005)));
            assert!(click(&mut hud, &mut ui, id));
            let a = hud.take_spotting_answers();
            assert_eq!(a.len(), 1);
            assert_eq!((a[0].choice, a[0].set_default), (choice, false));
        }
        // A kind with a saved answer opens ticked; answering keeps it ticked.
        hud.show_spotting(&ui, SpottedKind::Warship);
        hud.set_spotting_ticked(&ui, true);
        assert!(hud.state().is_selected(ItemId(0x3F34_0005)));
        assert!(click(&mut hud, &mut ui, 0x3F34_0003));
        assert!(hud.take_spotting_answers()[0].set_default);
        // Closed without an answer.
        hud.show_spotting(&ui, SpottedKind::Aircraft);
        hud.close_spotting(&ui);
        assert_eq!(hud.spotting(), None);
        assert!(hud.take_spotting_answers().is_empty());
    }
}
