//! The crew and damage screen (F7; manual: `notes/manual/crew-and-damage.md`, observed:
//! `notes/observed/ui/stations.md`, "Crew/damage management"). A plain overlay first version
//! (the original's art comes later from `opensh-ui`): one row per compartment in hull order
//! (stern to bow, then the outside locations and the damage-control team) with men/slots,
//! the efficiency state and bar, fatigue, damage and flooding, and the boat's systems with
//! their health. Orders without dragging: select a row (click or Up/Down), then **Man**
//! (Enter, or the row's button: men from the quarters until it works) or **Rest** (Delete,
//! a right click or the row's button: its crew to the quarters), sent as `Command::Crew`.

use opensh_player::text_ids as tx;
use opensh_render::overlay::{GLYPH, OverlayCanvas};
use opensh_sim::Command;
use opensh_sim::crew::{Compartment, CrewCommand, CrewView, EfficiencyLevel};
use opensh_sim::damage::{BOAT_COMPARTMENTS, CompartmentView as ZoneView};
use opensh_sim::snapshot::PlayerView;

use opensh_gamesound::messages::{FloodLevel, Messages, id, zone_compartment};

const TEXT: [u8; 4] = [235, 235, 235, 255];
const DIM: [u8; 4] = [160, 170, 180, 255];
const TITLE: [u8; 4] = [130, 190, 255, 255];
const WARN: [u8; 4] = [255, 170, 60, 255];
const BAD: [u8; 4] = [255, 80, 60, 255];
const GOOD: [u8; 4] = [90, 220, 110, 255];
const BACK: [u8; 4] = [10, 16, 24, 230];
const SELECTED: [u8; 4] = [40, 70, 110, 220];
const BAR_BACK: [u8; 4] = [50, 55, 60, 255];
const FATIGUE: [u8; 4] = [230, 200, 60, 255];

/// Compartments in hull order, stern to bow (as the observed screen, bow to the right),
/// then the outside locations and the damage-control team.
pub const HULL_ORDER: [Compartment; 12] = [
    Compartment::SternTorpedo,
    Compartment::ElectricEngines,
    Compartment::DieselEngines,
    Compartment::SternQuarters,
    Compartment::CommandRoom,
    Compartment::RadioRoom,
    Compartment::BowQuarters,
    Compartment::BowTorpedo,
    Compartment::Bridge,
    Compartment::DeckGun,
    Compartment::Flak,
    Compartment::DamageControl,
];

/// What a click or key on the screen does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrewAction {
    /// Select a row.
    Select(Compartment),
    /// Man a compartment from the quarters.
    Man(Compartment),
    /// Send its crew to the quarters.
    ToQuarters(Compartment),
}

impl CrewAction {
    /// The simulation command, if the action gives one.
    pub fn command(self) -> Option<Command> {
        match self {
            Self::Select(_) => None,
            Self::Man(c) => Some(Command::Crew(CrewCommand::Man(c))),
            Self::ToQuarters(c) => Some(Command::Crew(CrewCommand::ToQuarters(c))),
        }
    }
}

/// A clickable area.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CrewButton {
    /// Left edge.
    pub x: i32,
    /// Top edge.
    pub y: i32,
    /// Width.
    pub w: i32,
    /// Height.
    pub h: i32,
    /// What it does.
    pub action: CrewAction,
}

/// The button under (`x`, `y`), the last drawn on top.
pub fn hit(buttons: &[CrewButton], x: f64, y: f64) -> Option<CrewAction> {
    buttons
        .iter()
        .rev()
        .find(|b| {
            x >= f64::from(b.x)
                && y >= f64::from(b.y)
                && x < f64::from(b.x + b.w)
                && y < f64::from(b.y + b.h)
        })
        .map(|b| b.action)
}

/// The screen's state: open, selected row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CrewScreen {
    /// Shown.
    pub open: bool,
    /// Selected compartment.
    pub selected: Option<Compartment>,
}

impl CrewScreen {
    /// The rows the boat has, in [`HULL_ORDER`].
    pub fn rows(crew: &CrewView) -> Vec<Compartment> {
        HULL_ORDER
            .into_iter()
            .filter(|c| crew.compartments.iter().any(|v| v.compartment == *c))
            .collect()
    }

    /// Moves the selection by `step` rows (wraps).
    pub fn step(&mut self, crew: &CrewView, step: i32) {
        let rows = Self::rows(crew);
        if rows.is_empty() {
            return;
        }
        let i = self
            .selected
            .and_then(|s| rows.iter().position(|r| *r == s))
            .map_or(0, |i| {
                (i as i32 + step).rem_euclid(rows.len() as i32) as usize
            });
        self.selected = Some(rows[i]);
    }

    /// Applies a click or key action; returns the command to send.
    pub fn apply(&mut self, action: CrewAction) -> Option<Command> {
        match action {
            CrewAction::Select(c) | CrewAction::Man(c) | CrewAction::ToQuarters(c) => {
                self.selected = Some(c);
            }
        }
        action.command()
    }
}

fn level_name(l: EfficiencyLevel) -> (&'static str, [u8; 4]) {
    match l {
        EfficiencyLevel::None => ("None", BAD),
        EfficiencyLevel::Minimal => ("Minimal", WARN),
        EfficiencyLevel::Normal => ("Normal", TEXT),
        EfficiencyLevel::High => ("High", GOOD),
    }
}

/// The damage zone of a crew compartment, if it has one.
fn zone_of(zones: &[ZoneView], c: Compartment) -> Option<&ZoneView> {
    BOAT_COMPARTMENTS
        .iter()
        .position(|z| zone_compartment(z.name) == Some(c))
        .and_then(|i| zones.get(i))
}

fn bar(c: &mut OverlayCanvas, x: i32, y: i32, w: i32, h: i32, share: f64, color: [u8; 4]) {
    c.fill_rect(x, y, w as u32, h as u32, BAR_BACK);
    let fill = (f64::from(w) * share.clamp(0.0, 1.0)).round() as u32;
    if fill > 0 {
        c.fill_rect(x, y, fill, h as u32, color);
    }
}

/// Glyph cells per entry of the systems list (name, state).
const SYSTEM_CELLS: i32 = 30;
/// Glyph cells the screen needs across (columns, bars, flooding words and buttons).
const WIDTH_CELLS: i32 = 96;

/// Lines the screen needs for a boat with `rows` compartments and `systems` systems at a
/// width of `w` pixels and glyph cell `g`.
fn lines_needed(rows: usize, systems: usize, w: i32, g: i32) -> i32 {
    let per_row = ((w - 16) / (SYSTEM_CELLS * g)).max(1) as usize;
    (4 + rows + 2 + systems.div_ceil(per_row) + 2) as i32
}

/// What the crew screen shows: the player's boat, its hull integrity (share), the
/// screen's state and the texts.
#[derive(Debug, Clone, Copy)]
pub struct CrewPage<'a> {
    /// The player's boat.
    pub player: &'a PlayerView,
    /// Hull integrity, 0..1.
    pub integrity: f64,
    /// The screen's state.
    pub screen: &'a CrewScreen,
    /// The texts.
    pub messages: &'a Messages,
}

/// The screen's measures at its glyph scale (pixels).
#[derive(Debug, Clone, Copy)]
struct Metrics {
    /// The frame's width.
    w: i32,
    /// The glyph scale.
    scale: u32,
    /// A glyph cell.
    g: i32,
    /// A line's height.
    line: i32,
    /// The margin.
    pad: i32,
}

impl Metrics {
    /// The left edge of glyph column `n`.
    fn col(&self, n: i32) -> i32 {
        self.pad + n * self.g
    }
}

/// Draws the screen across the frame between `top` and `bottom` (pixels) at the largest
/// glyph scale up to `max_scale` that fits; returns its buttons.
pub fn draw(
    c: &mut OverlayCanvas,
    page: &CrewPage,
    max_scale: u32,
    top: i32,
    bottom: i32,
) -> Vec<CrewButton> {
    let CrewPage {
        player,
        integrity,
        messages,
        ..
    } = *page;
    let mut buttons = Vec::new();
    let w = c.width() as i32;
    let rows = player
        .crew
        .as_ref()
        .map_or(0, |c| CrewScreen::rows(c).len());
    let fits = |s: u32| {
        let g = (GLYPH * s) as i32;
        let line = g + 8 * s as i32;
        WIDTH_CELLS * g + 16 * s as i32 <= w
            && lines_needed(rows, player.systems.len(), w, g) * line <= bottom - top
    };
    let scale = (1..=max_scale.max(1)).rev().find(|&s| fits(s)).unwrap_or(1);
    let g = (GLYPH * scale) as i32;
    let m = Metrics {
        w,
        scale,
        g,
        line: g + 8 * scale as i32,
        pad: 8 * scale as i32,
    };
    let (line, pad) = (m.line, m.pad);
    c.fill_rect(0, top, w as u32, (bottom - top).max(0) as u32, BACK);
    let mut y = top + pad;
    c.text(
        pad,
        y,
        &messages.text(id::CREW_TITLE).to_ascii_uppercase(),
        TITLE,
        scale,
    );
    let hull = messages.line(id::HULL_INTEGRITY, &[&format!("{:.0}", integrity * 100.0)]);
    let hw = OverlayCanvas::text_width(&hull, scale) as i32;
    c.text(w - pad - hw, y, &hull, TEXT, scale);
    y += line;
    let Some(crew) = player.crew.as_ref() else {
        c.text(pad, y, messages.text(tx::NO_CREW), DIM, scale);
        return buttons;
    };
    c.text(pad, y, messages.text(tx::CREW_HELP), DIM, scale);
    y += line;
    // Columns (in glyph cells).
    let headers = [0, 17, 24, 44, 56, 64];
    for (k, x) in (0u32..).zip(headers) {
        c.text(m.col(x), y, messages.text(tx::CREW_COLUMNS + k), DIM, scale);
    }
    y += line;
    for comp in CrewScreen::rows(crew) {
        let Some(v) = crew.compartments.iter().find(|v| v.compartment == comp) else {
            continue;
        };
        draw_row(c, page, &m, v, y, &mut buttons);
        y += line;
    }
    draw_systems(c, page, crew, &m, y);
    buttons
}

/// One compartment's row at `y`: name, men, efficiency, bars, damage, flooding and its
/// buttons.
fn draw_row(
    c: &mut OverlayCanvas,
    page: &CrewPage,
    m: &Metrics,
    v: &opensh_sim::crew::CompartmentView,
    y: i32,
    buttons: &mut Vec<CrewButton>,
) {
    let (player, messages) = (page.player, page.messages);
    let (w, scale, g, line, pad) = (m.w, m.scale, m.g, m.line, m.pad);
    let col = |n: i32| m.col(n);
    let bar_h = (g / 2).max(3);
    let comp = v.compartment;
    let row_y = y - 3 * scale as i32;
    if page.screen.selected == Some(comp) {
        c.fill_rect(0, row_y, w as u32, line as u32, SELECTED);
    }
    buttons.push(CrewButton {
        x: 0,
        y: row_y,
        w,
        h: line,
        action: CrewAction::Select(comp),
    });
    c.text(col(0), y, messages.compartment(comp), TEXT, scale);
    c.text(
        col(17),
        y,
        &format!("{}/{}", v.crew.len(), v.capacity),
        TEXT,
        scale,
    );
    let (name, color) = level_name(v.level);
    c.text(col(24), y, name, color, scale);
    bar(c, col(32), y + g / 4, 10 * g, bar_h, v.bar, GOOD);
    bar(c, col(44), y + g / 4, 10 * g, bar_h, v.fatigue, FATIGUE);
    if let Some(z) = zone_of(&player.compartments, comp) {
        let (dmg, dcol) = if z.destroyed {
            (messages.text(id::DESTROYED).to_string(), BAD)
        } else if z.damage > 0.005 {
            (format!("{:.0}%", z.damage * 100.0), WARN)
        } else {
            ("-".into(), DIM)
        };
        c.text(col(56), y, &dmg, dcol, scale);
        let flood = FloodLevel::of(z.flooding, z.leaking);
        let fcol = match flood {
            FloodLevel::None => DIM,
            FloodLevel::Leaking | FloodLevel::Light => WARN,
            _ => BAD,
        };
        c.text(col(64), y, messages.flooding_state(flood), fcol, scale);
    } else if let Some(l) = player.damage.as_ref().and_then(|d| {
        d.locations
            .iter()
            .find(|l| l.location == comp && l.hull_index.is_none())
    }) {
        // The tower, the deck casing and the flak: their zone's own structure.
        let (dmg, dcol) = if l.structure > 0.005 {
            (format!("{:.0}%", l.structure * 100.0), WARN)
        } else {
            ("-".into(), DIM)
        };
        c.text(col(56), y, &dmg, dcol, scale);
    }
    // Row buttons at the right edge.
    let mut bx = w - pad;
    for (label, action) in [
        (messages.text(tx::REST), CrewAction::ToQuarters(comp)),
        (messages.text(tx::MAN), CrewAction::Man(comp)),
    ] {
        let bw = OverlayCanvas::text_width(label, scale) as i32 + g;
        bx -= bw + 4 * scale as i32;
        c.fill_rect(
            bx,
            row_y + scale as i32,
            bw as u32,
            (line - 2 * scale as i32) as u32,
            [70, 80, 95, 255],
        );
        c.text(bx + g / 2, y, label, TEXT, scale);
        buttons.push(CrewButton {
            x: bx,
            y: row_y,
            w: bw,
            h: line,
            action,
        });
    }
}

/// The boat's systems with their health from `y` on, then the men aboard and ashore.
fn draw_systems(c: &mut OverlayCanvas, page: &CrewPage, crew: &CrewView, m: &Metrics, y: i32) {
    let (player, messages) = (page.player, page.messages);
    let (w, scale, g, line) = (m.w, m.scale, m.g, m.line);
    let col = |n: i32| m.col(n);
    let mut y = y;
    y += line / 2;
    c.text(col(0), y, messages.text(tx::SYSTEMS), DIM, scale);
    y += line;
    let mut x = col(0);
    let cell = SYSTEM_CELLS * g;
    for (system, health) in &player.systems {
        let (state, color) = if *health <= 0.0 {
            (messages.text(id::DESTROYED).to_string(), BAD)
        } else if *health < 0.999 {
            (format!("{:.0}%", health * 100.0), WARN)
        } else {
            (messages.text(tx::OK).to_string(), GOOD)
        };
        c.text(x, y, messages.system(*system), TEXT, scale);
        c.text(x + 19 * g, y, &state, color, scale);
        x += cell;
        if x + cell > w {
            x = col(0);
            y += line;
        }
    }
    if x != col(0) {
        y += line;
    }
    let ashore = if crew.ashore > 0 {
        messages.line(tx::ASHORE, &[&crew.ashore.to_string()])
    } else {
        String::new()
    };
    let aboard = messages.line(tx::MEN_ABOARD, &[&crew.members.len().to_string()]);
    c.text(
        col(0),
        y + line / 2,
        &format!("{aboard}{ashore}"),
        DIM,
        scale,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_sim::crew::CompartmentView;

    fn crew() -> CrewView {
        let comp = |c| CompartmentView {
            compartment: c,
            capacity: 6,
            crew: vec![0, 1],
            level: EfficiencyLevel::Normal,
            efficiency: 1.0,
            bar: 0.6,
            fatigue: 0.2,
        };
        CrewView {
            compartments: vec![
                comp(Compartment::Bridge),
                comp(Compartment::CommandRoom),
                comp(Compartment::BowTorpedo),
            ],
            members: Vec::new(),
            ashore: 0,
            refusal: None,
            away: Vec::new(),
            labels: Vec::new(),
            voices: [None; 6],
        }
    }

    #[test]
    fn rows_in_hull_order_and_selection_wraps() {
        let c = crew();
        assert_eq!(
            CrewScreen::rows(&c),
            [
                Compartment::CommandRoom,
                Compartment::BowTorpedo,
                Compartment::Bridge
            ]
        );
        let mut s = CrewScreen::default();
        s.step(&c, 1);
        assert_eq!(s.selected, Some(Compartment::CommandRoom));
        s.step(&c, -1);
        assert_eq!(s.selected, Some(Compartment::Bridge));
        assert_eq!(
            s.apply(CrewAction::Man(Compartment::BowTorpedo)),
            Some(Command::Crew(CrewCommand::Man(Compartment::BowTorpedo)))
        );
        assert_eq!(s.selected, Some(Compartment::BowTorpedo));
    }

    #[test]
    fn draws_with_buttons() {
        let p = PlayerView {
            crew: Some(crew()),
            ..PlayerView::default()
        };
        let mut canvas = OverlayCanvas::new(1280, 720);
        let screen = CrewScreen {
            open: true,
            selected: Some(Compartment::CommandRoom),
        };
        let messages = Messages::default();
        let page = CrewPage {
            player: &p,
            integrity: 0.8,
            screen: &screen,
            messages: &messages,
        };
        let b = draw(&mut canvas, &page, 2, 0, 600);
        // A select area and two buttons per row.
        assert_eq!(b.len(), 9);
        let man = b
            .iter()
            .find(|b| b.action == CrewAction::Man(Compartment::BowTorpedo))
            .unwrap();
        assert_eq!(
            hit(&b, f64::from(man.x + 1), f64::from(man.y + 1)),
            Some(man.action)
        );
    }
}
