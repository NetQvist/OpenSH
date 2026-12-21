//! What the maps plot over the chart: sound bearings, radar, contacts, range rings,
//! tracks, the plotted course, the TDC's solution and the player's boat.

use glam::DVec2;
use opensh_core::angle::compass_degrees;
use opensh_sim::weapons::GuidanceKind;
use opensh_sim::{Snapshot, UnitKind};

use super::contacts::{GROUP_RADIUS_PX, KnownContact, group};
use super::draw::Canvas;
use super::font::{chart_text, chart_text_height, chart_text_turned, chart_text_width};
use super::palette::{
    AIRCRAFT, ATTACK_OWN, ATTACK_TORPEDO, ATTACK_TRACK, CARD, DEAD, DRAW_TEXT, LABEL_BACK, MOVING,
    OWN, OWN_MARK, RADAR_BEAM, RADAR_BLIP, RADIO, RADIO_WAKE_PX, RING, SHIP, SOLUTION,
    SOLUTION_INVALID, SOUND_LINE, SUB, TDC_TARGET, TEXT, TORPEDO, TORPEDO_OLD,
};
use super::render::Plot;
use super::style::SymbolKind;
use super::symbols::{blit_tinted, faded, fading_tail, hull, side_color, symbol};
use super::tools::direction;
use super::view::{distance_text, duration_text};
use super::{MapScreen, MapState, OWN_LENGTH, VECTOR_SECONDS, menu_id};
use crate::text_ids as tx;
use opensh_core::units::MS_TO_KNOTS;
use opensh_sim::UnitId;

/// The share of the true range a sound bearing's line is drawn at: 0.9 to 1.1, the same
/// for a contact every time ("give or take about 10 %").
fn sound_error(id: UnitId) -> f64 {
    let h = u64::from(id.0).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 40;
    0.9 + 0.2 * (h % 1000) as f64 / 999.0
}

/// A torpedo's dash on the attack map: length and width in layout pixels (the data's
/// `Units/Torp.tga`, a 2 × 15 px bar in a 4 × 16 picture).
const TORPEDO_DASH: (f64, f64) = (15.0, 2.0);

impl MapState {
    /// Hydrophone bearings: a line from the boat along each sound contact's bearing, as
    /// long as the contact's true range give or take about 10 % (fixed per contact), unless the
    /// contact is also held by sight. A contact the snapshot no longer has falls back to its range
    /// word's band.
    pub(super) fn draw_sound_bearings(&self, c: &mut Canvas, p: &Plot, snap: &Snapshot) {
        let (Some(own), Some(player)) = (self.own, snap.player.as_ref()) else {
            return;
        };
        if self.no_map_update {
            return;
        }
        let s = p.cam.to_screen(own.pos, p.size);
        for sc in &player.sound_contacts {
            if snap.contacts.iter().any(|c| c.target == sc.target) {
                continue;
            }
            let reach: f64 = match snap.unit(sc.target) {
                Some(u) => (crate::plane(u.position) - own.pos).length() * sound_error(sc.target),
                None => match sc.range {
                    opensh_sim::sensors::acoustic::RangeClass::Short => 1000.0,
                    opensh_sim::sensors::acoustic::RangeClass::Medium => 3000.0,
                    opensh_sim::sensors::acoustic::RangeClass::Long => 8000.0,
                },
            };
            let reach = reach.max(60.0 * p.cam.mpp);
            let end = p
                .cam
                .to_screen(own.pos + direction(sc.bearing) * reach, p.size);
            c.dashed_line(s, end, 1.5, 6.0, 4.0, SOUND_LINE);
        }
    }

    /// Radar: the beam as a line from the boat to the set's range while it is on and
    /// working, and each radar contact not also held by sight as a small square blip
    /// (*ours*: the original's radar plot is not observed).
    pub(super) fn draw_radar(&self, c: &mut Canvas, p: &Plot, snap: &Snapshot) {
        let (Some(own), Some(player)) = (self.own, snap.player.as_ref()) else {
            return;
        };
        let Some(radar) = player.radar.as_ref().filter(|r| r.on && r.working) else {
            return;
        };
        if self.no_map_update {
            return;
        }
        let s = p.cam.to_screen(own.pos, p.size);
        let heading = snap.unit(player.id).map_or(0.0, |u| u.heading);
        let end = p.cam.to_screen(
            own.pos + direction(heading + radar.beam) * radar.max_range,
            p.size,
        );
        c.line(s, end, 1.0, RADAR_BEAM);
        for rc in &radar.contacts {
            if snap.contacts.iter().any(|c| c.target == rc.target) {
                continue;
            }
            let at = p
                .cam
                .to_screen(own.pos + direction(rc.bearing) * rc.range, p.size);
            c.fill_rect(at.x as i32 - 3, at.y as i32 - 3, 7, 7, RADAR_BLIP);
        }
    }

    /// The navigation map's contacts: the crew's knowledge ([`ContactBook`]), as the
    /// data's symbols tinted by side (grey where it is not known), grouped from
    /// `GroupsZoom` up, as hulls below `SymbolZoom`; contacts the sensors dropped fade
    /// evenly over their decay time, with no age label; the TDC's target ringed. Radio
    /// contacts and the picked contact's info follow.
    pub(super) fn draw_nav_contacts(&self, c: &mut Canvas, p: &Plot, snap: &Snapshot) {
        self.draw_radio_contacts(c, p);
        if self.no_map_update {
            return;
        }
        let zoom = self.nav_zoom();
        let ls = self.layout_scale();
        let ts = self.text_scale();
        let font = self.art.pencil.as_ref().or(self.art.font.as_ref());
        let lock = snap
            .player
            .as_ref()
            .and_then(|pl| pl.tdc.as_ref())
            .and_then(|t| t.tdc.lock);
        let known = self.contacts.contacts();
        let fresh = |k: &KnownContact| k.age(self.time) < 1.0;
        // Wrecks: the destroyed marks.
        for k in known.iter().filter(|k| !k.alive) {
            let s = p.cam.to_screen(k.pos, p.size);
            let art = match k.kind {
                SymbolKind::Aircraft => self.art.air_destroyed.as_ref(),
                _ => self.art.ship_destroyed.as_ref(),
            };
            match art {
                Some(img) => blit_tinted(c, img, s, ls * 0.6, DEAD),
                None => symbol(c, s, UnitKind::Ship, false, DEAD, p.scale),
            }
        }
        let live: Vec<&KnownContact> = known.iter().copied().filter(|k| k.alive).collect();
        if zoom < self.settings.nav.symbol_zoom * 0.99 {
            // Close in: each contact as its hull, heading along its course.
            for k in &live {
                let s = p.cam.to_screen(k.pos, p.size);
                let len = (k.size.x.max(20.0) / p.cam.mpp).max(8.0);
                let beam = (k.size.y.max(4.0) / p.cam.mpp).max(3.0);
                let color = faded(side_color(k.side, k.side_known()), self.alpha_of(k));
                hull(c, s, k.heading, len, beam, color);
            }
        } else {
            let radius = if zoom >= self.settings.nav.groups_zoom * 0.99 {
                GROUP_RADIUS_PX * ls * p.cam.mpp
            } else {
                0.0
            };
            for g in group(&live, radius) {
                let s = p.cam.to_screen(g.pos, p.size);
                let members: Vec<&&KnownContact> =
                    live.iter().filter(|k| g.members.contains(&k.id)).collect();
                let all_fresh = members.iter().all(|k| fresh(k));
                let alpha = members.iter().map(|k| self.alpha_of(k)).fold(0.0, f64::max);
                let color = faded(side_color(g.side, g.known), alpha);
                // A single, current, moving contact carries a short fading line astern, as
                // observed (an enemy merchant: a red square with the line trailing behind it),
                // and no vector ahead.
                if let [k] = members.as_slice()
                    && all_fresh
                    && self.realism.contact_vectors
                    && k.kind != SymbolKind::Aircraft
                    && k.speed > 0.05
                {
                    let fwd = direction(k.heading);
                    let astern = DVec2::new(-fwd.x, fwd.y);
                    fading_tail(c, s + astern * 6.0 * ls, astern, 10.0 * ls, color);
                }
                match self
                    .art
                    .symbol(g.kind, self.contacts.settings().sizes.size(g.members.len()))
                {
                    Some(img) => blit_tinted(c, img, s, ls, color),
                    None => {
                        let kind = match g.kind {
                            SymbolKind::Aircraft => UnitKind::Aircraft,
                            SymbolKind::Submarine => UnitKind::Submarine,
                            _ => UnitKind::Ship,
                        };
                        symbol(c, s, kind, true, color, p.scale);
                    }
                }
                if g.members.len() > 1 {
                    let text = format!("{}", g.members.len());
                    chart_text(
                        c,
                        font,
                        s + DVec2::new(10.0 * ls, -14.0 * ls),
                        &text,
                        color,
                        ts,
                    );
                }
            }
        }
        if let Some(k) = lock.and_then(|id| live.iter().find(|k| k.id == id)) {
            let s = p.cam.to_screen(k.pos, p.size);
            match &self.art.selection {
                Some(img) => blit_tinted(c, img, s, ls * 0.6, [255, 255, 255, 255]),
                None => c.circle(s, 12.0 * ls, 2.0, SOLUTION),
            }
        }
    }

    /// How strong a remembered contact's symbol shows now ([`KnownContact::alpha`]).
    fn alpha_of(&self, k: &KnownContact) -> f64 {
        k.alpha(self.time, self.contacts.settings())
    }

    /// The radio contacts: a symbol at the reported position within the data's display
    /// range of the boat, fading evenly over the data's decay time. Shown also with "no
    /// map contact updates".
    fn draw_radio_contacts(&self, c: &mut Canvas, p: &Plot) {
        let (Some(own), settings) = (self.own, self.contacts.settings()) else {
            return;
        };
        let (ls, ts) = (self.layout_scale(), self.text_scale());
        let font = self.art.pencil.as_ref().or(self.art.font.as_ref());
        let mut picked = None;
        for r in &self.radio {
            let alpha = r.alpha(self.time, settings);
            if alpha <= 0.0 || !r.in_range(own.pos, settings) {
                continue;
            }
            let s = p.cam.to_screen(r.pos, p.size);
            let color = faded(side_color(r.side, true), alpha);
            let kind = if r.important {
                SymbolKind::Warship
            } else {
                SymbolKind::Merchant
            };
            let image = self.art.symbol(kind, settings.sizes.size(r.ships));
            // Its wake: a line astern along the reported course, as long as the symbol is wide.
            let length = image.map_or(RADIO_WAKE_PX, |i| f64::from(i.width)) * ls;
            let course = r.course_deg.to_radians();
            let astern = s - DVec2::new(course.sin(), -course.cos()) * length;
            c.line(s, astern, 2.0 * ls, color);
            match image {
                Some(img) => blit_tinted(c, img, s, ls, color),
                None => symbol(c, s, UnitKind::Ship, true, color, p.scale),
            }
            c.circle(s, 9.0 * ls, 1.0, faded(RADIO, alpha));
            if self.selected_radio == Some(r.group) {
                picked = Some((s, r));
            }
            if r.ships > 1 {
                let at = s + DVec2::new(10.0 * ls, -14.0 * ls);
                chart_text(c, font, at, &r.ships.to_string(), color, ts);
            }
        }
        // Over the other symbols.
        if let Some((s, r)) = picked {
            self.contact_lines(c, s, &r.lines(&self.messages, settings));
        }
    }

    /// The radio contact shown nearest to the plane point `at` within `radius`, for a click
    /// on the navigation map.
    pub(super) fn radio_contact_at(&self, at: DVec2, radius: f64) -> Option<u64> {
        let (own, settings) = (self.own.as_ref()?, self.contacts.settings());
        self.radio
            .iter()
            .filter(|r| r.alpha(self.time, settings) > 0.0 && r.in_range(own.pos, settings))
            .map(|r| (r.group, (r.pos - at).length()))
            .filter(|(_, d)| *d <= radius)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(group, _)| group)
    }

    /// The live contact nearest to the screen point `at` within the pick radius, for a
    /// click on the navigation map.
    pub(super) fn contact_at(&self, at: DVec2, radius: f64) -> Option<UnitId> {
        if self.no_map_update {
            return None;
        }
        self.contacts
            .contacts()
            .into_iter()
            .filter(|k| k.alive)
            .map(|k| (k.id, (k.pos - at).length()))
            .filter(|(_, d)| *d <= radius)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(id, _)| id)
    }

    /// The picked contact's few lines beside its symbol: what it is, its bearing and range from the
    /// boat, and its speed and course while the fix is current.
    pub(super) fn draw_selected_info(&self, c: &mut Canvas, p: &Plot) {
        let Some(k) = self
            .selected
            .and_then(|id| self.contacts.contacts().into_iter().find(|k| k.id == id))
        else {
            return;
        };
        if self.no_map_update || !k.alive {
            return;
        }
        let m = &self.messages;
        let word = m.text(match k.kind {
            SymbolKind::Aircraft => tx::AIRCRAFT,
            SymbolKind::Submarine => tx::SUB,
            _ => tx::SHIP,
        });
        let mut lines = vec![word.to_string()];
        if let Some(own) = self.own {
            let (r, b) = crate::tools::range_bearing(own.pos, k.pos);
            lines.push(
                m.line(
                    tx::CURSOR_RANGE,
                    &[&format!("{:03.0}", compass_degrees(b)), &distance_text(r)],
                )
                .trim()
                .to_string(),
            );
        }
        if k.age(self.time) < 1.0 && self.realism.contact_vectors && k.speed > 0.05 {
            lines.push(m.line(
                tx::SPEED_ON,
                &[
                    &format!("{:.1}", k.speed * MS_TO_KNOTS),
                    &format!("{:03.0}", compass_degrees(k.heading)),
                ],
            ));
        }
        self.contact_lines(c, p.cam.to_screen(k.pos, p.size), &lines);
    }

    /// Rings the picked contact at `s` and writes `lines` beside it.
    fn contact_lines(&self, c: &mut Canvas, s: DVec2, lines: &[String]) {
        let (ls, ts) = (self.layout_scale(), self.text_scale());
        let font = self.art.pencil.as_ref().or(self.art.font.as_ref());
        c.circle(s, 12.0 * ls, 1.5, SOLUTION);
        let th = chart_text_height(font, ts);
        let width = lines
            .iter()
            .map(|l| chart_text_width(font, l, ts))
            .fold(0.0, f64::max);
        let top = s + DVec2::new(16.0 * ls, -th);
        c.fill_rect(
            top.x as i32 - 2,
            top.y as i32 - 2,
            width as i32 + 4,
            (th * lines.len() as f64) as i32 + 4,
            LABEL_BACK,
        );
        for (i, l) in lines.iter().enumerate() {
            chart_text(c, font, top + DVec2::new(0.0, th * i as f64), l, TEXT, ts);
        }
    }

    /// The attack map's chart for its camera (the boat's position plus the panned offset):
    /// the paper with the land and sea depth from the terrain, as the navigation map's
    /// chart (the sea at the deep tint throughout, as observed), and from `SymbolZoom` up
    /// the naval grid, the patrol square and the places at the map's own `Maps.cfg` label
    /// thresholds. Cached per camera and size; false while terrain is
    /// still loading within `budget`.
    pub(super) fn attack_background(
        &mut self,
        c: &mut Canvas,
        width: u32,
        height: u32,
        budget: Option<std::time::Duration>,
    ) -> bool {
        let rect = [0.0, 0.0, f64::from(width), f64::from(height)];
        // The camera follows the boat: the chart is made for its centre snapped to whole
        // screen pixels (at most half a pixel off), so it is made again only once she has
        // moved a pixel.
        let mut cam = self.camera(MapScreen::Attack);
        cam.centre = (cam.centre / cam.mpp).round() * cam.mpp;
        let key = crate::chart::BackgroundKey {
            camera: cam,
            size: (width, height),
            rect,
            goal: self.goal.as_ref().map(|g| g.name.clone()),
            labelled: self.labelled_squares(),
            colours: self.tool_style.colours,
        };
        if let Some(bg) = &self.attack_chart
            && bg.complete
            && bg.key == key
        {
            c.copy_from(&bg.image);
            return true;
        }
        let zoom = self.attack_zoom;
        let source = self.settings.terrain.source(zoom);
        let (cover, complete) = self.chart.coverage(
            &cam,
            &self.frame,
            (width as usize, height as usize),
            source,
            budget,
        );
        self.scale_paper(rect, (width, height));
        let paper = self.paper.as_ref().map(|p| p.rgb.as_slice());
        let pixels = crate::chart::tint_chart(paper, &cover, true);
        *c = Canvas::from_image(opensh_render::RgbaImage {
            width,
            height,
            pixels,
        });
        // Close in, the observed plain paper; from the map's `SymbolZoom` up (units drawn
        // as symbols there, as on a chart) the naval grid and the places too.
        if zoom >= self.settings.attack.symbol_zoom * 0.99 {
            let cfg = (
                self.settings.attack.krieg_zoom,
                self.settings.attack.city_zoom,
            );
            let layer = self.draw_marks(cam, (width, height), zoom, cfg, &key.labelled);
            c.composite_at(&layer, 0, 0);
        }
        if complete {
            self.attack_chart = Some(crate::chart::Background {
                key,
                image: c.image().clone(),
                complete,
            });
        }
        complete
    }

    /// Attack map (an aid, `attack_aids`): range rings and a bearing fan around the boat
    /// (not seen in the original's attack map).
    pub(super) fn draw_rings(&self, c: &mut Canvas, p: &Plot) {
        let Some(own) = self.own else {
            return;
        };
        let centre = p.cam.to_screen(own.pos, p.size);
        let step = crate::view::nice_step(160.0 * p.cam.mpp);
        let reach = p.size.length() * p.cam.mpp;
        let mut r = step;
        while r <= reach {
            c.circle(centre, r / p.cam.mpp, 1.0, RING);
            let at = centre + DVec2::new(3.0, -r / p.cam.mpp - 10.0);
            c.text(at.x as i32, at.y as i32, &distance_text(r), RING, 1);
            r += step;
        }
        for k in 0..12 {
            let b = f64::from(k) * 30f64.to_radians();
            let end = p.cam.to_screen(own.pos + direction(b) * reach, p.size);
            c.line(centre, end, 1.0, RING);
        }
    }

    pub(super) fn draw_tracks(&self, c: &mut Canvas, p: &Plot, screen: MapScreen, snap: &Snapshot) {
        if screen == MapScreen::Navigation && self.own_track.len() > 1 {
            let pts: Vec<DVec2> = self
                .own_track
                .iter()
                .chain(self.own.as_ref().map(|o| &o.pos))
                .map(|q| p.cam.to_screen(*q, p.size))
                .collect();
            for w in pts.windows(2) {
                c.dashed_line(w[0], w[1], 1.0, 3.0, 3.0, [15, 25, 55, 140]);
            }
        }
        if screen == MapScreen::Attack && !self.attack_aids {
            self.draw_attack_tracks(c, p, snap);
            return;
        }
        for t in &self.torpedoes {
            let pts: Vec<DVec2> = t
                .points
                .iter()
                .map(|q| p.cam.to_screen(*q, p.size))
                .collect();
            let color = if t.alive { TORPEDO } else { TORPEDO_OLD };
            c.polyline(&pts, 2.0, color);
            if let Some(&head) = pts.last() {
                c.disc(head, 3.0, color);
                if t.alive {
                    // Run time since launch (the original's green line carries a time).
                    let text = duration_text(t.last_time - t.launched);
                    c.label(
                        head.x as i32 + 6,
                        head.y as i32 - 4,
                        &text,
                        TORPEDO,
                        LABEL_BACK,
                        1,
                    );
                }
            }
        }
    }

    /// The attack map as observed: once the TDC has a valid firing solution for the tube,
    /// the torpedo's course as a thin green line from the boat out along the set gyro angle
    /// (one line per tube of a salvo, fanned by the spread angle). A plain torpedo's line
    /// carries its run time (`mm:ss`) at its end; a pattern runner's ([`course_lines`])
    /// shows its pattern legs and no clock. Each running torpedo is a short olive dash
    /// along its course (the map's `Torp.tga` symbol, 2 × 15 layout pixels), no track
    /// behind it.
    fn draw_attack_tracks(&self, c: &mut Canvas, p: &Plot, snap: &Snapshot) {
        let tubes = snap.player.as_ref().map(|pl| &pl.tubes[..]).unwrap_or(&[]);
        if let Some(plot) = self.plot.as_ref() {
            let info = |tube: u8| {
                let t = tubes.iter().find(|t| t.index == tube);
                TubeInfo {
                    pattern: t.is_some_and(|t| {
                        matches!(t.guidance, Some(GuidanceKind::Fat | GuidanceKind::Lut))
                    }),
                    speed: t.and_then(|t| t.torpedo_speed).unwrap_or(0.0),
                }
            };
            for line in course_lines(plot, info) {
                let pts: Vec<DVec2> = line
                    .points
                    .iter()
                    .map(|q| p.cam.to_screen(*q, p.size))
                    .collect();
                c.polyline(&pts, 1.0, ATTACK_TRACK);
                if let (Some(end), Some(t)) = (pts.last(), line.run_time) {
                    c.label(
                        end.x as i32 + 6,
                        end.y as i32 - 4,
                        &duration_text(t),
                        ATTACK_TRACK,
                        LABEL_BACK,
                        1,
                    );
                }
            }
        }
        let ls = self.attack_layout_scale();
        for t in self.torpedoes.iter().filter(|t| t.alive) {
            let Some(&head) = t.points.last() else {
                continue;
            };
            let dir = t
                .points
                .iter()
                .rev()
                .skip(1)
                .map(|q| head - *q)
                .find(|d| d.length() > 1e-3)
                .map_or(DVec2::Y, |d| d.normalize());
            let s = p.cam.to_screen(head, p.size);
            let d = DVec2::new(dir.x, -dir.y) * TORPEDO_DASH.0 * ls * 0.5;
            c.line(s - d, s + d, (TORPEDO_DASH.1 * ls).max(1.0), ATTACK_TORPEDO);
        }
    }

    /// The plotted course, as observed: thin black legs, a small flag at each waypoint with
    /// two lines over it, the time still to go at the present speed (`hh:mm`, "N/A" while
    /// stopped) over the distance along the course (`204KM`); while plotting, the newest
    /// waypoint's text red and a compass card round it.
    pub(super) fn draw_course(&self, c: &mut Canvas, p: &Plot) {
        let wps = &self.course.waypoints;
        let to = |q: DVec2| p.cam.to_screen(q, p.size);
        let ink = self.tool_style.colours;
        let done = ink.course_done();
        if self.course.start_selected
            && let Some(o) = self.own
        {
            c.circle(to(o.pos), 8.0, 1.0, ink.tool);
        }
        if wps.is_empty() {
            return;
        }
        let next = self.course.next.min(wps.len());
        for i in 1..next {
            c.line(to(wps[i - 1]), to(wps[i]), 1.0, done);
        }
        let ts = self.text_scale();
        // The labels are written in the pencil face (observed).
        let font = self.art.pencil.as_ref().or(self.art.font.as_ref());
        let th = chart_text_height(font, ts);
        let km = self.shown_text(menu_id::KM).to_string();
        let na = self.shown_text(menu_id::NOT_AVAILABLE).to_string();
        let mut from = self.own.map(|o| o.pos);
        let speed = self.own.map_or(0.0, |o| o.speed);
        let mut dist = 0.0;
        let newest = wps.len() - 1;
        for (i, w) in wps.iter().enumerate() {
            let s = to(*w);
            if i < next {
                c.circle(s, 3.0, 1.0, done);
                continue;
            }
            if let Some(f) = from {
                c.line(to(f), s, 1.0, ink.course);
                dist += (*w - f).length();
            }
            from = Some(*w);
            let laying = self.course.plotting && i == newest;
            let picked = self.course.selected == Some(i);
            if laying {
                self.compass_card(c, s, ts);
            }
            // The flag at the point: a staff about 12 px high and a hollow pennant to the
            // right at its top, outlined; the distance beside it, the time over that
            // (observed, `navmap/z3_start_125km.png`, `w1_plotting_course.png`).
            let k = ts.max(1.0);
            let top = s - DVec2::new(0.0, 12.0 * k);
            let flag = if laying || picked {
                ink.tool
            } else {
                ink.course
            };
            c.line(s, top, 1.0, flag);
            let tip = top + DVec2::new(7.0 * k, 2.5 * k);
            let foot = top + DVec2::new(0.0, 5.0 * k);
            c.line(top, tip, 1.0, flag);
            c.line(tip, foot, 1.0, flag);
            let time = if speed > MOVING {
                let minutes = (dist / speed / 60.0).round() as u64;
                format!("{:02}:{:02}", minutes / 60, minutes % 60)
            } else {
                na.clone()
            };
            // Red while laid, black while the plotting goes on, grey once it ended (observed).
            let color = if laying || picked {
                ink.tool
            } else if self.course.plotting {
                ink.drawn
            } else {
                DRAW_TEXT
            };
            let d = format!("{:.0}{km}", dist / 1000.0);
            let x = s.x + 7.0 * k;
            chart_text(c, font, DVec2::new(x, s.y - th), &d, color, ts);
            let tx = x + (chart_text_width(font, &d, ts) - chart_text_width(font, &time, ts)) * 0.5;
            chart_text(c, font, DVec2::new(tx, s.y - 2.0 * th), &time, color, ts);
        }
    }

    /// The compass card round the waypoint being laid, as observed
    /// (`navmap/w1_plotting_course.png`): a translucent grey disc about 45 px across the
    /// radius with the eight points written turned about (S at the top, N at the bottom,
    /// E left, W right, SE top left), each label turned along the ring (S and N upright,
    /// E and W on their sides, the others at 45°; [`card_label_angle`]), a dash at each
    /// point, a ring of small dots inside and a larger dot between each two points.
    pub(super) fn compass_card(&self, c: &mut Canvas, s: DVec2, ts: f64) {
        let k = ts.max(1.0);
        let r = 45.0 * k;
        c.disc(s, r, CARD);
        let font = self.art.font.as_ref();
        let ink = [60, 60, 60, 210];
        // Directions on the screen: compass bearing `a` turned half round (south up).
        let dir = |deg: f64| {
            let a = deg.to_radians();
            DVec2::new(-a.sin(), a.cos())
        };
        for (i, text) in ["N", "NE", "E", "SE", "S", "SW", "W", "NW"]
            .into_iter()
            .enumerate()
        {
            let d = dir(i as f64 * 45.0);
            chart_text_turned(
                c,
                font,
                s + d * 37.5 * k,
                text,
                ink,
                ts,
                card_label_angle(d),
            );
            let (inner, outer) = if i % 2 == 0 {
                (21.0, 30.0)
            } else {
                (23.0, 28.0)
            };
            c.line(s + d * inner * k, s + d * outer * k, 1.0, ink);
            c.disc(s + dir(i as f64 * 45.0 + 22.5) * 35.0 * k, 1.2 * k, ink);
        }
        for j in 0..32 {
            if j % 4 != 0 {
                c.disc(s + dir(f64::from(j) * 11.25) * 26.0 * k, 0.6 * k, ink);
            }
        }
    }

    pub(super) fn draw_contacts(
        &self,
        c: &mut Canvas,
        p: &Plot,
        snap: &Snapshot,
        screen: MapScreen,
    ) {
        let Some(own) = self.own else {
            return;
        };
        let lock = snap
            .player
            .as_ref()
            .and_then(|pl| pl.tdc.as_ref())
            .and_then(|t| t.tdc.lock);
        let vector_seconds = match screen {
            MapScreen::Attack => VECTOR_SECONDS.0,
            MapScreen::Navigation => VECTOR_SECONDS.1,
        };
        for contact in &snap.contacts {
            let Some(u) = snap.unit(contact.target) else {
                continue;
            };
            if u.kind == UnitKind::Torpedo {
                continue;
            }
            let pos = own.pos + direction(contact.bearing) * contact.range;
            let s = p.cam.to_screen(pos, p.size);
            let color = match (u.alive, u.kind) {
                (false, _) => DEAD,
                (_, UnitKind::Submarine) => SUB,
                (_, UnitKind::Aircraft) => AIRCRAFT,
                _ => SHIP,
            };
            // Aircraft move too fast for a course vector at the map's time scale.
            let vector = u.kind != UnitKind::Aircraft;
            if self.realism.contact_vectors && vector && u.alive && u.speed > 0.05 {
                let end = p.cam.to_screen(
                    pos + direction(u.heading) * u.speed * vector_seconds,
                    p.size,
                );
                let end = if (end - s).length() < 12.0 {
                    s + (end - s).normalize_or_zero() * 12.0
                } else {
                    end
                };
                c.line(s, end, 1.5, color);
            }
            symbol(c, s, u.kind, u.alive, color, p.scale);
            if lock == Some(u.id) {
                let r = 9.0 * f64::from(p.scale);
                c.rect_outline(
                    (s.x - r) as i32,
                    (s.y - r) as i32,
                    (2.0 * r) as i32,
                    (2.0 * r) as i32,
                    SOLUTION,
                );
            }
            if screen == MapScreen::Attack && self.attack_aids {
                let kind = self.messages.text(match u.kind {
                    UnitKind::Submarine => crate::text_ids::SUB,
                    UnitKind::Aircraft => crate::text_ids::AIRCRAFT,
                    _ => crate::text_ids::SHIP,
                });
                let mut text = format!(
                    "{kind} {:03.0} {}",
                    compass_degrees(contact.bearing),
                    distance_text(contact.range)
                );
                if self.realism.contact_vectors && u.alive {
                    text.push_str(&format!(" {:.0} kn", u.speed * MS_TO_KNOTS));
                }
                c.label(s.x as i32 + 10, s.y as i32 + 6, &text, color, LABEL_BACK, 1);
            }
        }
    }

    /// The TDC's picture: its target (bearing, range, course, speed as entered), the
    /// bearing line and the solution as a red line to the predicted hit point.
    pub(super) fn draw_tdc(&self, c: &mut Canvas, p: &Plot, snap: &Snapshot) {
        let (Some(own), Some(t)) = (
            self.own,
            snap.player.as_ref().and_then(|pl| pl.tdc.as_ref()),
        ) else {
            return;
        };
        let to = |q: DVec2| p.cam.to_screen(q, p.size);
        let tdc = &t.tdc;
        if tdc.range > 0.0 {
            let target = own.pos + direction(tdc.bearing) * tdc.range;
            c.dashed_line(to(own.pos), to(target), 1.0, 6.0, 4.0, TDC_TARGET);
            c.circle(to(target), 7.0, 2.0, TDC_TARGET);
            if let Some(s) = t.solution {
                c.dashed_line(to(target), to(s.hit), 1.5, 6.0, 4.0, TDC_TARGET);
            } else if tdc.target_speed > 0.0 {
                let ahead =
                    target + direction(tdc.target_course) * tdc.target_speed * VECTOR_SECONDS.0;
                c.line(to(target), to(ahead), 1.5, TDC_TARGET);
            }
        }
        let plot = self.plot.as_ref();
        // Each firing tube's whole path as the simulation would run it (gyro turn, run,
        // FaT/LuT pattern): solid when the solution is valid, dashed when not.
        let shots = plot.map_or(&[][..], |p| &p.shots[..]);
        for shot in shots {
            for w in shot.path.windows(2) {
                if shot.valid {
                    c.line(to(w[0]), to(w[1]), 2.0, SOLUTION);
                } else {
                    c.dashed_line(to(w[0]), to(w[1]), 1.5, 5.0, 4.0, SOLUTION_INVALID);
                }
            }
        }
        // The boat's running torpedoes: the path still ahead (what the TDC expects).
        for r in plot.map_or(&[][..], |p| &p.running[..]) {
            let mut last = to(r.position);
            for &q in &r.ahead {
                let next = to(q);
                c.dashed_line(last, next, 1.5, 4.0, 4.0, TORPEDO);
                last = next;
            }
        }
        if let Some(s) = t.solution {
            let hit = to(s.hit);
            if shots.iter().all(|s| s.path.len() < 2) {
                c.line(to(own.pos), hit, 2.0, SOLUTION);
            }
            let x = 5.0;
            c.line(hit - DVec2::splat(x), hit + DVec2::splat(x), 2.0, SOLUTION);
            c.line(
                hit + DVec2::new(-x, x),
                hit + DVec2::new(x, -x),
                2.0,
                SOLUTION,
            );
            let m = &self.messages;
            let mut text = m.line(
                crate::text_ids::MAP_SOLUTION,
                &[
                    &format!("{:+.0}", s.gyro.to_degrees()),
                    &duration_text(s.run_time),
                ],
            );
            if !s.gyro_ok {
                text.push_str("  ");
                text.push_str(m.text(crate::text_ids::GYRO_LIMIT));
            }
            if !s.range_ok {
                text.push_str("  ");
                text.push_str(m.text(crate::text_ids::OUT_OF_RANGE));
            }
            c.label(
                hit.x as i32 + 10,
                hit.y as i32 - 14,
                &text,
                SOLUTION,
                LABEL_BACK,
                1,
            );
        }
    }

    pub(super) fn draw_own(&self, c: &mut Canvas, p: &Plot, screen: MapScreen) {
        let Some(own) = self.own else {
            return;
        };
        let s = p.cam.to_screen(own.pos, p.size);
        let fwd = direction(own.heading);
        let fwd_s = DVec2::new(fwd.x, -fwd.y);
        let length_px = OWN_LENGTH / p.cam.mpp;
        if screen == MapScreen::Attack && !self.attack_aids {
            // As observed: a dark grey cigar to scale (a fixed small one when zoomed out).
            let len = length_px.max(10.0);
            let beam = (len / 6.0).max(3.0);
            let half = fwd_s * (len - beam) * 0.5;
            c.line(s - half, s + half, beam, ATTACK_OWN);
            c.disc(s - half, beam * 0.5, ATTACK_OWN);
            c.disc(s + half, beam * 0.5, ATTACK_OWN);
            return;
        }
        if length_px >= 14.0 && screen == MapScreen::Attack {
            // Hull outline: pointed bow, rounded-off stern, beam 1/9 of the length.
            let side = DVec2::new(-fwd_s.y, fwd_s.x);
            let (l, b) = (length_px * 0.5, length_px / 18.0);
            let hull = [
                s + fwd_s * l,
                s + fwd_s * (l * 0.55) + side * b,
                s - fwd_s * (l * 0.8) + side * b * 0.8,
                s - fwd_s * l,
                s - fwd_s * (l * 0.8) - side * b * 0.8,
                s + fwd_s * (l * 0.55) - side * b,
            ];
            c.fill_convex(&hull, OWN);
        } else if screen == MapScreen::Navigation {
            // As observed: a black ring with a short fading line astern, inside a blue
            // ring while zoomed out (from `Maps.cfg` `HarborZoom` up; *ours*).
            let k = self.layout_scale().max(1.0);
            fading_tail(c, s, -fwd_s, 9.0 * k, [60, 64, 66, 200]);
            if self.nav_zoom() >= self.settings.nav.harbor_zoom * 0.99 {
                c.circle(s, 7.0 * k, 1.5, OWN_MARK);
            }
            c.circle(s, 5.5 * k, 1.2, [20, 20, 24, 235]);
        } else {
            // Ringed dot (the attack map).
            let k = f64::from(p.scale);
            c.circle(s, 6.0 * k, 1.5, OWN);
            c.disc(s, 2.5 * k, OWN);
        }
        // Heading line: a fixed length ahead on the navigation map, to the edge on the
        // attack map.
        let start = s + fwd_s * (length_px * 0.5).max(6.0);
        match screen {
            // No heading line on the navigation map (observed; the course line leaves the
            // ring).
            MapScreen::Navigation => {}
            MapScreen::Attack => {
                c.dashed_line(start, start + fwd_s * p.size.length(), 1.5, 10.0, 6.0, OWN);
            }
        }
    }
}

/// The turn (radians clockwise) of a compass-card label at screen direction `d` from the
/// card's centre (y down): along the ring, never upside down: the label's top outward on
/// the upper half and at the sides (E turned a quarter left, W a quarter right), inward
/// on the lower half (N upright; observed, `navmap/w1_plotting_course.png`).
pub(super) fn card_label_angle(d: DVec2) -> f64 {
    use std::f64::consts::{FRAC_PI_2, PI};
    // Clockwise from the screen's up, in (−π, π].
    let theta = d.x.atan2(-d.y);
    if theta > FRAC_PI_2 + 1e-9 {
        theta - PI
    } else if theta < -FRAC_PI_2 - 1e-9 {
        theta + PI
    } else {
        theta
    }
}

/// One torpedo course line of the attack map: from the tube's mouth along the gyro turn and
/// the run to the end of the speed setting's range.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct CourseLine {
    /// The line's points (east, north metres), the boat's end first.
    pub points: Vec<DVec2>,
    /// The torpedo's running time to the end of the line (s), when its speed is known.
    pub run_time: Option<f64>,
}

/// What the course line needs of a tube's torpedo.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct TubeInfo {
    /// A pattern runner (the data's pattern guidance): legs shown, no clock.
    pub pattern: bool,
    /// Running speed at the speed setting (m/s; 0 = unknown).
    pub speed: f64,
}

/// The course lines of the TDC's firing tubes that have a valid solution (one for a single
/// shot, one per tube of a salvo, fanned by the spread). The length is the setting's range
/// as the plot's path runs it (a pattern runner's path includes its legs); the run time is
/// the length over the tube's torpedo speed, none for a pattern runner.
pub(super) fn course_lines(
    plot: &opensh_sim::tdc::plot::AttackPlot,
    tube: impl Fn(u8) -> TubeInfo,
) -> Vec<CourseLine> {
    plot.shots
        .iter()
        .filter(|s| s.valid && s.path.len() >= 2)
        .map(|s| {
            let info = tube(s.tube);
            let length: f64 = s.path.windows(2).map(|w| w[0].distance(w[1])).sum();
            CourseLine {
                points: s.path.clone(),
                run_time: (!info.pattern && info.speed > 0.0).then(|| length / info.speed),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use opensh_sim::tdc::plot::{AttackPlot, ShotPlot};
    use opensh_sim::tdc::{Launch, plot::torpedo_path};
    use opensh_sim::weapons::TorpedoParams;

    use super::*;

    fn shot(path: Vec<DVec2>, offset: f64) -> ShotPlot {
        ShotPlot {
            tube: 0,
            offset,
            solution: None,
            valid: true,
            path,
        }
    }

    fn plot(shots: Vec<ShotPlot>) -> AttackPlot {
        AttackPlot {
            own_position: DVec2::ZERO,
            own_heading: 0.0,
            own_speed: 0.0,
            bearing_line: (DVec2::ZERO, DVec2::ZERO),
            target: None,
            shots,
            running: Vec::new(),
        }
    }

    #[test]
    fn the_line_runs_out_along_the_gyro_angle() {
        let launch = Launch {
            origin: DVec2::ZERO,
            heading: 0.0,
            turn_radius: 10.0,
            speed: 20.0,
            range: 4000.0,
            max_gyro: 135f64.to_radians(),
        };
        let path = torpedo_path(
            &TorpedoParams::default(),
            &launch,
            90f64.to_radians(),
            &Default::default(),
            None,
        );
        let lines = course_lines(&plot(vec![shot(path, 0.0)]), plain(20.0));
        assert_eq!(lines.len(), 1);
        let end = *lines[0].points.last().unwrap();
        // East of a boat heading north, after a short gyro turn.
        assert!(end.x > 3000.0 && end.y.abs() < 200.0, "{end}");
        let t = lines[0].run_time.unwrap();
        assert!((t - 200.0).abs() < 20.0, "{t}");
    }

    #[test]
    fn a_salvo_fans_out_one_line_per_tube() {
        let fan = |a: f64| vec![DVec2::ZERO, DVec2::new(a.sin(), a.cos()) * 3000.0];
        let spread = 3f64.to_radians();
        let lines = course_lines(
            &plot(vec![
                shot(fan(-spread), -spread),
                shot(fan(0.0), 0.0),
                shot(fan(spread), spread),
            ]),
            plain(15.0),
        );
        assert_eq!(lines.len(), 3);
        assert!(lines[0].points[1].x < lines[1].points[1].x);
        assert!(lines[1].points[1].x < lines[2].points[1].x);
        assert!((lines[1].run_time.unwrap() - 200.0).abs() < 1e-9);
    }

    #[test]
    fn no_speed_no_time_and_degenerate_paths_are_skipped() {
        let p = plot(vec![
            shot(vec![DVec2::ZERO], 0.0),
            shot(vec![DVec2::ZERO, DVec2::Y * 100.0], 0.0),
        ]);
        let lines = course_lines(&p, plain(0.0));
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].run_time, None);
    }

    #[test]
    fn a_pattern_runner_has_no_clock_and_an_invalid_shot_no_line() {
        let path = vec![DVec2::ZERO, DVec2::Y * 3000.0];
        let mut bad = shot(path.clone(), 0.0);
        bad.valid = false;
        let p = plot(vec![shot(path, 0.0), bad]);
        let pattern = |_| TubeInfo {
            pattern: true,
            speed: 15.0,
        };
        let lines = course_lines(&p, pattern);
        assert_eq!(lines.len(), 1, "only the valid solution's line");
        assert_eq!(lines[0].run_time, None);
        let lines = course_lines(&p, plain(15.0));
        assert!((lines[0].run_time.unwrap() - 200.0).abs() < 1e-9);
    }

    fn plain(speed: f64) -> impl Fn(u8) -> TubeInfo {
        move |_| TubeInfo {
            pattern: false,
            speed,
        }
    }
}
