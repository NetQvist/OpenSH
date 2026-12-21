//! Drawing the open map: the layers in order, the title, the scale bar, the tool helper,
//! OpenSH's tool strip and info panel, the compass rose (the tool cursor is the window's).

use crate::text_ids as tx;
use std::time::Duration;

use glam::DVec2;
use opensh_formats::lines::display_part;
use opensh_render::RgbaImage;
use opensh_sim::Snapshot;

use super::chart::{Border, BorderKey};
use super::draw::Canvas;
use super::font::{chart_text, chart_text_height, chart_text_width};
use super::input::Button;
use super::palette::{
    LABEL_BACK, PANEL, PANEL_SELECTED, PANEL_TEXT, PAPER_MEAN, SCALE_INK, TEXT, TITLE_SECONDS,
};
use super::style::ToolCursor;
use super::text::{angle_minutes, aob_text, measurement_text, scale_labels};
use super::tools::{Tool, direction, range_bearing};
use super::view::{MapCamera, distance_text, duration_text, scale_bar};
use super::{MapScreen, MapState, STRIP_PAD, STRIP_SCALE, menu_id};
use opensh_core::angle::compass_degrees;
use opensh_core::units::MS_TO_KNOTS;
use opensh_sim::mission_info::MissionInfo;

/// Distance between the chart frame's two lines, layout pixels (observed: 3).
const FRAME_GAP: f64 = 3.0;
/// The chart frame's ink (observed: black).
const FRAME_INK: [u8; 4] = [0, 0, 0, 255];

impl MapState {
    /// The shown part of string `id` (before a `;` comment; the entry "KM;kilometers").
    pub(super) fn shown_text(&self, id: u32) -> &str {
        display_part(self.messages.text(id))
    }

    /// [`Self::render`] handing over the image (stills and tests; the next render then
    /// allocates its buffer afresh).
    pub fn draw(
        &mut self,
        snap: &Snapshot,
        info: &MissionInfo,
        width: u32,
        height: u32,
        budget: Option<Duration>,
    ) -> Option<(RgbaImage, bool)> {
        let complete = self.render(snap, info, width, height, budget)?.1;
        self.out.take().map(|c| (c.into_image(), complete))
    }

    /// Renders the open map for `snap` at `width` × `height` into the map's own buffer
    /// (reused from draw to draw: no full-screen allocation or copy for the caller). Loads
    /// chart cells for at most `budget` (`None`: everything). Returns the image and whether
    /// the chart is complete (if not, draw again soon). `None` if no map is open.
    pub fn render(
        &mut self,
        snap: &Snapshot,
        info: &MissionInfo,
        width: u32,
        height: u32,
        budget: Option<Duration>,
    ) -> Option<(&RgbaImage, bool)> {
        let screen = self.screen?;
        self.size = DVec2::new(f64::from(width), f64::from(height));
        if screen == MapScreen::Navigation {
            // Follow a resize (the level's metres per layout pixel stay).
            let mpp = self.nav_zoom() / self.layout_scale();
            if (self.nav.mpp - mpp).abs() > 1e-9 * mpp {
                self.nav.mpp = mpp;
            }
            // Opened before the screen's size or the boat was known: centre now.
            if self.centre_pending && self.own.is_some() {
                self.centre_on_chart();
            }
        }
        self.edge_scroll();
        let cam = self.camera(screen);
        let mut c = self
            .out
            .take()
            .unwrap_or_else(|| Canvas::new(0, 0, [0, 0, 0, 0]));
        let complete = match screen {
            MapScreen::Navigation => self.nav_background(&mut c, width, height, budget),
            MapScreen::Attack => self.attack_background(&mut c, width, height, budget),
        };
        let p = Plot {
            cam,
            size: self.size,
            scale: ui_scale(self.size),
        };
        if screen == MapScreen::Attack && self.attack_aids {
            self.draw_rings(&mut c, &p);
        }
        self.draw_tracks(&mut c, &p, screen, snap);
        self.draw_sites(&mut c, &p);
        if screen == MapScreen::Navigation {
            self.draw_course(&mut c, &p);
            self.draw_sound_bearings(&mut c, &p, snap);
            self.draw_radar(&mut c, &p, snap);
            self.draw_nav_contacts(&mut c, &p, snap);
            self.draw_selected_rings(&mut c, &p);
            self.draw_selected_info(&mut c, &p);
        } else {
            self.draw_contacts(&mut c, &p, snap, screen);
            if self.attack_aids {
                self.draw_tdc(&mut c, &p, snap);
            }
        }
        self.draw_reveal(&mut c, &p, snap);
        self.draw_own(&mut c, &p, screen);
        self.draw_drawings(&mut c, &p, info);
        self.draw_pending(&mut c, &p);
        if screen == MapScreen::Navigation {
            self.draw_border(&mut c);
            // The page's night filter lies over the chart and under the page's items.
            self.draw_night_filter(&mut c);
            self.draw_scale(&mut c);
            // The original page's title box says it already (observed: one title).
            if !self.original_tools {
                self.draw_title(&mut c);
            }
            self.draw_tool_help(&mut c);
        }
        self.draw_frame(&mut c, &p, screen, snap);
        Some((self.out.insert(c).image(), complete))
    }

    /// Multiplies the canvas by the page's night filter, if it is on
    /// ([`opensh_ui::hud::NightFilter`]): the picture stretched over its rectangle
    /// (`Display=2`, linear), times the item's colour; the colour's alpha sets how much of
    /// it applies.
    pub(super) fn draw_night_filter(&mut self, c: &mut Canvas) {
        let Some(f) = self.night_filter.clone() else {
            self.night_factors = None;
            return;
        };
        let size = (c.width(), c.height());
        let key = (f, size);
        if self.night_factors.as_ref().is_none_or(|(k, _)| *k != key) {
            let factors = night_factors(&key.0, size);
            self.night_factors = Some((key, factors));
        }
        if let Some((_, factors)) = &self.night_factors {
            c.multiply(factors);
        }
    }

    /// The page's border round the chart: the plain paper outside the drawn chart (sea,
    /// land, grid and everything on it stop there) and the chart's double black frame,
    /// one line on its edge and one [`FRAME_GAP`] layout pixels inside (observed: lines
    /// at x 12 and 15, 1008 and 1011, y 28 and 31, 624 and 627 at 1024 × 768).
    pub(super) fn draw_border(&mut self, c: &mut Canvas) {
        let [x, y, w, h] = self.chart_inner_now();
        let (cw, ch) = (c.width() as usize, c.height() as usize);
        let (x0, y0) = (x.round().max(0.0) as usize, y.round().max(0.0) as usize);
        let (x1, y1) = (
            ((x + w).round().max(0.0) as usize).min(cw),
            ((y + h).round().max(0.0) as usize).min(ch),
        );
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        if (x0, y0, x1, y1) != (0, 0, cw, ch) {
            let key = BorderKey {
                inner: (x0, y0, x1, y1),
                size: (c.width(), c.height()),
                page: self.chart_rect_now(),
                paper: self
                    .paper
                    .as_ref()
                    .filter(|p| p.size == (c.width(), c.height()))
                    .map(|p| (p.rect, p.size)),
            };
            if self.border.as_ref().is_none_or(|b| b.key != key) {
                self.border = Some(Border {
                    key,
                    pixels: self.border_pixels(&key),
                });
            }
            // The border's pixels over the canvas: whole rows above and below the chart,
            // the spans left and right of it beside.
            let border = &self.border.as_ref().expect("just made").pixels;
            let img = c.image_mut();
            let row_len = cw * 4;
            for row in 0..ch {
                let r = row * row_len;
                if (y0..y1).contains(&row) {
                    img.pixels[r..r + x0 * 4].copy_from_slice(&border[r..r + x0 * 4]);
                    img.pixels[r + x1 * 4..r + row_len]
                        .copy_from_slice(&border[r + x1 * 4..r + row_len]);
                } else {
                    img.pixels[r..r + row_len].copy_from_slice(&border[r..r + row_len]);
                }
            }
        }
        let gap = (FRAME_GAP * self.layout_scale()).round().max(2.0) as i32;
        let (x, y) = (x0 as i32, y0 as i32);
        let (w, h) = ((x1 - x0) as i32, (y1 - y0) as i32);
        c.rect_outline(x, y, w, h, FRAME_INK);
        c.rect_outline(x + gap, y + gap, w - 2 * gap, h - 2 * gap, FRAME_INK);
    }

    /// The border's pixels for `key` on a full-screen image (inside the chart unused): the
    /// paper on the page, its plain colour beyond (under the bottom bar).
    fn border_pixels(&self, key: &BorderKey) -> Vec<u8> {
        let (x0, y0, x1, y1) = key.inner;
        let (cw, ch) = (key.size.0 as usize, key.size.1 as usize);
        let paper = self
            .paper
            .as_ref()
            .filter(|p| key.paper.is_some() && p.size == key.size)
            .map(|p| p.rgb.as_slice());
        // Beyond the page (under the bottom bar) the paper's plain colour (observed: an
        // even tone under the bar's panel), not its stretched edge.
        let page = key.page;
        let on_page = |col: usize, row: usize| {
            let (x, y) = (col as f64 + 0.5, row as f64 + 0.5);
            x >= page[0] && x < page[0] + page[2] && y >= page[1] && y < page[1] + page[3]
        };
        let plain = [PAPER_MEAN[0], PAPER_MEAN[1], PAPER_MEAN[2]];
        let mut out = vec![0u8; cw * ch * 4];
        for row in 0..ch {
            let inside_row = (y0..y1).contains(&row);
            for col in 0..cw {
                if inside_row && (x0..x1).contains(&col) {
                    continue;
                }
                let i = row * cw + col;
                let rgb = match paper {
                    Some(p) if on_page(col, row) => [p[i * 3], p[i * 3 + 1], p[i * 3 + 2]],
                    _ => plain,
                };
                out[i * 4..i * 4 + 3].copy_from_slice(&rgb);
                out[i * 4 + 3] = 255;
            }
        }
        out
    }

    /// "NAVIGATION MAP" at the chart's top left for a moment after opening (observed).
    pub(super) fn draw_title(&self, c: &mut Canvas) {
        if self
            .opened_at
            .is_none_or(|t| t.elapsed().as_secs_f64() > TITLE_SECONDS)
        {
            return;
        }
        let r = self.chart_rect_now();
        let ls = self.layout_scale();
        let text = self.shown_text(menu_id::TITLE);
        let font = self.art.font.as_ref();
        let at = DVec2::new(r[0] + 24.0 * ls, r[1] + 18.0 * ls);
        chart_text(c, font, at, text, SCALE_INK, self.text_scale() * 1.5);
    }

    /// The window's cursor for the tool in hand while a map is open: the tool's picture of
    /// `Menu/MouseCurs/Mouse.cfg` (*data*: `Pencil`, `Line`, `Compass`, `Course`,
    /// `Protractor`, `Square` for the timed speed, `Eraser`), extended while a drawing with
    /// it is in progress (its first point placed: the `...Ext` picture, *our reading*). No
    /// tool in hand: `None` (the window's ordinary cursor). The window draws it
    /// (`documentation/game/controls.md`, "Mouse cursors"); the chart never does.
    pub fn tool_cursor(&self) -> Option<ToolCursor> {
        self.screen?;
        let name = match self.tools.tool {
            Tool::Pan => return None,
            Tool::Mark => "Pencil",
            Tool::Ruler => "Line",
            Tool::Compass => "Compass",
            Tool::Course => "Course",
            Tool::Protractor => "Protractor",
            Tool::Speed => "Square",
            Tool::Delete => "Eraser",
        };
        Some(ToolCursor {
            name,
            extended: !self.tools.pending.is_empty(),
        })
    }

    /// Text scale of the navigation map: the layout's font size on screen.
    pub(super) fn text_scale(&self) -> f64 {
        self.layout_scale().clamp(0.75, 4.0)
    }

    /// The scale bar at the chart's lower left: 250 layout pixels (one large square of the
    /// fine net) in five parts, labelled in whole units: metres up to 10 km, else km
    /// (observed: `0 25 50 75 100 125 KM` at 500 m per layout pixel, `0 3 5 8 10 13 KM` at
    /// 50, `0 1000 2000 3000 4000 5000 M` at 20).
    pub(super) fn draw_scale(&self, c: &mut Canvas) {
        let r = self.chart_rect_now();
        let ls = self.layout_scale();
        let ts = self.text_scale();
        let font = self.art.font.as_ref();
        let part = self.nav_zoom() * 250.0 / 5.0;
        let part_px = 50.0 * ls;
        let x0 = r[0] + 27.0 * ls;
        // Observed at 1024 × 768: the bar from x 27, y 605 (51 layout pixels above the
        // chart's bottom).
        // The chart's height by `Maps.cfg` `Resolution` when the page's area is taller
        // (GWX: 1920 × 950 over a full-height page).
        let (res_w, res_h) = self.settings.nav.resolution;
        let bottom = r[1] + r[3].min(r[2] * res_h / res_w);
        let y0 = bottom - 51.0 * ls;
        let thick = (2.0 * ls).max(2.0);
        c.fill_rect(
            x0 as i32,
            y0 as i32,
            (5.0 * part_px) as i32,
            thick as i32,
            SCALE_INK,
        );
        let (labels, unit) = scale_labels(part);
        let unit = if unit == "KM" {
            self.shown_text(menu_id::KM).to_string()
        } else {
            unit.to_string()
        };
        for (k, text) in labels.iter().enumerate() {
            let x = x0 + part_px * k as f64;
            let w = if k == 0 {
                0.0
            } else {
                chart_text_width(font, text, ts) * 0.5
            };
            let text = if k == 5 {
                format!("{text} {unit}")
            } else {
                text.clone()
            };
            chart_text(
                c,
                font,
                DVec2::new(x - w, y0 + thick + 2.0 * ls),
                &text,
                SCALE_INK,
                ts,
            );
        }
        if self.art.paper.is_none() {
            // The paper art carries the compass rose; without it, ours.
            let p = Plot {
                cam: self.nav,
                size: self.size,
                scale: ui_scale(self.size),
            };
            self.draw_rose(c, &p);
        }
    }

    /// The tool helper: what the selected tool does next, beside the cursor.
    pub(super) fn draw_tool_help(&self, c: &mut Canvas) {
        let (true, Some(cursor)) = (self.tool_help, self.cursor) else {
            return;
        };
        let text = self
            .messages
            .text(self.tools.tool.hint_id(self.tools.pending.len()));
        let ts = self.text_scale();
        let font = self.art.font.as_ref();
        let w = chart_text_width(font, text, ts);
        let h = chart_text_height(font, ts);
        let at = cursor + DVec2::new(18.0, 18.0);
        c.fill_rect(
            at.x as i32 - 3,
            at.y as i32 - 2,
            (w + 6.0) as i32,
            (h + 4.0) as i32,
            LABEL_BACK,
        );
        chart_text(c, font, at, text, TEXT, ts);
    }

    /// Title, tool strip, info panel, scale bar and compass rose.
    pub(super) fn draw_frame(&self, c: &mut Canvas, p: &Plot, screen: MapScreen, snap: &Snapshot) {
        let s = p.scale;
        let th = Canvas::text_height(s);
        // The original page brings its own tool buttons (and, on the attack map, its
        // scale); the navigation map's scale bar is drawn by `draw_scale`.
        if self.original_tools {
            return;
        }
        // Tool strip.
        let strip = self.strip(screen, p.size.x, STRIP_SCALE);
        let strip_bottom = strip.first().map_or(0, |(_, r)| r[1] + r[3]);
        for (b, [x, y, w, h]) in strip {
            let selected = matches!(b, Button::Tool(t) if t == self.tools.tool);
            c.fill_rect(x, y, w, h, PANEL);
            if selected {
                c.rect_outline(x, y, w, h, PANEL_SELECTED);
            }
            let color = if selected { PANEL_SELECTED } else { PANEL_TEXT };
            c.text(
                x + STRIP_PAD,
                y + STRIP_PAD,
                b.label(&self.messages),
                color,
                STRIP_SCALE,
            );
        }
        // Info panel under the strip, right-aligned.
        let lines = self.info_lines(p, screen, snap);
        let width = lines
            .iter()
            .map(|l| Canvas::text_width(l, 1))
            .max()
            .unwrap_or(0)
            + 12;
        let x = p.size.x as i32 - width - 4;
        let y = strip_bottom + 6;
        let lh = Canvas::text_height(1) + 4;
        c.fill_rect(x, y, width, lines.len() as i32 * lh + 8, PANEL);
        for (i, l) in lines.iter().enumerate() {
            let color = if i == 0 { PANEL_SELECTED } else { PANEL_TEXT };
            c.text(x + 6, y + 4 + i as i32 * lh, l, color, 1);
        }
        if screen == MapScreen::Navigation {
            // The navigation map's scale bar and rose: `draw_scale`.
            return;
        }
        // Scale bar, bottom centre (the HUD's log takes the bottom left).
        let (_, px, label) = scale_bar(p.cam.mpp, 0.2 * p.size.x);
        let bx = (p.size.x * 0.42) as i32;
        let by = p.size.y as i32 - 3 * th - 10;
        let bar = px.round() as i32;
        c.fill_rect(
            bx - 6,
            by - th - 8,
            bar + 12 + Canvas::text_width(&label, s),
            2 * th + 14,
            LABEL_BACK,
        );
        c.fill_rect(bx, by, bar, 3, TEXT);
        for k in 0..=4 {
            c.fill_rect(bx + bar * k / 4, by - 4, 1, 7, TEXT);
        }
        c.text(bx, by - th - 8, "0", TEXT, s);
        c.text(bx + bar + 6, by - th / 2, &label, TEXT, s);
        self.draw_rose(c, p);
    }

    /// The info panel's lines: the screen and tool, the tool's hint, the cursor's place,
    /// the course, the attack data and the last measurement.
    fn info_lines(&self, p: &Plot, screen: MapScreen, snap: &Snapshot) -> Vec<String> {
        let m = &self.messages;
        let mut lines = vec![format!(
            "{}  ({})",
            m.text(screen.title_id()),
            m.text(self.tools.tool.text_id())
        )];
        lines.push(
            m.text(self.tools.tool.hint_id(self.tools.pending.len()))
                .to_string(),
        );
        if let Some(cursor) = self.cursor {
            let q = p.cam.to_plane(cursor, p.size);
            let g = self.frame.geo(q);
            let mut line = format!(
                "{} {}",
                angle_minutes(g.lat, ['N', 'S']),
                angle_minutes(opensh_core::coords::wrap_lon(g.lon), ['E', 'W'])
            );
            if let Some(own) = self.own {
                let (r, b) = range_bearing(own.pos, q);
                line.push_str(&m.line(
                    tx::CURSOR_RANGE,
                    &[&format!("{:03.0}", compass_degrees(b)), &distance_text(r)],
                ));
            }
            lines.push(line);
        }
        if screen == MapScreen::Navigation && !self.course.remaining().is_empty() {
            let own = self.own.map_or(DVec2::ZERO, |o| o.pos);
            let dist = self.course.distance_to_end(own);
            let speed = self.own.map_or(0.0, |o| o.speed);
            lines.push(format!(
                "{}{}{}",
                m.line(
                    tx::COURSE_LINE,
                    &[
                        &self.course.remaining().len().to_string(),
                        &distance_text(dist),
                    ],
                ),
                if speed > 0.3 {
                    format!(", {}", duration_text(dist / speed))
                } else {
                    String::new()
                },
                m.text(if self.course.following {
                    tx::FOLLOWING
                } else {
                    tx::NOT_FOLLOWING
                })
            ));
        }
        if screen == MapScreen::Attack
            && let Some(t) = snap.player.as_ref().and_then(|pl| pl.tdc.as_ref())
        {
            lines.push(m.line(
                tx::MAP_TDC,
                &[
                    &format!("{:03.0}", compass_degrees(t.tdc.bearing)),
                    &distance_text(t.tdc.range),
                    &aob_text(t.aob),
                    &format!("{:.1}", t.tdc.target_speed * MS_TO_KNOTS),
                ],
            ));
        }
        if let Some(m) = self.last_measurement {
            lines.push(
                self.messages
                    .line(tx::MEASURED, &[&measurement_text(m, &self.messages)]),
            );
        }
        lines
    }

    /// The compass rose, bottom right.
    pub(super) fn draw_rose(&self, c: &mut Canvas, p: &Plot) {
        let s = p.scale;
        let th = Canvas::text_height(s);
        let r = 22.0 * f64::from(s);
        let centre = DVec2::new(
            p.size.x - r - 16.0,
            p.size.y - r - 3.0 * f64::from(th) - 10.0,
        );
        c.circle(centre, r, 1.0, [60, 70, 90, 160]);
        for k in 0..4 {
            let d = direction(f64::from(k) * std::f64::consts::FRAC_PI_2);
            let d = DVec2::new(d.x, -d.y);
            c.line(centre - d * r * 0.3, centre + d * r, 1.0, [60, 70, 90, 200]);
        }
        c.fill_convex(
            &[
                centre + DVec2::new(0.0, -r),
                centre + DVec2::new(4.0, -r * 0.3),
                centre + DVec2::new(-4.0, -r * 0.3),
            ],
            [60, 70, 90, 230],
        );
        c.text(
            centre.x as i32 - 4 * s as i32,
            (centre.y - r) as i32 - th - 3,
            "N",
            TEXT,
            s,
        );
    }
}

/// Screen mapping of one draw call.
#[derive(Debug, Clone, Copy)]
pub(super) struct Plot {
    pub(super) cam: MapCamera,
    pub(super) size: DVec2,
    pub(super) scale: u32,
}

/// Text scale for a screen size (as the HUD: 2 from 1100 × 700).
pub(super) fn ui_scale(size: DVec2) -> u32 {
    if size.y >= 700.0 && size.x >= 1100.0 {
        2
    } else {
        1
    }
}

/// R G B factors per pixel of a `size` canvas for the night filter `f`: its picture
/// sampled bilinearly over its rectangle (255 outside it), times the item's colour, mixed
/// toward 255 by the colour's alpha.
fn night_factors(f: &opensh_ui::hud::NightFilter, (w, h): (u32, u32)) -> Vec<u8> {
    let mut out = vec![255u8; w as usize * h as usize * 3];
    let img = &*f.image;
    let r = f.rect;
    if img.width == 0 || img.height == 0 || r.w <= 0.0 || r.h <= 0.0 {
        return out;
    }
    let (iw, ih) = (img.width as usize, img.height as usize);
    let texel = |x: usize, y: usize, ch: usize| f32::from(img.rgba[(y * iw + x) * 4 + ch]);
    let x0 = r.x.max(0.0).floor() as u32;
    let y0 = r.y.max(0.0).floor() as u32;
    let x1 = ((r.x + r.w).ceil().max(0.0) as u32).min(w);
    let y1 = ((r.y + r.h).ceil().max(0.0) as u32).min(h);
    let a = f32::from(f.tint[3]) / 255.0;
    for py in y0..y1 {
        // Texel centres: pixel centre mapped into the picture, less half a texel.
        let v = ((py as f32 + 0.5 - r.y) / r.h * ih as f32 - 0.5).clamp(0.0, (ih - 1) as f32);
        let (ty, fy) = (v.floor() as usize, v.fract());
        let ty1 = (ty + 1).min(ih - 1);
        for px in x0..x1 {
            let u = ((px as f32 + 0.5 - r.x) / r.w * iw as f32 - 0.5).clamp(0.0, (iw - 1) as f32);
            let (tx, fx) = (u.floor() as usize, u.fract());
            let tx1 = (tx + 1).min(iw - 1);
            let o = (py as usize * w as usize + px as usize) * 3;
            for ch in 0..3 {
                let top = texel(tx, ty, ch) * (1.0 - fx) + texel(tx1, ty, ch) * fx;
                let bottom = texel(tx, ty1, ch) * (1.0 - fx) + texel(tx1, ty1, ch) * fx;
                let s = (top * (1.0 - fy) + bottom * fy) * f32::from(f.tint[ch]) / 255.0;
                out[o + ch] = (255.0 + (s - 255.0) * a).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_core::astro::UtcDateTime;
    use opensh_player::messages::Messages;

    fn map() -> MapState {
        let info = MissionInfo {
            start: UtcDateTime::new(1941, 6, 1, 12, 0, 0.0).unwrap(),
            origin_lat_lon: (50.0, -20.0),
            clock_offset_h: 0,
        };
        MapState::new(&info, None, Messages::showing_ids())
    }

    /// The tool in hand names the window's cursor; its `Ext` picture while a drawing with
    /// it is in progress; none with the map closed or no tool in hand.
    #[test]
    fn the_tool_in_hand_names_the_windows_cursor() {
        let mut m = map();
        m.tools.select(Tool::Ruler);
        assert_eq!(m.tool_cursor(), None, "map closed");
        m.open(MapScreen::Navigation);
        let cursor = |name, extended| Some(ToolCursor { name, extended });
        assert_eq!(m.tool_cursor(), cursor("Line", false));
        m.click(MapScreen::Navigation, DVec2::ZERO);
        assert_eq!(m.tool_cursor(), cursor("Line", true), "first point placed");
        m.click(MapScreen::Navigation, DVec2::new(0.0, 1500.0));
        assert_eq!(m.tool_cursor(), cursor("Line", false), "line done");
        for (tool, name) in [
            (Tool::Mark, "Pencil"),
            (Tool::Compass, "Compass"),
            (Tool::Course, "Course"),
            (Tool::Protractor, "Protractor"),
            (Tool::Speed, "Square"),
            (Tool::Delete, "Eraser"),
        ] {
            m.tools.select(tool);
            assert_eq!(m.tool_cursor(), cursor(name, false), "{tool:?}");
        }
        m.tools.select(Tool::Protractor);
        m.click(MapScreen::Navigation, DVec2::ZERO);
        assert_eq!(m.tool_cursor(), cursor("Protractor", true));
        m.tools.select(Tool::Pan);
        assert_eq!(m.tool_cursor(), None, "no tool in hand");
        // The tool's picture is the window's cursor: a bare move with a tool in hand and
        // nothing drawn at the pointer redraws nothing.
        m.original_tools = true;
        m.tools.select(Tool::Ruler);
        m.mouse_move(DVec2::new(10.0, 10.0));
        assert!(!m.mouse_move(DVec2::new(20.0, 10.0)));
    }
}
