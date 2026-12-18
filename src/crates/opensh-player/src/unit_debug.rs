//! The debug text of a unit (`documentation/game/debug.md`): what the 3D views' unit
//! labels, the unit list and the map reveal show of each unit, from the snapshot's
//! [`UnitView`] (name, class and side from the data) and the simulation's read-only
//! [`UnitDebug`]. Debug text is ours and English, like the debug panel's; it is no
//! knowledge of the crew.

use glam::DVec3;
use opensh_core::angle::compass_degrees;
use opensh_core::units::MS_TO_KNOTS;
use opensh_sim::debug_view::{UnitDebug, kind_label, side_label};
use opensh_sim::snapshot::UnitView;
use opensh_sim::{UnitId, UnitKind};

/// How much a label says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Detail {
    /// No labels.
    #[default]
    Off,
    /// Two lines: who, and what it does.
    Compact,
    /// Every line ([`lines`]).
    Detailed,
}

impl Detail {
    /// Off → compact → detailed → off (the toggle key).
    pub fn next(self) -> Self {
        match self {
            Self::Off => Self::Compact,
            Self::Compact => Self::Detailed,
            Self::Detailed => Self::Off,
        }
    }

    /// The settings file's word.
    pub fn key(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Compact => "Compact",
            Self::Detailed => "Detailed",
        }
    }

    /// A settings file's word (any case); `None` when unknown.
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "off" | "0" => Some(Self::Off),
            "compact" | "1" => Some(Self::Compact),
            "detailed" | "2" => Some(Self::Detailed),
            _ => None,
        }
    }
}

/// `m:ss` or `h:mm:ss`.
fn duration(seconds: f64) -> String {
    let s = seconds.max(0.0).round() as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s % 3600 / 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// A range as `850 m` or `12.4 km`.
pub fn range_text(metres: f64) -> String {
    if metres >= 1000.0 {
        format!("{:.1} km", metres / 1000.0)
    } else {
        format!("{metres:.0} m")
    }
}

/// The first line: name, class and id.
pub fn title(u: &UnitView) -> String {
    if u.class.is_empty() || u.class.as_ref() == u.name.as_ref() {
        format!("{} #{}", u.name, u.id.0)
    } else {
        format!("{} ({}) #{}", u.name, u.class, u.id.0)
    }
}

/// Side, kind, speed, heading and depth or altitude.
pub fn motion(u: &UnitView, d: Option<&UnitDebug>) -> String {
    let kind = d.map_or("", |d| kind_label(d.kind));
    let level = u.position.y - u.heave;
    let height = match u.kind {
        UnitKind::Aircraft => format!(" alt {level:.0} m"),
        UnitKind::Submarine | UnitKind::Torpedo if level < -1.0 => {
            format!(" depth {:.0} m", -level)
        }
        _ => String::new(),
    };
    format!(
        "{} {kind} {:.1} kn {:03.0}{height}",
        side_label(u.side),
        u.speed * MS_TO_KNOTS,
        compass_degrees(u.heading),
    )
}

/// What it does: the activity, its target and how it knows it, the attack run.
pub fn doing(d: &UnitDebug, name_of: &dyn Fn(UnitId) -> String) -> String {
    let mut s = d.activity.label().to_string();
    if let Some(t) = d.target {
        s += &format!(" > {} [{}]", name_of(t), d.target_senses.label());
    }
    if let Some(r) = d.run {
        s += &format!(" run {} #{}", r.label(), d.attacks);
    }
    s
}

/// What it knows of the player's boat, its alert.
pub fn awareness(d: &UnitDebug) -> Option<String> {
    let mut parts = Vec::new();
    if let Some(p) = d.player {
        let mut t = format!("player: {}", p.label());
        if d.player_senses.held() || d.player_senses.last_known.is_some() {
            t += &format!(" [{}]", d.player_senses.label());
        } else if let Some(s) = d.detect_in {
            t += &format!(" in ~{}", duration(s));
        }
        parts.push(t);
    }
    if let Some(a) = d.alerted_for {
        parts.push(format!("alert {}", duration(a)));
    }
    if d.alarm {
        parts.push("alarm".into());
    }
    (!parts.is_empty()).then(|| parts.join(" | "))
}

/// Hull, flooding, fires.
pub fn damage(d: &UnitDebug) -> Option<String> {
    let g = d.damage;
    if g.integrity >= 0.999 && g.flooding <= 0.001 && g.fires == 0 {
        return None;
    }
    let mut s = format!("hull {:.0}%", g.integrity * 100.0);
    if g.flooding > 0.001 {
        s += &format!(" flood {:.0}%", g.flooding * 100.0);
    }
    if g.fires > 0 {
        s += &format!(" fires {}", g.fires);
    }
    Some(s)
}

/// Depth charges, guns, an aircraft's stores and fuel.
pub fn weapons(d: &UnitDebug, name_of: &dyn Fn(UnitId) -> String) -> Option<String> {
    let w = d.weapons;
    let mut parts = Vec::new();
    if w.launchers > 0 {
        let mut t = format!("DC {} left", w.charges);
        if w.launchers_reloading > 0 {
            t += &format!(" ({}/{} reloading)", w.launchers_reloading, w.launchers);
        }
        parts.push(t);
    }
    if w.guns > 0 {
        let mut t = format!(
            "guns {}/{} ready {} rds",
            w.guns_ready, w.guns, w.gun_rounds
        );
        if let Some(g) = w.gun_target.filter(|&g| Some(g) != d.target) {
            t += &format!(" > {}", name_of(g));
        }
        parts.push(t);
    }
    if let Some((stores, fuel)) = d.air {
        parts.push(format!("stores {stores} fuel {:.0}%", fuel * 100.0));
    }
    (!parts.is_empty()).then(|| parts.join(" | "))
}

/// The label's lines at `detail` (none when off). `name_of` names another unit (its name
/// and id).
pub fn lines(
    u: &UnitView,
    d: Option<&UnitDebug>,
    detail: Detail,
    name_of: &dyn Fn(UnitId) -> String,
) -> Vec<String> {
    let mut out = Vec::new();
    match detail {
        Detail::Off => {}
        Detail::Compact => {
            out.push(format!("{} #{}", u.name, u.id.0));
            if let Some(d) = d {
                let mut s = d.activity.label().to_string();
                if let Some(t) = d.target {
                    s += &format!(" > #{}", t.0);
                }
                if let Some(p) = d.player {
                    s += &format!(" | {}", p.label());
                }
                out.push(s);
            }
        }
        Detail::Detailed => {
            out.push(title(u));
            out.push(motion(u, d));
            if let Some(d) = d {
                out.push(doing(d, name_of));
                out.extend(awareness(d));
                out.extend(damage(d));
                out.extend(weapons(d, name_of));
            }
        }
    }
    out
}

/// One line of the unit list: range, name and id, kind, speed, what it does and what it
/// knows of the player's boat.
pub fn list_line(u: &UnitView, d: Option<&UnitDebug>, range: f64) -> String {
    let mut s = format!(
        "{:>8} {:<22} {:<9} {:>4.1}kn",
        range_text(range),
        clip(&format!("{} #{}", u.name, u.id.0), 22),
        d.map_or("", |d| kind_label(d.kind)),
        u.speed * MS_TO_KNOTS,
    );
    if let Some(d) = d {
        s += &format!(" {:<15}", clip(d.activity.label(), 15));
        if let Some(t) = d.target {
            s += &format!(" >#{:<4}", t.0);
        } else {
            s += "       ";
        }
        if let Some(p) = d.player {
            s += &format!(" {}", p.label());
        }
        if d.damage.integrity < 0.999 {
            s += &format!(" hull {:.0}%", d.damage.integrity * 100.0);
        }
    }
    s
}

/// `text` cut to `n` characters.
fn clip(text: &str, n: usize) -> String {
    text.chars().take(n).collect()
}

/// The horizontal range between two mission-frame points (m).
pub fn flat_range(a: DVec3, b: DVec3) -> f64 {
    let d = a - b;
    (d.x * d.x + d.z * d.z).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detail_cycles_and_parses() {
        assert_eq!(Detail::Off.next(), Detail::Compact);
        assert_eq!(Detail::Detailed.next(), Detail::Off);
        for d in [Detail::Off, Detail::Compact, Detail::Detailed] {
            assert_eq!(Detail::parse(d.key()), Some(d));
        }
        assert_eq!(Detail::parse("nonsense"), None);
        assert_eq!(duration(200.0), "3:20");
        assert_eq!(duration(3725.0), "1:02:05");
        assert_eq!(range_text(850.0), "850 m");
        assert_eq!(range_text(12_400.0), "12.4 km");
    }
}
