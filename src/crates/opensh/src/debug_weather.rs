//! The debug panel for weather and time (`documentation/game/debug-panel.md`): a small
//! overlay of our own, opened with Ctrl+F9 when the game runs with `--debug`, that shows
//! the weather and the mission clock and steps them through the simulation's debug orders
//! (`opensh_sim::debug`), so the picture, the sensors, the sound and saves all follow.
//!
//! This module holds the panel's state, its keys and its text; `window/debug_weather.rs`
//! wires it into the game.

use opensh_core::astro::{
    Horizon, JulianDay, Observer, Refraction, SunEvents, UtcDateTime, sun_events, sun_horizontal,
};
use opensh_core::coords::{GeoPos, WorldPos};
use opensh_render::overlay::{GLYPH, OverlayCanvas};
use opensh_sim::Snapshot;
use opensh_sim::debug::DebugCommand;
use opensh_sim::weather::{HeldWeather, WeatherView, held::DEBUG_MAX_WIND};
use winit::keyboard::KeyCode;

use crate::session::MissionInfo;

/// Wind step of the panel (m/s).
pub const WIND_STEP: f64 = 1.0;
/// Wind heading step of the panel (degrees).
pub const HEADING_STEP: f64 = 15.0;

/// What a key did to the panel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum KeyResult {
    /// Not the panel's key: the game handles it.
    Pass,
    /// Taken by the panel (it changed what it shows).
    Taken,
    /// Taken, and this order goes to the simulation.
    Order(DebugCommand),
}

/// A fixed time of day the panel jumps to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimePreset {
    /// Sunrise of the local day (the sun's upper limb on the horizon).
    Dawn,
    /// Local mean noon.
    Noon,
    /// Sunset of the local day.
    Dusk,
    /// Local mean midnight at the start of the day.
    Midnight,
}

/// What the panel reads of the game now.
#[derive(Debug, Clone, Copy)]
pub struct PanelContext<'a> {
    /// The weather (None: the scenario has none).
    pub weather: Option<&'a WeatherView>,
    /// The mission clock now (the HUD's).
    pub clock: UtcDateTime,
    /// The same instant in UT (sun and moon).
    pub ut: JulianDay,
    /// The boat's (else the mission origin's) latitude and longitude, degrees.
    pub lat_lon: (f64, f64),
    /// The clock's label (`UTC`, `UTC+1`).
    pub clock_label: &'a str,
    /// Seconds the clock is moved by now.
    pub shift_s: i64,
}

impl<'a> PanelContext<'a> {
    /// The context of snapshot `snap` (whose tick is `seconds`) under `info` (already
    /// following the snapshot's clock shift, [`DebugPanel::follow_clock`]).
    pub fn of(snap: &'a Snapshot, info: &MissionInfo, label: &'a str) -> Self {
        let seconds = snap.tick.seconds();
        let (lat, lon) = info.origin_lat_lon;
        let origin = WorldPos::from_geo(GeoPos::new(lon, lat, 0.0));
        let at = snap
            .player
            .as_ref()
            .and_then(|p| snap.unit(p.id))
            .map_or(glam::DVec3::ZERO, |u| u.position);
        let geo = origin.offset(at).to_geo();
        Self {
            weather: snap.weather.as_ref(),
            clock: info.time_at(seconds),
            ut: info.julian_at(seconds),
            lat_lon: (geo.lat, geo.lon),
            clock_label: label,
            shift_s: snap.clock_shift_s,
        }
    }
}

/// The panel's state.
#[derive(Debug, Clone)]
pub struct DebugPanel {
    /// The panel may open (`--debug`).
    pub enabled: bool,
    /// The panel is shown and takes its keys.
    pub open: bool,
    /// Digits typed for a new time (`G`, then `HHMM`, Enter).
    entry: Option<String>,
    /// The mission start before any debug shift.
    base_start: UtcDateTime,
    /// `R` asked for the changed data to be reloaded now (`crate::hot_reload`; taken by
    /// [`Self::take_reload_request`]).
    reload_asked: bool,
    /// The clock shift the game's mission clock follows now.
    applied_shift: i64,
}

impl DebugPanel {
    /// The panel of a mission whose clock starts at `info.start` (unshifted).
    pub fn new(enabled: bool, info: &MissionInfo) -> Self {
        Self {
            enabled,
            open: false,
            entry: None,
            base_start: info.start,
            applied_shift: 0,
            reload_asked: false,
        }
    }

    /// Moves `info`'s start by the simulation's clock shift `shift_s` (so every clock
    /// reading `info` follows); true if it changed.
    pub fn follow_clock(&mut self, info: &mut MissionInfo, shift_s: i64) -> bool {
        if shift_s == self.applied_shift {
            return false;
        }
        self.applied_shift = shift_s;
        info.start = self.base_start.julian_day().add_seconds(shift_s).to_utc();
        true
    }

    /// A key press (`shift`, `ctrl` held) with the game in `ctx`.
    pub fn key(&mut self, code: KeyCode, shift: bool, ctrl: bool, ctx: &PanelContext) -> KeyResult {
        if !self.enabled {
            return KeyResult::Pass;
        }
        if code == KeyCode::F9 && ctrl && !shift {
            self.open = !self.open;
            self.entry = None;
            return KeyResult::Taken;
        }
        if !self.open || ctrl {
            return KeyResult::Pass;
        }
        if self.entry.is_some() {
            return self.entry_key(code, ctx);
        }
        let sign = if shift { -1 } else { 1 };
        let clock = |s: i64| KeyResult::Order(DebugCommand::ShiftClock(s * sign));
        match code {
            KeyCode::Escape => {
                self.open = false;
                KeyResult::Taken
            }
            KeyCode::KeyN => KeyResult::Order(DebugCommand::HoldWeather(None)),
            KeyCode::KeyW | KeyCode::KeyH | KeyCode::KeyC | KeyCode::KeyP | KeyCode::KeyF => {
                match ctx.weather {
                    Some(w) => KeyResult::Order(DebugCommand::HoldWeather(Some(step_weather(
                        start_values(w),
                        code,
                        sign,
                    )))),
                    None => KeyResult::Taken,
                }
            }
            KeyCode::KeyM => clock(600),
            KeyCode::KeyT => clock(3600),
            KeyCode::KeyD => clock(86_400),
            KeyCode::KeyO => {
                KeyResult::Order(DebugCommand::ShiftClock(month_shift(ctx.clock, sign)))
            }
            KeyCode::Digit1 => preset(ctx, TimePreset::Dawn),
            KeyCode::Digit2 => preset(ctx, TimePreset::Noon),
            KeyCode::Digit3 => preset(ctx, TimePreset::Dusk),
            KeyCode::Digit4 => preset(ctx, TimePreset::Midnight),
            KeyCode::KeyG => {
                self.entry = Some(String::new());
                KeyResult::Taken
            }
            KeyCode::KeyR => {
                self.reload_asked = true;
                KeyResult::Taken
            }
            _ => KeyResult::Pass,
        }
    }

    /// Whether `R` asked for the changed data to be reloaded now since the last call (the
    /// window's hot reload takes it, `crate::hot_reload`).
    pub fn take_reload_request(&mut self) -> bool {
        std::mem::take(&mut self.reload_asked)
    }

    /// A key while typing a time: digits, Backspace, Enter (apply), Escape (cancel).
    fn entry_key(&mut self, code: KeyCode, ctx: &PanelContext) -> KeyResult {
        let entry = self.entry.get_or_insert_with(String::new);
        if let Some(d) = digit(code) {
            if entry.len() < 4 {
                entry.push(d);
            }
            return KeyResult::Taken;
        }
        match code {
            KeyCode::Backspace => {
                entry.pop();
                KeyResult::Taken
            }
            KeyCode::Escape => {
                self.entry = None;
                KeyResult::Taken
            }
            KeyCode::Enter | KeyCode::NumpadEnter => {
                let typed = self.entry.take().unwrap_or_default();
                match parse_hhmm(&typed).and_then(|(h, m)| time_shift(ctx.clock, h, m)) {
                    Some(s) => KeyResult::Order(DebugCommand::ShiftClock(s)),
                    None => KeyResult::Taken,
                }
            }
            // Everything else is swallowed while typing.
            _ => KeyResult::Taken,
        }
    }

    /// The panel's lines (first: the title).
    pub fn lines(&self, ctx: &PanelContext) -> Vec<String> {
        let c = ctx.clock;
        let mut out = vec!["DEBUG: WEATHER AND TIME   (Ctrl+F9 / Esc close)".to_string()];
        let (lat, lon) = ctx.lat_lon;
        let sun = sun_horizontal(ctx.ut, &Observer::sea_level(lat, lon), Refraction::Standard);
        out.push(format!(
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02} {}  shift {}  sun {:+.1} deg",
            c.year,
            c.month,
            c.day,
            c.hour,
            c.minute,
            c.second.floor() as u32,
            ctx.clock_label,
            format_shift(ctx.shift_s),
            sun.elevation_deg,
        ));
        match &self.entry {
            Some(e) => out.push(format!("Set time (HHMM, Enter): {e}_")),
            None => out.push(String::new()),
        }
        match ctx.weather {
            None => out.push("No weather in this scenario".into()),
            Some(w) => {
                let held = w.held.is_some();
                let v = start_values(w);
                out.push(format!(
                    "Weather: {}",
                    if held { "HELD (N: natural)" } else { "natural" }
                ));
                out.push(format!(
                    "W wind     {:4.1} m/s   H heading {:3.0} deg",
                    w.conditions.wind_speed, w.conditions.wind_heading_deg
                ));
                out.push(format!(
                    "C clouds   {} ({})",
                    v.clouds,
                    cloud_name(v.clouds)
                ));
                out.push(format!(
                    "P precip   {}",
                    precip_name(
                        v.precip,
                        v.snow || w.precipitation == opensh_core::visibility::Precipitation::Snow
                    )
                ));
                out.push(format!(
                    "F fog      {} (fog visibility {:.1} km)",
                    v.fog,
                    w.conditions.fog_visibility_m / 1000.0
                ));
                out.push(format!(
                    "Visibility {:.1} km   cover {:.2}",
                    w.visibility_m / 1000.0,
                    w.conditions.cloud_cover
                ));
            }
        }
        out.push("Shift steps back. T hour  M 10 min  D day  O month".into());
        out.push("1 dawn  2 noon  3 dusk  4 midnight  G type HH:MM".into());
        out.push("R reload the changed data now".into());
        out
    }

    /// Draws the panel at the top left of `c` (font scale `scale`); returns the y below it.
    pub fn draw(&self, c: &mut OverlayCanvas, ctx: &PanelContext, scale: u32) -> i32 {
        let lines = self.lines(ctx);
        let s = scale.max(1);
        let cell = (GLYPH * s) as i32;
        let line = cell + 3 * s as i32;
        let pad = 6 * s as i32;
        let cols = lines.iter().map(|l| l.len()).max().unwrap_or(0) as i32;
        let (x, y) = (8 * s as i32, 8 * s as i32);
        let w = cols * cell + 2 * pad;
        let h = lines.len() as i32 * line + 2 * pad;
        c.fill_rect(x, y, w.max(0) as u32, h.max(0) as u32, [0, 0, 0, 190]);
        for (i, text) in lines.iter().enumerate() {
            let color = if i == 0 {
                [255, 210, 90, 255]
            } else {
                [230, 230, 230, 255]
            };
            c.text(x + pad, y + pad + i as i32 * line, text, color, s);
        }
        y + h
    }
}

/// The values the panel steps from: the held ones, else the nearest of the weather now.
pub fn start_values(w: &WeatherView) -> HeldWeather {
    w.held
        .unwrap_or_else(|| HeldWeather::of_conditions(&w.conditions, w.precipitation))
}

/// One step of an item (`W` wind, `H` heading, `C` clouds, `P` precipitation, `F` fog;
/// `sign` −1 steps back). Levels wrap around; the wind stops at 0 and
/// [`DEBUG_MAX_WIND`].
pub fn step_weather(v: HeldWeather, code: KeyCode, sign: i64) -> HeldWeather {
    let wrap = |x: i64, n: i64| (x + sign).rem_euclid(n);
    let mut v = v;
    match code {
        KeyCode::KeyW => {
            v.wind_speed = (v.wind_speed + WIND_STEP * sign as f64).clamp(0.0, DEBUG_MAX_WIND)
        }
        KeyCode::KeyH => {
            v.wind_heading_deg = (v.wind_heading_deg + HEADING_STEP * sign as f64).rem_euclid(360.0)
        }
        KeyCode::KeyC => v.clouds = wrap(v.clouds, 3),
        KeyCode::KeyF => v.fog = wrap(v.fog, 4),
        KeyCode::KeyP => {
            // none, rain light, rain heavy, snow light, snow heavy.
            let i = match (v.precip, v.snow) {
                (0, _) => 0,
                (p, false) => p,
                (p, true) => p + 2,
            };
            let i = wrap(i, 5);
            (v.precip, v.snow) = match i {
                0 => (0, false),
                1 | 2 => (i, false),
                _ => (i - 2, true),
            };
        }
        _ => {}
    }
    v.clean()
}

/// Seconds from `now` to `target` (whole seconds).
fn seconds_between(now: UtcDateTime, target: UtcDateTime) -> i64 {
    ((target.julian_day().0 - now.julian_day().0) * 86_400.0).round() as i64
}

/// The shift to the same day of the next (`sign` 1) or previous month at the same time
/// (the day kept within the month's length).
pub fn month_shift(now: UtcDateTime, sign: i64) -> i64 {
    let m = i64::from(now.month) - 1 + sign;
    let year = now.year + m.div_euclid(12) as i32;
    let month = (m.rem_euclid(12) + 1) as u8;
    let target = (1..=now.day)
        .rev()
        .find_map(|d| UtcDateTime::new(year, month, d, now.hour, now.minute, now.second));
    target.map_or(0, |t| seconds_between(now, t))
}

/// The shift to `hour`:`minute`:00 of the same day.
pub fn time_shift(now: UtcDateTime, hour: u8, minute: u8) -> Option<i64> {
    let t = UtcDateTime::new(now.year, now.month, now.day, hour, minute, 0.0)?;
    Some(seconds_between(now, t))
}

/// `HHMM` (or `H`, `HH`, `HMM`) as hour and minute.
pub fn parse_hhmm(s: &str) -> Option<(u8, u8)> {
    let (h, m) = match s.len() {
        1 | 2 => (s, "0"),
        3 => s.split_at(1),
        4 => s.split_at(2),
        _ => return None,
    };
    let (h, m) = (h.parse::<u8>().ok()?, m.parse::<u8>().ok()?);
    (h < 24 && m < 60).then_some((h, m))
}

/// The shift to a preset of the local day at the boat (sun events by
/// `opensh_core::astro::sun_events`; polar day or night: noon ∓ 6 h).
pub fn preset_shift(ctx: &PanelContext, preset: TimePreset) -> i64 {
    let (lat, lon) = ctx.lat_lon;
    let local = ctx.ut.add_days(lon / 360.0).to_utc();
    let Some(day) = UtcDateTime::midnight(local.year, local.month, local.day) else {
        return 0;
    };
    let midnight = day.julian_day().add_days(-lon / 360.0);
    let noon = midnight.add_days(0.5);
    let observer = Observer::sea_level(lat, lon);
    let (rise, set) = match sun_events(day, &observer, Horizon::Sunrise) {
        SunEvents::Crossings { rise, set } => (rise, set),
        _ => (None, None),
    };
    let target = match preset {
        TimePreset::Dawn => rise.unwrap_or(noon.add_days(-0.25)),
        TimePreset::Noon => noon,
        TimePreset::Dusk => set.unwrap_or(noon.add_days(0.25)),
        TimePreset::Midnight => midnight,
    };
    ((target.0 - ctx.ut.0) * 86_400.0).round() as i64
}

fn preset(ctx: &PanelContext, p: TimePreset) -> KeyResult {
    KeyResult::Order(DebugCommand::ShiftClock(preset_shift(ctx, p)))
}

fn digit(code: KeyCode) -> Option<char> {
    Some(match code {
        KeyCode::Digit0 | KeyCode::Numpad0 => '0',
        KeyCode::Digit1 | KeyCode::Numpad1 => '1',
        KeyCode::Digit2 | KeyCode::Numpad2 => '2',
        KeyCode::Digit3 | KeyCode::Numpad3 => '3',
        KeyCode::Digit4 | KeyCode::Numpad4 => '4',
        KeyCode::Digit5 | KeyCode::Numpad5 => '5',
        KeyCode::Digit6 | KeyCode::Numpad6 => '6',
        KeyCode::Digit7 | KeyCode::Numpad7 => '7',
        KeyCode::Digit8 | KeyCode::Numpad8 => '8',
        KeyCode::Digit9 | KeyCode::Numpad9 => '9',
        _ => return None,
    })
}

fn format_shift(s: i64) -> String {
    let sign = if s < 0 { '-' } else { '+' };
    let a = s.unsigned_abs();
    let (d, h, m) = (a / 86_400, a % 86_400 / 3600, a % 3600 / 60);
    if d > 0 {
        format!("{sign}{d}d{h:02}h{m:02}m")
    } else {
        format!("{sign}{h}h{m:02}m")
    }
}

fn cloud_name(c: i64) -> &'static str {
    match c {
        0 => "clear",
        1 => "partly",
        _ => "overcast",
    }
}

fn precip_name(p: i64, snow: bool) -> &'static str {
    match (p, snow) {
        (0, _) => "none",
        (1, false) => "rain, light",
        (_, false) => "rain, heavy",
        (1, true) => "snow, light",
        (_, true) => "snow, heavy",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(y: i32, mo: u8, d: u8, h: u8, mi: u8) -> UtcDateTime {
        UtcDateTime::new(y, mo, d, h, mi, 0.0).unwrap()
    }

    #[test]
    fn clock_steps() {
        assert_eq!(parse_hhmm("0630"), Some((6, 30)));
        assert_eq!(parse_hhmm("7"), Some((7, 0)));
        assert_eq!(parse_hhmm("2460"), None);
        assert_eq!(
            time_shift(t(1941, 6, 1, 12, 0), 6, 30),
            Some(-(5 * 3600 + 1800))
        );
        // 31 January + 1 month: 28 February (1941 is a common year).
        assert_eq!(month_shift(t(1941, 1, 31, 12, 0), 1), 28 * 86_400);
        assert_eq!(month_shift(t(1941, 1, 15, 12, 0), -1), -31 * 86_400);
        assert_eq!(format_shift(-5400), "-1h30m");
    }

    #[test]
    fn weather_steps_wrap_and_clamp() {
        let v = HeldWeather {
            wind_speed: 20.0,
            ..HeldWeather::default()
        };
        assert_eq!(step_weather(v, KeyCode::KeyW, 1).wind_speed, 20.0);
        assert_eq!(step_weather(v, KeyCode::KeyC, -1).clouds, 2);
        let mut p = v;
        let mut seen = Vec::new();
        for _ in 0..5 {
            p = step_weather(p, KeyCode::KeyP, 1);
            seen.push((p.precip, p.snow));
        }
        assert_eq!(
            seen,
            [(1, false), (2, false), (1, true), (2, true), (0, false)]
        );
    }

    #[test]
    fn presets_find_the_sun() {
        let info_start = t(1941, 6, 1, 15, 0);
        let ctx = PanelContext {
            weather: None,
            clock: info_start,
            ut: info_start.julian_day(),
            lat_lon: (50.0, -20.0),
            clock_label: "UTC",
            shift_s: 0,
        };
        let observer = Observer::sea_level(50.0, -20.0);
        let elev = |p| {
            let jd = ctx.ut.add_seconds(preset_shift(&ctx, p));
            sun_horizontal(jd, &observer, Refraction::None).elevation_deg
        };
        assert!(elev(TimePreset::Noon) > 55.0);
        assert!(elev(TimePreset::Midnight) < -10.0);
        assert!(elev(TimePreset::Dawn).abs() < 1.0);
        assert!(elev(TimePreset::Dusk).abs() < 1.0);
    }
}
