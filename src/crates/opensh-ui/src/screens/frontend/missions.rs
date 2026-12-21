use super::*;

/// The SINGLE MISSION sub-menu: SINGLE MISSIONS and SAVED MISSIONS (observed), and
/// OpenSH's REPLAY entry under them to the data's replay list (`super::super::replays`).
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
        super::super::replays::add_entry(cx);
        profile_line(cx);
    }

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        let UiEvent::Clicked(id) = event else {
            return Nav::Stay;
        };
        match text_of(cx, *id) {
            Some(super::super::replays::strings::REPLAY) => {
                Nav::Push(Box::new(super::super::replays::ReplayList::default()))
            }
            Some(strings::SINGLE_MISSIONS) => Nav::Push(Box::new(SingleMissions::default())),
            Some(strings::SAVED_MISSIONS) => {
                Nav::Push(Box::new(super::super::saves::LoadSaves::default()))
            }
            _ => Nav::Stay,
        }
    }
}

/// Stock ids of the single-missions page.
pub(super) mod sm {
    pub const MISSIONS: u32 = 0x6600_0004;
    pub const BOATS: u32 = 0x6600_0006;
    pub const BRIEFING: u32 = 0x6600_0003;
    pub const START: u32 = 0x6600_0002;
}

/// The single-missions page: mission list, briefing, boat list, realism, start.
#[derive(Debug, Default)]
pub struct SingleMissions {
    pub(super) mission: usize,
}

impl SingleMissions {
    pub(super) fn missions_list(cx: &ScreenCtx<'_>) -> Option<ItemId> {
        cx.item(sm::MISSIONS)
    }

    pub(super) fn boats_list(cx: &ScreenCtx<'_>) -> Option<ItemId> {
        cx.item_named("SubmarineList")
            .or_else(|| cx.item(sm::BOATS))
    }

    pub(super) fn visible(cx: &ScreenCtx<'_>, id: ItemId) -> usize {
        cx.ui
            .tree
            .node(id)
            .and_then(|n| crate::widgets::key_f32(&cx.ui.tree.layout.items[n], "VisibleItems"))
            .unwrap_or(1.0) as usize
    }

    /// Shows the chosen mission: briefing and boat choices.
    pub(super) fn show_mission(&mut self, cx: &mut ScreenCtx<'_>) {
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

    /// Starts the chosen mission with the chosen boat (START, or a mission row
    /// activated).
    pub(super) fn start(&self, cx: &mut ScreenCtx<'_>) -> Nav {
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
            course: None,
        }));
        Nav::Stay
    }

    pub(super) fn show_realism(cx: &mut ScreenCtx<'_>) {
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
            // A double click on a mission (or Enter on the list) starts it.
            UiEvent::Activated { item, row } if Some(item) == Self::missions_list(cx) => {
                if row != self.mission {
                    self.mission = row;
                    self.show_mission(cx);
                }
                self.start(cx)
            }
            UiEvent::Clicked(id) if text_of(cx, id) == Some(strings::CHANGE_REALISM) => {
                Nav::Push(Box::new(Realism::default()))
            }
            UiEvent::Clicked(id) if Some(id) == cx.item(sm::START) => self.start(cx),
            _ => Nav::Stay,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::{FontStore, TextureStore};
    use crate::missions::MissionEntry;
    use crate::placement::Viewport;
    use crate::screens::{FrontEndData, Input, ScreenStack};
    use crate::state::Key;
    use crate::tree::{CanvasPolicy, UiTree};
    use opensh_formats::menu::{MenuLayout, StringTable};
    use opensh_vfs::Vfs;

    /// The single-missions page: a mission list with arrows, the briefing and START.
    const L: &str = "[Main groups and pages]\r\nGroupsNo=1\r\n1=66;Page single mission\r\n\r\n\
        [G66 I1]\r\nType=1027\r\nItemID=0x66000000\r\nParentID=0x0\r\nPos=0,0,0,0\r\n\
        [G66 I2]\r\nType=1037\r\nItemID=0x66000004\r\nParentID=0x66000000\r\nPos=600,768,300,120\r\nVisibleItems=4\r\nMaterials=12\r\nMat 8=u.tga\r\nMat 10=d.tga\r\n\
        [G66 I3]\r\nType=1029\r\nItemID=0x66000003\r\nParentID=0x66000000\r\nPos=0,768,400,400\r\nTextFlags=16\r\n\
        [G66 I4]\r\nType=1032\r\nItemID=0x66000002\r\nParentID=0x66000000\r\nPos=900,60,100,50\r\n";

    fn ui() -> crate::Ui {
        crate::Ui {
            vfs: Vfs::default(),
            tree: UiTree::new(MenuLayout::parse(L.as_bytes()), CanvasPolicy::Auto),
            strings: StringTable::default(),
            own: StringTable::default(),
            textures: TextureStore::default(),
            fonts: FontStore::default(),
            help: Default::default(),
        }
    }

    fn stack(ui: &mut crate::Ui) -> ScreenStack {
        let missions = ["Alpha", "Bravo", "Charlie", "Delta", "Echo", "Foxtrot"]
            .iter()
            .map(|n| MissionEntry {
                name: (*n).into(),
                briefing: format!("{n} briefing"),
                ..Default::default()
            })
            .collect();
        let data = FrontEndData {
            missions,
            ..Default::default()
        };
        let mut s = ScreenStack::new(ui, data, Box::new(SingleMissions::default()));
        s.draw(ui, Viewport::new(1024, 768));
        s
    }

    fn started(out: &[Action]) -> Option<String> {
        out.iter().find_map(|a| match a {
            Action::StartMission(l) => Some(l.mission.name.clone()),
            _ => None,
        })
    }

    /// A double click on a mission starts it; the keys choose and start one too.
    #[test]
    fn a_mission_starts_by_double_click_or_by_keys() {
        let mut ui = ui();
        let mut s = stack(&mut ui);
        let list = ItemId(sm::MISSIONS);
        let r = s.item_rect(list, &ui).expect("list drawn");
        let row = r.h / 4.0;
        let (x, y) = (r.x + 10.0, r.y + row * 1.5);
        let first = s.click_at(&mut ui, x, y).unwrap();
        assert_eq!(started(&first), None, "one click selects");
        assert_eq!(
            s.state().unwrap().text(ItemId(sm::BRIEFING)),
            Some("Bravo briefing")
        );
        s.handle(&mut ui, Input::Tick(0.2));
        let second = s.click_at(&mut ui, x, y).unwrap();
        assert_eq!(started(&second).as_deref(), Some("Bravo"));
        // The list keeps the focus: Down chooses Charlie, Enter starts it.
        s.handle(&mut ui, Input::Tick(1.0));
        assert!(s.handle(&mut ui, Input::Key(Key::Down)).is_empty());
        assert_eq!(
            s.state().unwrap().text(ItemId(sm::BRIEFING)),
            Some("Charlie briefing")
        );
        let out = s.handle(&mut ui, Input::Key(Key::Enter));
        assert_eq!(started(&out).as_deref(), Some("Charlie"));
    }

    /// The list's down arrow held scrolls on with the frames' time (the stack hands the
    /// repeats to the screen).
    #[test]
    fn a_held_arrow_scrolls_with_the_frames() {
        let mut ui = ui();
        let mut s = stack(&mut ui);
        let list = ItemId(sm::MISSIONS);
        let r = s.item_rect(list, &ui).expect("list drawn");
        let (x, y) = (r.right() - 2.0, r.bottom() - 2.0);
        s.handle(&mut ui, Input::PointerMoved { x, y });
        s.handle(&mut ui, Input::PointerDown { x, y });
        let first = |s: &ScreenStack| s.state().unwrap().list(list).unwrap().first;
        assert_eq!(first(&s), 1);
        s.handle(&mut ui, Input::Tick(0.1));
        assert_eq!(first(&s), 2, "the most it scrolls: 6 rows, 4 shown");
        s.handle(&mut ui, Input::PointerUp { x, y });
        assert_eq!(first(&s), 2);
        // A message box over the page ends a held arrow: its release goes to the box.
        s.handle(&mut ui, Input::PointerDown { x, y: r.y + 2.0 });
        assert_eq!(first(&s), 1, "the up arrow");
        s.tell(&ui, String::new(), "news".into());
        s.handle(&mut ui, Input::Tick(0.5));
        assert_eq!(first(&s), 1, "no steps under the box");
    }

    /// A screen that takes every key as a chord (as the controls page does while it waits
    /// for a new key) and notes the item events it gets.
    #[derive(Debug, Default)]
    struct Capture(std::sync::Arc<std::sync::Mutex<Vec<UiEvent>>>);

    impl Screen for Capture {
        fn name(&self) -> &'static str {
            "capture"
        }

        fn pages(&self) -> Vec<&'static str> {
            vec!["single mission"]
        }

        fn enter(&mut self, _cx: &mut ScreenCtx<'_>, _again: bool) {}

        fn event(&mut self, _cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
            self.0.lock().unwrap().push(event.clone());
            Nav::Stay
        }

        fn chord(&mut self, _cx: &mut ScreenCtx<'_>, _name: &str) -> Option<Nav> {
            Some(Nav::Stay)
        }
    }

    /// The window sends a key press as a chord, then as a key: a key the screen took as a
    /// chord does nothing more (Enter does not click the focused button as well).
    #[test]
    fn a_key_taken_as_a_chord_is_not_a_key_too() {
        let mut ui = ui();
        let events = std::sync::Arc::default();
        let mut s = ScreenStack::new(
            &mut ui,
            FrontEndData::default(),
            Box::new(Capture(std::sync::Arc::clone(&events))),
        );
        s.draw(&mut ui, Viewport::new(1024, 768));
        let (x, y) = s.item_center(ItemId(sm::START), &ui).unwrap();
        s.handle(&mut ui, Input::PointerMoved { x, y });
        s.handle(&mut ui, Input::Chord("Enter".into()));
        s.handle(&mut ui, Input::Key(Key::Enter));
        assert!(events.lock().unwrap().is_empty());
        // A key alone clicks the focused button.
        s.handle(&mut ui, Input::Key(Key::Enter));
        assert_eq!(
            events.lock().unwrap().as_slice(),
            [UiEvent::Clicked(ItemId(sm::START))]
        );
    }
}
