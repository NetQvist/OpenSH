//! The navigator's reports of the plotted course and the fuel, his search patterns and
//! "Plot course" (his menu; the data's `Report_time_to_turn`, `Report_time_to_course_end`,
//! `Report_range_to_course_end`, `Search_pattern_1..3`, `Plot_course`; the stock manual's
//! navigator orders, `notes/manual/officer-orders.md`).
//!
//! **Search patterns:** the data's `Menu/Patterns/Patterns.cfg` names three mission files
//! whose one unit has a start and waypoints; the pattern is the waypoints' offsets from
//! that start, turned by the boat's heading less the unit's (*ours*: the pattern is laid
//! ahead of the boat as drawn ahead of the unit) and laid from the boat; it replaces the
//! plotted course and the navigator follows it.

use glam::DVec2;
use opensh_vfs::Vfs;

use super::{MapOutput, MapState};

/// What the navigator is asked (his "Reports" menu).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NavAsk {
    /// "Maximum range at current speed" (string 2847; the stock layout's entry "Time to
    /// turn"): the fuel's range at the present speed (4716 / 4717).
    MaxRange,
    /// "Time to course end" (4718 / 4719).
    TimeToEnd,
    /// "Range to course end" (4720 / 4721).
    RangeToEnd,
}

/// String ids of the navigator's answers (English string table).
mod id {
    pub const PLOTTING_COURSE: u32 = 4700;
    pub const PLOTTING_PATTERN: u32 = 4703;
    pub const PATTERN_PLOTTED: u32 = 4704;
    pub const MAX_RANGE: u32 = 4716;
    pub const NO_MAX_RANGE: u32 = 4717;
    pub const TIME_TO_END: u32 = 4718;
    pub const NO_TIME_TO_END: u32 = 4719;
    pub const RANGE_TO_END: u32 = 4720;
    pub const NO_RANGE_TO_END: u32 = 4721;
    pub const NO_COURSE: u32 = 4713;
}

/// Slowest speed at which the navigator gives a time to the course's end (m/s; *ours*:
/// about half a knot).
const MIN_SPEED: f64 = 0.25;

/// One search pattern: the waypoints' offsets (east, north; m) from the pattern unit's
/// start, turned so that the unit's heading is north.
pub type Pattern = Vec<DVec2>;

/// The data's search patterns in `Patterns.cfg` order (empty without the file).
pub fn load_patterns(vfs: &Vfs) -> Vec<Pattern> {
    let Ok(bytes) = vfs.read("data/Menu/Patterns/Patterns.cfg") else {
        return Vec::new();
    };
    let ini = opensh_formats::ini::Ini::parse(&bytes, opensh_formats::ini::Comments::Inline);
    let count = ini
        .get("Patterns", "PatternsNb")
        .and_then(|v| v.trim().parse::<usize>().ok())
        .unwrap_or(0);
    (1..=count)
        .map(|k| {
            ini.get(&format!("Pattern{k}"), "File")
                .and_then(|f| vfs.read(f.trim()).ok())
                .and_then(|b| opensh_sim::mission::mis::parse(&b).ok())
                .and_then(|m| pattern_of(&m))
                .unwrap_or_default()
        })
        .collect()
}

/// The pattern of a pattern mission: its first unit's waypoints from its start.
fn pattern_of(m: &opensh_sim::mission::mis::MisFile) -> Option<Pattern> {
    let u = m.units.first()?;
    let turn = -u.heading_deg.to_radians();
    Some(
        u.waypoints
            .iter()
            .map(|w| rotate(DVec2::new(w.long - u.long, w.lat - u.lat), turn))
            .collect(),
    )
}

/// `v` (east, north) turned clockwise by `angle` (radians, compass sense).
fn rotate(v: DVec2, angle: f64) -> DVec2 {
    let (s, c) = angle.sin_cos();
    DVec2::new(v.x * c + v.y * s, -v.x * s + v.y * c)
}

/// The pattern's waypoints laid from `boat` heading `heading` (compass radians).
pub fn lay_pattern(pattern: &[DVec2], boat: DVec2, heading: f64) -> Vec<DVec2> {
    pattern.iter().map(|&p| boat + rotate(p, heading)).collect()
}

impl MapState {
    /// The navigator's answer to `ask`; `fuel_range` is the range on the fuel left at the
    /// present speed (m; the snapshot's supplies).
    pub fn navigator_report(&self, ask: NavAsk, fuel_range: Option<f64>) -> MapOutput {
        let m = &self.messages;
        let km = |metres: f64| format!("{:.0}", metres / 1000.0);
        let remaining = !self.course.remaining().is_empty();
        let own = self.own;
        let text = match ask {
            NavAsk::MaxRange => match fuel_range.filter(|r| *r > 0.0) {
                Some(r) => m.line(
                    id::MAX_RANGE,
                    "Maximum range at current speed is %.0f km!",
                    &[&km(r)],
                ),
                None => m
                    .text(
                        id::NO_MAX_RANGE,
                        "Maximum range at current speed is not available!",
                    )
                    .into(),
            },
            NavAsk::RangeToEnd => match own.filter(|_| remaining) {
                Some(o) => m.line(
                    id::RANGE_TO_END,
                    "Range to end is %.0f km!",
                    &[&km(self.course.distance_to_end(o.pos))],
                ),
                None if !remaining => m.text(id::NO_COURSE, "No course plotted, sir!").into(),
                None => m
                    .text(id::NO_RANGE_TO_END, "Range to end is not available!")
                    .into(),
            },
            NavAsk::TimeToEnd => match own.filter(|o| remaining && o.speed.abs() >= MIN_SPEED) {
                Some(o) => {
                    let hours = self.course.distance_to_end(o.pos) / o.speed.abs() / 3600.0;
                    m.line(
                        id::TIME_TO_END,
                        "Time to end is %.0f hours!",
                        &[&format!("{hours:.0}")],
                    )
                }
                None if !remaining => m.text(id::NO_COURSE, "No course plotted, sir!").into(),
                None => m
                    .text(id::NO_TIME_TO_END, "Time to end is not available!")
                    .into(),
            },
        };
        MapOutput::report(format!("NA: {text}"))
    }

    /// The navigator lays search pattern `n` (1-based) from the boat and follows it
    /// ("Plotting search pattern!", "Search pattern plotted, sir!").
    pub fn search_pattern(&mut self, n: u8) -> MapOutput {
        let Some(pattern) = usize::from(n)
            .checked_sub(1)
            .and_then(|i| self.patterns.get(i))
            .filter(|p| !p.is_empty())
        else {
            return MapOutput::report(format!("Not available in OpenSH yet: Pattern {n}"));
        };
        let Some(o) = self.own else {
            return MapOutput::default();
        };
        let points = lay_pattern(pattern, o.pos, o.heading);
        self.course.waypoints = points;
        self.course.next = 0;
        self.course.plotting = false;
        self.course.following = true;
        let m = &self.messages;
        MapOutput {
            commands: Vec::new(),
            reports: vec![
                format!(
                    "NA: {}",
                    m.text(id::PLOTTING_PATTERN, "Plotting search pattern!")
                ),
                format!(
                    "NA: {}",
                    m.text(id::PATTERN_PLOTTED, "Search pattern plotted, sir!")
                ),
            ],
        }
    }

    /// "Plot course": the course tool in hand ("Plotting course!"); the caller opens the
    /// navigation map.
    pub fn plot_course(&mut self) -> MapOutput {
        let mut out = self.press_tool(opensh_ui::hud::MapTool::Course);
        out.reports.push(format!(
            "NA: {}",
            self.messages.text(id::PLOTTING_COURSE, "Plotting course!")
        ));
        out
    }

    /// The search patterns read from the data (count).
    pub fn pattern_count(&self) -> usize {
        self.patterns.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns_turn_with_the_boat() {
        let p = vec![DVec2::new(0.0, 1000.0), DVec2::new(1000.0, 1000.0)];
        // Heading east: ahead is east, the pattern's right is south.
        let laid = lay_pattern(&p, DVec2::new(10.0, 20.0), std::f64::consts::FRAC_PI_2);
        assert!(
            (laid[0] - DVec2::new(1010.0, 20.0)).length() < 1e-6,
            "{laid:?}"
        );
        assert!(
            (laid[1] - DVec2::new(1010.0, -980.0)).length() < 1e-6,
            "{laid:?}"
        );
        assert!(
            (rotate(DVec2::new(0.0, 1.0), -std::f64::consts::FRAC_PI_2) - DVec2::new(-1.0, 0.0))
                .length()
                < 1e-9
        );
    }
}
