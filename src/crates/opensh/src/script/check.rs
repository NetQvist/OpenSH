//! The `expect` script entries: what a headless run asserts about the state
//! (`documentation/game/script.md`, "Checks"). This file holds the condition grammar and its
//! parser; [`super::checker`] evaluates them.

use anyhow::{Context, Result, anyhow, bail};
use opensh_sim::Tick;
use opensh_sim::scenario_ops::UnitRef;

use super::parse_unit;

/// A comparison operator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    /// `=`
    Eq,
    /// `!=`
    Ne,
    /// `<`
    Lt,
    /// `<=`
    Le,
    /// `>`
    Gt,
    /// `>=`
    Ge,
}

impl Op {
    /// The operators, longest spelling first (so `<=` is not read as `<`).
    const ALL: [(&'static str, Op); 6] = [
        ("!=", Op::Ne),
        ("<=", Op::Le),
        (">=", Op::Ge),
        ("=", Op::Eq),
        ("<", Op::Lt),
        (">", Op::Gt),
    ];

    /// How it is written.
    pub fn symbol(self) -> &'static str {
        Self::ALL
            .iter()
            .find(|(_, o)| *o == self)
            .map_or("?", |(s, _)| s)
    }

    /// Whether `a op b` holds.
    pub fn holds(self, a: f64, b: f64) -> bool {
        match self {
            Op::Eq => (a - b).abs() < 1e-9,
            Op::Ne => (a - b).abs() >= 1e-9,
            Op::Lt => a < b,
            Op::Le => a <= b,
            Op::Gt => a > b,
            Op::Ge => a >= b,
        }
    }
}

/// A numeric field of a unit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum UnitNum {
    /// Hull integrity, 0..1.
    Integrity,
    /// Flooding, 0..1.
    Flooding,
    /// Number of fires.
    Fires,
    /// Depth of the reference point, metres (positive down).
    Depth,
    /// Speed in knots.
    Speed,
    /// Compass heading in degrees.
    Heading,
    /// Horizontal distance to another unit, metres.
    RangeTo(UnitRef),
}

/// A text field of a unit's inspector report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnitText {
    /// The escort's mode name (`--` for a unit that is no escort).
    Mode,
    /// The escort's sonar, `on` or `off`.
    Sonar,
    /// The unit's alarm, `on` or `off`.
    Alarm,
    /// The unit's target id, or `none`.
    Target,
}

/// A numeric field of the player's boat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerNum {
    /// Keel depth, metres.
    Depth,
    /// Speed in knots.
    Speed,
    /// Hull integrity, 0..1.
    Integrity,
    /// The breathing air left, as the chief reports it, percent.
    Oxygen,
    /// Compass heading in degrees.
    Heading,
}

/// The sensor named in `contact`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sensor {
    /// Sight.
    Eye,
    /// Hydrophone.
    Hydro,
    /// Active sonar.
    Sonar,
    /// Radar.
    Radar,
}

/// One condition on the state.
#[derive(Debug, Clone, PartialEq)]
pub enum Cond {
    /// `unit <u> alive`
    Alive(UnitRef),
    /// `unit <u> sunk`
    Sunk(UnitRef),
    /// `unit <u> <field> <op> <number>`
    Num(UnitRef, UnitNum, Op, f64),
    /// `unit <u> <text field> =|!= <word>[|<word>…]`
    Text(UnitRef, UnitText, bool, Vec<String>),
    /// `unit <u> label~<substring>`
    Label(UnitRef, String),
    /// `player <field> <op> <number>`
    Player(PlayerNum, Op, f64),
    /// `contact <id> held-by <id> [sensor]`
    Held(UnitRef, UnitRef, Option<Sensor>),
    /// `event ~<substring>`
    Event(String),
    /// `gun <u> fired <op> <n>`
    GunFired(UnitRef, Op, f64),
    /// `torpedoes running <op> <n>`
    Torpedoes(Op, f64),
}

/// When a check is evaluated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum When {
    /// At one tick.
    At,
    /// At every second of a window.
    Always,
    /// At least once in a window.
    Eventually,
}

/// An `expect` entry.
#[derive(Debug, Clone, PartialEq)]
pub struct Check {
    /// At one tick, throughout a window, or somewhere in it.
    pub when: When,
    /// The tick (or the window's first).
    pub from: Tick,
    /// The window's last tick (`from` for a single tick).
    pub to: Tick,
    /// What is asserted.
    pub cond: Cond,
    /// The condition as written, for the output.
    pub text: String,
}

impl Check {
    /// `t=<from>[..<to>] [eventually ]<condition>` as it is printed.
    pub fn label(&self) -> String {
        let t = match self.when {
            When::At => format!("t={}", secs(self.from)),
            _ => format!("t={}..{}", secs(self.from), secs(self.to)),
        };
        let word = if self.when == When::Eventually {
            "eventually "
        } else {
            ""
        };
        format!("{t} {word}{}", self.text)
    }
}

/// Seconds of a tick, without trailing zeros.
fn secs(t: Tick) -> String {
    format!("{}", t.seconds())
}

/// Parses the part of an entry after `expect`: `[eventually] <condition>`; `window` is the
/// `(from, to)` of a `t=<a>..<b>` prefix, `at` the entry's time.
pub fn parse(at: Tick, window: Option<Tick>, rest: &str) -> Result<Check> {
    let rest = rest.trim();
    let (eventually, body) = match rest.strip_prefix("eventually") {
        Some(b) if b.starts_with(char::is_whitespace) => (true, b.trim()),
        _ => (false, rest),
    };
    let when = match (window, eventually) {
        (None, false) => When::At,
        (None, true) => bail!("`expect eventually` needs a window, `t=<a>..<b>:`"),
        (Some(_), false) => When::Always,
        (Some(_), true) => When::Eventually,
    };
    let to = window.unwrap_or(at);
    if to < at {
        bail!("the window ends before it starts");
    }
    Ok(Check {
        when,
        from: at,
        to,
        cond: parse_cond(body).with_context(|| format!("condition `{body}`"))?,
        text: body.to_string(),
    })
}

/// A number.
fn num(w: &str, what: &str) -> Result<f64> {
    let v: f64 = w.trim().parse().map_err(|_| anyhow!("bad {what} `{w}`"))?;
    if !v.is_finite() {
        bail!("bad {what} `{w}`");
    }
    Ok(v)
}

/// Splits `<lhs> <op> <rhs>` (spaces around the operator optional).
fn comparison(s: &str) -> Result<(&str, Op, &str)> {
    let at = s
        .char_indices()
        .find(|(i, _)| Op::ALL.iter().any(|(sym, _)| s[*i..].starts_with(sym)))
        .map(|(i, _)| i)
        .ok_or_else(|| anyhow!("expected a comparison (= != < <= > >=)"))?;
    let (sym, op) = Op::ALL
        .iter()
        .find(|(sym, _)| s[at..].starts_with(sym))
        .copied()
        .ok_or_else(|| anyhow!("expected a comparison"))?;
    Ok((s[..at].trim(), op, s[at + sym.len()..].trim()))
}

fn parse_cond(s: &str) -> Result<Cond> {
    let (verb, rest) = s
        .split_once(char::is_whitespace)
        .map_or((s, ""), |(v, r)| (v, r.trim()));
    match verb {
        "unit" => parse_unit_cond(rest),
        "player" => {
            let (field, op, value) = comparison(rest)?;
            let field = match field {
                "depth" => PlayerNum::Depth,
                "speed" => PlayerNum::Speed,
                "integrity" => PlayerNum::Integrity,
                "oxygen" => PlayerNum::Oxygen,
                "heading" => PlayerNum::Heading,
                other => bail!("unknown player field `{other}`"),
            };
            Ok(Cond::Player(field, op, num(value, "value")?))
        }
        "contact" => {
            let w: Vec<&str> = rest.split_whitespace().collect();
            match w.as_slice() {
                [target, "held-by", by] => {
                    Ok(Cond::Held(parse_unit(target)?, parse_unit(by)?, None))
                }
                [target, "held-by", by, sensor] => {
                    let sensor = match *sensor {
                        "eye" => Sensor::Eye,
                        "hydro" | "hydrophone" => Sensor::Hydro,
                        "sonar" => Sensor::Sonar,
                        "radar" => Sensor::Radar,
                        other => bail!("unknown sensor `{other}` (eye, hydro, sonar, radar)"),
                    };
                    Ok(Cond::Held(
                        parse_unit(target)?,
                        parse_unit(by)?,
                        Some(sensor),
                    ))
                }
                _ => bail!("expected `contact <id> held-by <id> [sensor]`"),
            }
        }
        "event" => {
            let text = rest
                .strip_prefix('~')
                .ok_or_else(|| anyhow!("expected `event ~<substring>`"))?
                .trim();
            if text.is_empty() {
                bail!("event: empty substring");
            }
            Ok(Cond::Event(text.to_string()))
        }
        "gun" => {
            let (unit, tail) = rest
                .split_once(char::is_whitespace)
                .ok_or_else(|| anyhow!("expected `gun <unit> fired <op> <n>`"))?;
            let (field, op, value) = comparison(tail)?;
            if field != "fired" {
                bail!("gun: the field is `fired`, got `{field}`");
            }
            Ok(Cond::GunFired(parse_unit(unit)?, op, num(value, "count")?))
        }
        "torpedoes" => {
            let (field, op, value) = comparison(rest)?;
            if field != "running" {
                bail!("torpedoes: the field is `running`, got `{field}`");
            }
            Ok(Cond::Torpedoes(op, num(value, "count")?))
        }
        other => bail!("unknown condition `{other}`"),
    }
}

fn parse_unit_cond(rest: &str) -> Result<Cond> {
    let (unit, tail) = rest
        .split_once(char::is_whitespace)
        .ok_or_else(|| anyhow!("expected `unit <id|player> …`"))?;
    let unit = parse_unit(unit)?;
    let tail = tail.trim();
    match tail {
        "alive" => return Ok(Cond::Alive(unit)),
        "sunk" => return Ok(Cond::Sunk(unit)),
        _ => {}
    }
    // `label~text` or `label ~text`: the rest of the line is the substring.
    let label = tail
        .strip_prefix("label")
        .map(str::trim_start)
        .and_then(|t| t.strip_prefix('~'));
    if let Some(text) = label {
        let text = text.trim();
        if text.is_empty() {
            bail!("label: empty substring");
        }
        return Ok(Cond::Label(unit, text.to_string()));
    }
    // `range-to=<id> <op> <m>`: the `=` after the field name belongs to it.
    if let Some(r) = tail.strip_prefix("range-to=") {
        let (id, tail) = r
            .split_once(char::is_whitespace)
            .ok_or_else(|| anyhow!("expected `range-to=<id> <op> <metres>`"))?;
        let (lhs, op, value) = comparison(tail)?;
        if !lhs.is_empty() {
            bail!("unexpected `{lhs}`");
        }
        return Ok(Cond::Num(
            unit,
            UnitNum::RangeTo(parse_unit(id)?),
            op,
            num(value, "range")?,
        ));
    }
    let (field, op, value) = comparison(tail)?;
    let numeric = match field {
        "integrity" => Some(UnitNum::Integrity),
        "flooding" => Some(UnitNum::Flooding),
        "fires" => Some(UnitNum::Fires),
        "depth" => Some(UnitNum::Depth),
        "speed" => Some(UnitNum::Speed),
        "heading" => Some(UnitNum::Heading),
        _ => None,
    };
    if let Some(f) = numeric {
        return Ok(Cond::Num(unit, f, op, num(value, "value")?));
    }
    let text = match field {
        "mode" => UnitText::Mode,
        "sonar" => UnitText::Sonar,
        "alarm" => UnitText::Alarm,
        "target" => UnitText::Target,
        other => bail!("unknown unit field `{other}`"),
    };
    if !matches!(op, Op::Eq | Op::Ne) {
        bail!("`{field}` is compared with = or !=");
    }
    let words = value
        .split('|')
        .map(|w| normal_word(text, w.trim()))
        .collect::<Vec<_>>();
    if words.iter().any(String::is_empty) {
        bail!("empty value");
    }
    Ok(Cond::Text(unit, text, op == Op::Eq, words))
}

/// A value word in the form the report prints (lower case; on/off for switches).
fn normal_word(field: UnitText, w: &str) -> String {
    let w = w.to_ascii_lowercase();
    match (field, w.as_str()) {
        (UnitText::Sonar | UnitText::Alarm, "true" | "yes" | "1") => "on".into(),
        (UnitText::Sonar | UnitText::Alarm, "false" | "no" | "0") => "off".into(),
        _ => w,
    }
}
