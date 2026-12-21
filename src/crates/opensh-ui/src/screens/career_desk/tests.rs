//! The career pages over a desk of our own.

use super::super::career::{CareerStart, PatrolStartPage, strings};
use super::*;
use crate::Ui;
use crate::assets::{FontStore, TextureStore};
use crate::state::UiState;
use crate::tree::{CanvasPolicy, UiTree};
use opensh_formats::menu::{MenuLayout, StringTable};

/// A desk with one dockyard page and one answer to "may she sail?".
struct OneDesk {
    dockyard: DockyardView,
    sail: Result<(), Said>,
}

impl CareerDesk for OneDesk {
    fn starts(&self) -> Vec<CareerStart> {
        Vec::new()
    }
    fn saved_careers(&self, _: &Path) -> Vec<SavedCareer> {
        Vec::new()
    }
    fn saved_career(&self, _: &Path) -> Option<SavedCareer> {
        None
    }
    fn new_career(
        &self,
        _: &Path,
        _: &CareerStart,
        _: &str,
        _: &[bool],
        _: u64,
    ) -> Option<PathBuf> {
        None
    }
    fn dockyard(&self, _: &Path) -> Option<DockyardView> {
        Some(self.dockyard.clone())
    }
    fn buy(&self, _: &Path, _: &str) -> Result<(), Said> {
        Ok(())
    }
    fn barracks(&self, _: &Path) -> Option<BarracksView> {
        None
    }
    fn crew(&self, _: &Path, _: CrewOrder) -> Result<(), Said> {
        Ok(())
    }
    fn may_sail(&self, _: &Path) -> Result<(), Said> {
        self.sail.clone()
    }
    fn logs(&self, _: &Path) -> Option<LogsView> {
        None
    }
    fn transfer(&self, _: &Path, _: usize) -> Result<Said, Said> {
        Ok(Said::default())
    }
    fn original_careers(&self) -> Vec<PathBuf> {
        Vec::new()
    }
    fn import_career(
        &self,
        _: &Path,
        _: &Path,
        _: &[bool],
    ) -> Result<(PathBuf, Vec<String>), String> {
        Err(String::new())
    }
}

const PAGE: ItemId = ItemId(0x6700_0000);
const START: ItemId = ItemId(0x6700_0001);
const TORPEDOES: ItemId = ItemId(0x6700_0002);
const LIST: ItemId = ItemId(0x6700_0003);
const CONFIRM: ItemId = ItemId(0x6700_0004);

/// Runs `f` on a page of our own (a Start button, the torpedo tab, the list of what is on
/// sale, Confirm) with `desk`; the actions it emitted.
fn on_page(desk: OneDesk, f: impl FnOnce(&mut ScreenCtx<'_>)) -> Vec<Action> {
    let item = |k: u32, kind: u32, id: ItemId, more: &str| {
        format!(
            "[G67 I{k}]\r\nType={kind}\r\nItemID=0x{:08X}\r\nParentID=0x67000000\r\n\
             Pos=0,{},10,10\r\n{more}\r\n",
            id.0,
            700 - 12 * k
        )
    };
    let layout = String::from(
        "[G67 I0]\r\nType=1027\r\nItemID=0x67000000\r\nParentID=0x0\r\nPos=0,0,0,0\r\n",
    ) + &item(1, 1032, START, &format!("Text={}", strings::START))
        + &item(
            2,
            1036,
            TORPEDOES,
            &format!("Text={}", desk_strings::TABS[3]),
        )
        + &item(3, 1037, LIST, "Name=ListWeapons")
        + &item(4, 1032, CONFIRM, "Name=Validate");
    let mut ui = Ui {
        vfs: opensh_vfs::Vfs::default(),
        tree: UiTree::new(MenuLayout::parse(layout.as_bytes()), CanvasPolicy::Auto),
        strings: StringTable::default(),
        own: StringTable::default(),
        textures: TextureStore::default(),
        fonts: FontStore::default(),
        help: Default::default(),
    };
    let page = ui.tree.node(PAGE).expect("page");
    let mut state = UiState::default();
    let mut data = FrontEndData {
        career_desk: Some(DeskRef::new(desk)),
        ..FrontEndData::default()
    };
    let mut actions = Vec::new();
    let pages = [page];
    f(&mut ScreenCtx {
        ui: &mut ui,
        state: &mut state,
        data: &mut data,
        pages: &pages,
        actions: &mut actions,
    });
    actions
}

/// A boat whose crew is too small stays in base: Start says why and starts nothing.
#[test]
fn start_is_refused_while_the_crew_is_too_small() {
    let start = |sail: Result<(), Said>| {
        let desk = OneDesk {
            dockyard: DockyardView::default(),
            sail,
        };
        let mut asked = None;
        let actions = on_page(desk, |cx| {
            let mut page = PatrolStartPage {
                start: CareerStart::default(),
                career: Some(PathBuf::from("a.career")),
            };
            if let Nav::Ask(d) = page.event(cx, &UiEvent::Clicked(START)) {
                asked = Some(d.text);
            }
        });
        let started = actions.iter().any(|a| matches!(a, Action::StartCareer(_)));
        (asked, started)
    };
    let short = Said {
        string: Some(417),
        text: "too few officers".into(),
    };
    assert_eq!(start(Err(short)), (Some("too few officers".into()), false));
    assert_eq!(start(Ok(())), (None, true));
}

/// The torpedo list shows how many of each type are on sale, and a type already aboard can be
/// bought again.
#[test]
fn torpedoes_show_their_count_and_can_be_bought_again() {
    let row = |name: &str, count: u32, refusal: Option<Said>| DockRow {
        key: name.into(),
        name: name.into(),
        count: Some(count),
        refusal,
        ..DockRow::default()
    };
    let mut dockyard = DockyardView::default();
    dockyard.tabs[3] = vec![DockCategory {
        rows: vec![row("A", 12, None), row("B", 0, Some(Said::default()))],
        ..DockCategory::default()
    }];
    let desk = OneDesk {
        dockyard,
        sail: Ok(()),
    };
    on_page(desk, |cx| {
        let mut page = Dockyard::new(PathBuf::from("a.career"));
        page.enter(cx, false);
        page.event(cx, &UiEvent::Clicked(TORPEDOES));
        let list = cx.state.list(LIST).expect("the list");
        assert_eq!(list.rows, ["A  12", "B  0"]);
        page.event(cx, &UiEvent::Selected { item: LIST, row: 0 });
        assert!(cx.state.is_visible(CONFIRM));
        page.event(cx, &UiEvent::Selected { item: LIST, row: 1 });
        assert!(!cx.state.is_visible(CONFIRM));
    });
}
