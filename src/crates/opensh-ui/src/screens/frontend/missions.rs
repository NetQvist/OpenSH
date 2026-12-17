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
                    course: None,
                }));
                Nav::Stay
            }
            _ => Nav::Stay,
        }
    }
}
