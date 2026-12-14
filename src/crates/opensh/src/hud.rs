//! The text HUD: time, compression, the boat's instruments, tubes, contacts, view and the
//! event log, plus the F1 controls list, drawn with `opensh_render::overlay`. A plain
//! readable stand-in until the styled UI of ADR 0008. In the optic views it adds the optic
//! (`crate::periscope`), the TDC panel (`crate::tdc_panel`) and the recognition manual
//! (`crate::recognition_ui`).

use opensh_render::RgbaImage;
use opensh_render::overlay::{GLYPH, OverlayCanvas};
use opensh_sim::sensors::acoustic::ContactClass;
use opensh_sim::{Snapshot, UnitKind};

use crate::controls::{CONTROLS, FireControl, telegraph_name};
use crate::crew_ui::{self, CrewButton, CrewScreen};
use crate::periscope::{self, OpticGeometry, OpticMarks};
use crate::recognition_ui;
use crate::session::{MS_TO_KNOTS, MissionInfo, format_elapsed, format_utc};
use crate::tdc_panel::{self, AttackUi, Button, PanelInput};
use crate::view::{View, ViewMode};
use opensh_gamesound::events::EventLog;
use opensh_gamesound::messages::id;

const TEXT: [u8; 4] = [235, 235, 235, 255];
const DIM: [u8; 4] = [160, 170, 180, 255];
const TITLE: [u8; 4] = [130, 190, 255, 255];
const WARN: [u8; 4] = [255, 170, 60, 255];
const PANEL: [u8; 4] = [8, 12, 18, 170];
/// Event log lines shown.
const LOG_LINES: usize = 4;
/// Contacts listed.
const MAX_CONTACTS: usize = 4;

/// Everything the HUD shows.
#[derive(Debug, Clone, Copy)]
pub struct HudInput<'a> {
    /// Newest snapshot.
    pub snapshot: Option<&'a Snapshot>,
    /// Mission info.
    pub info: &'a MissionInfo,
    /// Requested compression.
    pub compression: u32,
    /// Achieved compression (simulated seconds per wall second).
    pub effective: f64,
    /// Paused.
    pub paused: bool,
    /// Torpedo settings.
    pub fire: &'a FireControl,
    /// Camera.
    pub view: &'a View,
    /// Compass bearing of the view (radians).
    pub view_bearing: f64,
    /// Event log.
    pub log: &'a EventLog,
}

fn deg(radians: f64) -> f64 {
    radians.to_degrees().rem_euclid(360.0)
}

fn range_text(metres: f64) -> String {
    if metres >= 1000.0 {
        format!("{:.1} km", metres / 1000.0)
    } else {
        format!("{metres:.0} m")
    }
}

/// The TDC line: lock, target data and the solution's gyro angle and run time. AOB as
/// the dial shows it: degrees with S (starboard) or P (port).
fn tdc_line(t: &opensh_sim::tdc::TdcView, snap: &Snapshot) -> String {
    let lock = t
        .tdc
        .lock
        .and_then(|id| snap.units.get(id.index()))
        .map_or("no lock".to_string(), |u| format!("lock {}", u.name));
    let side = if t.aob >= 0.0 { "S" } else { "P" };
    let solution = match t.solution {
        Some(s) => format!(
            "gyro {:+.0}{}  run {:.0} s{}",
            s.gyro.to_degrees(),
            if s.gyro_ok { "" } else { " (limit!)" },
            s.run_time,
            if s.range_ok { "" } else { " (out of range!)" }
        ),
        None if t.torpedo_speed.is_none() => "tube not ready".into(),
        None => "no solution".into(),
    };
    format!(
        "TDC: {lock}  brg {:.0}  rng {}  AOB {:.0}{side}  spd {:.1} kn  {solution}",
        deg(t.tdc.bearing),
        range_text(t.tdc.range),
        t.aob.abs().to_degrees(),
        t.tdc.target_speed * MS_TO_KNOTS,
    )
}

/// The status lines (one string per line; the first is the clock).
pub fn status_lines(h: &HudInput<'_>) -> Vec<String> {
    let mut lines = Vec::new();
    let seconds = h.snapshot.map_or(0.0, |s| s.tick.seconds());
    let compression = if h.paused {
        "PAUSED".to_string()
    } else if (h.effective - f64::from(h.compression)).abs() > 0.1 * f64::from(h.compression)
        && h.effective > 0.0
    {
        format!("x{} (running x{:.1})", h.compression, h.effective)
    } else {
        format!("x{}", h.compression)
    };
    lines.push(format!(
        "{} UTC  +{}  {compression}",
        format_utc(&h.info.time_at(seconds)),
        format_elapsed(seconds)
    ));
    let Some(snap) = h.snapshot else {
        lines.push("waiting for the simulation...".into());
        return lines;
    };
    match snap
        .player
        .as_ref()
        .and_then(|p| Some((p, snap.units.get(p.id.index())?)))
    {
        Some((p, boat)) => {
            let course = p
                .ordered_course
                .map_or("-".to_string(), |c| format!("{:03.0}", deg(c)));
            let rudder = p.rudder.to_degrees();
            let rudder = if rudder.abs() < 0.5 {
                "amidships".to_string()
            } else {
                format!(
                    "{:.0} {}",
                    rudder.abs(),
                    if rudder > 0.0 { "stbd" } else { "port" }
                )
            };
            lines.push(format!(
                "Speed {:.1} kn  Heading {:03.0}  Course {course}  Rudder {rudder}",
                boat.speed * MS_TO_KNOTS,
                deg(boat.heading)
            ));
            lines.push(format!(
                "Depth {:.1} m  Ordered {:.0} m  Telegraph: {}{}",
                // `+ 0.0` turns −0.0 into 0.0.
                p.keel_depth + 0.0,
                p.ordered_depth,
                telegraph_name(p.telegraph),
                if boat.alive { "" } else { "  SINKING" }
            ));
            let tubes = if p.tubes.is_empty() {
                "none".to_string()
            } else {
                p.tubes
                    .iter()
                    .map(|t| {
                        let state = match (&t.loaded, t.reload_seconds > 0.0) {
                            (_, true) => format!("reload {:.0}s", t.reload_seconds),
                            (Some(_), false) => "ready".to_string(),
                            (None, false) => "empty".to_string(),
                        };
                        let mark = if t.index == h.fire.tube { ">" } else { " " };
                        format!("{mark}{}:{state}", t.index + 1)
                    })
                    .collect::<Vec<_>>()
                    .join(" ")
            };
            // In the optics the TDC panel shows the tubes and the TDC.
            if h.view.optic().is_none() {
                lines.push(format!("Tubes {tubes}"));
                lines.push(format!(
                    "Torpedo: depth {:.0} m, speed setting {}, course = view bearing",
                    h.fire.depth, h.fire.speed
                ));
                if let Some(t) = &p.tdc {
                    lines.push(tdc_line(t, snap));
                }
            }
        }
        None => lines.push("no player boat".into()),
    }
    let contacts: Vec<String> = snap
        .contacts
        .iter()
        .take(MAX_CONTACTS)
        .map(|c| {
            let name = snap
                .units
                .get(c.target.index())
                .filter(|u| u.kind != UnitKind::Torpedo)
                .map_or("?", |u| &*u.name);
            format!("{name} {:03.0} {}", deg(c.bearing), range_text(c.range))
        })
        .collect();
    lines.push(if contacts.is_empty() {
        "Contacts: none".to_string()
    } else {
        format!("Contacts: {}", contacts.join(" | "))
    });
    if let Some(p) = snap.player.as_ref() {
        let m = h.log.messages();
        if !p.sound_contacts.is_empty() {
            let sounds: Vec<String> = p
                .sound_contacts
                .iter()
                .take(MAX_CONTACTS)
                .map(|c| {
                    let class = match c.class {
                        ContactClass::Warship => m.text(id::WARSHIP, "Warship"),
                        ContactClass::Merchant => m.text(id::MERCHANT, "Merchant"),
                    };
                    format!(
                        "{class} {:03.0} {} {}",
                        deg(c.bearing),
                        m.range_class_word(c.range),
                        if c.closing { "closing" } else { "opening" }
                    )
                })
                .collect();
            lines.push(format!("Sound: {}", sounds.join(" | ")));
        }
        if let Some(line) = electronics_line(p) {
            lines.push(line);
        }
        let crush = p
            .crush_depth
            .map_or(String::new(), |c| format!("  crush {c:.0} m"));
        // The realism switch `NoNoiseMeter` hides the meter here too.
        let noise = if p.realism.no_noise_meter {
            String::new()
        } else {
            format!("Noise {} {:.0}%", noise_meter(p.noise), p.noise * 100.0)
        };
        lines.push(format!(
            "{noise}{}  Battery {:.0}%{crush}",
            if p.silent_running {
                "  SILENT RUNNING"
            } else {
                ""
            },
            p.battery * 100.0
        ));
    }
    let zoom = match h.view.mode {
        ViewMode::External | ViewMode::Free | ViewMode::Ship | ViewMode::Remote => String::new(),
        _ => format!(" {:.1}x", h.view.magnification()),
    };
    lines.push(format!(
        "View: {}{zoom}, bearing {:03.0}   F1 controls",
        h.view.mode.name(),
        deg(h.view_bearing)
    ));
    lines
}

/// Draws the HUD (and the controls list if `help`) for a `width` × `height` frame.
pub fn draw(h: &HudInput<'_>, help: bool, width: u32, height: u32) -> RgbaImage {
    draw_with(h, None, None, help, width, height).image
}

/// A drawn HUD with its clickable areas.
#[derive(Debug, Clone)]
pub struct HudDrawn {
    /// The overlay image.
    pub image: RgbaImage,
    /// Attack-station panel buttons.
    pub buttons: Vec<Button>,
    /// Crew screen buttons.
    pub crew_buttons: Vec<CrewButton>,
}

/// The noise meter as text: ten cells filled by `PlayerView::noise` (0..1).
pub fn noise_meter(noise: f64) -> String {
    let filled = (noise.clamp(0.0, 1.0) * 10.0).round() as usize;
    format!("[{}{}]", "#".repeat(filled), ".".repeat(10 - filled))
}

/// Like [`draw`], with the attack stations' notepad, TDC panel and recognition manual in
/// the optic views and the crew screen (F7) when open; returns the buttons too.
pub fn draw_with(
    h: &HudInput<'_>,
    attack: Option<&AttackUi>,
    crew: Option<&CrewScreen>,
    help: bool,
    width: u32,
    height: u32,
) -> HudDrawn {
    let mut c = OverlayCanvas::new(width, height);
    let mut buttons = Vec::new();
    let mut crew_buttons = Vec::new();
    let mut scale = if height >= 700 && width >= 1100 { 2 } else { 1 };
    // In the optics the text uses the largest scale whose panel fits beside the optic.
    let free =
        width as i32 / 2 - (periscope::optic_radius(width, height) * f64::from(height)) as i32;
    if h.view.optic().is_some() {
        scale = (1..=scale)
            .rev()
            .find(|&s| tdc_panel::panel_width(s) <= free)
            .unwrap_or(1);
    }
    let g = (GLYPH * scale) as i32;
    let line = g + 3 * scale as i32;
    let pad = 6 * scale as i32;

    // The crew screen (F7) takes the space above the log instead of the status panel.
    let crew_open = crew.filter(|s| s.open).zip(h.snapshot);
    let lines = if crew_open.is_some() {
        Vec::new()
    } else {
        status_lines(h)
    };
    let w = lines
        .iter()
        .map(|l| OverlayCanvas::text_width(l, scale))
        .max()
        .unwrap_or(0)
        + 2 * pad as u32;
    c.fill_rect(0, 0, w, (lines.len() as i32 * line + 2 * pad) as u32, PANEL);
    for (i, l) in lines.iter().enumerate() {
        let color = if i == 0 { TITLE } else { TEXT };
        c.text(pad, pad + i as i32 * line, l, color, scale);
    }

    let mut log_top = height as i32;
    let log: Vec<_> = h.log.recent(LOG_LINES).collect();
    if !log.is_empty() {
        let texts: Vec<String> = log
            .iter()
            .map(|(tick, text)| {
                let t = h.info.time_at(tick.seconds());
                format!("{:02}:{:02} {text}", t.hour, t.minute)
            })
            .collect();
        let w = texts
            .iter()
            .map(|l| OverlayCanvas::text_width(l, scale))
            .max()
            .unwrap_or(0)
            + 2 * pad as u32;
        let h_px = texts.len() as i32 * line + 2 * pad;
        let y = height as i32 - h_px;
        log_top = y;
        c.fill_rect(0, y, w, h_px as u32, PANEL);
        let newest = texts.len() - 1;
        for (i, t) in texts.iter().enumerate() {
            let color = if i == newest { WARN } else { TEXT };
            c.text(pad, y + pad + i as i32 * line, t, color, scale);
        }
    }
    let optic = h.view.optic().zip(h.snapshot).map(|(optic, snap)| {
        let magnification = h.view.magnification();
        let g = OpticGeometry::new(width, height, optic, magnification);
        let blind = periscope::blind_reason(h.view, snap);
        let marks = OpticMarks {
            snap,
            view_bearing: h.view_bearing,
            relative: h.view.look,
            magnification,
            stadimeter: attack.and_then(|a| a.stadimeter),
            mast: attack.and_then(|a| a.notepad.mast),
            blind,
            blurred: periscope::view_blurred(h.view, snap),
            awash: periscope::awash_note(h.view, snap),
        };
        periscope::draw_optic(&mut c, &g, optic, &marks);
        (g, blind.is_some())
    });
    if let (Some(a), Some(snap), true) = (attack, h.snapshot, optic.is_some()) {
        // Panel anchored to the right edge (ADR 0008: anchored, never stretched).
        let ps = scale;
        let input = PanelInput {
            snap,
            attack: a,
            fire: h.fire,
        };
        buttons.extend(tdc_panel::draw_panel(&mut c, &input, width as i32, 0, ps));
        if a.book.open {
            let bw =
                ((periscope::OPTIC_RADIUS * 2.2 * f64::from(height)) as i32).min(width as i32 - 8);
            let bh = (f64::from(height) * 0.42) as i32;
            let rect = ((width as i32 - bw) / 2, height as i32 - bh - 8, bw, bh);
            buttons.extend(recognition_ui::draw_book(
                &mut c,
                &a.book,
                a.notepad.ship,
                rect,
                ps,
            ));
        }
    }
    if let Some((screen, snap)) = crew_open
        && let Some(p) = snap.player.as_ref()
    {
        let integrity = snap.units.get(p.id.index()).map_or(1.0, |u| u.integrity);
        crew_buttons = crew_ui::draw(
            &mut c,
            p,
            integrity,
            screen,
            h.log.messages(),
            scale,
            0,
            log_top,
        );
    }
    if help {
        draw_help(&mut c, 2, height as i32);
    }
    let mut image = c.image().clone();
    if let Some((g, blind)) = optic
        && crew_open.is_none()
    {
        periscope::apply_mask(&mut image, &g, blind);
    }
    HudDrawn {
        image,
        buttons,
        crew_buttons,
    }
}

/// Draws the F1 controls list above `bottom` at up to `max_scale`.
pub fn draw_help(c: &mut OverlayCanvas, max_scale: u32, bottom: i32) {
    let cols_key = CONTROLS.iter().map(|(k, _)| k.len()).max().unwrap_or(0) + 3;
    let cols_all = CONTROLS
        .iter()
        .map(|(k, a)| {
            if k.is_empty() {
                a.len()
            } else {
                cols_key + a.len()
            }
        })
        .max()
        .unwrap_or(0);
    let layout = |s: u32| {
        let cell = (GLYPH * s) as i32;
        let line = cell + 3 * s as i32;
        let pad = 6 * s as i32;
        let w = cols_all as i32 * cell + 2 * pad;
        let h = (CONTROLS.len() as i32 + 2) * line + 2 * pad;
        (cell, line, pad, w, h)
    };
    let scale = (1..=max_scale.max(1))
        .rev()
        .find(|&s| {
            let (_, _, _, w, h) = layout(s);
            w <= c.width() as i32 && h <= bottom
        })
        .unwrap_or(1);
    let (cell, line, pad, w, h) = layout(scale);
    let x = ((c.width() as i32 - w) / 2).max(0);
    let y = ((bottom - h) / 2).max(0);
    c.fill_rect(x, y, w as u32, h as u32, [8, 12, 18, 225]);
    let mut ty = y + pad;
    c.text(x + pad, ty, "Controls (F1 to close)", TITLE, scale);
    ty += line * 2;
    for (key, action) in CONTROLS {
        if key.is_empty() {
            c.text(x + pad, ty, action, TITLE, scale);
        } else {
            c.text(x + pad, ty, key, TEXT, scale);
            c.text(x + pad + cols_key as i32 * cell, ty, action, DIM, scale);
        }
        ty += line;
    }
}

/// The radar, warning receiver and decoys in one line (boats with none: `None`).
fn electronics_line(p: &opensh_sim::snapshot::PlayerView) -> Option<String> {
    use opensh_sim::sensors::warning::SignalTrend;
    let mut parts = Vec::new();
    if let Some(r) = &p.radar {
        let state = match (r.on, r.working) {
            (false, _) => "off".to_string(),
            (true, false) => "on (aerial under)".to_string(),
            (true, true) => format!("{} contacts", r.contacts.len()),
        };
        parts.push(format!("Radar {}: {state}", r.name));
    }
    if let Some(w) = &p.radar_warning {
        let heard = match (&w.heard, w.on, w.working) {
            (_, false, _) => "off".to_string(),
            (_, true, false) => "on (aerial under)".to_string(),
            (None, true, true) => "quiet".to_string(),
            (Some(h), true, true) => format!(
                "RADAR SIGNALS{}",
                match h.trend {
                    SignalTrend::Stronger => ", stronger",
                    SignalTrend::Weaker => ", weaker",
                    SignalTrend::New | SignalTrend::Steady => "",
                }
            ),
        };
        parts.push(format!("{}: {heard}", w.name));
    }
    if let Some(d) = &p.decoys {
        parts.push(format!(
            "Decoys {} left{}{}",
            d.left,
            if d.active > 0 {
                format!(", {} in the water", d.active)
            } else {
                String::new()
            },
            if d.ready { "" } else { " (not ready)" }
        ));
    }
    (!parts.is_empty()).then(|| parts.join("  "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_core::astro::UtcDateTime;

    #[test]
    fn lines_without_a_snapshot() {
        let info = MissionInfo {
            start: UtcDateTime::new(1941, 6, 1, 12, 0, 0.0).unwrap(),
            origin_lat_lon: (50.0, -20.0),
            clock_offset_h: 0,
        };
        let fire = FireControl::default();
        let view = View::default();
        let log = EventLog::default();
        let h = HudInput {
            snapshot: None,
            info: &info,
            compression: 8,
            effective: 8.0,
            paused: false,
            fire: &fire,
            view: &view,
            view_bearing: 0.0,
            log: &log,
        };
        let lines = status_lines(&h);
        assert_eq!(lines[0], "1941-06-01 12:00:00 UTC  +0:00:00  x8");
        let img = draw(&h, true, 320, 200);
        assert_eq!((img.width, img.height), (320, 200));
    }
}
