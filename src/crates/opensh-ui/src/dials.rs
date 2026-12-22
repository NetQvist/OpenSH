//! Dial definitions (`data/Menu/cfg/Dials.cfg`, `notes/formats/menu-ini/README.md`, "Dials"):
//! which layout item is a dial's needle and how a value maps to its angle.
//!
//! Each `[Dial<k>]` names the needle item (`CrtVal`, a `Display=5` bitmap that turns
//! about its centre), the dial group (`Dial`), an optional second needle for a new value
//! (`NewVal`, 0 = none), the screen angle range `DialVal=a0,a1` (degrees, clockwise) and the
//! value range `RealVal=v0,v1`; the value maps linearly between them. `Cmd` is the
//! command a drag sends. `Logarithmic=f` (the TDC range) bends the share `t` of the value
//! range to `ln(t f + 1) / ln(f + 1)` (the HUD applies it when it maps values to faces).

use opensh_formats::ini::{Comments, Ini, parse_bool, parse_f64, split_list};
use opensh_formats::menu::ItemId;
use opensh_vfs::Vfs;

/// The dial configuration file.
pub const DIALS_PATH: &str = "data/Menu/cfg/Dials.cfg";

/// One dial.
#[derive(Debug, Clone, PartialEq)]
pub struct DialDef {
    /// `Name`.
    pub name: String,
    /// `Type` number.
    pub kind: i64,
    /// `Cmd`: the command a drag sends (empty for display-only dials).
    pub command: String,
    /// `Dial`: the dial's group (as stored, e.g. `0x3B0600FF`).
    pub dial: ItemId,
    /// `CrtVal`: the needle showing the current value.
    pub needle: ItemId,
    /// `NewVal`: a second needle for an ordered value, if any.
    pub new_needle: Option<ItemId>,
    /// `DialVal`: screen angles in degrees for the two ends of the range.
    pub angles: (f32, f32),
    /// `RealVal`: values at the two ends.
    pub values: (f32, f32),
    /// `CmdOnDrag`: the command goes out while dragging (else on release).
    pub drag: bool,
    /// `RelativeDrag`: a drag turns the needle by the pointer's turn (the range dial).
    pub relative: bool,
    /// `Circular` (default yes). `No` (the fuel marker) moves the needle in a straight
    /// line: `DialVal` are then the needle's bottom edge in canvas pixels below the top of
    /// its group for the two ends (Likely: at rest the stock marker sits at the full end).
    pub circular: bool,
    /// `Logarithmic` factor, if set (see the module docs).
    pub logarithmic: Option<f32>,
    /// `SndStep` and `SndList`: the sound the dial makes while it turns.
    pub sound: DialSound,
}

/// The sound a dial makes while it turns (`SndStep`, `SndList` of `Dials.cfg`): one sound
/// of the table each time the value passes a multiple of the step; which sound by the
/// value the dial is turned to.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DialSound {
    /// `SndStep`: a sound each time the value passes a multiple of this (none: silent).
    pub step: Option<f32>,
    /// `SndList`: sound-table names with the highest value each one is used up to (the
    /// first entry whose limit reaches the value; the last one beyond them all).
    pub list: Vec<(String, f32)>,
}

impl DialSound {
    /// Reads `SndStep` and `SndList=<count>,<name>,<limit>,<name>,<limit>...`.
    pub fn parse(step: Option<&str>, list: Option<&str>) -> DialSound {
        let step = step
            .and_then(parse_f64)
            .map(|v| v as f32)
            .filter(|v| *v > 0.0);
        let list = list.map(split_list).unwrap_or_default();
        let count = list
            .first()
            .and_then(|c| c.parse::<usize>().ok())
            .unwrap_or(0);
        let entries = (0..count)
            .filter_map(|i| {
                let name = list.get(1 + 2 * i)?.trim();
                let limit = parse_f64(list.get(2 + 2 * i)?)? as f32;
                (!name.is_empty()).then(|| (name.to_string(), limit))
            })
            .collect();
        DialSound {
            step,
            list: entries,
        }
    }

    /// The sound for a turn from `from` to `to` (values of the dial): one when the move
    /// passes a multiple of the step, picked by the multiple passed.
    pub fn turned(&self, from: f32, to: f32) -> Option<&str> {
        let step = self.step?;
        if (from / step).floor() as i64 == (to / step).floor() as i64 {
            return None;
        }
        self.at((to / step).round() * step)
    }

    /// The sound the dial makes at `value`.
    pub fn at(&self, value: f32) -> Option<&str> {
        let hit = self
            .list
            .iter()
            .find(|(_, limit)| value <= *limit + 1e-3)
            .or(self.list.last())?;
        Some(hit.0.as_str())
    }
}

impl DialDef {
    /// A dial with a command and no `CmdOnDrag` (the boat's heading, rudder, depth, ...)
    /// sends its order on the press; the others send while dragging.
    pub fn acts_on_press(&self) -> bool {
        !self.command.is_empty() && !self.drag
    }

    /// The angle range, start to end. A circular dial whose end angle is below its start
    /// turns clockwise through 0 (the throttle's `DialVal=45,-15` spans 300°: the
    /// telegraph face's dividers sit at 45° + 30° k, Likely).
    pub fn sweep(&self) -> (f32, f32) {
        let (a0, a1) = self.angles;
        if self.circular && a1 < a0 {
            (a0, a1 + 360.0)
        } else {
            (a0, a1)
        }
    }

    /// The needle angle (degrees, clockwise from the bitmap's own orientation) for a
    /// value, clamped to the range.
    pub fn angle(&self, value: f32) -> f32 {
        let (v0, v1) = self.values;
        let (a0, a1) = self.sweep();
        let t = if (v1 - v0).abs() < f32::EPSILON {
            0.0
        } else {
            ((value - v0) / (v1 - v0)).clamp(0.0, 1.0)
        };
        a0 + (a1 - a0) * t
    }

    /// The value for a needle angle (inverse of [`DialDef::angle`], clamped). Angles a
    /// full turn away count (a pointer at -90° on a dial running 20°..340° is 270°); in the gap
    /// of a circular dial the nearer end counts.
    pub fn value(&self, angle: f32) -> f32 {
        let (a0, a1) = self.sweep();
        let (lo, hi) = (a0.min(a1), a0.max(a1));
        let in_gap = |a: f32| {
            if !self.circular {
                return a;
            }
            // Past the high end by up to half the gap, else short of the low one.
            let past = (a - hi).rem_euclid(360.0);
            if past <= (360.0 - (hi - lo)) / 2.0 {
                hi
            } else {
                lo
            }
        };
        let angle = [angle, angle + 360.0, angle - 360.0]
            .into_iter()
            .find(|a| (lo..=hi).contains(a))
            .unwrap_or_else(|| in_gap(angle));
        let t = if (a1 - a0).abs() < f32::EPSILON {
            0.0
        } else {
            ((angle - a0) / (a1 - a0)).clamp(0.0, 1.0)
        };
        self.values.0 + (self.values.1 - self.values.0) * t
    }
}

fn id(s: Option<&str>) -> Option<ItemId> {
    let s = s?.trim();
    let hex = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X"))?;
    u32::from_str_radix(hex, 16)
        .ok()
        .filter(|&v| v != 0)
        .map(ItemId)
}

fn pair(s: Option<&str>) -> Option<(f32, f32)> {
    let list = split_list(s?);
    Some((
        parse_f64(list.first()?)? as f32,
        parse_f64(list.get(1)?)? as f32,
    ))
}

/// Parses the dial file; sections without a needle or ranges are skipped.
pub fn parse(bytes: &[u8]) -> Vec<DialDef> {
    let ini = Ini::parse(bytes, Comments::Inline);
    ini.sections
        .iter()
        .filter(|s| {
            s.name.len() > 4 && s.name[..4].eq_ignore_ascii_case("dial") && s.name != "DIALS"
        })
        .filter_map(|s| {
            Some(DialDef {
                name: s.get("Name").unwrap_or("").to_string(),
                kind: s.get_i64("Type").unwrap_or(0),
                command: s.get("Cmd").unwrap_or("").to_string(),
                dial: id(s.get("Dial")).unwrap_or(ItemId(0)),
                needle: id(s.get("CrtVal"))?,
                new_needle: id(s.get("NewVal")),
                angles: pair(s.get("DialVal"))?,
                values: pair(s.get("RealVal"))?,
                drag: s.get("CmdOnDrag").and_then(parse_bool).unwrap_or(false),
                relative: s.get("RelativeDrag").and_then(parse_bool).unwrap_or(false),
                circular: s.get("Circular").and_then(parse_bool).unwrap_or(true),
                logarithmic: s.get_f64("Logarithmic").map(|v| v as f32),
                sound: DialSound::parse(s.get("SndStep"), s.get("SndList")),
            })
        })
        .collect()
}

/// Loads [`DIALS_PATH`] (empty when missing).
pub fn load(vfs: &Vfs) -> Vec<DialDef> {
    match vfs.read(DIALS_PATH) {
        Ok(bytes) => parse(&bytes),
        Err(e) => {
            tracing::debug!(%e, "ui: no dial definitions");
            Vec::new()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CFG: &str = "[DIALS]\r\nDialsNo=2\r\n\r\n[Dial0]\r\nName=Depth\r\nType=16; DEPTH\r\n\
        Cmd=Set_depth\r\nDial=0x3B0600FF\r\nCrtVal=0x3B060001\r\nNewVal=0x0\r\nDialVal=30,330\r\n\
        RealVal=0,25; meters\r\nCircular=Yes\r\nCmdOnDrag=Yes\r\n\r\n[Dial1]\r\nName=Broken\r\n";

    #[test]
    fn dial_sounds() {
        let s = DialSound::parse(Some("1"), Some("3,Snd.S,0.1,Snd.M,1.1,Snd.F,2"));
        assert_eq!(s.at(0.0), Some("Snd.S"));
        assert_eq!(s.at(1.0), Some("Snd.M"));
        assert_eq!(s.at(2.0), Some("Snd.F"));
        assert_eq!(s.at(9.0), Some("Snd.F"));
        assert_eq!(s.turned(0.4, 0.9), None, "no step passed");
        assert_eq!(s.turned(0.4, 1.2), Some("Snd.M"));
        assert_eq!(
            DialSound::parse(None, Some("1,A,360")).turned(0.0, 100.0),
            None
        );
    }

    #[test]
    fn parses_and_maps() {
        let d = parse(CFG.as_bytes());
        assert_eq!(d.len(), 1);
        let dial = &d[0];
        assert_eq!(dial.needle, ItemId(0x3B06_0001));
        assert_eq!(dial.new_needle, None);
        assert!(dial.drag);
        assert!(!dial.acts_on_press(), "CmdOnDrag dials send while dragging");
        let boat = DialDef {
            drag: false,
            ..dial.clone()
        };
        assert!(boat.acts_on_press());
        assert!(dial.circular && !dial.relative);
        assert_eq!(dial.angle(0.0), 30.0);
        assert_eq!(dial.angle(12.5), 180.0);
        assert_eq!(dial.angle(99.0), 330.0, "clamped");
        assert_eq!(dial.value(180.0), 12.5);
        // A clockwise sweep through 0 (the throttle).
        let throttle = DialDef {
            angles: (45.0, -15.0),
            values: (0.0, 10.0),
            ..dial.clone()
        };
        assert_eq!(throttle.sweep(), (45.0, 345.0));
        assert_eq!(throttle.angle(4.5), 180.0);
        assert_eq!(throttle.value(-30.0), 9.5);
        assert_eq!(throttle.value(60.0), 0.5);
        // The gap from flank (345°) to emergency astern (45°): each half its own end.
        assert_eq!(throttle.value(-10.0), 10.0);
        assert_eq!(throttle.value(350.0), 10.0);
        assert_eq!(throttle.value(14.0), 10.0);
        assert_eq!(throttle.value(16.0), 0.0);
        assert_eq!(throttle.value(40.0), 0.0);
        // A half-circle dial, pointed at just past its end.
        let spread = DialDef {
            angles: (0.0, 180.0),
            values: (0.0, 20.0),
            ..dial.clone()
        };
        assert_eq!(spread.value(-160.0), 20.0);
        assert_eq!(spread.value(-20.0), 0.0);
        // A straight one has no gap: clamped.
        let straight = DialDef {
            circular: false,
            ..spread
        };
        assert_eq!(straight.value(-160.0), 0.0);
    }
}
