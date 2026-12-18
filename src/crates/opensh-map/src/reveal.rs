//! The map reveal (`documentation/game/debug.md`, "Map reveal"): a debug layer of our own
//! that draws every unit in play on both maps regardless of the player's contacts, with
//! its planned waypoints and the point it steers for, the convoys' groups and routes, and
//! for the unit under the mouse its state (`opensh_player::unit_debug`) and its sensor
//! ranges. It reads the snapshot and the simulation's read-only debug view only: no
//! contact is made, nothing is reported, nothing changes in the simulation, the crew's
//! knowledge, the scores or the career. A banner ([`BANNER`], drawn by the game on its
//! overlay) says on screen that it is a debug view.

use std::sync::Arc;

use glam::DVec2;
use opensh_player::unit_debug::{Detail, lines};
use opensh_sim::debug_view::{DebugView, Detection, OffstageGroup, UnitDebug};
use opensh_sim::snapshot::UnitView;
use opensh_sim::state::Side;
use opensh_sim::{Snapshot, UnitId, UnitKind};

use crate::MapState;
use crate::draw::{Canvas, Rgba};
use crate::render::Plot;
use crate::sensor_rings::{SensorKind, SensorRing};
use crate::symbols::hull;
use crate::tools::direction;

/// The banner the game draws over the map while the reveal is on (on the overlay, over
/// every page, so no panel covers it).
pub const BANNER: &str = "DEBUG MAP REVEAL: every unit, not the crew's knowledge";
/// The units' numbers are written at this scale and closer (metres per pixel). *Ours.*
const ID_MPP: f64 = 60.0;
/// The career groups not in play are named at this scale and closer (metres per pixel).
/// *Ours.*
const OFFSTAGE_NAME_MPP: f64 = 800.0;
/// The hover box lists this many of a group's units. *Ours.*
const OFFSTAGE_UNITS: usize = 8;
/// Pick radius for the unit under the mouse (pixels).
const HOVER_PX: f64 = 14.0;
/// The info box's background.
const BOX: Rgba = [0, 0, 0, 200];
/// Waypoint lines.
const ROUTE: Rgba = [40, 40, 40, 150];
/// Convoy outlines and labels.
const CONVOY: Rgba = [20, 90, 160, 200];
/// The arcs' step (radians, as the picked ship's sensor shapes).
const ARC_STEP: f64 = 5.0 * std::f64::consts::PI / 180.0;

/// A unit's symbol colour: by side, warmer as it has the player's boat.
fn colour(side: Side, d: Option<&UnitDebug>) -> Rgba {
    match d.and_then(|d| d.player) {
        Some(Detection::Tracking) => return [220, 30, 20, 255],
        Some(Detection::Aware) => return [235, 120, 0, 255],
        Some(Detection::Suspicious) => return [200, 160, 0, 255],
        _ => {}
    }
    match side {
        Side::Axis => [20, 130, 40, 255],
        Side::Allies => [30, 60, 200, 255],
        Side::Neutral => [90, 90, 90, 255],
    }
}

fn with_alpha(c: Rgba, a: u8) -> Rgba {
    [c[0], c[1], c[2], a]
}

impl MapState {
    /// Sets the reveal's debug view (`None`: the reveal is off).
    pub fn set_reveal(&mut self, view: Option<Arc<DebugView>>) {
        self.reveal = view;
    }

    /// Whether the reveal is on.
    pub fn reveals(&self) -> bool {
        self.reveal.is_some()
    }

    /// Where mission-frame point `at` lies on the open map as last drawn (screen pixels).
    pub fn screen_position(&self, at: glam::DVec3) -> Option<DVec2> {
        let screen = self.screen?;
        Some(self.camera(screen).to_screen(crate::plane(at), self.size))
    }

    /// The unit the reveal shows under screen point `at`, if any (the nearest within
    /// [`HOVER_PX`]).
    pub(super) fn revealed_at<'a>(
        &self,
        snap: &'a Snapshot,
        p: &Plot,
        at: DVec2,
    ) -> Option<&'a UnitView> {
        snap.units
            .iter()
            .filter(|u| u.alive || u.loss.is_some())
            .map(|u| {
                (
                    p.cam
                        .to_screen(crate::plane(u.position), p.size)
                        .distance(at),
                    u,
                )
            })
            .filter(|(d, _)| *d <= HOVER_PX * self.layout_scale().max(1.0))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, u)| u)
    }

    /// Draws the reveal over the chart (after the contacts, before the boat and the
    /// drawings).
    pub(super) fn draw_reveal(&self, c: &mut Canvas, p: &Plot, snap: &Snapshot) {
        let Some(view) = self.reveal.as_deref() else {
            return;
        };
        let ls = self.layout_scale().max(1.0);
        let scale = p.scale;
        let screen = |w: glam::DVec3| p.cam.to_screen(crate::plane(w), p.size);
        // The convoys: a ring round the members, the route ahead.
        for cv in &view.convoys {
            let centre = screen(cv.view.position);
            let radius = cv
                .members
                .iter()
                .filter_map(|&m| snap.unit(m))
                .map(|u| screen(u.position).distance(centre))
                .fold(0.0, f64::max)
                + 8.0 * ls;
            c.circle(centre, radius, ls, CONVOY);
            let mut route = vec![centre];
            route.extend(cv.route.iter().map(|&w| screen(w)));
            for w in route.windows(2) {
                c.dashed_line(w[0], w[1], ls, 6.0 * ls, 4.0 * ls, CONVOY);
            }
            let r = cv.view.on_station;
            let text = format!(
                "convoy {} ({}+{}){}",
                cv.view.id.0,
                r.0,
                r.1,
                if cv.view.zigzag { " zig-zag" } else { "" }
            );
            c.text(
                (centre.x + radius * 0.7) as i32,
                (centre.y - radius * 0.7) as i32,
                &text,
                CONVOY,
                scale,
            );
        }
        // The career's traffic beyond the streaming radius: a hollow diamond, its route.
        for g in view.offstage.iter() {
            let s = screen(g.position);
            let col = with_alpha(colour(g.side.unwrap_or(Side::Neutral), None), 170);
            let mut route = vec![s];
            route.extend(g.route.iter().map(|&w| screen(w)));
            for w in route.windows(2) {
                c.dashed_line(w[0], w[1], ls, 2.0 * ls, 5.0 * ls, with_alpha(ROUTE, 90));
            }
            let k = 4.0 * ls;
            let corners = [
                s + DVec2::new(0.0, -k),
                s + DVec2::new(k, 0.0),
                s + DVec2::new(0.0, k),
                s + DVec2::new(-k, 0.0),
                s + DVec2::new(0.0, -k),
            ];
            c.polyline(&corners, ls, col);
            if p.cam.mpp <= OFFSTAGE_NAME_MPP {
                c.text(
                    (s.x + k + 2.0) as i32,
                    (s.y - k) as i32,
                    &g.name,
                    col,
                    scale,
                );
            }
        }
        // Every unit: its waypoints, the line to its goal, its symbol.
        for u in snap.units.iter().filter(|u| u.alive || u.loss.is_some()) {
            let d = view.unit(u.id);
            let col = colour(u.side, d);
            let s = screen(u.position);
            if let Some(d) = d {
                let mut route = vec![s];
                route.extend(d.waypoints.iter().map(|&w| screen(w)));
                for w in route.windows(2) {
                    c.dashed_line(w[0], w[1], ls, 3.0 * ls, 3.0 * ls, ROUTE);
                }
                for &w in &route[1..] {
                    c.disc(w, 1.5 * ls, ROUTE);
                }
                if let Some(g) = d.goal {
                    c.line(s, screen(g), ls, with_alpha(col, 140));
                }
            }
            match u.kind {
                UnitKind::Aircraft => {
                    let k = 5.0 * ls;
                    c.line(
                        s - DVec2::new(k, 0.0),
                        s + DVec2::new(k, 0.0),
                        1.5 * ls,
                        col,
                    );
                    c.line(
                        s - DVec2::new(0.0, k),
                        s + DVec2::new(0.0, k * 0.6),
                        1.5 * ls,
                        col,
                    );
                }
                UnitKind::Torpedo => c.disc(s, 1.5 * ls, col),
                _ => {
                    let len = (u.length / p.cam.mpp.max(1e-6)).max(8.0 * ls);
                    hull(c, s, u.heading, len, len * 0.3, col);
                    if !u.alive {
                        c.circle(s, len * 0.6, ls, col);
                    }
                }
            }
            // The numbers only where the units stand apart.
            if p.cam.mpp <= ID_MPP {
                c.text(
                    (s.x + 6.0 * ls) as i32,
                    (s.y + 4.0 * ls) as i32,
                    &format!("#{}", u.id.0),
                    col,
                    scale,
                );
            }
        }
        self.draw_reveal_hover(c, p, snap, view);
    }

    /// The unit under the mouse: its sensor ranges and its state in a box beside it (or
    /// the career group not in play under it).
    fn draw_reveal_hover(&self, c: &mut Canvas, p: &Plot, snap: &Snapshot, view: &DebugView) {
        let Some(at) = self.cursor else {
            return;
        };
        let Some(u) = self.revealed_at(snap, p, at) else {
            if let Some(g) = self.offstage_at(view, p, at) {
                let text = offstage_lines(g);
                let col = colour(g.side.unwrap_or(Side::Neutral), None);
                self.info_box(c, p, crate::plane(g.position), &text, col);
            }
            return;
        };
        let ls = self.layout_scale().max(1.0);
        let pos = crate::plane(u.position);
        let r = u.sensor_ranges;
        let round = opensh_sim::sensors::ALL_ROUND;
        for ring in [
            (SensorKind::Visual, r.visual, r.visual_arc),
            (SensorKind::Hydrophone, r.hydrophone, r.hydrophone_arc),
            (SensorKind::Sonar, r.sonar, r.sonar_arc),
            (SensorKind::Radar, r.radar, round),
        ]
        .into_iter()
        .filter(|(_, range, _)| range.is_finite() && *range > 0.0)
        .map(|(kind, range, arc)| SensorRing { kind, range, arc })
        {
            let ink = match ring.kind {
                SensorKind::Visual => [60, 60, 60, 170],
                SensorKind::Hydrophone => [0, 110, 140, 170],
                SensorKind::Sonar => [0, 140, 80, 170],
                SensorKind::Radar => [150, 0, 150, 170],
            };
            for (from, to) in ring.arcs() {
                let steps = ((to - from) / ARC_STEP).ceil().max(1.0) as usize;
                let points: Vec<DVec2> = (0..=steps)
                    .map(|i| {
                        let rel = from + (to - from) * i as f64 / steps as f64;
                        let at = pos + direction(u.heading + rel) * ring.range;
                        p.cam.to_screen(at, p.size)
                    })
                    .collect();
                c.polyline(&points, ls, ink);
            }
        }
        let name = |id: UnitId| {
            snap.unit(id)
                .map_or_else(|| format!("#{}", id.0), |v| format!("{} #{}", v.name, id.0))
        };
        let text = lines(u, view.unit(u.id), Detail::Detailed, &name);
        self.info_box(c, p, pos, &text, colour(u.side, view.unit(u.id)));
    }

    /// The career group not in play under screen point `at`, if any.
    fn offstage_at<'a>(
        &self,
        view: &'a DebugView,
        p: &Plot,
        at: DVec2,
    ) -> Option<&'a OffstageGroup> {
        view.offstage
            .iter()
            .map(|g| {
                (
                    p.cam
                        .to_screen(crate::plane(g.position), p.size)
                        .distance(at),
                    g,
                )
            })
            .filter(|(d, _)| *d <= HOVER_PX * self.layout_scale().max(1.0))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, g)| g)
    }

    /// `text` in a box beside map point `pos`, inside the chart; the first line in `col`.
    fn info_box(&self, c: &mut Canvas, p: &Plot, pos: DVec2, text: &[String], col: Rgba) {
        let scale = p.scale;
        let line = Canvas::text_height(scale) + 3 * scale as i32;
        let w = text
            .iter()
            .map(|t| Canvas::text_width(t, scale))
            .max()
            .unwrap_or(0);
        let pad = 4 * scale as i32;
        let s = p.cam.to_screen(pos, p.size);
        // Beside the unit, inside the chart.
        let [cx, cy, cw, ch] = self.chart_rect_now().map(|v| v as i32);
        let mut x = s.x as i32 + 16 * scale as i32;
        if x + w + 2 * pad > cx + cw {
            x = s.x as i32 - 16 * scale as i32 - w - 2 * pad;
        }
        let x = x.clamp(cx, (cx + cw - w - 2 * pad).max(cx));
        let h = text.len() as i32 * line + 2 * pad;
        let y = (s.y as i32 - h / 2).clamp(cy, (cy + ch - h).max(cy));
        c.fill_rect(x, y, w + 2 * pad, h, BOX);
        for (k, t) in text.iter().enumerate() {
            let ink = if k == 0 {
                with_alpha(col.map(|v| v.saturating_add(90)), 255)
            } else {
                [235, 235, 235, 255]
            };
            c.text(x + pad, y + pad + k as i32 * line, t, ink, scale);
        }
    }
}

/// The hover box's lines for a career group not in play.
fn offstage_lines(g: &OffstageGroup) -> Vec<String> {
    let mut out = vec![
        g.name.clone(),
        format!(
            "{} group, {} units, {:03.0} at {:.1} kn",
            g.category,
            g.units.len(),
            g.course_deg.rem_euclid(360.0),
            g.speed_kn
        ),
        "not in play: the campaign's reckoning".to_string(),
    ];
    let shown = g.units.len().min(OFFSTAGE_UNITS);
    out.extend(g.units[..shown].iter().map(|(n, c)| format!("  {n} ({c})")));
    if g.units.len() > shown {
        out.push(format!("  and {} more", g.units.len() - shown));
    }
    out
}
