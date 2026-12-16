//! The TDC panel's drawing: the notepad, the TDC's dials, the tube rows and the buttons
//! ([`draw_panel`]).

use opensh_core::angle::compass_degrees;
use opensh_render::overlay::{GLYPH, OverlayCanvas};

use super::*;
use opensh_gamesound::messages::Messages;
use opensh_player::text_ids as tx;

/// Panel width in characters.
const PANEL_COLUMNS: i32 = 36;

const PANEL: [u8; 4] = [10, 14, 20, 205];
const TEXT: [u8; 4] = [235, 235, 235, 255];
const DIM: [u8; 4] = [160, 170, 180, 255];
const TITLE: [u8; 4] = [130, 190, 255, 255];
const GOOD: [u8; 4] = [110, 230, 120, 255];
const WARN: [u8; 4] = [255, 170, 60, 255];
const BUTTON: [u8; 4] = [50, 62, 80, 235];
const BUTTON_EDGE: [u8; 4] = [150, 165, 185, 255];
const FIRE: [u8; 4] = [170, 30, 25, 240];

/// Draws one button with a frame; returns it.
pub fn draw_button(
    c: &mut OverlayCanvas,
    x: i32,
    y: i32,
    label: &str,
    action: AttackAction,
    scale: u32,
) -> Button {
    let g = (GLYPH * scale) as i32;
    let w = OverlayCanvas::text_width(label, scale) as i32 + g;
    let h = g + 6 * scale as i32;
    let fill = if action == AttackAction::Fire {
        FIRE
    } else {
        BUTTON
    };
    c.fill_rect(x, y, w as u32, h as u32, BUTTON_EDGE);
    c.fill_rect(x + 1, y + 1, (w - 2) as u32, (h - 2) as u32, fill);
    c.text(x + g / 2, y + 3 * scale as i32, label, TEXT, scale);
    Button { x, y, w, h, action }
}

/// What the panel shows.
#[derive(Debug, Clone, Copy)]
pub struct PanelInput<'a> {
    /// Newest snapshot.
    pub snap: &'a Snapshot,
    /// Attack station state.
    pub attack: &'a AttackUi,
    /// Torpedo settings.
    pub fire: &'a FireControl,
}

/// Width of the panel in pixels at a glyph scale.
pub fn panel_width(scale: u32) -> i32 {
    PANEL_COLUMNS * (GLYPH * scale) as i32 + 12 * scale as i32
}

/// Writes rows into the panel.
struct Writer<'c> {
    c: &'c mut OverlayCanvas,
    x: i32,
    y: i32,
    w: i32,
    scale: u32,
    buttons: Vec<Button>,
}

impl Writer<'_> {
    fn line_h(&self) -> i32 {
        (GLYPH * self.scale) as i32 + 9 * self.scale as i32
    }

    fn text(&mut self, text: &str, color: [u8; 4]) {
        let pad = 6 * self.scale as i32;
        self.c.text(self.x + pad, self.y, text, color, self.scale);
    }

    /// Buttons right-aligned on the current row.
    fn buttons_right(&mut self, list: &[(&str, AttackAction)]) {
        let pad = 6 * self.scale as i32;
        let g = (GLYPH * self.scale) as i32;
        let total: i32 = list
            .iter()
            .map(|(l, _)| OverlayCanvas::text_width(l, self.scale) as i32 + g + 2)
            .sum();
        let mut bx = self.x + self.w - pad - total;
        for (label, action) in list {
            let b = draw_button(
                self.c,
                bx,
                self.y - 3 * self.scale as i32,
                label,
                *action,
                self.scale,
            );
            bx += b.w + 2;
            self.buttons.push(b);
        }
    }

    /// A row of buttons from the left.
    fn buttons_left(&mut self, list: &[(&str, AttackAction)]) {
        let pad = 6 * self.scale as i32;
        let mut bx = self.x + pad;
        for (label, action) in list {
            let b = draw_button(
                self.c,
                bx,
                self.y - 3 * self.scale as i32,
                label,
                *action,
                self.scale,
            );
            bx += b.w + 3 * self.scale as i32;
            self.buttons.push(b);
        }
    }

    fn next(&mut self) {
        self.y += self.line_h();
    }
}

fn roman(n: u8) -> &'static str {
    const R: [&str; 10] = ["I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X"];
    R.get(n as usize).copied().unwrap_or("?")
}

/// The validity word of a solution (a line id) and whether it is valid.
pub fn solution_flag(s: &Solution) -> (u32, bool) {
    match (s.gyro_ok, s.range_ok) {
        (true, true) => (tx::VALID, true),
        (false, _) => (tx::GYRO_LIMIT, false),
        (true, false) => (tx::OUT_OF_RANGE, false),
    }
}

/// Per-tube solution rows: (tube, text, valid). Each tube shows its own solution from the
/// snapshot (`TubeView::solution`: its own mouth, facing and torpedo); without one, tubes
/// that fire the same way with the same torpedo as the TDC's reference tube share its
/// solution. A salvo adds its fan offset.
pub fn tube_rows(
    player: &PlayerView,
    t: &TdcView,
    fire: &FireControl,
    m: &Messages,
) -> Vec<(u8, String, bool)> {
    let salvo_tubes: Vec<u8> = if t.tdc.salvo {
        t.tdc.firing_tubes(player.tubes.len())
    } else {
        Vec::new()
    };
    let reference = if t.tdc.salvo {
        salvo_tubes.first().copied()
    } else {
        Some(t.tdc.tube)
    };
    let reference = reference.and_then(|r| player.tubes.get(r as usize));
    player
        .tubes
        .iter()
        .map(|tube| {
            let mark = if !t.tdc.salvo && tube.index == fire.tube {
                ">"
            } else if salvo_tubes.contains(&tube.index) {
                "*"
            } else {
                " "
            };
            let name = tube
                .loaded
                .as_deref()
                .map_or("-".to_string(), |n| n.chars().take(7).collect());
            let head = format!(
                "{mark}{:<4}{}",
                roman(tube.index),
                if tube.stern { "S" } else { "B" }
            );
            if tube.reload_stopped {
                let secs = format!("{:.0}", tube.reload_seconds);
                return (
                    tube.index,
                    m.line(tx::TUBE_RELOAD_STOPPED, &[&head, &secs]),
                    false,
                );
            }
            if tube.reload_seconds > 0.0 {
                let secs = format!("{:.0}", tube.reload_seconds);
                return (tube.index, m.line(tx::TUBE_RELOAD, &[&head, &secs]), false);
            }
            if tube.loaded.is_none() {
                return (tube.index, m.line(tx::TUBE_EMPTY, &[&head]), false);
            }
            let same = reference.is_some_and(|r| r.stern == tube.stern && r.loaded == tube.loaded);
            let solution = tube.solution.or(t.solution.filter(|_| same));
            match solution {
                Some(s) => {
                    let offset = salvo_offset(t, &salvo_tubes, tube.index);
                    let (flag, ok) = solution_flag(&s);
                    (
                        tube.index,
                        format!(
                            "{head} {name:<7} {:+6.1} {:>4.0}s {}",
                            wrap_pi(s.gyro + offset).to_degrees(),
                            s.run_time,
                            m.text(flag)
                        ),
                        ok,
                    )
                }
                None if same || tube.torpedo_speed.is_some() => (
                    tube.index,
                    m.line(tx::TUBE_NO_SOLUTION, &[&head, &format!("{name:<7}")]),
                    false,
                ),
                None => (
                    tube.index,
                    m.line(tx::TUBE_SELECT, &[&head, &format!("{name:<7}")]),
                    false,
                ),
            }
        })
        .collect()
}

/// The fan offset of a salvo tube (as the simulation fires it).
fn salvo_offset(t: &TdcView, salvo: &[u8], tube: u8) -> f64 {
    let n = salvo.len();
    match salvo.iter().position(|&s| s == tube) {
        Some(i) if n > 1 => t.tdc.spread * (i as f64 / (n - 1) as f64 - 0.5),
        _ => 0.0,
    }
}

/// Draws the notepad and TDC panel with its right edge at `right`, top at `top`; returns
/// its buttons.
pub fn draw_panel(
    c: &mut OverlayCanvas,
    input: &PanelInput<'_>,
    right: i32,
    top: i32,
    scale: u32,
) -> Vec<Button> {
    let w = panel_width(scale);
    let x = right - w;
    let Some(player) = input.snap.player.as_ref() else {
        return Vec::new();
    };
    // Height is known after writing; draw the background first with a generous estimate.
    let rows = 23 + player.tubes.len() as i32;
    let line = (GLYPH * scale) as i32 + 9 * scale as i32;
    let h = rows * line + 12 * scale as i32;
    c.fill_rect(x, top, w as u32, h as u32, PANEL);
    let mut wr = Writer {
        c,
        x,
        y: top + 8 * scale as i32,
        w,
        scale,
        buttons: Vec::new(),
    };
    draw_notepad(&mut wr, input);
    let Some(t) = player.tdc else {
        wr.text(input.attack.messages.text(tx::NO_TDC), DIM);
        return wr.buttons;
    };
    draw_dials(&mut wr, input, &t);
    draw_patterns(&mut wr, player, &t, &input.attack.messages);
    draw_tubes(&mut wr, input, player, &t);
    wr.buttons
}

/// The notepad's rows: the identified ship, range, AOB, speed and the stadimeter, clock,
/// send and reset buttons.
fn draw_notepad(wr: &mut Writer<'_>, input: &PanelInput<'_>) {
    let note = &input.attack.notepad;
    let m = &input.attack.messages;
    wr.text(m.text(tx::NOTEPAD), TITLE);
    wr.buttons_right(&[(m.text(tx::MANUAL), AttackAction::BookToggle)]);
    wr.next();
    let ship = m.text(tx::SHIP_LABEL);
    let ship = match (note.ship.and_then(|i| input.attack.book.get(i)), note.mast) {
        (Some(p), Some(h)) => format!("{ship} {} ({} {h:.1} m)", p.class, m.text(tx::MAST_LABEL)),
        (None, Some(h)) => format!("{ship} ? ({} {h:.1} m)", m.text(tx::MAST_LABEL)),
        _ => format!("{ship} -"),
    };
    wr.text(&ship, TEXT);
    wr.next();
    let r = note.range.map_or("-".into(), range_text);
    wr.text(&format!("{} {r}", m.text(tx::RANGE_LABEL)), TEXT);
    wr.buttons_right(&[
        ("-", AttackAction::StepRange(-100.0)),
        ("+", AttackAction::StepRange(100.0)),
    ]);
    wr.next();
    let a = note.aob.map_or("-".into(), aob_text);
    wr.text(&format!("{} {a}", m.text(tx::AOB_LABEL)), TEXT);
    wr.buttons_right(&[
        ("-", AttackAction::StepAob(-5f64.to_radians())),
        ("+", AttackAction::StepAob(5f64.to_radians())),
        ("P/S", AttackAction::FlipAobSide),
    ]);
    wr.next();
    let s = note
        .speed
        .map_or("-".into(), |s| format!("{:.1} kn", s * MS_TO_KNOTS));
    wr.text(&format!("{} {s}", m.text(tx::SPEED_LABEL)), TEXT);
    wr.buttons_right(&[
        ("-", AttackAction::StepSpeed(-0.5 / MS_TO_KNOTS)),
        ("+", AttackAction::StepSpeed(0.5 / MS_TO_KNOTS)),
    ]);
    wr.next();
    let clock = m.text(if note.clock_running() {
        tx::CLOCK_STOP
    } else {
        tx::CLOCK
    });
    wr.buttons_left(&[
        (m.text(tx::STADI), AttackAction::StadimeterStart),
        (clock, AttackAction::Clock),
        (m.text(tx::SEND), AttackAction::Send),
        ("X", AttackAction::Reset),
    ]);
    wr.next();
    wr.next();
}

/// The TDC's dials: lock, bearing and range, AOB and speed, the torpedo settings, salvo
/// and spread.
fn draw_dials(wr: &mut Writer<'_>, input: &PanelInput<'_>, t: &TdcView) {
    let snap = input.snap;
    let m = &input.attack.messages;
    let lock = t
        .tdc
        .lock
        .and_then(|id| snap.units.get(id.index()))
        .map_or(m.text(tx::NO_LOCK).to_string(), |u| {
            m.line(tx::LOCKED_ON, &[&u.name])
        });
    wr.text(&format!("TDC  {lock}"), TITLE);
    wr.next();
    let bearing = format!("{:05.1}", compass_degrees(t.tdc.bearing));
    let range = format!("{:.1}", t.tdc.range / 100.0);
    wr.text(&m.line(tx::TDC_BEARING, &[&bearing, &range]), TEXT);
    wr.next();
    let speed = format!("{:.1}", t.tdc.target_speed * MS_TO_KNOTS);
    wr.text(&m.line(tx::TDC_AOB, &[&aob_text(t.aob), &speed]), TEXT);
    wr.next();
    let torpedo = t
        .torpedo_speed
        .map_or("-".to_string(), |v| format!("{:.0} kn", v * MS_TO_KNOTS));
    let setting = (input.fire.speed + 1).to_string();
    let depth = format!("{:.0}", t.tdc.depth);
    wr.text(
        &m.line(tx::TDC_TORPEDO, &[&torpedo, &setting, &depth]),
        TEXT,
    );
    wr.next();
    let pistol = format!(
        "{} {}",
        m.text(tx::PISTOL),
        m.text(if t.tdc.pistol == Pistol::Impact {
            tx::PISTOL_IMPACT
        } else {
            tx::PISTOL_MAGNETIC
        })
    );
    wr.buttons_left(&[
        (m.text(tx::SPD), AttackAction::NextSpeedSetting),
        (m.text(tx::DEPTH_UP), AttackAction::StepDepth(-1.0)),
        (m.text(tx::DEPTH_DOWN), AttackAction::StepDepth(1.0)),
        (&pistol, AttackAction::TogglePistol),
    ]);
    wr.next();
    let mode = m.text(if t.tdc.salvo { tx::SALVO } else { tx::SINGLE });
    let spread = format!("{:.0}", t.tdc.spread.to_degrees());
    wr.text(&m.line(tx::SPREAD_LINE, &[mode, &spread]), TEXT);
    wr.buttons_right(&[
        ("S/S", AttackAction::Salvo(!t.tdc.salvo)),
        ("-", AttackAction::StepSpread(-1f64.to_radians())),
        ("+", AttackAction::StepSpread(1f64.to_radians())),
    ]);
    wr.next();
}

/// The pattern dials: only while a FaT or LuT torpedo is loaded (the LuT row for LuT only).
fn draw_patterns(wr: &mut Writer<'_>, player: &PlayerView, t: &TdcView, m: &Messages) {
    let guidance = |g: GuidanceKind| player.tubes.iter().any(|t| t.guidance == Some(g));
    let (fat, lut) = (guidance(GuidanceKind::Fat), guidance(GuidanceKind::Lut));
    let p = t.tdc.pattern;
    if fat || lut {
        let auto = || m.text(tx::AUTO).to_string();
        let run = p.straight_run.map_or_else(auto, |r| format!("{r:.0} m"));
        let leg = p.leg.map_or_else(auto, |l| format!("{l:.0} m"));
        let side = if p.starboard { "S" } else { "P" };
        wr.text(&m.line(tx::PATTERN_LINE, &[&run, &leg, side]), DIM);
        wr.next();
        wr.buttons_left(&[
            ("R-", AttackAction::StepStraightRun(-100.0)),
            ("R+", AttackAction::StepStraightRun(100.0)),
            ("RA", AttackAction::StraightRunAuto),
            ("L-", AttackAction::StepLeg(-100.0)),
            ("L+", AttackAction::StepLeg(100.0)),
            ("LA", AttackAction::LegAuto),
            ("P/S", AttackAction::TogglePatternSide),
        ]);
        wr.next();
    }
    if lut {
        let gyro = format!("{:+.0}", p.second_gyro.to_degrees());
        let angle = format!("{:.0}", p.angle.to_degrees());
        wr.text(&m.line(tx::LUT_LINE, &[&gyro, &angle]), DIM);
        wr.buttons_right(&[
            ("G-", AttackAction::StepSecondGyro(-5f64.to_radians())),
            ("G+", AttackAction::StepSecondGyro(5f64.to_radians())),
            ("A-", AttackAction::StepPatternAngle(-5f64.to_radians())),
            ("A+", AttackAction::StepPatternAngle(5f64.to_radians())),
        ]);
        wr.next();
    }
}

/// The tube rows (a click selects in single mode, adds or removes in salvo mode), the
/// reference tube's solution, the salvo in progress, LOCK and FIRE.
fn draw_tubes(wr: &mut Writer<'_>, input: &PanelInput<'_>, player: &PlayerView, t: &TdcView) {
    let (x, w, line, scale) = (wr.x, wr.w, wr.line_h(), wr.scale);
    let m = &input.attack.messages;
    wr.text(m.text(tx::TUBE_HEADER), DIM);
    wr.next();
    for (index, text, ok) in tube_rows(player, t, input.fire, m) {
        let color = if ok { GOOD } else { TEXT };
        let row_y = wr.y - 3 * scale as i32;
        wr.text(&text, color);
        wr.buttons.push(Button {
            x,
            y: row_y,
            w,
            h: line,
            action: if t.tdc.salvo {
                AttackAction::ToggleSalvoTube(index)
            } else {
                AttackAction::Tube(index)
            },
        });
        wr.next();
    }
    // Solution summary of the reference tube (the gyro angle indicator).
    let summary = match t.solution {
        Some(s) => {
            let (flag, ok) = solution_flag(&s);
            let gyro = format!("{:+06.1}", s.gyro.to_degrees());
            let time = format!("{:.0}", s.run_time);
            (
                m.line(tx::GYRO_SUMMARY, &[&gyro, &time, m.text(flag)]),
                if ok { GOOD } else { WARN },
            )
        }
        None if t.torpedo_speed.is_none() => (m.text(tx::GYRO_NOT_READY).into(), WARN),
        None => (m.text(tx::GYRO_NO_SOLUTION).into(), WARN),
    };
    wr.text(&summary.0, summary.1);
    wr.next();
    if player.salvo_pending > 0 {
        let left = player.salvo_pending.to_string();
        wr.text(&m.line(tx::SALVO_GOING, &[&left]), WARN);
        wr.next();
    }
    let locked = t.tdc.lock.is_some();
    wr.buttons_left(&[
        (
            m.text(if locked { tx::UNLOCK } else { tx::LOCK }),
            AttackAction::ToggleLock,
        ),
        (m.text(tx::FIRE), AttackAction::Fire),
    ]);
    wr.next();
}
