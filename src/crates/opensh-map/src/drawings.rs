//! The plotting tools' drawings: finished ones and the one in progress (ruler, dividers,
//! protractor, marks, timed speed).

use glam::DVec2;

use super::draw::{Canvas, Rgba};
use super::font::{ChartFont, chart_text, chart_text_height, chart_text_width};
use super::palette::{DRAW_TEXT, LABEL_BACK};
use super::render::Plot;
use super::tools::{Drawing, Tool, speed_course};
use super::view::duration_text;
use super::{MapState, menu_id};
use opensh_core::angle::compass_degrees;
use opensh_core::units::MS_TO_KNOTS;
use opensh_sim::mission_info::MissionInfo;

impl MapState {
    /// The tools' ink: the newest drawing red, as it was made; earlier ones black lines
    /// with grey writing (observed; the red and the black are the data set's tool and
    /// drawn colours, [`super::MapColours`]).
    pub(super) fn ink(&self, newest: bool) -> Ink<'_> {
        let ink = self.tool_style.colours;
        Ink {
            font: self.art.pencil.as_ref().or(self.art.font.as_ref()),
            scale: self.text_scale(),
            line: if newest { ink.tool } else { ink.drawn },
            text: if newest { ink.tool } else { DRAW_TEXT },
            style: self.tool_style,
        }
    }

    pub(super) fn draw_drawings(&self, c: &mut Canvas, p: &Plot, _info: &MissionInfo) {
        let to = |q: DVec2| p.cam.to_screen(q, p.size);
        let mut marks = 0u32;
        let last = self.drawings.len().saturating_sub(1);
        for (i, d) in self.drawings.iter().enumerate() {
            let ink = self.ink(i == last && self.tools.pending.is_empty());
            match *d {
                Drawing::Mark(f) => {
                    // A small black X with `Mark <n>` (string 2254) beside it, no time (observed).
                    marks += 1;
                    let s = to(f.pos);
                    let k = 3.5 * ink.scale.max(1.0);
                    let drawn = self.tool_style.colours.drawn;
                    c.line(s - DVec2::splat(k), s + DVec2::splat(k), 1.5, drawn);
                    c.line(s + DVec2::new(-k, k), s + DVec2::new(k, -k), 1.5, drawn);
                    let n = marks.to_string();
                    let text = self.messages.line(menu_id::MARK, &[n.as_str()]);
                    let at = s + DVec2::new(k + 3.0, -ink.height() * 0.5);
                    // The newest label is red, the older ones grey (observed).
                    chart_text(c, ink.font, at, &text, ink.text, ink.scale);
                }
                Drawing::Ruler(a, b) => ruler(c, ink, to(a), to(b), a, b, self.ruler_step()),
                Drawing::Circle(centre, edge) => {
                    let r = (edge - centre).length();
                    dividers(c, ink, to(centre), to(edge), r, p.cam.mpp);
                }
                Drawing::Protractor(t, a, o) => {
                    protractor(c, ink, ink.line, to(t), to(a), to(o));
                }
                Drawing::Bearing {
                    from,
                    to: end,
                    label,
                } => {
                    // A dashed line from where the boat was, the type's word at its end
                    // (*ours*: the original's plot is not observed).
                    let (sa, sb) = (to(from), to(end));
                    c.dashed_line(sa, sb, 1.5, 6.0, 4.0, ink.line);
                    let word = self.messages.text(label).trim().to_string();
                    if !word.is_empty() {
                        ink.write(c, sb + DVec2::new(4.0, -ink.height() * 0.5), &word);
                    }
                }
                Drawing::Speed(a, b) => {
                    let (sa, sb) = (to(a.pos), to(b.pos));
                    c.line(sa, sb, 1.0, ink.line);
                    c.disc(sa, 2.0, ink.line);
                    c.disc(sb, 2.0, ink.line);
                    if let Some((speed, course)) = speed_course(a, b) {
                        let text = format!(
                            "{:.1} kn {:03.0} ({})",
                            speed * MS_TO_KNOTS,
                            compass_degrees(course),
                            duration_text(b.time - a.time)
                        );
                        ink.write(c, sb + DVec2::new(8.0, 4.0), &text);
                    }
                }
            }
        }
    }

    /// The drawing in progress, rubber-banded to the cursor, in red.
    pub(super) fn draw_pending(&self, c: &mut Canvas, p: &Plot) {
        let (Some(first), Some(cursor)) = (self.tools.pending.first(), self.cursor) else {
            return;
        };
        let to = |q: DVec2| p.cam.to_screen(q, p.size);
        let cur = p.cam.to_plane(cursor, p.size);
        let colours = self.tool_style.colours;
        let ink = self.ink(true);
        match self.tools.tool {
            Tool::Ruler => ruler(
                c,
                ink,
                to(first.pos),
                cursor,
                first.pos,
                cur,
                self.ruler_step(),
            ),
            Tool::Compass => {
                let r = (cur - first.pos).length();
                dividers(c, ink, to(first.pos), cursor, r, p.cam.mpp);
            }
            // The first arm, once placed, black; the arm being swung red (observed).
            Tool::Protractor => match self.tools.pending.get(1) {
                Some(ahead) => {
                    protractor(c, ink, colours.drawn, to(first.pos), to(ahead.pos), cursor)
                }
                None => {
                    c.line(to(first.pos), cursor, 1.0, colours.tool);
                    arrowhead(c, to(first.pos), cursor, 9.0, colours.tool);
                }
            },
            Tool::Speed => {
                c.line(to(first.pos), cursor, 1.5, colours.tool);
                let elapsed = self.time - first.time;
                let mut text = format!("timer {}", duration_text(elapsed));
                if elapsed > 0.0 {
                    let speed = (cur - first.pos).length() / elapsed;
                    text.push_str(&format!("  {:.1} kn", speed * MS_TO_KNOTS));
                }
                c.label(
                    cursor.x as i32 + 10,
                    cursor.y as i32,
                    &text,
                    colours.drawn,
                    LABEL_BACK,
                    1,
                );
            }
            _ => {}
        }
    }
}

/// An open arrowhead at `tip`, pointing away from `from` (as observed on the dividers'
/// radius and the protractor's arms).
pub(super) fn arrowhead(c: &mut Canvas, from: DVec2, tip: DVec2, len: f64, color: Rgba) {
    let d = (tip - from).normalize_or_zero();
    if d == DVec2::ZERO {
        return;
    }
    let side = DVec2::new(-d.y, d.x) * len * 0.45;
    let back = tip - d * len;
    c.line(tip, back + side, 1.0, color);
    c.line(tip, back - side, 1.0, color);
}

/// How the tools write: the face, its scale, the line and text colours.
#[derive(Clone, Copy)]
pub(super) struct Ink<'a> {
    pub(super) font: Option<&'a ChartFont>,
    pub(super) scale: f64,
    pub(super) line: Rgba,
    pub(super) text: Rgba,
    pub(super) style: super::ToolStyle,
}

impl Ink<'_> {
    pub(super) fn write(&self, c: &mut Canvas, at: DVec2, text: &str) {
        chart_text(c, self.font, at, text, self.text, self.scale);
    }

    pub(super) fn width(&self, text: &str) -> f64 {
        chart_text_width(self.font, text, self.scale)
    }

    pub(super) fn height(&self) -> f64 {
        chart_text_height(self.font, self.scale)
    }
}

/// Kilometres with `decimals` decimals, as the tools write them (one: `0.0`, `43.5`, `50.0`).
pub(super) fn km_text(metres: f64, decimals: usize) -> String {
    format!("{:.*}", decimals, metres / 1000.0)
}

/// The ruler, as observed: a thin line, `0.0` at the start, the length in km at the end, and
/// a small labelled dot every `step` metres along it, `step` being the scale bar's full length
/// (observed at four zooms: 125, 25, 5 and 500 km, always about 250 px apart; a line shorter
/// than one step has none, and no dot was seen falling right at the end).
pub(super) fn ruler(c: &mut Canvas, ink: Ink, sa: DVec2, sb: DVec2, a: DVec2, b: DVec2, step: f64) {
    c.line(sa, sb, 1.0, ink.line);
    // A small cross at each end, the labels right-aligned over the points (observed: `0.0`
    // left of the start, the length left of the end).
    let h = ink.height();
    for s in [sa, sb] {
        c.line(s - DVec2::X * 3.0, s + DVec2::X * 3.0, 1.0, ink.line);
        c.line(s - DVec2::Y * 3.0, s + DVec2::Y * 3.0, 1.0, ink.line);
    }
    let label = |c: &mut Canvas, s: DVec2, text: &str| {
        ink.write(c, s - DVec2::new(ink.width(text) + 2.0, h + 1.0), text);
    };
    let [start, marks, end, _, _] = ink.style.decimals;
    label(c, sa, &km_text(0.0, start));
    let length = (b - a).length();
    label(c, sb, &km_text(length, end));
    if !ink.style.ruler_marks {
        return;
    }
    for d in ruler_dots(length, step) {
        let s = sa.lerp(sb, d / length);
        c.disc(s, 2.0, ink.line);
        label(c, s, &km_text(d, marks));
    }
}

/// The distances along a ruler line of `length` metres at which the labelled dots sit: every
/// `step` metres, none at the start or right at the end.
pub(super) fn ruler_dots(length: f64, step: f64) -> Vec<f64> {
    if !(step > 0.0 && length.is_finite()) {
        return Vec::new();
    }
    (1..)
        .map(|k| f64::from(k) * step)
        .take_while(|d| *d < length - 1e-6)
        .take(64)
        .collect()
}

/// The dividers, as observed: the circle, a radius line with an arrowhead at the rim, a
/// cross at the centre and the radius in km beside it.
pub(super) fn dividers(c: &mut Canvas, ink: Ink, sc: DVec2, se: DVec2, radius: f64, mpp: f64) {
    c.circle(sc, radius / mpp, 1.0, ink.line);
    c.line(sc, se, 1.0, ink.line);
    arrowhead(c, sc, se, 8.0, ink.line);
    c.line(sc - DVec2::X * 3.0, sc + DVec2::X * 3.0, 1.0, ink.line);
    c.line(sc - DVec2::Y * 3.0, sc + DVec2::Y * 3.0, 1.0, ink.line);
    let text = km_text(radius, ink.style.decimals[3]);
    let at = sc - DVec2::new(ink.width(&text) + 6.0, ink.height() * 0.5);
    ink.write(c, at, &text);
}

/// The protractor, as observed: two arms from the corner (the first click) with open
/// arrowheads, and the angle between them at the corner with a small mark.
pub(super) fn protractor(
    c: &mut Canvas,
    ink: Ink,
    first_arm: Rgba,
    st: DVec2,
    sa: DVec2,
    so: DVec2,
) {
    c.line(st, sa, 1.0, first_arm);
    arrowhead(c, st, sa, 9.0, first_arm);
    c.line(st, so, 1.0, ink.line);
    arrowhead(c, st, so, 9.0, ink.line);
    let (u, v) = ((sa - st).normalize_or_zero(), (so - st).normalize_or_zero());
    if u == DVec2::ZERO || v == DVec2::ZERO {
        return;
    }
    // The mark: a short chord between the arms near the corner.
    c.line(st + u * 7.0, st + v * 7.0, 1.0, ink.text);
    let angle = u.dot(v).clamp(-1.0, 1.0).acos().to_degrees();
    ink.write(
        c,
        st + DVec2::new(3.0, 2.0),
        &format!("{angle:.*}°", ink.style.decimals[4]),
    );
}
