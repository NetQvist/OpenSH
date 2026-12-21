//! The navigator's reports of the plotted course and the fuel, his search patterns and
//! "Plot course" (his menu; the data's `Report_time_to_turn`, `Report_time_to_course_end`,
//! `Report_range_to_course_end`, `Search_pattern_1..3`, `Plot_course`).
//!
//! **Search patterns:** the data's `Menu/Patterns/Patterns.cfg` names three mission files
//! whose one unit has waypoints; the pattern is their offsets from the first one, which is
//! where it starts. It goes on from the end of the plotted course (from the boat without
//! one), never turned, only mirrored east-west and north-south to go on the way the last
//! leg runs (without a course: the way the boat heads), and the navigator follows it. The
//! packs' second and third patterns are the Kiel Canal out and in, point by point.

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

/// One search pattern: the offsets (east, north; m) of the pattern unit's waypoints from its
/// first one, without that first one.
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

/// The pattern of a pattern mission: its first unit's waypoints from the first of them.
fn pattern_of(m: &opensh_sim::mission::mis::MisFile) -> Option<Pattern> {
    let (first, rest) = m.units.first()?.waypoints.split_first()?;
    Some(
        rest.iter()
            .map(|w| DVec2::new(w.long - first.long, w.lat - first.lat))
            .collect(),
    )
}

/// The pattern's waypoints for a boat at `boat` heading `heading` (compass radians) with
/// the waypoints `ahead` still to sail: from the last of them (from the boat without one),
/// mirrored to go on the way the last leg runs (without one: the heading's quadrant, the
/// pattern as drawn for a boat heading between north and east).
pub fn lay_pattern(pattern: &[DVec2], boat: DVec2, heading: f64, ahead: &[DVec2]) -> Vec<DVec2> {
    let (from, east, north) = match *ahead {
        [] => {
            let h = heading.to_degrees().rem_euclid(360.0);
            (boat, h <= 180.0, h <= 90.0 || h > 270.0)
        }
        [.., last] => {
            let before = ahead.len().checked_sub(2).map_or(boat, |i| ahead[i]);
            (last, last.x > before.x, last.y > before.y)
        }
    };
    let side = |ahead: bool| if ahead { 1.0 } else { -1.0 };
    let mirror = DVec2::new(side(east), side(north));
    pattern.iter().map(|&p| from + p * mirror).collect()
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
                Some(r) => m.line(id::MAX_RANGE, &[&km(r)]),
                None => m.text(id::NO_MAX_RANGE).into(),
            },
            NavAsk::RangeToEnd => match own.filter(|_| remaining) {
                Some(o) => m.line(id::RANGE_TO_END, &[&km(self.course.distance_to_end(o.pos))]),
                None if !remaining => m.text(id::NO_COURSE).into(),
                None => m.text(id::NO_RANGE_TO_END).into(),
            },
            NavAsk::TimeToEnd => match own.filter(|o| remaining && o.speed.abs() >= MIN_SPEED) {
                Some(o) => {
                    let hours = self.course.distance_to_end(o.pos) / o.speed.abs() / 3600.0;
                    m.line(id::TIME_TO_END, &[&format!("{hours:.0}")])
                }
                None if !remaining => m.text(id::NO_COURSE).into(),
                None => m.text(id::NO_TIME_TO_END).into(),
            },
        };
        MapOutput::report(format!("NA: {text}"))
    }

    /// The navigator lays search pattern `n` (1-based) after the plotted course's last point
    /// (from the boat without one) and follows the course (the pattern being laid out, then
    /// laid out).
    pub fn search_pattern(&mut self, n: u8) -> MapOutput {
        let Some(pattern) = usize::from(n)
            .checked_sub(1)
            .and_then(|i| self.patterns.get(i))
            .filter(|p| !p.is_empty())
        else {
            return MapOutput::report(
                self.messages
                    .line(crate::text_ids::NO_PATTERN, &[&n.to_string()]),
            );
        };
        let Some(o) = self.own else {
            return MapOutput::default();
        };
        let points = lay_pattern(pattern, o.pos, o.heading, self.course.remaining());
        self.course.append(&points);
        let m = &self.messages;
        MapOutput {
            commands: Vec::new(),
            reports: vec![
                format!("NA: {}", m.text(id::PLOTTING_PATTERN)),
                format!("NA: {}", m.text(id::PATTERN_PLOTTED)),
            ],
        }
    }

    /// "Plot course": the course tool in hand ("Plotting course!"); the caller opens the
    /// navigation map.
    pub fn plot_course(&mut self) -> MapOutput {
        let mut out = self.press_tool(opensh_ui::hud::MapTool::Course);
        out.reports
            .push(format!("NA: {}", self.messages.text(id::PLOTTING_COURSE)));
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
    fn a_pattern_goes_on_from_the_course_unturned() {
        let p = [DVec2::new(1000.0, 200.0), DVec2::new(3000.0, 500.0)];
        let boat = DVec2::new(10.0, 20.0);
        let laid = |deg: f64, ahead: &[DVec2]| lay_pattern(&p, boat, deg.to_radians(), ahead);
        // As drawn for every heading between north and east.
        for deg in [0.0, 10.0, 55.0, 90.0] {
            assert_eq!(laid(deg, &[]), [boat + p[0], boat + p[1]], "{deg}");
        }
        // Mirrored by the heading's quadrant.
        assert_eq!(laid(135.0, &[])[0], boat + DVec2::new(1000.0, -200.0));
        assert_eq!(laid(225.0, &[])[0], boat + DVec2::new(-1000.0, -200.0));
        assert_eq!(laid(315.0, &[])[0], boat + DVec2::new(-1000.0, 200.0));
        // After the plotted course's last point, on the way its last leg runs.
        let (a, b) = (DVec2::new(5000.0, 5000.0), DVec2::new(4000.0, 9000.0));
        assert_eq!(laid(135.0, &[a])[0], a + DVec2::new(1000.0, 200.0));
        assert_eq!(laid(135.0, &[a, b])[0], b + DVec2::new(-1000.0, 200.0));
    }

    /// The packs' second and third patterns are the Kiel Canal: laid by a boat at its mouth
    /// on any heading towards it they follow the canal to the other end. Every set: a
    /// pattern starts where the boat is, not a day's sail away.
    #[test]
    #[ignore = "needs game data (OPENSH_DATA)"]
    fn real_patterns_start_at_the_boat() {
        let root = std::env::var("OPENSH_DATA").expect("OPENSH_DATA");
        let vfs = Vfs::new([root]).unwrap();
        let ini = vfs.read("data/Menu/Patterns/Pattern2.mis").unwrap();
        let mis = opensh_sim::mission::mis::parse(&ini).unwrap();
        let points = &mis.units[0].waypoints;
        let at = |i: usize| DVec2::new(points[i].long, points[i].lat);
        let patterns = load_patterns(&vfs);
        assert_eq!(patterns.len(), 3);
        assert_eq!(patterns[1].len(), points.len() - 1);
        let laid = lay_pattern(&patterns[1], at(0), 0.3, &[]);
        assert!((laid[0] - at(1)).length() < 1e-3);
        assert!((laid[laid.len() - 1] - at(points.len() - 1)).length() < 1e-3);
    }
}
