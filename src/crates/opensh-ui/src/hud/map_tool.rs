//! The tool buttons of a map page, resolved once from their layout names when the page
//! binds ([`MapTool::from_layout_name`]); clicks come as [`super::HudCommand::MapTool`].

/// A tool button of the original's map page (navigation or attack map).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MapTool {
    /// Zoom in one level.
    ZoomIn,
    /// Zoom out one level.
    ZoomOut,
    /// Centre the chart on the boat.
    Centre,
    /// No tool in hand (pointer: a drag pans).
    Pointer,
    /// The marker (pencil).
    Mark,
    /// The ruler (a line with its length and bearing).
    Ruler,
    /// The dividers (range circle).
    Compass,
    /// The protractor (angle).
    Protractor,
    /// The eraser.
    Erase,
    /// Plot course (waypoints).
    Course,
    /// The timed speed measurement.
    Speed,
    /// Clear the map's drawings.
    ClearMap,
    /// The tool helper check box (hints beside the cursor).
    Help,
    /// The attack map's bearing tool: the page's one tool button (its layout name is
    /// `Help`, its tooltip string 2244).
    Bearing,
}

/// The tooltip string of the attack map's bearing tool button (`ToolTipText`, "Bearing
/// tool" in every set's menu strings).
pub const BEARING_TOOLTIP: u32 = 2244;

impl MapTool {
    /// The tool a button's layout name stands for (`Zoom in`, `Ruler`, `Range`, ...;
    /// matched loosely, case-insensitive, a leading `&` ignored); `None` for a name without
    /// a tool. The stock page's names (`menu_1024_768.ini`, page navigation map, `Buttons`;
    /// tooltips 2242-2256): Zoom in, Zoom out, Waypoints (plot course), Ruler, Range
    /// (compass), Marks (marker), Angle (protractor), Eraser, Clear map, Help (tool helper).
    pub fn from_layout_name(name: &str) -> Option<Self> {
        Self::from_button(name, None)
    }

    /// The tool a button stands for given its layout name and its `ToolTipText`: the
    /// tooltip decides first (the attack map page's button named `Help` carries the
    /// "Bearing tool" tooltip, 2244, where the navigation map's carries "Tool helper"),
    /// the name otherwise.
    pub fn from_button(name: &str, tooltip: Option<u32>) -> Option<Self> {
        if tooltip == Some(BEARING_TOOLTIP) {
            return Some(Self::Bearing);
        }
        let n = name.trim_start_matches('&').to_ascii_lowercase();
        let has = |w: &str| n.contains(w);
        // First match wins: "Clear map" is not the marker, "Range" not a zoom.
        let tool = if has("clear") {
            Self::ClearMap
        } else if n == "help" || has("helper") {
            Self::Help
        } else if has("range") {
            Self::Compass
        } else if has("zoom in") || n == "+" {
            Self::ZoomIn
        } else if has("zoom out") || n == "-" {
            Self::ZoomOut
        } else if has("centre") || has("center") {
            Self::Centre
        } else if has("ruler") || has("line") {
            Self::Ruler
        } else if has("compass") || has("circle") {
            Self::Compass
        } else if has("protractor") || has("angle") {
            Self::Protractor
        } else if has("erase") || has("delete") {
            Self::Erase
        } else if has("mark") || has("pencil") {
            Self::Mark
        } else if has("course") || has("waypoint") {
            Self::Course
        } else if has("speed") || has("time") {
            Self::Speed
        } else if has("pointer") || has("select") || has("pan") {
            Self::Pointer
        } else {
            return None;
        };
        Some(tool)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stock_button_names_resolve() {
        let cases = [
            ("Zoom in", MapTool::ZoomIn),
            ("&Zoom out", MapTool::ZoomOut),
            ("Waypoints", MapTool::Course),
            ("Ruler", MapTool::Ruler),
            ("Range", MapTool::Compass),
            ("Marks", MapTool::Mark),
            ("Angle", MapTool::Protractor),
            ("Eraser", MapTool::Erase),
            ("Clear map", MapTool::ClearMap),
            ("Help", MapTool::Help),
        ];
        for (name, tool) in cases {
            assert_eq!(MapTool::from_layout_name(name), Some(tool), "{name}");
        }
        assert_eq!(MapTool::from_layout_name("Night filter"), None);
    }

    #[test]
    fn the_attack_maps_help_button_is_the_bearing_tool() {
        // `Help` with tooltip 2256 is the navigation map's tool helper; with 2244 it is
        // the attack map's bearing tool.
        assert_eq!(
            MapTool::from_button("Help", Some(2256)),
            Some(MapTool::Help)
        );
        assert_eq!(MapTool::from_button("Help", None), Some(MapTool::Help));
        assert_eq!(
            MapTool::from_button("Help", Some(BEARING_TOOLTIP)),
            Some(MapTool::Bearing)
        );
        assert_eq!(
            MapTool::from_button("Zoom in", Some(2242)),
            Some(MapTool::ZoomIn)
        );
    }
}
