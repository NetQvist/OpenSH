//! The crew page under the pointer: dragging a man to another compartment, a click on a
//! dead man (the burial question), compartment titles (hover shows the description, a
//! double click mans the station) and the page's items on screen for the game's crew
//! screen.

use opensh_formats::menu::ItemId;

use super::drag::drag_started;
use super::{Hud, PageCommand, Station, model, pages};
use crate::Ui;
use crate::tree::Rect;

/// A man being dragged on the crew page.
#[derive(Debug, Clone, Copy)]
pub(super) struct CrewDrag {
    /// (compartment, man) of the crew model.
    man: (usize, usize),
    /// His figure (it follows the pointer).
    item: ItemId,
    /// Pointer at the press (screen pixels) and the page's canvas → screen scale.
    start: (f32, f32),
    scale: f32,
    /// Moved far enough to be a drag rather than a click.
    pub(super) moved: bool,
}

/// Longest time between two presses on a crew page title that makes a double click
/// (seconds; *guess*: the desktop's usual 0.5 s).
pub(super) const DOUBLE_CLICK_SECONDS: f64 = 0.5;

/// The room a man of room `from` goes to on a double click: the first other room with a
/// free place (the simulation checks the move).
fn free_slot_room(crew: &model::CrewModel, from: usize) -> Option<usize> {
    crew.compartments
        .iter()
        .enumerate()
        .find(|&(k, c)| k != from && c.capacity > c.crew.len())
        .map(|(k, _)| k)
}

impl Hud {
    /// The crew page when it shows the crew model.
    fn crew_page(&self) -> Option<&pages::Crew> {
        if self.model.station != Station::Crew {
            return None;
        }
        self.stations.get(&Station::Crew)?.crew.as_ref()
    }

    /// A press on a man of the crew page starts a drag (or, without moving, a click).
    pub(super) fn crew_drag_start(&mut self, ui: &Ui, x: f32, y: f32) -> bool {
        self.crew_drag = None;
        let (Some(crew), Some(page)) = (self.model.crew.as_ref(), self.crew_page()) else {
            return false;
        };
        let found = self
            .placed
            .iter()
            .rev()
            .filter(|p| p.rect.contains(x, y))
            .find_map(|p| {
                let id = ui.tree.layout.items[p.node].id;
                page.man_at(crew, id).map(|man| (man, id, p.scale))
            });
        let Some((man, item, scale)) = found else {
            return false;
        };
        let look = crew.compartments[man.0].crew[man.1];
        self.crew_drag = Some(CrewDrag {
            man,
            item,
            start: (x, y),
            scale: scale.max(1e-3),
            moved: false,
        });
        self.page_state.crew_highlight = Some(man);
        if let Some(&member) = crew.compartments[man.0].members.get(man.1) {
            self.page_state.crew_man = Some(member);
        }
        self.state.set_value(item, look + model::LOOK_HIGHLIGHT);
        true
    }

    /// Moves the dragged man's figure with the pointer; true while a drag runs.
    pub(super) fn crew_drag_moved(&mut self, x: f32, y: f32) -> bool {
        let Some(mut d) = self.crew_drag else {
            return false;
        };
        let (dx, dy) = (x - d.start.0, y - d.start.1);
        d.moved |= drag_started(dx, dy, d.scale);
        if d.moved {
            self.state
                .set_offset(d.item, Some((dx / d.scale, dy / d.scale)));
        }
        self.crew_drag = Some(d);
        true
    }

    /// Drops a dragged man: on another compartment's box [`PageCommand::MoveCrewman`]
    /// (the simulation checks the move: free slot, surfaced for the deck, …); a click
    /// without a drag on a dead man [`PageCommand::BuryDead`]. The figure springs back
    /// either way. False when no drag ran.
    pub(super) fn crew_drag_end(&mut self, ui: &Ui, x: f32, y: f32) -> bool {
        let Some(d) = self.crew_drag.take() else {
            return false;
        };
        self.page_state.crew_highlight = None;
        self.state.set_offset(d.item, None);
        let Some(crew) = self.model.crew.as_ref() else {
            return true;
        };
        let Some(from) = crew.compartments.get(d.man.0) else {
            return true;
        };
        if let Some(&look) = from.crew.get(d.man.1) {
            self.state.set_value(d.item, look);
        }
        if !d.moved {
            if from.dead.get(d.man.1).copied().unwrap_or(false) {
                self.ask_bury(ui);
                return true;
            }
            self.crew_man_click(d.man);
            return true;
        }
        let Some(page) = self.crew_page() else {
            return true;
        };
        let target = self
            .placed
            .iter()
            .rev()
            .filter(|p| p.rect.contains(x, y))
            .map(|p| ui.tree.layout.items[p.node].id)
            .filter(|&id| id != d.item)
            .find_map(|id| page.compartment_at(crew, id));
        if let (Some(t), Some(&member)) = (target, from.members.get(d.man.1))
            && t != d.man.0
        {
            self.page_commands.push(PageCommand::MoveCrewman {
                member,
                to: crew.compartments[t].name.clone(),
            });
        }
        true
    }

    /// A click on a living man: the second within [`DOUBLE_CLICK_SECONDS`] sends him to a
    /// free slot of another room (the first one in the page's order with a free place;
    /// twoteam/behaviour_spec_two_team.md 8.13 (A): "he goes to a free slot").
    fn crew_man_click(&mut self, man: (usize, usize)) {
        let double = self
            .crew_man_click
            .is_some_and(|(last, at)| last == man && self.clock - at <= DOUBLE_CLICK_SECONDS);
        if !double {
            self.crew_man_click = Some((man, self.clock));
            return;
        }
        self.crew_man_click = None;
        let Some(crew) = self.model.crew.as_ref() else {
            return;
        };
        let Some(&member) = crew
            .compartments
            .get(man.0)
            .and_then(|c| c.members.get(man.1))
        else {
            return;
        };
        if let Some(to) = free_slot_room(crew, man.0) {
            self.page_commands.push(PageCommand::FreeSlot {
                member,
                to: crew.compartments[to].name.clone(),
            });
        }
    }

    /// A right click on the crew page (8.13, A): on a room's name its men go to the
    /// quarters, or, with another room selected, to that room; on a man he goes to the
    /// selected room. True when it hit a name or a man.
    pub(super) fn crew_secondary(&mut self, ui: &Ui, x: f32, y: f32) -> bool {
        let Some(crew) = self.model.crew.as_ref() else {
            return false;
        };
        let selected = self.page_state.crew_selected;
        if let Some((k, _)) = self.crew_title_at(ui, x, y) {
            let name = crew.compartments[k].name.clone();
            self.page_commands.push(match selected {
                Some(s) if s != k && s < crew.compartments.len() => PageCommand::CrewMoveRoom {
                    from: name,
                    to: crew.compartments[s].name.clone(),
                },
                _ => PageCommand::CrewToQuarters(name),
            });
            return true;
        }
        let Some(page) = self.crew_page() else {
            return false;
        };
        let man = self
            .placed
            .iter()
            .rev()
            .filter(|p| p.rect.contains(x, y))
            .find_map(|p| page.man_at(crew, ui.tree.layout.items[p.node].id));
        let Some(man) = man else {
            return false;
        };
        if let Some(s) = selected
            && s != man.0
            && let (Some(c), Some(&member)) = (
                crew.compartments.get(s),
                crew.compartments[man.0].members.get(man.1),
            )
        {
            self.page_commands.push(PageCommand::MoveCrewman {
                member,
                to: c.name.clone(),
            });
        }
        true
    }

    /// The crew page's compartment title under the pointer: (model compartment, title).
    fn crew_title_at(&self, ui: &Ui, x: f32, y: f32) -> Option<(usize, ItemId)> {
        let (crew, page) = (self.model.crew.as_ref()?, self.crew_page()?);
        self.placed
            .iter()
            .rev()
            .filter(|p| p.rect.contains(x, y))
            .find_map(|p| {
                let id = ui.tree.layout.items[p.node].id;
                page.title_at(crew, id).map(|k| (k, id))
            })
    }

    /// A compartment title under the pointer lights up (the check box's highlighted
    /// colour, orange) and the panel below shows its description (the observer, 2026-12-13,
    /// screenshots); a man under the pointer puts his file there instead
    /// ([`Hud::crew_man_at`]). The panel keeps the last one *(guess)*.
    pub(super) fn crew_title_hover(&mut self, ui: &Ui, x: f32, y: f32) -> Option<ItemId> {
        let Some((k, id)) = self.crew_title_at(ui, x, y) else {
            if let Some(member) = self.crew_man_at(ui, x, y) {
                self.page_state.crew_man = Some(member);
            }
            return None;
        };
        self.page_state.crew_info = Some(k);
        self.page_state.crew_man = None;
        Some(id)
    }

    /// The man (the game's index) whose figure or seat is under the pointer on the crew
    /// page, if the model gives the men.
    fn crew_man_at(&self, ui: &Ui, x: f32, y: f32) -> Option<u16> {
        let (crew, page) = (self.model.crew.as_ref()?, self.crew_page()?);
        let (c, k) = self
            .placed
            .iter()
            .rev()
            .filter(|p| p.rect.contains(x, y))
            .find_map(|p| page.man_at(crew, ui.tree.layout.items[p.node].id))?;
        crew.compartments.get(c)?.members.get(k).copied()
    }

    /// The man whose file the crew page's panel below the row shows (the game's index),
    /// for tests: the last one pointed at or pressed since a title was.
    pub fn crew_file_man(&self) -> Option<u16> {
        self.page_state.crew_man
    }

    /// The damage page's location id of the crew model's compartment `k` (by its name
    /// against the location strings), if it has one.
    fn damage_location_of(&self, ui: &Ui, k: usize) -> Option<u8> {
        let name = self.model.crew.as_ref()?.compartments.get(k)?.name.trim();
        (0..=10u8).find(|&i| {
            ui.menu_string(super::damage::LOCATION_STRING + u32::from(i))
                .trim()
                .eq_ignore_ascii_case(name)
        })
    }

    /// A press on a compartment title: the second within [`DOUBLE_CLICK_SECONDS`] mans
    /// the station from the quarters ([`PageCommand::ManStation`]).
    pub(super) fn crew_title_press(&mut self, ui: &Ui, x: f32, y: f32) -> bool {
        let Some((k, _)) = self.crew_title_at(ui, x, y) else {
            self.crew_title_click = None;
            return false;
        };
        self.page_state.crew_info = Some(k);
        self.page_state.crew_man = None;
        self.page_state.crew_selected = Some(k);
        // The tick box also picks the location for the damage page's detail.
        if let Some(loc) = self.damage_location_of(ui, k) {
            self.page_state.damage_sel = Some(loc);
        }
        let double = self
            .crew_title_click
            .is_some_and(|(last, at)| last == k && self.clock - at <= DOUBLE_CLICK_SECONDS);
        if double {
            self.crew_title_click = None;
            if let Some(c) = self.model.crew.as_ref().and_then(|c| c.compartments.get(k)) {
                self.page_commands
                    .push(PageCommand::ManStation(c.name.clone()));
            }
        } else {
            self.crew_title_click = Some((k, self.clock));
        }
        true
    }

    /// A press on one of the crew page's six squares: an enabled one sends
    /// [`PageCommand::ArrangeCrew`]; a disabled one does nothing (and gives no message).
    pub(super) fn crew_preset_press(&mut self, ui: &Ui, x: f32, y: f32) -> bool {
        let Some(page) = self.crew_page() else {
            return false;
        };
        let surfaced = !self.model.unavailable.contains(&Station::Bridge);
        let hit = self
            .placed
            .iter()
            .rev()
            .filter(|p| p.rect.contains(x, y))
            .find_map(|p| {
                let id = ui.tree.layout.items[p.node].id;
                page.presets()
                    .iter()
                    .find(|(i, _)| *i == id)
                    .map(|&(_, t)| t)
            });
        let Some(tip) = hit else {
            return false;
        };
        if pages::Crew::preset_enabled(tip, surfaced) {
            self.page_commands.push(PageCommand::ArrangeCrew(tip));
        }
        true
    }

    /// The men shown on the crew page: (compartment, man) of the crew model and the
    /// figure's screen rectangle (after [`Hud::draw`]).
    pub fn crew_figures(&self, ui: &Ui) -> Vec<((usize, usize), Rect)> {
        let (Some(crew), Some(page)) = (self.model.crew.as_ref(), self.crew_page()) else {
            return Vec::new();
        };
        self.placed
            .iter()
            .filter_map(|p| {
                let id = ui.tree.layout.items[p.node].id;
                page.man_at(crew, id).map(|man| (man, p.rect))
            })
            .collect()
    }

    /// The qualification badges shown on the crew page: the man (as [`Hud::crew_figures`]),
    /// the badge's cell (the qualification) and its screen rectangle (after [`Hud::draw`]).
    pub fn crew_badges(&self, ui: &Ui) -> Vec<((usize, usize), usize, Rect)> {
        let (Some(crew), Some(page)) = (self.model.crew.as_ref(), self.crew_page()) else {
            return Vec::new();
        };
        self.placed
            .iter()
            .filter_map(|p| {
                let id = ui.tree.layout.items[p.node].id;
                if !self.state.is_visible(id) {
                    return None;
                }
                let man = page.man_at(crew, page.figure_of_badge(id)?)?;
                Some((man, self.state.value(id), p.rect))
            })
            .collect()
    }

    /// The fitted tower's and guns' pictures drawn over the crew page's cutaway: the
    /// picture's path and its screen rectangle (after [`Hud::draw`]).
    pub fn crew_tower(&self, ui: &Ui) -> Vec<(String, Rect)> {
        let Some(page) = self.crew_page() else {
            return Vec::new();
        };
        let items = page.tower_items();
        let mut seen = Vec::new();
        self.placed
            .iter()
            .filter_map(|p| {
                let id = ui.tree.layout.items[p.node].id;
                // A layout listing an id twice draws the same picture twice (OAE).
                if seen.contains(&id) || !items.contains(&id) || !self.state.is_visible(id) {
                    return None;
                }
                seen.push(id);
                Some((self.state.image(id)?.to_string(), p.rect))
            })
            .collect()
    }

    /// The crew page's boxes: model compartment and the frame's screen rectangle (after
    /// [`Hud::draw`]).
    pub fn crew_boxes(&self, ui: &Ui) -> Vec<(usize, Rect)> {
        let (Some(crew), Some(page)) = (self.model.crew.as_ref(), self.crew_page()) else {
            return Vec::new();
        };
        let frames = page.frames(crew);
        self.placed
            .iter()
            .filter_map(|p| {
                let id = ui.tree.layout.items[p.node].id;
                frames.iter().find(|f| f.1 == id).map(|f| (f.0, p.rect))
            })
            .collect()
    }

    /// The crew page's compartment titles: (model compartment, screen rect, lit: under the
    /// pointer, drawn in the check box's highlighted colour), after [`Hud::draw`]. The room
    /// picked with a press shows the check box's selected look instead
    /// ([`Hud::crew_selected_title`]).
    pub fn crew_titles(&self, ui: &Ui) -> Vec<(usize, Rect, bool)> {
        let (Some(crew), Some(page)) = (self.model.crew.as_ref(), self.crew_page()) else {
            return Vec::new();
        };
        self.placed
            .iter()
            .filter_map(|p| {
                let id = ui.tree.layout.items[p.node].id;
                let k = page.title_at(crew, id)?;
                let lit = self.state.interaction(id) == crate::state::Interaction::Highlighted;
                Some((k, p.rect, lit))
            })
            .collect()
    }

    /// The crew page's selected room (model compartment) whose title check box is drawn
    /// ticked, after [`Hud::draw`].
    pub fn crew_selected_title(&self, ui: &Ui) -> Option<usize> {
        let (crew, page) = (self.model.crew.as_ref()?, self.crew_page()?);
        self.placed.iter().find_map(|p| {
            let id = ui.tree.layout.items[p.node].id;
            let k = page.title_at(crew, id)?;
            self.state.is_selected(id).then_some(k)
        })
    }

    /// The crew page's six squares as drawn (after [`Hud::draw`]): tooltip string, screen
    /// rectangle and the material slot shown (0 disabled, 1 normal, 2 hover).
    pub fn crew_presets(&self, ui: &Ui) -> Vec<(u32, Rect, usize)> {
        let Some(page) = self.crew_page() else {
            return Vec::new();
        };
        self.placed
            .iter()
            .filter_map(|p| {
                let id = ui.tree.layout.items[p.node].id;
                let tip = page.presets().iter().find(|q| q.0 == id)?.1;
                Some((tip, p.rect, self.state.value(id)))
            })
            .collect()
    }

    /// The needs-rest marks drawn on the crew page (after [`Hud::draw`]): the man
    /// ((compartment, man) as [`Hud::crew_figures`]) and the mark's screen rectangle.
    pub fn crew_marks(&self, ui: &Ui) -> Vec<((usize, usize), Rect)> {
        let (Some(crew), Some(page)) = (self.model.crew.as_ref(), self.crew_page()) else {
            return Vec::new();
        };
        let marked = page.marked(crew);
        self.placed
            .iter()
            .filter_map(|p| {
                let id = ui.tree.layout.items[p.node].id;
                if !self.state.is_visible(id) {
                    return None;
                }
                let &(_, man) = marked.iter().find(|m| m.0 == id)?;
                Some((man, p.rect))
            })
            .collect()
    }

    /// The crew page's description panel text, if shown.
    pub fn crew_description(&self) -> Option<String> {
        let id = self.crew_page()?.description()?;
        self.state
            .is_visible(id)
            .then(|| self.state.text(id).unwrap_or("").to_string())
    }

    /// The man being dragged on the crew page ((compartment, man) of the crew model) and
    /// where the pointer went down, for tests and headless renders.
    pub fn crew_drag(&self) -> Option<((usize, usize), (f32, f32))> {
        self.crew_drag.map(|d| (d.man, d.start))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_double_clicked_man_goes_to_the_first_other_room_with_a_free_place() {
        let room = |name: &str, men: usize, capacity: usize| model::CompartmentModel {
            name: name.into(),
            crew: vec![0; men],
            capacity,
            ..model::CompartmentModel::default()
        };
        let crew = model::CrewModel {
            compartments: vec![room("a", 1, 1), room("b", 2, 2), room("c", 1, 3)],
            ..model::CrewModel::default()
        };
        assert_eq!(free_slot_room(&crew, 0), Some(2));
        assert_eq!(free_slot_room(&crew, 2), None);
    }
}
