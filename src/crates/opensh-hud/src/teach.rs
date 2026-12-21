//! The academy's teaching overlays (`documentation/game/teaching.md`), off by default
//! (`[Academy] Teaching`): a small panel that walks the player through a lesson step by step,
//! the "what is this" line under a station control's tooltip, and the guided first patrol of
//! a new career. Presentation only: the [`Teacher`] reads what the game shows
//! ([`Observed`]: the snapshot and the player's interface state) and never gives an order,
//! so a mission's data, its scoring and the simulation are the same with the overlays on.
//!
//! | Module | Content |
//! |--------|---------|
//! | [`steps`] | A step: its text, highlight, keys and completion condition; what a frame shows |
//! | [`lessons`] | The lessons of the academy courses and of the first patrol; the "what is this" lines |
//! | [`panel`] | The panel's text and its drawing into the HUD's draw list |

pub mod lessons;
pub mod panel;
pub mod steps;

use std::collections::BTreeSet;

use opensh_sim::UnitId;
use opensh_ui::Ui;
use opensh_ui::hud::{Hud, MapTool, Station, find};
use opensh_ui::tree::{NodeIndex, Rect};

pub use lessons::{ControlPlace, Lesson, LessonSet, Title, lesson, what_is_this};
pub use steps::{Condition, Highlight, Observed, Step, TdcDials};

/// The stations column's group in the HUD layout (the data's name).
const STATIONS_COLUMN: &str = "Group shortcuts";

/// One lesson being taught: the step shown and the look when it began. Fed every frame's
/// [`Observed`] ([`Teacher::observe`]); it moves on when a step's condition holds.
#[derive(Debug, Clone)]
pub struct Teacher {
    set: LessonSet,
    lesson: Lesson,
    step: usize,
    /// The look when the current step began (`None`: nothing observed yet).
    start: Option<Observed>,
    /// The boat's torpedoes seen so far.
    seen: BTreeSet<UnitId>,
    /// Torpedoes fired since the first look.
    fired: u32,
    dismissed: bool,
}

impl Teacher {
    /// The teacher of a lesson set; `None` when the set has no lesson.
    pub fn new(set: LessonSet) -> Option<Teacher> {
        Some(Teacher {
            set,
            lesson: lesson(set)?,
            step: 0,
            start: None,
            seen: BTreeSet::new(),
            fired: 0,
            dismissed: false,
        })
    }

    /// The lesson set taught.
    pub fn set(&self) -> LessonSet {
        self.set
    }

    /// The lesson taught.
    pub fn lesson(&self) -> &Lesson {
        &self.lesson
    }

    /// The current step's place (0-based).
    pub fn step_index(&self) -> usize {
        self.step
    }

    /// The current step.
    pub fn step(&self) -> &'static Step {
        let steps = self.lesson.steps;
        &steps[self.step.min(steps.len().saturating_sub(1))]
    }

    /// The steps before the closing one (what "Step n of m" counts).
    pub fn working_steps(&self) -> usize {
        self.lesson
            .steps
            .iter()
            .filter(|s| s.done != Condition::Read)
            .count()
    }

    /// Every step is done: the closing step shows.
    pub fn complete(&self) -> bool {
        self.step().done == Condition::Read
    }

    /// The player closed the panel: nothing more of this lesson shows.
    pub fn dismiss(&mut self) {
        self.dismissed = true;
    }

    /// Whether the player closed the panel.
    pub fn dismissed(&self) -> bool {
        self.dismissed
    }

    /// Takes one frame's look: counts the torpedoes fired, then moves on over every step
    /// whose condition holds (each against the look when it began). True if a step was
    /// done.
    pub fn observe(&mut self, mut look: Observed) -> bool {
        if self.start.is_none() {
            // Torpedoes already in the water at the first look were not fired in the lesson.
            self.seen.extend(look.own_torpedoes.iter().copied());
        } else {
            for &id in &look.own_torpedoes {
                if self.seen.insert(id) {
                    self.fired += 1;
                }
            }
        }
        look.torpedoes_fired = self.fired;
        let start = self.start.get_or_insert_with(|| look.clone());
        let mut advanced = false;
        while let Some(step) = self.lesson.steps.get(self.step)
            && step.done.met(&look, start)
        {
            self.step += 1;
            *start = look.clone();
            advanced = true;
        }
        advanced
    }
}

/// Where a node of the HUD layout sits for [`what_is_this`]: in the stations column, on a
/// map page (`station` a map), or elsewhere.
pub fn control_place(ui: &Ui, node: NodeIndex, station: Station) -> ControlPlace {
    let tree = &ui.tree;
    let in_column = tree.nodes[node]
        .parent
        .is_some_and(|p| find::is_named(tree, p, STATIONS_COLUMN));
    if in_column {
        ControlPlace::StationsColumn
    } else if matches!(station, Station::NavigationMap | Station::AttackMap) {
        ControlPlace::MapPage
    } else {
        ControlPlace::Elsewhere
    }
}

/// The "what is this" line of the HUD control under the pointer (the hovered one), with
/// the hovered item's id; `None` when it has none.
pub fn hovered_note(
    ui: &Ui,
    hud: &Hud,
    station: Station,
) -> Option<(opensh_formats::menu::ItemId, u32)> {
    let id = hud.state().hovered?;
    let node = ui.tree.node(id)?;
    let item = &ui.tree.layout.items[node];
    let note = what_is_this(
        find::name(&ui.tree, node),
        item.tooltip_text,
        control_place(ui, node, station),
    )?;
    Some((id, note))
}

/// The screen rectangle of what a step points at, from the HUD's last draw; `None` when it
/// is not drawn now.
pub fn highlight_rect(h: Highlight, ui: &Ui, hud: &Hud) -> Option<Rect> {
    let tree = &ui.tree;
    let drawn = |pick: &dyn Fn(NodeIndex) -> bool| {
        (0..tree.nodes.len())
            .filter(|&n| pick(n))
            .find_map(|n| hud.item_rect(ui, tree.layout.items[n].id))
    };
    match h {
        Highlight::Station(s) => drawn(&|n| {
            tree.nodes[n]
                .parent
                .is_some_and(|p| find::is_named(tree, p, STATIONS_COLUMN))
                && Station::from_button(find::name(tree, n).trim_start_matches('&')) == Some(s)
        }),
        Highlight::MapTool(t) => drawn(&|n| {
            tree.layout.items[n].kind == opensh_formats::menu::ItemKind::Button
                && MapTool::from_button(find::name(tree, n), tree.layout.items[n].tooltip_text)
                    == Some(t)
        }),
        Highlight::Item(name) => hud
            .item_named(ui, name)
            .and_then(|id| hud.item_rect(ui, id)),
    }
}

#[cfg(test)]
mod tests;
