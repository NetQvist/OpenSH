//! Optical attack stations: the attack and observation periscopes, the UZO and the bridge
//! binoculars (`documentation/game/periscope-and-tdc.md`, "Periscope and TDC").
//!
//! - **Optics**: zoom levels and field angle come from the data set's camera library
//!   (`data/Library/Cameras.dat`: `Optical.ZoomLevels` and `CameraParams.AngularAngle` of the
//!   optic camera nodes; `notes/formats/controllers/dat-cameras.md`, `Optical`), read at start
//!   (`opensh::profile::read_optics`, held by each view, `opensh::view::View::optics`); the
//!   stock values below are the fallback.
//! - **Geometry**: the optic circle is centred and sized by the screen height
//!   ([`OPTIC_RADIUS`]); the field across its diameter is the data's angle divided by the
//!   magnification (Likely: the original's optic viewport is square at 4:3 and the angle
//!   spans it). Reticle marks, the lock and the stadimeter use the same projection as the
//!   camera, so they behave the same at every aspect ratio.
//! - **Drawing**: the reticle with the manual's graduations, a relative-bearing scale, the
//!   bearing readout, the lock marker and the stadimeter line on the overlay canvas, then
//!   the mask around the optic straight into the finished image ([`apply_mask`]). Which of
//!   the marks show is the data set's ([`EngineReticle`], [`Optic::marks`]).

use std::borrow::Cow;

use opensh_gamesound::messages::Messages;
use opensh_player::text_ids as tx;
use std::f64::consts::TAU;

use opensh_core::angle::{compass_degrees, wrap_pi};
use opensh_render::RgbaImage;
use opensh_render::overlay::{GLYPH, OverlayCanvas};
use opensh_sim::sensors::ContactView;
use opensh_sim::{Snapshot, UnitKind};

use crate::camera::{CameraView, ViewMode};

pub use opensh_ui::hud::engine_reticle::*;

/// Optic circle radius as a fraction of the screen height (optics sized by the
/// screen height; the attack periscope's circle is about 0.37 of the height, tuned).
pub const OPTIC_RADIUS: f64 = 0.36;
/// Smallest optic radius (fraction of the height) when the TDC panel needs the room.
pub const MIN_OPTIC_RADIUS: f64 = 0.26;
/// Gap between the optic's edge and the TDC panel in pixels.
const PANEL_GAP: f64 = 6.0;

/// The optic radius (fraction of the screen height) on a `width` × `height` screen:
/// [`OPTIC_RADIUS`], or smaller (down to [`MIN_OPTIC_RADIUS`]) on narrow screens (4:3 at
/// small heights) so the TDC panel anchored to the right edge at its smallest scale does
/// not cover the optic (panels are anchored and scaled uniformly; the optic gives way).
/// The field across the circle stays the optic's, so the camera's field of view follows
/// ([`fov_y`]).
pub fn optic_radius(width: u32, height: u32) -> f64 {
    let h = f64::from(height.max(1));
    let room = f64::from(width) / 2.0 - f64::from(crate::tdc_panel::panel_width(1)) - PANEL_GAP;
    (room / h).clamp(MIN_OPTIC_RADIUS, OPTIC_RADIUS)
}

/// Binocular-shaped masks: offset of each eyepiece circle from the centre, in radii.
const BINOCULAR_OFFSET: f64 = 0.45;
/// Width of the darkened band inside the optic edge, in radii.
const VIGNETTE: f64 = 0.06;

const RETICLE: [u8; 4] = [12, 12, 12, 225];
const SCALE_TEXT: [u8; 4] = [235, 235, 225, 255];
const LOCK: [u8; 4] = [255, 160, 40, 255];
const STADIMETER: [u8; 4] = [235, 40, 30, 255];
const MASK: [f32; 3] = [10.0, 11.0, 13.0];

/// Reticle style of an optic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reticle {
    /// Periscope graduations (manual p. 39: 1°/5° at low, 0.25°/1.25° at high power).
    Periscope,
    /// UZO graduations (0.2° small, 1° large).
    Uzo,
    /// A plain cross (hand binoculars).
    Cross,
}

/// One optic.
#[derive(Debug, Clone, PartialEq)]
pub struct Optic {
    /// Display name.
    pub name: &'static str,
    /// Magnifications, low to high (data `Optical.ZoomLevels`).
    pub zoom_levels: Cow<'static, [f32]>,
    /// Field angle at 1× in degrees (data `CameraParams.AngularAngle`).
    pub field_deg: f64,
    /// Reticle.
    pub reticle: Reticle,
    /// Binocular-shaped (two eyepieces) mask.
    pub binocular: bool,
    /// On the bridge: usable only with the boat surfaced (manual p. 18–19).
    pub surfaced_only: bool,
    /// The engine-drawn marks this data set shows over the view (stock: all).
    pub marks: EngineReticle,
}

/// The attack periscope (stock data: zoom 1.5× / 6×, angle 57.265°).
pub const ATTACK_PERISCOPE: Optic = Optic {
    name: "attack periscope",
    zoom_levels: Cow::Borrowed(&[1.5, 6.0]),
    field_deg: 57.265,
    reticle: Reticle::Periscope,
    binocular: false,
    surfaced_only: false,
    marks: EngineReticle::ALL,
};
/// The observation periscope (stock data: zoom 1× / 4×, angle 57.265°).
pub const OBSERVATION_PERISCOPE: Optic = Optic {
    name: "observation periscope",
    zoom_levels: Cow::Borrowed(&[1.0, 4.0]),
    field_deg: 57.265,
    reticle: Reticle::Periscope,
    binocular: false,
    surfaced_only: false,
    marks: EngineReticle::ALL,
};
/// The UZO on the bridge (stock data: zoom 7×, angle 57.265°).
pub const UZO: Optic = Optic {
    name: "UZO",
    zoom_levels: Cow::Borrowed(&[7.0]),
    field_deg: 57.265,
    reticle: Reticle::Uzo,
    binocular: true,
    surfaced_only: true,
    marks: EngineReticle::ALL,
};
/// The bridge binoculars (stock data: zoom 7×, angle 91.8°).
pub const BINOCULARS: Optic = Optic {
    name: "binoculars",
    zoom_levels: Cow::Borrowed(&[7.0]),
    field_deg: 91.8,
    reticle: Reticle::Cross,
    binocular: true,
    surfaced_only: false,
    marks: EngineReticle::ALL,
};

impl Optic {
    /// Magnification at the low (`zoomed` = false) or high setting.
    pub fn magnification(&self, zoomed: bool) -> f32 {
        let i = usize::from(zoomed).min(self.zoom_levels.len().saturating_sub(1));
        self.zoom_levels.get(i).copied().unwrap_or(1.0)
    }

    /// Field across the optic circle in radians at a magnification.
    pub fn field(&self, magnification: f32) -> f64 {
        (self.field_deg / f64::from(magnification.max(0.1))).to_radians()
    }

    /// Small and large reticle mark spacing in degrees, if the reticle has marks.
    /// (`opensh_sim::tdc::notepad::reticle`, manual p. 39.)
    pub fn graduations(&self, magnification: f32) -> Option<(f64, f64)> {
        use opensh_sim::tdc::notepad::reticle;
        let (small, large) = match self.reticle {
            Reticle::Periscope if magnification < 3.0 => reticle::PERISCOPE_LOW,
            Reticle::Periscope => reticle::PERISCOPE_HIGH,
            Reticle::Uzo => reticle::UZO,
            Reticle::Cross => return None,
        };
        // Whole hundredths of a degree (the marks are 0.2° .. 5°).
        let deg = |r: f64| (r.to_degrees() * 100.0).round() / 100.0;
        Some((deg(small), deg(large)))
    }
}

/// The four optics of a data set (read once per data set, `opensh::profile::read_optics`;
/// each view holds the set of its data, `opensh::view::View::optics`).
#[derive(Debug, Clone, PartialEq)]
pub struct OpticSet {
    /// Attack periscope.
    pub attack: Optic,
    /// Observation periscope.
    pub observation: Optic,
    /// UZO.
    pub uzo: Optic,
    /// Bridge binoculars.
    pub binoculars: Optic,
}

impl OpticSet {
    /// The set with `marks` as every optic's engine-drawn marks (profile `[OPTICS]
    /// EngineReticle`).
    pub fn with_engine_reticle(mut self, marks: EngineReticle) -> Self {
        for o in [
            &mut self.attack,
            &mut self.observation,
            &mut self.uzo,
            &mut self.binoculars,
        ] {
            o.marks = marks;
        }
        self
    }
}

impl Default for OpticSet {
    /// The stock values.
    fn default() -> Self {
        OpticSet {
            attack: ATTACK_PERISCOPE,
            observation: OBSERVATION_PERISCOPE,
            uzo: UZO,
            binoculars: BINOCULARS,
        }
    }
}

/// The optic of a view in `set`, if it looks through one.
pub fn optic_of(set: &OpticSet, mode: ViewMode, zoomed: bool) -> Option<&Optic> {
    match mode {
        ViewMode::Periscope => Some(&set.attack),
        ViewMode::ObsPeriscope => Some(&set.observation),
        ViewMode::Uzo => Some(&set.uzo),
        ViewMode::Bridge if zoomed => Some(&set.binoculars),
        _ => None,
    }
}

/// The camera's vertical field of view (radians) that makes an optic circle of `radius`
/// (fraction of the screen height, [`optic_radius`]) span the optic's field.
pub fn fov_y(optic: &Optic, magnification: f32, radius: f64) -> f32 {
    let half = optic.field(magnification) / 2.0;
    (2.0 * (half.tan() * 0.5 / radius).atan()) as f32
}

/// The optic on a `width` × `height` screen: centre, radius and the projection of angles.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OpticGeometry {
    /// Centre x in pixels (the aim point).
    pub cx: f64,
    /// Centre y in pixels.
    pub cy: f64,
    /// Eyepiece radius in pixels.
    pub radius: f64,
    /// Focal length in pixels (same as the camera's).
    pub focal: f64,
    /// Half the field across the circle (radians).
    pub half_field: f64,
    /// Two eyepieces.
    pub binocular: bool,
}

impl OpticGeometry {
    /// The geometry of `optic` at `magnification` on a screen.
    pub fn new(width: u32, height: u32, optic: &Optic, magnification: f32) -> Self {
        let h = f64::from(height);
        let radius = optic_radius(width, height) * h;
        let half_field = optic.field(magnification) / 2.0;
        Self {
            cx: f64::from(width) / 2.0,
            cy: h / 2.0,
            radius,
            focal: radius / half_field.tan(),
            half_field,
            binocular: optic.binocular,
        }
    }

    /// Screen x of a direction `relative` radians right of the aim.
    pub fn x_at(&self, relative: f64) -> f64 {
        self.cx + self.focal * relative.tan()
    }

    /// Screen y of a direction `elevation` radians above the aim.
    pub fn y_at(&self, elevation: f64) -> f64 {
        self.cy - self.focal * elevation.tan()
    }

    /// Elevation (radians above the aim) of screen row `y`.
    pub fn elevation_at(&self, y: f64) -> f64 {
        ((self.cy - y) / self.focal).atan()
    }

    /// Eyepiece centres (one, or two side by side).
    fn centres(&self) -> [(f64, f64); 2] {
        let d = if self.binocular {
            BINOCULAR_OFFSET * self.radius
        } else {
            0.0
        };
        [(self.cx - d, self.cy), (self.cx + d, self.cy)]
    }

    /// Half width of the visible area at row `y` around the centre column (for clipping
    /// horizontal lines), 0 outside.
    pub fn half_chord(&self, y: f64) -> f64 {
        let dy = (y - self.cy).abs();
        if dy >= self.radius {
            return 0.0;
        }
        let d = if self.binocular {
            BINOCULAR_OFFSET * self.radius
        } else {
            0.0
        };
        (self.radius * self.radius - dy * dy).sqrt() + d
    }
}

/// Stadimeter range and masthead angle: the simulation's notepad maths (manual p. 39;
/// `opensh_sim::tdc::notepad`).
pub use opensh_sim::tdc::notepad::{masthead_angle, stadimeter_range};

/// What the lock can take: the held contacts, then the ships the boat has in plain sight
/// that are not among them (`PlayerView::sighted`: what the optic draws beyond the watch's
/// reach).
pub fn lockable(snap: &Snapshot) -> impl Iterator<Item = &ContactView> {
    let sighted = snap.player.as_ref().map_or(&[][..], |p| &p.sighted[..]);
    snap.contacts.iter().chain(
        sighted
            .iter()
            .filter(|s| !snap.contacts.iter().any(|c| c.target == s.target)),
    )
}

/// [`lockable`]'s view of `target`, if it has one.
pub fn lockable_view(snap: &Snapshot, target: opensh_sim::UnitId) -> Option<&ContactView> {
    lockable(snap).find(|c| c.target == target)
}

/// The lockable unit closest to the crosshair ([`lockable`]): live ships and submarines
/// whose bearing is within `half_field` of `view_bearing` (any bearing if `None`), smallest
/// angle off first.
pub fn target_under_crosshair(
    snap: &Snapshot,
    view_bearing: f64,
    half_field: Option<f64>,
) -> Option<&ContactView> {
    lockable(snap)
        .filter(|c| target_kind(snap, c))
        .map(|c| (c, wrap_pi(c.bearing - view_bearing).abs()))
        .filter(|(_, off)| half_field.is_none_or(|h| *off <= h))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(c, _)| c)
}

/// The nearest lockable unit by range ([`lockable`]; live ships and submarines).
pub fn nearest_contact(snap: &Snapshot) -> Option<&ContactView> {
    lockable(snap)
        .filter(|c| target_kind(snap, c))
        .min_by(|a, b| a.range.total_cmp(&b.range))
}

fn target_kind(snap: &Snapshot, c: &ContactView) -> bool {
    snap.unit(c.target)
        .is_some_and(|u| u.alive && u.kind != UnitKind::Torpedo)
}

/// Why the optic shows nothing, if it does.
pub fn blind_reason(view: &dyn CameraView, snap: &Snapshot) -> Option<u32> {
    let p = snap.player.as_ref()?;
    let scope = match view.mode() {
        ViewMode::ObsPeriscope => 1,
        _ => 0,
    };
    let mast = p.periscopes[scope];
    let has_scopes = p.depths.periscope > 0.0;
    match view.mode() {
        ViewMode::Uzo if !p.surfaced => Some(tx::UZO_SUBMERGED),
        ViewMode::Periscope | ViewMode::ObsPeriscope if has_scopes && !mast.working => {
            Some(tx::PERISCOPE_BROKEN)
        }
        ViewMode::Periscope | ViewMode::ObsPeriscope if has_scopes && mast.extension <= 0.0 => {
            Some(tx::PERISCOPE_LOWERED)
        }
        _ => None,
    }
}

/// A raised periscope whose head is under the water (the boat too deep for it, or a wave
/// over it: the simulation's `PeriscopeView::washed`, the water as drawn): the optic is not
/// dark, it shows the water from the head's real height (the renderer's under-water look),
/// with this note. *Open value*: the original's view of a head under water is not
/// observed (`documentation/open-values.md`).
pub fn awash_note(view: &dyn CameraView, snap: &Snapshot) -> Option<u32> {
    let p = snap.player.as_ref()?;
    let boat = snap.unit(p.id)?;
    let washed = match view.mode() {
        ViewMode::Periscope => p.periscopes[0].washed,
        ViewMode::ObsPeriscope => p.periscopes[1].washed,
        _ => false,
    };
    (view.mode().periscope()
        && blind_reason(view, snap).is_none()
        && (washed || boat.position.y + view.periscope_height() < 0.0))
        .then_some(tx::PERISCOPE_AWASH)
}

/// The periscope in use shakes: the boat is faster than the data set's blur speed (OAE
/// profile, `Tuning::periscope_blur_speed`). The overlay says so and the scene is blurred
/// ([`scene_blur`]).
pub fn view_blurred(view: &dyn CameraView, snap: &Snapshot) -> bool {
    let Some(p) = snap.player.as_ref() else {
        return false;
    };
    match view.mode() {
        ViewMode::Periscope => p.periscopes[0].blurred,
        ViewMode::ObsPeriscope => p.periscopes[1].blurred,
        _ => false,
    }
}

/// Blur radius of the periscope view in pixels at 768 lines: the view is blurred too fast
/// ([`view_blurred`], *ours*) and while the scope travels (raising or lowering, a smaller
/// blur; *guess*, the observer's request 2026-12-13). Scaled by `height / 768`.
pub fn scene_blur(view: &dyn CameraView, snap: &Snapshot, height: f32) -> f32 {
    let Some(p) = snap.player.as_ref() else {
        return 0.0;
    };
    let scope = match view.mode() {
        ViewMode::Periscope => &p.periscopes[0],
        ViewMode::ObsPeriscope => &p.periscopes[1],
        _ => return 0.0,
    };
    let radius = if scope.blurred {
        4.0
    } else if (scope.extension - scope.ordered).abs() > 1e-3 {
        2.0
    } else {
        0.0
    };
    radius * height / 768.0
}

/// What the optic overlay shows besides the reticle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OpticMarks<'a> {
    /// Newest snapshot (contacts, lock).
    pub snap: &'a Snapshot,
    /// Compass bearing of the aim (radians).
    pub view_bearing: f64,
    /// Bearing relative to the bow (radians).
    pub relative: f64,
    /// Magnification.
    pub magnification: f32,
    /// Stadimeter line elevation (radians above the aim), while measuring.
    pub stadimeter: Option<f64>,
    /// Mast height for the stadimeter readout (metres), if known.
    pub mast: Option<f64>,
    /// Why the optic is dark, if it is (a line id).
    pub blind: Option<u32>,
    /// The view shakes and blurs (`view_blurred`).
    pub blurred: bool,
    /// The head is under the water (`awash_note`): the scene shows, with this note.
    pub awash: Option<u32>,
}

/// Draws the reticle, bearing scale, readout, lock marker and stadimeter line (the words:
/// `words`); of the marks only those of `optic.marks`.
pub fn draw_optic(
    c: &mut OverlayCanvas,
    g: &OpticGeometry,
    optic: &Optic,
    m: &OpticMarks<'_>,
    words: &Messages,
) {
    let h = f64::from(c.height());
    let t = ((h / 720.0).round() as u32).max(1);
    let text_scale = if h >= 900.0 { 2 } else { 1 };
    if let Some(reason) = m.blind {
        centred_text(c, g.cx, g.cy, words.text(reason), SCALE_TEXT, text_scale);
        return;
    }
    draw_reticle(c, g, optic, m.magnification, t, text_scale);
    if m.blurred {
        let y = g.cy + 0.6 * g.radius;
        let note = words.text(tx::VIEW_BLURRED);
        centred_text(c, g.cx, y, note, SCALE_TEXT, text_scale);
    }
    if let Some(note) = m.awash {
        let y = g.cy + 0.7 * g.radius;
        centred_text(c, g.cx, y, words.text(note), SCALE_TEXT, text_scale);
    }
    let marks = optic.marks;
    if marks.bearing_scale && (!optic.binocular || optic.reticle != Reticle::Cross) {
        draw_bearing_scale(c, g, m.relative, t, text_scale);
    }
    if marks.lock {
        draw_lock(c, g, m, words.text(tx::LOCK), t, text_scale);
    }
    if let Some(elevation) = m.stadimeter.filter(|_| marks.stadimeter) {
        let y = g.y_at(elevation);
        let half = g.half_chord(y);
        if half > 0.0 {
            c.fill_rect(
                (g.cx - half) as i32,
                y as i32,
                (2.0 * half) as u32,
                t,
                STADIMETER,
            );
        }
        let range = m
            .mast
            .and_then(|mast| stadimeter_range(mast, elevation))
            .map_or(words.text(tx::IDENTIFY_FIRST).to_string(), |r| {
                words.line(tx::STADIMETER_RANGE, &[&format!("{r:.0}")])
            });
        let label = words.line(
            tx::STADIMETER,
            &[&format!("{:.2}", elevation.to_degrees()), &range],
        );
        centred_text(
            c,
            g.cx,
            g.cy + g.radius * 0.55,
            &label,
            STADIMETER,
            text_scale,
        );
    }
    // Readout under the optic: true and relative bearing, magnification.
    let readout = words.line(
        tx::BEARING_LINE,
        &[
            &format!("{:05.1}", compass_degrees(m.view_bearing)),
            &format!("{:05.1}", compass_degrees(m.relative)),
            &format!("{:.1}", m.magnification),
        ],
    );
    let y = (g.cy + g.radius + 6.0).min(h - f64::from(GLYPH * text_scale) - 2.0);
    let w = OverlayCanvas::text_width(&readout, text_scale) as f64;
    c.fill_rect(
        (g.cx - w / 2.0 - 4.0) as i32,
        y as i32 - 2,
        w as u32 + 8,
        GLYPH * text_scale + 4,
        [8, 12, 18, 200],
    );
    c.text(
        (g.cx - w / 2.0) as i32,
        y as i32,
        &readout,
        SCALE_TEXT,
        text_scale,
    );
}

fn draw_reticle(
    c: &mut OverlayCanvas,
    g: &OpticGeometry,
    optic: &Optic,
    magnification: f32,
    t: u32,
    text_scale: u32,
) {
    let half = g.half_chord(g.cy);
    let (cx, cy) = (g.cx as i32, g.cy as i32);
    let marks = optic.marks;
    if marks.centre {
        c.fill_rect((g.cx - half) as i32, cy, (2.0 * half) as u32, t, RETICLE);
    }
    let Some((small, large)) = optic.graduations(magnification) else {
        // Plain cross.
        if marks.centre {
            let len = (g.radius * 0.15) as i32;
            c.fill_rect(cx, cy - len, t, (2 * len) as u32, RETICLE);
        }
        return;
    };
    // Vertical centre line (lower part, like a periscope's post) and a short upper part.
    let r = g.radius as i32;
    if marks.centre {
        c.fill_rect(cx, cy, t, (r as f64 * 0.85) as u32, RETICLE);
        c.fill_rect(cx, cy - r / 6, t, (r / 6) as u32, RETICLE);
    }
    if !marks.graduations {
        return;
    }
    let per_large = (large / small).round().max(1.0) as i64;
    let max = (g.half_field.to_degrees() / small).ceil() as i64;
    let tick = (g.radius * 0.025).max(3.0);
    for k in -max..=max {
        if k == 0 {
            continue;
        }
        let angle = (k as f64 * small).to_radians();
        let is_large = k % per_large == 0;
        let len = if is_large { tick * 2.2 } else { tick };
        // Horizontal ruler: marks below the line.
        let x = g.x_at(angle);
        if (x - g.cx).abs() < half - 2.0 {
            c.fill_rect(x as i32, cy, t, len as u32, RETICLE);
            if is_large && k > 0 {
                let label = trim_degrees(k as f64 * small);
                let lw = OverlayCanvas::text_width(&label, text_scale) as f64;
                c.text(
                    (x - lw / 2.0) as i32,
                    cy + len as i32 + 2,
                    &label,
                    RETICLE,
                    text_scale,
                );
            }
        }
        // Vertical ruler on the centre line (for reading heights).
        let y = g.y_at(angle);
        if (y - g.cy).abs() < g.radius * 0.85 {
            let len = len * 0.8;
            c.fill_rect(cx - len as i32, y as i32, len as u32, t, RETICLE);
        }
    }
}

fn trim_degrees(v: f64) -> String {
    let s = format!("{v:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// Relative-bearing scale along the top of the optic: ticks every 1°/5°/10° (as space
/// allows), labels every 10°.
fn draw_bearing_scale(c: &mut OverlayCanvas, g: &OpticGeometry, relative: f64, t: u32, ts: u32) {
    let y = g.cy - g.radius * 0.80;
    let half = g.half_chord(y) - 4.0;
    if half <= 0.0 {
        return;
    }
    let px_per_degree = g.focal * 1f64.to_radians();
    let step = if px_per_degree >= 4.0 {
        1
    } else if px_per_degree >= 1.2 {
        5
    } else {
        10
    };
    let centre = relative.to_degrees();
    let span = g.half_field.to_degrees() * 1.6 + 10.0;
    let first = ((centre - span) / f64::from(step)).floor() as i64 * i64::from(step);
    let last = (centre + span).ceil() as i64;
    let tick = (g.radius * 0.02).max(3.0);
    for d in (first..=last).step_by(step as usize) {
        let off = wrap_pi((d as f64).to_radians() - relative);
        if off.abs() >= std::f64::consts::FRAC_PI_2 {
            continue;
        }
        let x = g.x_at(off);
        if (x - g.cx).abs() > half {
            continue;
        }
        let deg = d.rem_euclid(360);
        let len = if deg % 10 == 0 {
            tick * 2.0
        } else if deg % 5 == 0 {
            tick * 1.4
        } else {
            tick
        };
        c.fill_rect(x as i32, (y - len) as i32, t, len as u32, SCALE_TEXT);
        if deg % 10 == 0 && px_per_degree * 10.0 >= f64::from(GLYPH * ts * 4) {
            let label = format!("{deg:03}");
            let lw = OverlayCanvas::text_width(&label, ts) as f64;
            c.text(
                (x - lw / 2.0) as i32,
                (y - len) as i32 - (GLYPH * ts) as i32 - 2,
                &label,
                SCALE_TEXT,
                ts,
            );
        }
    }
    // Centre pointer.
    c.fill_rect(g.cx as i32 - 1, y as i32, t + 2, (tick * 1.5) as u32, LOCK);
}

/// Brackets around the locked contact (assumed on the horizon at the aim's height).
fn draw_lock(
    c: &mut OverlayCanvas,
    g: &OpticGeometry,
    m: &OpticMarks<'_>,
    label: &str,
    t: u32,
    ts: u32,
) {
    let Some(lock) = m
        .snap
        .player
        .as_ref()
        .and_then(|p| p.tdc)
        .and_then(|t| t.tdc.lock)
    else {
        return;
    };
    let Some(contact) = lockable_view(m.snap, lock) else {
        return;
    };
    let off = wrap_pi(contact.bearing - m.view_bearing);
    if off.abs() > g.half_field {
        return;
    }
    let (x, y) = (g.x_at(off), g.cy);
    let s = (g.radius * 0.07).max(8.0);
    let arm = (s * 0.5) as u32;
    let (x0, y0, x1, y1) = (
        (x - s) as i32,
        (y - s) as i32,
        (x + s) as i32,
        (y + s) as i32,
    );
    for (px, py, dx) in [(x0, y0, 0), (x1, y0, 1), (x0, y1, 0), (x1, y1, 1)] {
        let hx = if dx == 0 { px } else { px - arm as i32 };
        c.fill_rect(hx, py, arm, t + 1, LOCK);
        let vy = if py == y0 { py } else { py - arm as i32 };
        c.fill_rect(px, vy, t + 1, arm, LOCK);
    }
    c.text(x0, y0 - (GLYPH * ts) as i32 - 3, label, LOCK, ts);
}

fn centred_text(c: &mut OverlayCanvas, x: f64, y: f64, text: &str, color: [u8; 4], scale: u32) {
    let w = f64::from(OverlayCanvas::text_width(text, scale));
    c.fill_rect(
        (x - w / 2.0 - 4.0) as i32,
        y as i32 - 3,
        w as u32 + 8,
        GLYPH * scale + 6,
        [8, 12, 18, 200],
    );
    c.text((x - w / 2.0) as i32, y as i32, text, color, scale);
}

/// Puts the mask under the overlay: opaque outside the eyepieces (with a soft rim), a dark
/// band inside the edge, everything dark when `blind`. What is already drawn stays on top.
pub fn apply_mask(image: &mut RgbaImage, g: &OpticGeometry, blind: bool) {
    let inner = g.radius * (1.0 - VIGNETTE);
    let inner2 = inner * inner;
    let centres = g.centres();
    let width = image.width as usize;
    for (i, px) in image.pixels.chunks_exact_mut(4).enumerate() {
        let x = (i % width) as f64 + 0.5;
        let y = (i / width) as f64 + 0.5;
        let near = centres
            .iter()
            .map(|(cx, cy)| (x - cx) * (x - cx) + (y - cy) * (y - cy))
            .fold(f64::INFINITY, f64::min);
        let under = if blind {
            1.0
        } else if near <= inner2 {
            continue;
        } else {
            let d = near.sqrt();
            if d >= g.radius + 1.0 {
                1.0
            } else if d >= g.radius - 1.0 {
                // Anti-aliased edge, from the vignette's darkest to opaque.
                0.55 + 0.45 * (d - (g.radius - 1.0)) / 2.0
            } else {
                0.55 * ((d - inner) / (g.radius - 1.0 - inner)).clamp(0.0, 1.0)
            }
        };
        let a = f32::from(px[3]) / 255.0;
        let ua = under as f32;
        let out = a + ua * (1.0 - a);
        if out <= 0.0 {
            continue;
        }
        for k in 0..3 {
            let v = (f32::from(px[k]) * a + MASK[k] * ua * (1.0 - a)) / out;
            px[k] = v.round() as u8;
        }
        px[3] = (out * 255.0).round() as u8;
    }
}

/// Relative bearing (radians, `[0, 2π)`) of a true bearing for a boat heading.
pub fn relative_bearing(bearing: f64, heading: f64) -> f64 {
    (bearing - heading).rem_euclid(TAU)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fov_puts_the_field_on_the_circle() {
        let o = ATTACK_PERISCOPE;
        let m = o.magnification(false);
        assert_eq!(m, 1.5);
        assert_eq!(o.magnification(true), 6.0);
        assert_eq!(UZO.magnification(true), 7.0);
        let g = OpticGeometry::new(1920, 1080, &o, m);
        // The camera's focal length (from its vertical fov) equals the optic's.
        let fov = f64::from(fov_y(&o, m, optic_radius(1920, 1080)));
        let focal = 540.0 / (fov / 2.0).tan();
        assert!(
            (focal - g.focal).abs() < 1e-3 * focal,
            "{focal} {}",
            g.focal
        );
        // The circle's edge is half the field off the aim.
        assert!((g.x_at(g.half_field) - (g.cx + g.radius)).abs() < 1e-6);
        assert!((g.elevation_at(g.y_at(0.01)) - 0.01).abs() < 1e-12);
        // Same angles at 4:3 and 21:9 for the same height.
        let narrow = OpticGeometry::new(1440, 1080, &o, m);
        assert_eq!(narrow.focal, g.focal);
        // A small 4:3 screen: the circle shrinks to clear the panel, the field stays.
        let small = OpticGeometry::new(1024, 768, &o, m);
        let panel = f64::from(crate::tdc_panel::panel_width(1));
        assert!(small.cx + small.radius <= 1024.0 - panel, "{small:?}");
        assert!((small.x_at(small.half_field) - (small.cx + small.radius)).abs() < 1e-6);
        let fov = f64::from(fov_y(&o, m, optic_radius(1024, 768)));
        assert!((384.0 / (fov / 2.0).tan() - small.focal).abs() < 1e-3 * small.focal);
    }

    #[test]
    fn graduations_follow_the_manual() {
        assert_eq!(ATTACK_PERISCOPE.graduations(1.5), Some((1.0, 5.0)));
        assert_eq!(ATTACK_PERISCOPE.graduations(6.0), Some((0.25, 1.25)));
        assert_eq!(OBSERVATION_PERISCOPE.graduations(4.0), Some((0.25, 1.25)));
        assert_eq!(UZO.graduations(7.0), Some((0.2, 1.0)));
        assert_eq!(BINOCULARS.graduations(7.0), None);
    }

    #[test]
    fn stadimeter_inverts_the_masthead_angle() {
        let alpha = masthead_angle(23.2, 1800.0);
        let r = stadimeter_range(23.2, alpha).unwrap();
        assert!((r - 1800.0).abs() < 1e-6);
        // Manual example: 30 m under 1° is about 1719 m (tan; sin gives 1719 too).
        let r = stadimeter_range(30.0, 1f64.to_radians()).unwrap();
        assert!((r - 1718.7).abs() < 1.0, "{r}");
        assert_eq!(stadimeter_range(30.0, 0.0), None);
        assert_eq!(stadimeter_range(0.0, 0.1), None);
    }

    /// The data set's engine marks: all (stock), none (the view carries only the page's own
    /// art), or the centre cross and the stadimeter line alone.
    #[test]
    fn the_engine_marks_follow_the_data_set() {
        let snap = Snapshot::capture(&opensh_sim::SimState::new(0));
        let words = Messages::default();
        let (w, h) = (800, 600);
        let draw = |marks: EngineReticle| {
            let optic = Optic {
                marks,
                ..ATTACK_PERISCOPE
            };
            let g = OpticGeometry::new(w, h, &optic, 1.5);
            let mut c = OverlayCanvas::new(w, h);
            let m = OpticMarks {
                snap: &snap,
                view_bearing: 0.0,
                relative: 0.0,
                magnification: 1.5,
                stadimeter: Some(0.02),
                mast: None,
                blind: None,
                blurred: false,
                awash: None,
            };
            draw_optic(&mut c, &g, &optic, &m, &words);
            (c.image().clone(), g)
        };
        let inked = |img: &RgbaImage, x: f64, y: f64| img.pixel(x as u32, y as u32)[3] > 0;
        let tick = |g: &OpticGeometry| (g.radius * 0.025).max(3.0);
        // Probes: the centre line, a 5° graduation, the bearing scale's pointer, the
        // stadimeter line (away from the centre post).
        let probes = |img: &RgbaImage, g: &OpticGeometry| {
            [
                inked(img, g.cx + 0.5 * g.radius, g.cy),
                inked(img, g.x_at(5f64.to_radians()) + 0.5, g.cy + 1.5 * tick(g)),
                inked(img, g.cx, g.cy - 0.8 * g.radius + 1.0),
                inked(img, g.cx + 0.3 * g.radius, g.y_at(0.02)),
            ]
        };
        let (all, g) = draw(EngineReticle::ALL);
        assert_eq!(probes(&all, &g), [true; 4]);
        let (none, g) = draw(EngineReticle::NONE);
        assert_eq!(probes(&none, &g), [false; 4]);
        // Nothing at all inside the view (the readout sits under it).
        let r2 = (0.98 * g.radius).powi(2);
        let drawn = (0..h)
            .flat_map(|y| (0..w).map(move |x| (x, y)))
            .filter(|&(x, y)| {
                let (dx, dy) = (f64::from(x) + 0.5 - g.cx, f64::from(y) + 0.5 - g.cy);
                dx * dx + dy * dy < r2 && none.pixel(x, y)[3] > 0
            })
            .count();
        assert_eq!(drawn, 0, "no engine mark in the view");
        let cross_and_line = EngineReticle {
            centre: true,
            stadimeter: true,
            ..EngineReticle::NONE
        };
        let (some, g) = draw(cross_and_line);
        assert_eq!(probes(&some, &g), [true, false, false, true]);
        // Every optic of a set takes the set's marks.
        let set = OpticSet::default().with_engine_reticle(cross_and_line);
        for o in [&set.attack, &set.observation, &set.uzo, &set.binoculars] {
            assert_eq!(o.marks, cross_and_line, "{}", o.name);
        }
        assert_eq!(OpticSet::default().uzo.marks, EngineReticle::ALL);
    }

    #[test]
    fn mask_keeps_the_centre_and_covers_the_corners() {
        let g = OpticGeometry::new(200, 100, &ATTACK_PERISCOPE, 1.5);
        let mut img = RgbaImage {
            width: 200,
            height: 100,
            pixels: vec![0; 200 * 100 * 4],
        };
        apply_mask(&mut img, &g, false);
        assert_eq!(img.pixel(100, 50)[3], 0);
        assert_eq!(img.pixel(0, 0)[3], 255);
        let mut blind = img.clone();
        apply_mask(&mut blind, &g, true);
        assert_eq!(blind.pixel(100, 50)[3], 255);
    }
}
