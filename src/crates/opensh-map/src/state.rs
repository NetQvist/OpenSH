//! [`MapState`]'s life cycle: construction, opening and closing, the snapshot update
//! (tracks, contacts, the navigator), cameras and zoom.

use opensh_core::angle::compass_degrees;
use std::time::Instant;

use glam::DVec2;
use opensh_sim::{Command, Snapshot, UnitKind};
use opensh_vfs::Vfs;

use super::contacts::ContactBook;
use super::course::{NavReport, PlottedCourse};
use super::grid::GridScratch;
use super::places::{Place, location_places, naval_bases};
use super::style::{MapArt, MapSettings};
use super::terrain::Chart;
use super::tools::{Tool, ToolState};
use super::view::{MapCamera, MapFrame};
use super::{
    ATTACK_LIMITS, MapOutput, MapRealism, MapScreen, MapState, OWN_TORPEDO_RADIUS, OWN_TRACK,
    OwnBoat, TORPEDO_TRACK, ToolStyle, TorpedoTrack, id, plane,
};
use opensh_player::messages::Messages;
use opensh_sim::mission_info::MissionInfo;

impl MapState {
    /// Map state for a mission whose frame origin is `info.origin_lat_lon`, with the chart
    /// of `vfs` (`None`: no terrain, open sea) and the navigator's message text.
    pub fn new(info: &MissionInfo, vfs: Option<&Vfs>, messages: Messages) -> Self {
        let settings = vfs.map(MapSettings::load).unwrap_or_default();
        let attack_zoom = settings.attack.initial_zoom;
        let nav_level = settings.nav.nearest_level(settings.nav.initial_zoom);
        let bases = vfs.map(|v| naval_bases(v, info.start)).unwrap_or_default();
        let places = if bases.is_empty() {
            vfs.map(|v| location_places(v, &[])).unwrap_or_default()
        } else {
            // One dot per name (a base may have several units).
            let mut seen = std::collections::HashSet::new();
            bases
                .into_iter()
                .filter(|(name, ..)| !name.is_empty() && seen.insert(name.to_ascii_lowercase()))
                .map(|(name, pos, enemy)| Place { name, pos, enemy })
                .collect()
        };
        Self {
            screen: None,
            nav: MapCamera {
                centre: DVec2::ZERO,
                mpp: settings
                    .nav
                    .zoom_levels
                    .get(nav_level)
                    .copied()
                    .unwrap_or(500.0),
            },
            chart_rect: None,
            night_filter: None,
            night_factors: None,
            goal: None,
            tool_help: false,
            nav_level,
            art: vfs.map(MapArt::load).unwrap_or_default(),
            settings,
            places,
            contacts: ContactBook::with_settings(
                vfs.map(opensh_campaign::world::RadioContacts::load)
                    .unwrap_or_default(),
            ),
            no_map_update: false,
            paper: None,
            attack_chart: None,
            drag_waypoint: None,
            ctrl: false,
            boat_press: false,
            attack_zoom,
            attack_aids: false,
            attack_offset: DVec2::ZERO,
            course: PlottedCourse::default(),
            tools: ToolState::default(),
            drawings: Vec::new(),
            last_measurement: None,
            realism: MapRealism::default(),
            tool_style: ToolStyle::default(),
            original_tools: false,
            frame: MapFrame::new(info.origin_lat_lon),
            chart: vfs.map(Chart::open).unwrap_or_default(),
            messages,
            background: None,
            marks: None,
            border: None,
            grid_scratch: GridScratch::default(),
            own: None,
            own_track: Vec::new(),
            sites: Vec::new(),
            selected: None,
            selected_radio: None,
            identified: std::collections::HashMap::new(),
            radio: Vec::new(),
            last_scroll: None,
            target_site: None,
            torpedoes: Vec::new(),
            last_tick: None,
            time: 0.0,
            tdc_bearing: None,
            patterns: vfs.map(super::reports::load_patterns).unwrap_or_default(),
            centred_once: false,
            centre_pending: false,
            fresh_open: false,
            opened_at: None,
            cursor: None,
            press: None,
            size: DVec2::new(1280.0, 720.0),
            plot: None,
            out: None,
            reveal: None,
        }
    }

    /// True while a map is shown.
    pub fn is_open(&self) -> bool {
        self.screen.is_some()
    }

    /// Whether the open map hides the whole 3D view at `width` × `height`: both maps draw
    /// an opaque full-screen image (the chart, or the attack map's paper over the whole
    /// page) under the original's page, so nothing of the 3D view shows (once drawn at
    /// that size by [`Self::render`]).
    pub fn covers_view(&self, width: u32, height: u32) -> bool {
        self.screen.is_some()
            && self
                .out
                .as_ref()
                .is_some_and(|c| (c.width(), c.image().height) == (width, height))
    }

    /// Opens a map. As observed, the navigation map opens centred on the boat in the
    /// chart's middle; the first time at the data's `InitialZoom` (the 125 km scale; *ours*:
    /// later openings keep the player's zoom).
    pub fn open(&mut self, screen: MapScreen) {
        if self.screen != Some(screen) {
            self.tools.cancel();
            if screen == MapScreen::Attack && self.tools.tool == Tool::Course {
                self.select_tool(Tool::Pan);
            }
            if screen == MapScreen::Navigation {
                self.fresh_open = true;
                self.opened_at = Some(Instant::now());
                if !self.centred_once {
                    self.nav_level = self
                        .settings
                        .nav
                        .nearest_level(self.settings.nav.initial_zoom);
                    self.nav.mpp = self.nav_zoom() / self.layout_scale();
                }
                self.centre_on_chart();
            }
        }
        self.screen = Some(screen);
    }

    /// Lays the mission's course for the player's boat (world positions,
    /// `SimState::player_course`) as the plotted course, not followed until ordered
    /// (observed: the mission opens with the course drawn to a flag reading `N/A`; new
    /// waypoints go after its end). Ignored once a course is laid.
    pub fn seed_course(&mut self, waypoints: &[glam::DVec3]) {
        if !self.course.waypoints.is_empty() || waypoints.is_empty() {
            return;
        }
        self.course.waypoints = waypoints.iter().map(|&p| super::plane(p)).collect();
        self.course.next = 0;
        self.course.following = false;
        self.course.plotting = false;
    }

    /// Closes the map (ending a plot in progress: the navigator then follows it).
    pub fn close(&mut self) -> MapOutput {
        let out = self.finish_plot();
        self.screen = None;
        self.press = None;
        self.tools.cancel();
        // The grid's full-screen layers are only needed while the map is open.
        self.grid_scratch = GridScratch::default();
        self.border = None;
        self.out = None;
        out
    }

    /// Puts the boat at the chart's centre (the drawn chart inside the page's chart
    /// rectangle, not the screen's). Without the boat or the screen's size yet it is done
    /// at the next render.
    pub(super) fn centre_on_chart(&mut self) {
        let Some(own) = self.own.filter(|_| self.size.x > 0.0 && self.size.y > 0.0) else {
            self.centre_pending = true;
            return;
        };
        let r = self.chart_inner_now();
        let off = DVec2::new(r[0] + r[2] * 0.5, r[1] + r[3] * 0.5) - self.size * 0.5;
        self.nav.centre = own.pos - DVec2::new(off.x, -off.y) * self.nav.mpp;
        self.centred_once = true;
        self.centre_pending = false;
    }

    /// Takes the tool `tool` in hand; laying a course ends when another tool is taken.
    pub(super) fn select_tool(&mut self, tool: Tool) -> MapOutput {
        let out = if tool != Tool::Course {
            self.course.deselect();
            self.finish_plot()
        } else {
            MapOutput::default()
        };
        self.tools.select(tool);
        out
    }

    /// Ends laying a course: the following report, and with the engines stopped the
    /// order for ahead standard (observed: the navigator's line, then the CE's "Ahead
    /// standard").
    pub(super) fn finish_plot(&mut self) -> MapOutput {
        let Some(report) = self.course.finish() else {
            return MapOutput::default();
        };
        let mut out = MapOutput::report(self.say(report));
        if self
            .own
            .is_some_and(|o| o.telegraph == opensh_sim::EngineOrder::Stop)
        {
            out.commands
                .push(Command::Telegraph(opensh_sim::EngineOrder::Standard));
        }
        out
    }

    /// The plane position of the player's boat, if known.
    pub fn own_position(&self) -> Option<DVec2> {
        self.own.map(|o| o.pos)
    }

    pub(super) fn say(&self, report: NavReport) -> String {
        let line = self.messages.text(match report {
            NavReport::Following => id::FOLLOWING,
            NavReport::Returning => id::RETURNING,
            NavReport::NoCourse => id::NO_COURSE,
            NavReport::LastWaypoint => id::LAST_WAYPOINT,
        });
        if line.is_empty() {
            String::new()
        } else {
            format!("NA: {line}")
        }
    }

    /// Takes a new snapshot: records the tracks and runs the navigator. Call it for every
    /// published snapshot (or at least regularly), map open or not.
    pub fn update(&mut self, snap: &Snapshot) -> MapOutput {
        let mut out = MapOutput::default();
        if self.last_tick == Some(snap.tick) {
            return out;
        }
        self.last_tick = Some(snap.tick);
        self.time = snap.tick.seconds();
        let player = snap
            .player
            .as_ref()
            .and_then(|p| Some((p, snap.unit(p.id)?)));
        self.tdc_bearing = player
            .and_then(|(p, _)| p.tdc.as_ref())
            .map(|t| t.tdc.bearing);
        self.own = player.map(|(p, u)| OwnBoat {
            pos: plane(u.position),
            heading: u.heading,
            speed: u.speed,
            telegraph: p.telegraph,
        });
        if let Some(own) = self.own {
            if self
                .own_track
                .last()
                .is_none_or(|l| (*l - own.pos).length() >= OWN_TRACK.0)
            {
                if self.own_track.len() >= OWN_TRACK.1 {
                    self.own_track.drain(..OWN_TRACK.1 / 10);
                }
                self.own_track.push(own.pos);
            }
            if !self.centred_once {
                self.nav.centre = own.pos;
                self.centred_once = true;
            }
        }
        self.record_torpedoes(snap);
        self.update_sites(snap);
        self.no_map_update = player.is_some_and(|(p, _)| p.realism.no_map_update);
        if let Some(own) = self.own {
            self.contacts.update(snap, own.pos, self.time, plane);
        }
        // The navigator steers through the helm: with the chief's post empty he holds
        // his course orders (they would be refused, `opensh_sim::crew::posts`).
        let helm_held = |p: &opensh_sim::snapshot::PlayerView| {
            p.crew
                .as_ref()
                .is_none_or(|c| !c.away.contains(&opensh_sim::crew::Post::Helm))
        };
        if let Some((p, u)) = player.filter(|(p, u)| u.alive && helm_held(p)) {
            let (command, report) =
                self.course
                    .update(plane(u.position), u.heading, p.ordered_course);
            out.commands.extend(command);
            if let Some(r) = report {
                out.reports.push(self.say(r));
            }
        }
        out
    }

    pub(super) fn record_torpedoes(&mut self, snap: &Snapshot) {
        for t in &mut self.torpedoes {
            t.alive = false;
        }
        for u in snap.units.iter().filter(|u| u.kind == UnitKind::Torpedo) {
            let pos = plane(u.position);
            match self.torpedoes.iter_mut().find(|t| t.id == u.id) {
                Some(t) => {
                    t.alive = u.alive;
                    if u.alive {
                        t.last_time = self.time;
                    }
                    if u.alive
                        && t.points.len() < TORPEDO_TRACK.1
                        && t.points
                            .last()
                            .is_none_or(|l| (*l - pos).length() >= TORPEDO_TRACK.0)
                    {
                        t.points.push(pos);
                    }
                }
                None if u.alive => {
                    // Only the player's own torpedoes: by the snapshot's launcher, else
                    // (older snapshots) launched next to the boat.
                    let ours = match (u.launcher, snap.player.as_ref()) {
                        (Some(l), Some(p)) => l == p.id,
                        _ => self
                            .own
                            .is_some_and(|o| (o.pos - pos).length() <= OWN_TORPEDO_RADIUS),
                    };
                    if ours {
                        if self.torpedoes.len() >= TORPEDO_TRACK.2
                            && let Some(i) = self.torpedoes.iter().position(|t| !t.alive)
                        {
                            self.torpedoes.remove(i);
                        }
                        self.torpedoes.push(TorpedoTrack {
                            id: u.id,
                            points: vec![pos],
                            launched: self.time,
                            last_time: self.time,
                            alive: true,
                        });
                    }
                }
                None => {}
            }
        }
    }

    /// The camera of `screen`.
    pub(super) fn camera(&self, screen: MapScreen) -> MapCamera {
        match screen {
            MapScreen::Navigation => self.nav,
            MapScreen::Attack => MapCamera {
                centre: self.own.map_or(DVec2::ZERO, |o| o.pos) + self.attack_offset,
                mpp: self.attack_mpp(),
            },
        }
    }

    /// Screen pixels per layout pixel of the attack map's page (`Maps.cfg` `[Map1]`
    /// `Resolution`, placed uniformly as the HUD's screen pages are).
    pub(super) fn attack_layout_scale(&self) -> f64 {
        let (w, h) = self.settings.attack.resolution;
        let s = (self.size.x / w).min(self.size.y / h);
        if s.is_finite() && s > 1e-3 { s } else { 1.0 }
    }

    /// The attack map's scale limits in metres per screen pixel: the data's zoom levels'
    /// range (`Maps.cfg` `[Map1] ZoomLevels`, metres per layout pixel; stock 1..20, OAE
    /// 1..20000, GWX 1..50), else [`ATTACK_LIMITS`].
    pub(super) fn attack_limits(&self) -> (f64, f64) {
        let levels = &self.settings.attack.zoom_levels;
        let lo = levels.iter().copied().fold(f64::INFINITY, f64::min);
        let hi = levels.iter().copied().fold(0.0, f64::max);
        if lo.is_finite() && lo > 0.0 && hi >= lo {
            let s = self.attack_layout_scale();
            (lo / s, hi / s)
        } else {
            ATTACK_LIMITS
        }
    }

    /// The attack map's scale in metres per screen pixel.
    pub fn attack_mpp(&self) -> f64 {
        self.attack_zoom / self.attack_layout_scale()
    }

    /// The TDC's believed target on the attack map, for the page's target symbol: its
    /// screen point (pixels of the last drawn chart) and believed course (compass degrees);
    /// `None` without target data or before the chart was drawn.
    pub fn attack_target_on_screen(&self) -> Option<(f64, f64, f64)> {
        let t = self.plot.as_ref()?.target?;
        if self.size.x <= 0.0 || self.size.y <= 0.0 || self.own.is_none() {
            return None;
        }
        let s = self
            .camera(MapScreen::Attack)
            .to_screen(t.position, self.size);
        Some((s.x, s.y, compass_degrees(t.course)))
    }

    /// The attack map's scale bar: its length in layout pixels (one map unit,
    /// `PixPerUnit`) and the metres it spans (observed "100 m" at the start).
    pub fn attack_scale_bar(&self) -> (f64, f64) {
        let px = self.settings.attack.pix_per_unit;
        (px, px * self.attack_zoom)
    }

    /// The chart rectangle (x, y, w, h) on the current screen.
    pub(super) fn chart_rect_now(&self) -> [f64; 4] {
        self.chart_rect
            .filter(|r| r[2] > 1.0 && r[3] > 1.0)
            .unwrap_or([0.0, 0.0, self.size.x, self.size.y])
    }

    /// The drawn chart (x, y, w, h) on the current screen: the chart rectangle less the
    /// page's border (`Maps.cfg`, [`super::style::MapConfig::chart_area`]).
    pub(super) fn chart_inner_now(&self) -> [f64; 4] {
        let r = self.chart_rect_now();
        let nav = &self.settings.nav;
        let ls = self.layout_scale();
        let bx = ((nav.resolution.0 - nav.chart_area.0) * 0.5 * ls).max(0.0);
        let by = ((nav.resolution.1 - nav.chart_area.1) * 0.5 * ls).max(0.0);
        [
            r[0] + bx,
            r[1] + by,
            (r[2] - 2.0 * bx).max(1.0),
            (r[3] - 2.0 * by).max(1.0),
        ]
    }

    /// Screen pixels per layout pixel of the navigation map (`Maps.cfg` `Resolution`).
    pub(super) fn layout_scale(&self) -> f64 {
        (self.chart_rect_now()[2] / self.settings.nav.resolution.0).max(1e-3)
    }

    /// The navigation map's zoom now, in metres per layout pixel (`Maps.cfg` levels).
    /// The ruler's dot spacing (m): the navigation map's scale bar, five parts of
    /// `nav_zoom() × 250 / 5` (`draw_scale`), so its full length.
    pub(super) fn ruler_step(&self) -> f64 {
        self.nav_zoom() * 250.0
    }

    pub fn nav_zoom(&self) -> f64 {
        let levels = &self.settings.nav.zoom_levels;
        levels
            .get(self.nav_level.min(levels.len().saturating_sub(1)))
            .copied()
            .unwrap_or(500.0)
    }

    /// Sets the navigation map's zoom level, keeping the plane point under `at` (screen;
    /// default the centre) in place.
    pub fn set_nav_level(&mut self, level: usize, at: Option<DVec2>) {
        let max = self.settings.nav.zoom_levels.len().saturating_sub(1);
        self.nav_level = level.min(max);
        let mpp = self.nav_zoom() / self.layout_scale();
        let at = at.unwrap_or(self.size * 0.5);
        let factor = self.nav.mpp / mpp;
        self.nav.zoom_at(factor, at, self.size, (1e-6, 1e9));
        self.nav.mpp = mpp;
    }

    /// Sets the navigation map to the level nearest `zoom` metres per layout pixel.
    pub fn set_nav_zoom(&mut self, zoom: f64) {
        let level = self.settings.nav.nearest_level(zoom);
        self.set_nav_level(level, None);
    }

    /// The navigation map's settings from the data (`Maps.cfg`, `TerMaps.cfg`).
    pub fn settings(&self) -> &MapSettings {
        &self.settings
    }

    /// One zoom step of the navigation map (`closer`: a smaller level).
    pub(super) fn nav_step(&mut self, closer: bool, at: Option<DVec2>) {
        let level = if closer {
            self.nav_level.saturating_sub(1)
        } else {
            self.nav_level + 1
        };
        self.set_nav_level(level, at);
    }

    pub(super) fn zoom(&mut self, factor: f64, at: Option<DVec2>) {
        let Some(screen) = self.screen else {
            return;
        };
        let size = self.size;
        let at = at.unwrap_or(size * 0.5);
        match screen {
            MapScreen::Navigation => {
                if (factor - 1.0).abs() > 1e-9 {
                    self.nav_step(factor > 1.0, Some(at));
                }
            }
            MapScreen::Attack => {
                let mut cam = self.camera(screen);
                cam.zoom_at(factor, at, size, self.attack_limits());
                self.attack_zoom = cam.mpp * self.attack_layout_scale();
                self.attack_offset = cam.centre - self.own.map_or(DVec2::ZERO, |o| o.pos);
            }
        }
    }

    /// Steps through the zoom presets (Tab; `out` = Shift+Tab).
    pub(super) fn zoom_step(&mut self, out: bool) {
        let (steps, current) = match self.screen {
            Some(MapScreen::Navigation) => {
                // Through the data's levels, wrapping round at the ends.
                let last = self.settings.nav.zoom_levels.len().saturating_sub(1);
                let level = match (out, self.nav_level) {
                    (true, l) if l >= last => 0,
                    (true, l) => l + 1,
                    (false, 0) => last,
                    (false, l) => l - 1,
                };
                self.set_nav_level(level, None);
                return;
            }
            Some(MapScreen::Attack) => (self.settings.attack.zoom_levels.clone(), self.attack_zoom),
            None => return,
        };
        if steps.is_empty() {
            return;
        }
        let next = if out {
            steps.iter().copied().find(|&s| s > current * 1.01)
        } else {
            steps.iter().rev().copied().find(|&s| s < current * 0.99)
        };
        // Wrap round at the ends.
        let next = next.unwrap_or(if out {
            steps[0]
        } else {
            steps[steps.len() - 1]
        });
        self.zoom(current / next, None);
    }

    pub(super) fn centre_on_boat(&mut self) {
        match self.screen {
            Some(MapScreen::Navigation) => self.centre_on_chart(),
            Some(MapScreen::Attack) => self.attack_offset = DVec2::ZERO,
            None => {}
        }
    }
}
