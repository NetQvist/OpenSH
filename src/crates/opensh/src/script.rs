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
//! | `periscope up` / `periscope down` / `periscope stop` [`obs`] | raise / lower the attack (or observation) periscope all the way, or stop it where it is |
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
//! Example: `t=0:telegraph full; t=0:course 90; t=30:periscope; t=60:fire 0 bearing=45`.

use anyhow::{Context, Result, anyhow, bail};
use opensh_sim::crew::{Compartment, CrewCommand};
use opensh_sim::guns::FireMode;
use opensh_sim::sensors::periscope::Scope;
use opensh_sim::{EngineOrder, Tick};

use crate::controls::{Action, DEPTH_STEP, FireSpec};
use crate::guns_ui::GunAction;
use crate::session::MS_TO_KNOTS;
use crate::tdc_panel::AttackAction;

/// One scripted order.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScriptEntry {
    /// When it is given (applied at the start of this tick).
    pub at: Tick,
    /// What.
    pub action: Action,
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
    let (at, order) = match s.strip_prefix("t=") {
        Some(rest) => {
            let (time, order) = rest
                .split_once(':')
                .ok_or_else(|| anyhow!("expected `t=<seconds>:<order>`"))?;
            let seconds: f64 = time.trim().parse().context("bad time")?;
            if !seconds.is_finite() || seconds < 0.0 {
                bail!("time must be a non-negative number of seconds");
            }
            (Tick::from_seconds(seconds), order)
        }
        None => (Tick(0), s),
    };
    Ok(ScriptEntry {
        at,
        action: parse_order(order)?,
    })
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

fn parse_order(s: &str) -> Result<Action> {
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
    let station = crate::guns_ui::parse_station(name)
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
                crate::guns_ui::parse_ammo(w)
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
mod tests {
    use super::*;

    #[test]
    fn parses_periscope_orders() {
        let s = parse("periscope; periscope up; periscope down obs; periscope stop").unwrap();
        assert_eq!(s[3].action, Action::PeriscopeStop(Scope::Attack));
        assert_eq!(s[0].action, Action::PeriscopeDepth);
        assert_eq!(
            s[1].action,
            Action::Periscope {
                scope: Scope::Attack,
                step: 1.0
            }
        );
        assert_eq!(
            s[2].action,
            Action::Periscope {
                scope: Scope::Observation,
                step: -1.0
            }
        );
        assert!(parse("periscope sideways").is_err());
        assert!(parse("periscope up mast").is_err());
    }

    #[test]
    fn parses_torpedo_orders() {
        use opensh_sim::weapons::{Store, StorePlace, WeaponsCommand};
        let s = parse("torpedo auto off; t=5:torpedo move fore:5 tube:0").unwrap();
        assert_eq!(
            s[0].action,
            Action::Weapons(WeaponsCommand::AutoLoading(false))
        );
        assert_eq!(
            s[1].action,
            Action::Weapons(WeaponsCommand::Move {
                from: StorePlace::new(Store::ForeReserve, 5),
                to: StorePlace::new(Store::Tube, 0),
            })
        );
        assert!(parse("torpedo move fore:1").is_err());
        assert!(parse("torpedo move hold:1 tube:0").is_err());
        assert!(parse("torpedo auto maybe").is_err());
    }

    #[test]
    fn parses_attack_orders() {
        let s =
            parse("tdc lock; tdc aob 60p; tdc speed 8; tdc salvo 0,1; tdc stadimeter 0.5").unwrap();
        assert_eq!(s[0].action, Action::Attack(AttackAction::Lock));
        let Action::Attack(AttackAction::SetAob(a)) = s[1].action else {
            panic!("aob");
        };
        assert!((a + 60f64.to_radians()).abs() < 1e-12);
        let Action::Attack(AttackAction::SetSpeed(v)) = s[2].action else {
            panic!("speed");
        };
        assert!((v * MS_TO_KNOTS - 8.0).abs() < 1e-9);
        assert_eq!(s[3].action, Action::Attack(AttackAction::SalvoTubes(0b11)));
        assert!(matches!(
            s[4].action,
            Action::Attack(AttackAction::Stadimeter(Some(_)))
        ));
        let s = parse("tdc open; tdc close; tdc weapons; tdc card 2").unwrap();
        let orders: Vec<_> = s.iter().map(|e| e.action).collect();
        assert_eq!(
            orders,
            [
                AttackAction::TubeDoor(true),
                AttackAction::TubeDoor(false),
                AttackAction::WeaponsScreen(Some(true)),
                AttackAction::TorpedoCard(Some(2)),
            ]
            .map(Action::Attack)
        );
        for bad in [
            "tdc",
            "tdc card",
            "tdc warp",
            "tdc aob x",
            "tdc salvo 0,99",
            "tdc lock now",
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn parses_fitting_orders() {
        use opensh_sim::fittings::Fitting;
        let s = parse("fitting aerial up; t=4:fitting crew down").unwrap();
        assert_eq!(s[0].action, Action::Fitting(Fitting::Aerial, true));
        assert_eq!(s[1].action, Action::Fitting(Fitting::CrewOnDeck, false));
        assert!(parse("fitting mast up").is_err() && parse("fitting flag").is_err());
    }

    #[test]
    fn parses_sensor_and_crew_orders() {
        let s = parse("silent; silent off; ping; crew man bow-torpedo; crew rest diesel").unwrap();
        assert_eq!(s[0].action, Action::SilentRunning(None));
        assert_eq!(s[1].action, Action::SilentRunning(Some(false)));
        assert_eq!(s[2].action, Action::SonarPing);
        assert_eq!(
            s[3].action,
            Action::Crew(CrewCommand::Man(Compartment::BowTorpedo))
        );
        assert_eq!(
            s[4].action,
            Action::Crew(CrewCommand::ToQuarters(Compartment::DieselEngines))
        );
        for bad in [
            "silent maybe",
            "crew man",
            "crew man galley",
            "crew dance bridge",
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn parses_and_sorts() {
        let s = parse("t=5:fire 1 bearing=45 depth=4; t=0:telegraph full;\ncourse 90").unwrap();
        assert_eq!(s.len(), 3);
        assert_eq!(s[0].at, Tick(0));
        assert_eq!(s[0].action, Action::Telegraph(EngineOrder::Full));
        assert_eq!(s[1].action, Action::Course(90.0));
        assert_eq!(s[2].at, Tick(100));
        assert_eq!(
            s[2].action,
            Action::Fire(FireSpec {
                tube: Some(1),
                bearing_deg: Some(45.0),
                depth: Some(4.0),
                speed: None
            })
        );
    }

    #[test]
    fn rejects_bad_entries() {
        for bad in [
            "t=x:surface",
            "t=-1:surface",
            "t=1 surface",
            "dive",
            "course",
            "course abc",
            "telegraph warp",
            "fire 0 range=3",
            "surface now",
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
        assert!(parse(" ; ").unwrap().is_empty());
    }
}
