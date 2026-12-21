//! The `--script` order list for headless runs and the window (`documentation/game/script.md`,
//! "Scripted orders").
//!
//! Entries are separated by `;` (or newlines): `t=<seconds>:<order>`, where the time prefix
//! is optional (default 0). Orders:
//!
//! | Order | Meaning |
//! |-------|---------|
//! | `telegraph <stop\|slow\|third\|standard\|full\|flank\|slow-astern\|half-astern\|full-astern\|emergency-astern>` | engine telegraph |
//! | `course <deg>` | steer to a compass course |
//! | `turn <deg>` | ordered course change (positive = starboard) |
//! | `rudder <deg>` | hold the rudder (positive = starboard, 0 = amidships) |
//! | `depth <m>` | keel depth |
//! | `deeper` / `shallower` | depth ±10 m |
//! | `surface` / `periscope` / `crash` | surface, periscope depth, crash dive |
//! | `periscope up` / `periscope down` / `periscope stop` `obs` | raise / lower the attack (or observation) periscope all the way, or stop it where it is |
//! | `silent [on\|off]` | silent running (toggle without an argument) |
//! | `ping` | one active sonar ping along the view bearing |
//! | `crew man\|rest <compartment>` | man a compartment / send its crew to the quarters (`bridge`, `radio`, `command`, `diesel`, `electric`, `bow-torpedo`, `bow-quarters`, `stern-quarters`, `stern-torpedo`, `deck-gun`, `flak`, `damage-control`) |
//! | `fire [tube] [bearing=<deg>] [depth=<m>] [speed=<n>]` | fire (tube numbers from 0; defaults as in the window) through the TDC as the fire key does (its lock or the view bearing, its solution); with `bearing=` straight on that course, bypassing the TDC |
//! | `tdc <order>` | attack station: `lock`, `unlock`, `range <m>`, `aob <deg>[s\|p]`, `speed <kn>`, `mast <m>`, `stadimeter [deg]`, `clock`, `send`, `reset`, `fire`, `tube <n>`, `salvo <n,n,…>`, `single`, `spread <deg>`, `depth <m>`, `book`, `page <n>`, `identify` |
//! | `torpedo auto on\|off` | the weapons page's "Auto Loading" switch |
//! | `torpedo move <from> <to>` | drag a torpedo; places `tube:<n>` (tubes from 0, bow first), `fore:<n>`, `aft:<n>` (room stores, from 0; the bow room's extra places last), `fore-deck:<n>`, `aft-deck:<n>` (deck containers) |
//! | `fitting aerial\|hatches\|flag\|crew up\|down` | the packs' fitting orders: raise / lower the radio aerial, open / shut the hatches, raise / lower the flag, muster / dismiss the crew on deck |
//! | `gun deck\|flak <order>` | guns: `man`, `rest` (crew below), `fire` (fire at will), `hold`, `target` (the locked contact, else the one nearest the view bearing), `clear`, `ammo ap\|he\|aa\|ss` |
//!
//! World orders (`opensh_sim::scenario_ops`) set up the situation; units are named by the
//! numeric id the state dump shows, or `player`; places are `at=<unit>:<bearing>/<range_m>`
//! (compass bearing in degrees clockwise from north, range in metres, from that unit; `at=<unit>`
//! alone is the unit's own place):
//!
//! | Order | Meaning |
//! |-------|---------|
//! | `spawn <class> side=axis\|allies\|neutral at=<place> [heading=<deg>] [speed=<kn>] [depth=<m>] [height=<m>] [crew=<0-4>] [name=<word>]` | add a complete unit of any class of the data (ships, boats, aircraft; `depth` for a boat, `height` for an aircraft) |
//! | `place <unit> at=<place> [heading=<deg>] [speed=<kn>] [depth=<m>]` | move a unit (an AI unit given a heading or speed holds them) |
//! | `order <unit> course=<deg> speed=<kn> [depth=<m>]` / `order <unit> release` | steer an AI unit by hand until released |
//! | `damage <unit> <0..1>` / `sink <unit>` / `remove <unit>` | structural damage to that share of the hit points / break the hull / take the unit out |
//! | `alarm <unit\|all> at=<place>` | tell escorts of a hostile boat at the place (other ships are alerted to it) |
//! | `weather wind=<m/s> [heading=<deg>]` / `weather release` / `sea state=<0-9>` | hold the wind / let it change naturally / hold the wind that raises that WMO sea state |
//! | `note <text>` | a marker line in the event log |
//! | `fire [tube] at=<unit> [depth=<m>] [speed=<n>]` | fire straight on the bearing that meets the unit's present course and speed with the loaded torpedo's speed; the bearing is logged |
//!
//! Checks (`expect`, `opensh::script::check`): `t=<s>:expect <condition>`, `t=<a>..<b>:expect
//! <condition>` (holds every second of the window), `t=<a>..<b>:expect eventually <condition>`;
//! see `documentation/game/script.md`, "Checks".
//!
//! Example: `t=0:telegraph full; t=0:course 90; t=30:periscope; t=60:fire 0 bearing=45`.

mod check;
mod checker;

pub use check::{Check, Cond, Op, When};
pub use checker::{Checker, Verdict};

use anyhow::{Context, Result, anyhow, bail};
use opensh_sim::crew::{Compartment, CrewCommand};
use opensh_sim::guns::FireMode;
use opensh_sim::scenario_ops::{Position, SpawnSpec, UnitRef, WorldOrder};
use opensh_sim::sensors::periscope::Scope;
use opensh_sim::{EngineOrder, Side, Tick};

use crate::controls::{Action, DEPTH_STEP, FireSpec};
use crate::session::MS_TO_KNOTS;
use opensh_hud::guns_ui::GunAction;
use opensh_hud::tdc_panel::AttackAction;

/// What a script entry does.
#[derive(Debug, Clone, PartialEq)]
pub enum ScriptAction {
    /// An order for the player's boat, as a key gives it.
    Player(Action),
    /// A change to the world (`opensh_sim::scenario_ops`): spawn, place, steer, damage,
    /// alarm, weather, note.
    World(WorldOrder),
    /// `fire [tube] at=<unit>`: a straight-running shot at the intercept bearing of a unit.
    Aim(AimedFire),
    /// `expect <condition>`: a check on the state, evaluated by [`Checker`] in a headless
    /// run (given to no unit; the window ignores it).
    Expect(Check),
}

impl ScriptAction {
    /// The player order, if it is one.
    pub fn player(&self) -> Option<Action> {
        match self {
            Self::Player(a) => Some(*a),
            _ => None,
        }
    }
}

impl From<Action> for ScriptAction {
    fn from(a: Action) -> Self {
        Self::Player(a)
    }
}

impl PartialEq<Action> for ScriptAction {
    fn eq(&self, other: &Action) -> bool {
        matches!(self, Self::Player(a) if a == other)
    }
}

/// `fire [tube] at=<unit> [depth=<m>] [speed=<n>]`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AimedFire {
    /// Tube (default: the selected one).
    pub tube: Option<u8>,
    /// The unit shot at.
    pub target: UnitRef,
    /// Running depth in metres (default: the fire control's).
    pub depth: Option<f64>,
    /// Speed setting (default: the fire control's).
    pub speed: Option<u8>,
}

/// One scripted order.
#[derive(Debug, Clone, PartialEq)]
pub struct ScriptEntry {
    /// When it is given (applied at the start of this tick).
    pub at: Tick,
    /// What.
    pub action: ScriptAction,
}

/// Parses a script; entries come back sorted by time (stable, so same-time entries keep
/// their order).
pub fn parse(text: &str) -> Result<Vec<ScriptEntry>> {
    let mut entries = text
        .split([';', '\n'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| parse_entry(s).with_context(|| format!("script entry `{s}`")))
        .collect::<Result<Vec<_>>>()?;
    entries.sort_by_key(|e| e.at);
    Ok(entries)
}

fn parse_entry(s: &str) -> Result<ScriptEntry> {
    let (at, window, order) = match s.strip_prefix("t=") {
        Some(rest) => {
            let (time, order) = rest
                .split_once(':')
                .ok_or_else(|| anyhow!("expected `t=<seconds>:<order>`"))?;
            let seconds = |w: &str| -> Result<Tick> {
                let v: f64 = w.trim().parse().context("bad time")?;
                if !v.is_finite() || v < 0.0 {
                    bail!("time must be a non-negative number of seconds");
                }
                Ok(Tick::from_seconds(v))
            };
            match time.split_once("..") {
                Some((a, b)) => (seconds(a)?, Some(seconds(b)?), order),
                None => (seconds(time)?, None, order),
            }
        }
        None => (Tick(0), None, s),
    };
    if let Some(cond) = expect_body(order) {
        return Ok(ScriptEntry {
            at,
            action: ScriptAction::Expect(check::parse(at, window, cond)?),
        });
    }
    if window.is_some() {
        bail!("a time window `t=<a>..<b>:` is for `expect` entries");
    }
    Ok(ScriptEntry {
        at,
        action: parse_order(order)?,
    })
}

/// The condition of an `expect …` order.
fn expect_body(order: &str) -> Option<&str> {
    let order = order.trim_start();
    let rest = order.strip_prefix("expect")?;
    (rest.is_empty() || rest.starts_with(char::is_whitespace)).then_some(rest)
}

fn number(word: Option<&str>, what: &str) -> Result<f64> {
    let w = word.ok_or_else(|| anyhow!("missing {what}"))?;
    let v: f64 = w.parse().with_context(|| format!("bad {what} `{w}`"))?;
    if !v.is_finite() {
        bail!("bad {what} `{w}`");
    }
    Ok(v)
}

/// Parses a telegraph name.
pub fn parse_telegraph(name: &str) -> Result<EngineOrder> {
    Ok(match name.to_ascii_lowercase().as_str() {
        "stop" => EngineOrder::Stop,
        "slow" => EngineOrder::Slow,
        "third" | "1/3" | "one-third" => EngineOrder::OneThird,
        "standard" => EngineOrder::Standard,
        "full" => EngineOrder::Full,
        "flank" => EngineOrder::Flank,
        "slow-astern" => EngineOrder::SlowAstern,
        "half-astern" => EngineOrder::HalfAstern,
        "full-astern" => EngineOrder::FullAstern,
        "emergency-astern" => EngineOrder::EmergencyAstern,
        other => bail!("unknown telegraph `{other}`"),
    })
}

fn parse_order(s: &str) -> Result<ScriptAction> {
    let verb = s
        .split_whitespace()
        .next()
        .ok_or_else(|| anyhow!("empty order"))?
        .to_ascii_lowercase();
    Ok(match verb.as_str() {
        "spawn" | "place" | "order" | "damage" | "sink" | "remove" | "alarm" | "weather"
        | "sea" | "note" => ScriptAction::World(parse_world(&verb, s)?),
        "fire" if s.split_whitespace().any(|w| w.starts_with("at=")) => {
            ScriptAction::Aim(parse_aim(s)?)
        }
        _ => ScriptAction::Player(parse_player_order(s)?),
    })
}

/// A unit: `player` or its numeric id.
pub fn parse_unit(w: &str) -> Result<UnitRef> {
    if w.eq_ignore_ascii_case("player") {
        return Ok(UnitRef::Player);
    }
    w.parse::<u32>()
        .map(UnitRef::Id)
        .map_err(|_| anyhow!("bad unit `{w}` (a unit id or `player`)"))
}

/// A place: `<unit>:<bearing>/<range_m>`, or `<unit>` alone.
pub fn parse_place_at(w: &str) -> Result<Position> {
    let (unit, rest) = match w.split_once(':') {
        Some((u, r)) => (u, Some(r)),
        None => (w, None),
    };
    let from = parse_unit(unit)?;
    let (bearing_deg, range_m) = match rest {
        None => (0.0, 0.0),
        Some(r) => {
            let (b, d) = r
                .split_once('/')
                .ok_or_else(|| anyhow!("place `{w}`: expected `<unit>:<bearing>/<range_m>`"))?;
            (number(Some(b), "bearing")?, number(Some(d), "range")?)
        }
    };
    if range_m < 0.0 {
        bail!("place `{w}`: the range must not be negative");
    }
    Ok(Position {
        from,
        bearing_deg,
        range_m,
    })
}

/// The words of a world order: `key=value` settings and positional words, in order.
struct Words<'a> {
    positional: Vec<&'a str>,
    keyed: Vec<(&'a str, &'a str)>,
}

impl<'a> Words<'a> {
    fn of(words: impl Iterator<Item = &'a str>) -> Self {
        let mut out = Self {
            positional: Vec::new(),
            keyed: Vec::new(),
        };
        for w in words {
            match w.split_once('=') {
                Some((k, v)) => out.keyed.push((k, v)),
                None => out.positional.push(w),
            }
        }
        out
    }

    /// Takes the value of `key`.
    fn take(&mut self, key: &str) -> Option<&'a str> {
        let i = self
            .keyed
            .iter()
            .position(|(k, _)| k.eq_ignore_ascii_case(key))?;
        Some(self.keyed.remove(i).1)
    }

    fn number(&mut self, key: &str) -> Result<Option<f64>> {
        self.take(key).map(|v| number(Some(v), key)).transpose()
    }

    fn required(&mut self, key: &str) -> Result<&'a str> {
        self.take(key).ok_or_else(|| anyhow!("missing `{key}=`"))
    }

    /// The first positional word, taken.
    fn first(&mut self, what: &str) -> Result<&'a str> {
        if self.positional.is_empty() {
            bail!("missing {what}");
        }
        Ok(self.positional.remove(0))
    }

    /// Takes the positional word `word` if it comes next.
    fn flag(&mut self, word: &str) -> bool {
        let next = self.positional.first() == Some(&word);
        if next {
            self.positional.remove(0);
        }
        next
    }

    /// No word is left over.
    fn done(&self) -> Result<()> {
        if let Some((k, _)) = self.keyed.first() {
            bail!("unknown setting `{k}`");
        }
        if let Some(w) = self.positional.first() {
            bail!("unexpected `{w}`");
        }
        Ok(())
    }
}

fn parse_world(verb: &str, s: &str) -> Result<WorldOrder> {
    let mut all = s.split_whitespace();
    all.next();
    if verb == "note" {
        let text = all.collect::<Vec<_>>().join(" ");
        if text.is_empty() {
            bail!("note: missing text");
        }
        return Ok(WorldOrder::Note(text));
    }
    let mut w = Words::of(all);
    let order = match verb {
        "spawn" => {
            let class = w.first("class")?.to_string();
            let side = match w.required("side")?.to_ascii_lowercase().as_str() {
                "axis" => Side::Axis,
                "allies" | "allied" => Side::Allies,
                "neutral" => Side::Neutral,
                other => bail!("spawn: side must be axis, allies or neutral, got `{other}`"),
            };
            let at = parse_place_at(w.required("at")?)?;
            let crew = w.number("crew")?;
            if crew.is_some_and(|c| !(0.0..=4.0).contains(&c)) {
                bail!("spawn: crew is 0 to 4");
            }
            WorldOrder::Spawn(SpawnSpec {
                class,
                side,
                at,
                heading_deg: w.number("heading")?.unwrap_or(0.0),
                speed_kn: w.number("speed")?.unwrap_or(0.0),
                depth: w.number("depth")?,
                height: w.number("height")?,
                crew: crew.map(|c| c as i64),
                name: w.take("name").map(str::to_string),
            })
        }
        "place" => {
            let unit = parse_unit(w.first("unit")?)?;
            WorldOrder::Place {
                unit,
                at: parse_place_at(w.required("at")?)?,
                heading_deg: w.number("heading")?,
                speed_kn: w.number("speed")?,
                depth: w.number("depth")?,
            }
        }
        "order" => {
            let unit = parse_unit(w.first("unit")?)?;
            if w.flag("release") {
                WorldOrder::Release(unit)
            } else {
                WorldOrder::Steer {
                    unit,
                    course_deg: w
                        .number("course")?
                        .ok_or_else(|| anyhow!("order: missing `course=` (or `release`)"))?,
                    speed_kn: w
                        .number("speed")?
                        .ok_or_else(|| anyhow!("order: missing `speed=`"))?,
                    depth: w.number("depth")?,
                }
            }
        }
        "damage" => {
            let unit = parse_unit(w.first("unit")?)?;
            let share = number(Some(w.first("fraction")?), "fraction")?;
            if !(0.0..=1.0).contains(&share) {
                bail!("damage: the fraction is 0 to 1");
            }
            WorldOrder::Damage(unit, share)
        }
        "sink" => WorldOrder::Sink(parse_unit(w.first("unit")?)?),
        "remove" => WorldOrder::Remove(parse_unit(w.first("unit")?)?),
        "alarm" => {
            let who = w.first("unit or `all`")?;
            let who = if who.eq_ignore_ascii_case("all") {
                None
            } else {
                Some(parse_unit(who)?)
            };
            WorldOrder::Alarm(who, parse_place_at(w.required("at")?)?)
        }
        "weather" => {
            if w.flag("release") {
                WorldOrder::WeatherRelease
            } else {
                let wind = w
                    .number("wind")?
                    .ok_or_else(|| anyhow!("weather: missing `wind=` (or `release`)"))?;
                if wind < 0.0 {
                    bail!("weather: the wind is not negative");
                }
                WorldOrder::Wind(wind, w.number("heading")?)
            }
        }
        "sea" => {
            let n = w
                .number("state")?
                .ok_or_else(|| anyhow!("sea: missing `state=`"))?;
            if !(0.0..=9.0).contains(&n) {
                bail!("sea: the state is 0 to 9");
            }
            WorldOrder::SeaState(n)
        }
        other => bail!("unknown world order `{other}`"),
    };
    w.done().with_context(|| format!("{verb} order"))?;
    Ok(order)
}

fn parse_aim(s: &str) -> Result<AimedFire> {
    let mut all = s.split_whitespace();
    all.next();
    let mut w = Words::of(all);
    let target = parse_unit(w.required("at")?)?;
    let tube = if w.positional.is_empty() {
        None
    } else {
        let t = w.positional.remove(0);
        Some(t.parse().with_context(|| format!("bad tube `{t}`"))?)
    };
    let depth = w.number("depth")?;
    let speed = w
        .take("speed")
        .map(|v| v.parse().with_context(|| format!("bad speed `{v}`")))
        .transpose()?;
    if w.keyed.iter().any(|(k, _)| *k == "bearing") {
        bail!("fire: `at=` and `bearing=` are two ways to aim");
    }
    w.done().context("fire order")?;
    Ok(AimedFire {
        tube,
        target,
        depth,
        speed,
    })
}

/// The straight-running shot that meets a target: from a shooter, the target's position
/// `rel` (x east, z south, metres, horizontal) and velocity `vel` (m/s) relative to the
/// shooter, for a torpedo of `speed` m/s. Returns the compass bearing (radians) to run
/// along and the run time (s) of the earliest meeting; `None` if the torpedo cannot catch
/// the target.
pub fn intercept(rel: glam::DVec3, vel: glam::DVec3, speed: f64) -> Option<(f64, f64)> {
    let (dx, dz) = (rel.x, rel.z);
    let (vx, vz) = (vel.x, vel.z);
    let a = vx * vx + vz * vz - speed * speed;
    let b = 2.0 * (dx * vx + dz * vz);
    let c = dx * dx + dz * dz;
    let t = if a.abs() < 1e-9 {
        (b.abs() > 1e-12).then(|| -c / b).filter(|t| *t > 0.0)?
    } else {
        let disc = b * b - 4.0 * a * c;
        if disc < 0.0 {
            return None;
        }
        let r = disc.sqrt();
        [(-b - r) / (2.0 * a), (-b + r) / (2.0 * a)]
            .into_iter()
            .filter(|t| *t > 0.0)
            .min_by(f64::total_cmp)?
    };
    let meet = glam::DVec3::new(dx + vx * t, 0.0, dz + vz * t);
    Some((opensh_core::angle::bearing_of(meet), t))
}

fn parse_player_order(s: &str) -> Result<Action> {
    let mut words = s.split_whitespace();
    let verb = words.next().ok_or_else(|| anyhow!("empty order"))?;
    let action = match verb.to_ascii_lowercase().as_str() {
        "telegraph" => Action::Telegraph(parse_telegraph(
            words.next().ok_or_else(|| anyhow!("missing telegraph"))?,
        )?),
        "course" => Action::Course(number(words.next(), "course")?),
        "turn" => Action::CourseStep(number(words.next(), "turn")?),
        "rudder" => Action::Rudder(number(words.next(), "rudder angle")?),
        "depth" => Action::Depth(number(words.next(), "depth")?),
        "deeper" => Action::DepthStep(DEPTH_STEP),
        "shallower" => Action::DepthStep(-DEPTH_STEP),
        "dive" => Action::Dive,
        "surface" => Action::Surface,
        "periscope" => match words.next() {
            None => Action::PeriscopeDepth,
            Some(dir) => {
                let step = match dir.to_ascii_lowercase().as_str() {
                    "up" => Some(1.0),
                    "down" => Some(-1.0),
                    "stop" => None,
                    w => bail!("periscope: expected up, down or stop, got `{w}`"),
                };
                let scope = match words.next() {
                    None | Some("attack") => Scope::Attack,
                    Some("obs" | "observation") => Scope::Observation,
                    Some(w) => bail!("periscope: expected attack or obs, got `{w}`"),
                };
                match step {
                    Some(step) => Action::Periscope { scope, step },
                    None => Action::PeriscopeStop(scope),
                }
            }
        },
        "crash" => Action::CrashDive,
        "blow" => Action::BlowBallast,
        "snorkel" => Action::Snorkel(match words.next() {
            None => None,
            Some("up" | "on") => Some(true),
            Some("down" | "off") => Some(false),
            Some(w) => bail!("snorkel: expected up or down, got `{w}`"),
        }),
        "silent" => Action::SilentRunning(match words.next() {
            None => None,
            Some("on") => Some(true),
            Some("off") => Some(false),
            Some(w) => bail!("silent: expected on or off, got `{w}`"),
        }),
        "ping" => Action::SonarPing,
        "radar" => match words.next() {
            None => Action::Radar(None),
            Some("on") => Action::Radar(Some(true)),
            Some("off") => Action::Radar(Some(false)),
            Some("focus") => Action::RadarFocus(true),
            Some("sweep") => Action::RadarFocus(false),
            Some(w) => bail!("radar: expected on, off, focus or sweep, got `{w}`"),
        },
        "decoy" => Action::LaunchDecoy,
        "crew" => {
            let verb = words
                .next()
                .ok_or_else(|| anyhow!("crew: missing man or rest"))?;
            let name = words
                .next()
                .ok_or_else(|| anyhow!("crew: missing compartment"))?;
            let c = parse_compartment(name)?;
            Action::Crew(match verb {
                "man" => CrewCommand::Man(c),
                "rest" => CrewCommand::ToQuarters(c),
                other => bail!("crew: expected man or rest, got `{other}`"),
            })
        }
        "fire" => {
            let mut spec = FireSpec::default();
            for w in words.by_ref() {
                match w.split_once('=') {
                    Some(("bearing", v)) => spec.bearing_deg = Some(number(Some(v), "bearing")?),
                    Some(("depth", v)) => spec.depth = Some(number(Some(v), "depth")?),
                    Some(("speed", v)) => {
                        spec.speed = Some(v.parse().with_context(|| format!("bad speed `{v}`"))?)
                    }
                    Some((k, _)) => bail!("unknown fire setting `{k}`"),
                    None => spec.tube = Some(w.parse().with_context(|| format!("bad tube `{w}`"))?),
                }
            }
            Action::Fire(spec)
        }
        "fitting" => {
            use opensh_sim::fittings::Fitting;
            let f = match words.next() {
                Some("aerial") => Fitting::Aerial,
                Some("hatches") => Fitting::Hatches,
                Some("flag") => Fitting::Flag,
                Some("crew") => Fitting::CrewOnDeck,
                w => bail!("fitting: expected aerial, hatches, flag or crew, got {w:?}"),
            };
            match words.next() {
                Some("up") => Action::Fitting(f, true),
                Some("down") => Action::Fitting(f, false),
                w => bail!("fitting: expected up or down, got {w:?}"),
            }
        }
        "tdc" => Action::Attack(parse_attack(&mut words)?),
        "gun" => Action::Gun(parse_gun(&mut words)?),
        "torpedo" => Action::Weapons(parse_torpedo(&mut words)?),
        other => bail!("unknown order `{other}`"),
    };
    if let Some(extra) = words.next() {
        bail!("unexpected `{extra}`");
    }
    Ok(action)
}

/// `torpedo auto on|off`, `torpedo move <from> <to>`.
fn parse_torpedo<'a>(
    words: &mut impl Iterator<Item = &'a str>,
) -> Result<opensh_sim::weapons::WeaponsCommand> {
    use opensh_sim::weapons::WeaponsCommand;
    match words.next().map(str::to_ascii_lowercase).as_deref() {
        Some("auto") => Ok(WeaponsCommand::AutoLoading(
            match words.next().map(str::to_ascii_lowercase).as_deref() {
                Some("on") => true,
                Some("off") => false,
                other => bail!("expected `on` or `off`, got {other:?}"),
            },
        )),
        Some("move") => Ok(WeaponsCommand::Move {
            from: parse_place(words.next())?,
            to: parse_place(words.next())?,
        }),
        other => bail!("unknown torpedo order {other:?}"),
    }
}

/// A weapons-page place: `tube:<n>`, `fore:<n>`, `aft:<n>`, `fore-deck:<n>`, `aft-deck:<n>`.
fn parse_place(word: Option<&str>) -> Result<opensh_sim::weapons::StorePlace> {
    use opensh_sim::weapons::{Store, StorePlace};
    let w = word.ok_or_else(|| anyhow!("missing torpedo place"))?;
    let (store, index) = w
        .split_once(':')
        .ok_or_else(|| anyhow!("expected `<store>:<n>`, got `{w}`"))?;
    let store = match store.to_ascii_lowercase().as_str() {
        "tube" => Store::Tube,
        "fore" => Store::ForeReserve,
        "aft" => Store::AftReserve,
        "fore-deck" => Store::ForeExternal,
        "aft-deck" => Store::AftExternal,
        other => bail!("unknown torpedo store `{other}`"),
    };
    let index: u8 = index
        .parse()
        .with_context(|| format!("bad place `{index}`"))?;
    Ok(StorePlace::new(store, index))
}

/// Crew compartment names for `crew man|rest <name>`.
pub const COMPARTMENT_NAMES: [(&str, Compartment); 12] = [
    ("bridge", Compartment::Bridge),
    ("radio", Compartment::RadioRoom),
    ("command", Compartment::CommandRoom),
    ("diesel", Compartment::DieselEngines),
    ("electric", Compartment::ElectricEngines),
    ("bow-torpedo", Compartment::BowTorpedo),
    ("bow-quarters", Compartment::BowQuarters),
    ("stern-quarters", Compartment::SternQuarters),
    ("stern-torpedo", Compartment::SternTorpedo),
    ("deck-gun", Compartment::DeckGun),
    ("flak", Compartment::Flak),
    ("damage-control", Compartment::DamageControl),
];

fn parse_compartment(name: &str) -> Result<Compartment> {
    let name = name.to_ascii_lowercase();
    COMPARTMENT_NAMES
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, c)| *c)
        .ok_or_else(|| anyhow!("unknown compartment `{name}`"))
}

/// Parses an AOB in degrees: `60s` / `60` starboard, `60p` / `-60` port.
fn parse_aob(word: Option<&str>) -> Result<f64> {
    let w = word
        .ok_or_else(|| anyhow!("missing AOB"))?
        .to_ascii_lowercase();
    let (number_part, sign) = match (w.strip_suffix('s'), w.strip_suffix('p')) {
        (Some(n), _) => (n, 1.0),
        (_, Some(n)) => (n, -1.0),
        _ => (w.as_str(), 1.0),
    };
    Ok(sign * number(Some(number_part), "AOB")?.to_radians())
}

/// The `gun <deck|flak> <order>` gun orders: `man`, `rest` (crew below), `fire` (fire at
/// will), `hold`, `target` (the locked contact or the one nearest the view), `clear`,
/// `ammo <ap|he|aa|ss>`; the player's hand (`crate::gun_hand`): `lay <bearing°> <elevation°>
/// [mount]` (relative to the bow), `free` (back to the crew), `trigger` (one pull).
fn parse_gun<'a>(words: &mut impl Iterator<Item = &'a str>) -> Result<GunAction> {
    let name = words
        .next()
        .ok_or_else(|| anyhow!("gun: missing station"))?;
    let station = opensh_hud::guns_ui::parse_station(name)
        .ok_or_else(|| anyhow!("gun: unknown station `{name}` (deck or flak)"))?;
    let verb = words.next().ok_or_else(|| anyhow!("gun: missing order"))?;
    Ok(match verb {
        "man" => GunAction::Man(station, Some(true)),
        "rest" => GunAction::Man(station, Some(false)),
        "fire" => GunAction::Mode(station, FireMode::FireAtWill),
        "hold" => GunAction::Mode(station, FireMode::Hold),
        "target" => GunAction::Target(station),
        "clear" => GunAction::ClearTarget(station),
        "lay" => {
            let mut deg = |what: &str| -> Result<f64> {
                let w = words
                    .next()
                    .ok_or_else(|| anyhow!("gun lay: missing {what}"))?;
                Ok(w.parse::<f64>()
                    .map_err(|_| anyhow!("gun lay: bad {what} `{w}`"))?
                    .to_radians())
            };
            let bearing = deg("bearing")?;
            let elevation = deg("elevation")?;
            let mount = match words.next() {
                Some(w) => w
                    .parse::<u8>()
                    .map_err(|_| anyhow!("gun lay: bad mount `{w}`"))?,
                None => 0,
            };
            GunAction::Lay(
                station,
                Some(opensh_sim::guns::GunLay {
                    mount,
                    bearing,
                    elevation,
                }),
            )
        }
        "free" => GunAction::Lay(station, None),
        "trigger" => GunAction::Fire(station),
        "ammo" => {
            let w = words
                .next()
                .ok_or_else(|| anyhow!("gun: missing ammunition"))?;
            GunAction::Ammo(
                station,
                opensh_hud::guns_ui::parse_ammo(w)
                    .ok_or_else(|| anyhow!("gun: unknown ammunition `{w}`"))?,
            )
        }
        other => bail!("gun: unknown order `{other}`"),
    })
}

/// The `tdc …` attack-station orders (`documentation/game/periscope-and-tdc.md`, "Periscope and TDC").
fn parse_attack<'a>(words: &mut impl Iterator<Item = &'a str>) -> Result<AttackAction> {
    let verb = words.next().ok_or_else(|| anyhow!("missing tdc order"))?;
    Ok(match verb.to_ascii_lowercase().as_str() {
        "lock" => AttackAction::Lock,
        "unlock" => AttackAction::Unlock,
        "range" => AttackAction::SetRange(number(words.next(), "range")?),
        "aob" => AttackAction::SetAob(parse_aob(words.next())?),
        "speed" => AttackAction::SetSpeed(number(words.next(), "speed")? / MS_TO_KNOTS),
        "mast" => AttackAction::SetMast(number(words.next(), "mast height")?),
        "stadimeter" => AttackAction::Stadimeter(match words.next() {
            Some(w) => Some(number(Some(w), "masthead angle")?.to_radians()),
            None => None,
        }),
        "clock" => AttackAction::Clock,
        "send" => AttackAction::Send,
        "reset" => AttackAction::Reset,
        "fire" => AttackAction::Fire,
        "tube" => AttackAction::Tube(number(words.next(), "tube")?.clamp(0.0, 15.0) as u8),
        "single" => AttackAction::Salvo(false),
        "salvo" => {
            let list = words.next().ok_or_else(|| anyhow!("missing salvo tubes"))?;
            let mut mask = 0u16;
            for t in list.split(',') {
                let t: u8 = t
                    .trim()
                    .parse()
                    .with_context(|| format!("bad tube `{t}`"))?;
                if t > 15 {
                    bail!("tube {t} out of range");
                }
                mask |= 1 << t;
            }
            AttackAction::SalvoTubes(mask)
        }
        "spread" => AttackAction::SetSpread(number(words.next(), "spread")?.to_radians()),
        "depth" => AttackAction::SetDepth(number(words.next(), "depth")?),
        "page" => AttackAction::BookPage(number(words.next(), "page")?.max(0.0) as usize),
        "identify" => AttackAction::Identify,
        "book" => AttackAction::BookToggle,
        "open" => AttackAction::TubeDoor(true),
        "close" => AttackAction::TubeDoor(false),
        "weapons" => AttackAction::WeaponsScreen(Some(true)),
        "card" => AttackAction::TorpedoCard(Some(
            number(words.next(), "torpedo type")?.clamp(0.0, 255.0) as u8,
        )),
        other => bail!("unknown tdc order `{other}`"),
    })
}

#[cfg(test)]
mod tests;
