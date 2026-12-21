//! Orders as one line of text: the order streams of replays
//! (`documentation/game/replays.md`).
//!
//! An [`Order`] is written as words separated by blanks: the unit's number, the command's
//! variant name, then its fields in declaration order, nested commands the same way
//! (`3 Fire 2 1.5707963267948966 4 0`, `0 Tdc Lock 5`, `0 Guns Range Deck _`). Numbers use
//! the shortest text that reads back to the same bits, so a stream read back gives the
//! very same orders; `_` is an absent value (`None`). Variant names, not indices, so
//! reordering a command's variants keeps old streams readable. Every command type is
//! listed once below (`words!`): a variant added to a command does not compile until it
//! is listed.

use std::str::SplitAsciiWhitespace;

use crate::command::{Command, EngineOrder, Order, RadioReport};
use crate::crew::{Arrangement, Compartment, CrewCommand};
use crate::debug::DebugCommand;
use crate::fittings::Fitting;
use crate::guns::{AimPoint, AirPriority, AmmoKind, FireMode, GunCommand, GunLay, GunStation};
use crate::sensors::periscope::Scope;
use crate::sensors::radar::RadarCommand;
use crate::state::UnitId;
use crate::tdc::TdcCommand;
use crate::weapons::Pistol;
use crate::weapons::stores::{Store, StorePlace, WeaponsCommand};
use crate::weather::HeldWeather;

/// The word of an absent value.
const NONE: &str = "_";

/// Why a line did not read as orders.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("bad order text `{line}`: {why}")]
pub struct OrderTextError {
    /// The line.
    pub line: String,
    /// What was wrong.
    pub why: String,
}

/// The words of one line being read.
#[derive(Debug)]
pub struct Words<'a> {
    words: std::iter::Peekable<SplitAsciiWhitespace<'a>>,
}

impl<'a> Words<'a> {
    fn new(line: &'a str) -> Self {
        Self {
            words: line.split_ascii_whitespace().peekable(),
        }
    }

    fn next(&mut self) -> Result<&'a str, String> {
        self.words.next().ok_or_else(|| "too few words".to_string())
    }

    fn parse<T: std::str::FromStr>(&mut self) -> Result<T, String> {
        let w = self.next()?;
        w.parse().map_err(|_| format!("`{w}` is not a number"))
    }
}

/// A value written as words ([`Words`]).
pub trait Text: Sized {
    /// Appends the value's words.
    fn put(&self, out: &mut String);
    /// Reads the value from the next words.
    fn take(w: &mut Words<'_>) -> Result<Self, String>;
}

/// Appends one word.
fn word(out: &mut String, w: impl std::fmt::Debug) {
    use std::fmt::Write as _;
    if !out.is_empty() {
        out.push(' ');
    }
    let _ = write!(out, "{w:?}");
}

/// Appends one name (no quotes).
fn out_name(out: &mut String, name: &str) {
    if !out.is_empty() {
        out.push(' ');
    }
    out.push_str(name);
}

macro_rules! numbers {
    ($($t:ty),*) => {$(
        impl Text for $t {
            fn put(&self, out: &mut String) {
                word(out, self);
            }
            fn take(w: &mut Words<'_>) -> Result<Self, String> {
                w.parse()
            }
        }
    )*};
}
// `f64`'s `Debug` is the shortest text that reads back to the same bits (`1e-300`, `inf`,
// `NaN`).
numbers!(f64, u8, u16, u32, i64, bool);

impl<T: Text> Text for Option<T> {
    fn put(&self, out: &mut String) {
        match self {
            Some(v) => v.put(out),
            None => out_name(out, NONE),
        }
    }
    fn take(w: &mut Words<'_>) -> Result<Self, String> {
        if w.words.peek() == Some(&NONE) {
            w.words.next();
            return Ok(None);
        }
        T::take(w).map(Some)
    }
}

impl Text for UnitId {
    fn put(&self, out: &mut String) {
        self.0.put(out);
    }
    fn take(w: &mut Words<'_>) -> Result<Self, String> {
        u32::take(w).map(UnitId)
    }
}

/// [`Text`] for enums (unit, tuple and struct variants, by name) and structs (fields in
/// the order listed). Every variant and field is listed: the matches are exhaustive.
macro_rules! words {
    (enum $ty:ty { $( $v:ident $( ( $($p:ident),* ) )? $( { $($f:ident),* } )? ),* $(,)? }) => {
        impl Text for $ty {
            fn put(&self, out: &mut String) {
                match self {
                    $( Self::$v $( ( $($p),* ) )? $( { $($f),* } )? => {
                        out_name(out, stringify!($v));
                        $( $( Text::put($p, out); )* )?
                        $( $( Text::put($f, out); )* )?
                    } )*
                }
            }
            fn take(w: &mut Words<'_>) -> Result<Self, String> {
                let name = w.next()?;
                $( if name == stringify!($v) {
                    return Ok(Self::$v
                        $( ( $( { let $p = Text::take(w)?; $p } ),* ) )?
                        $( { $( $f: Text::take(w)? ),* } )?);
                } )*
                Err(format!("unknown `{name}` for {}", stringify!($ty)))
            }
        }
    };
    (struct $ty:ident { $($f:ident),* $(,)? }) => {
        impl Text for $ty {
            fn put(&self, out: &mut String) {
                let $ty { $($f),* } = self;
                $( Text::put($f, out); )*
            }
            fn take(w: &mut Words<'_>) -> Result<Self, String> {
                Ok($ty { $( $f: Text::take(w)? ),* })
            }
        }
    };
}

words!(enum Command {
    Telegraph(order),
    Speed(v),
    Course(v),
    Rudder(v),
    Depth(v),
    CrashDive,
    BlowBallast,
    Fire { tube, course, depth, speed_setting },
    Tdc(c),
    Snorkel(on),
    SilentRunning(on),
    SonarPing { bearing },
    EchoSounding,
    Crew(c),
    Guns(c),
    Weapons(c),
    Periscope { scope, extension },
    Radar(c),
    RadarWarning(on),
    LaunchDecoy,
    Fitting { fitting, up },
    Report(r),
    Propulsion { recharge },
    Debug(c),
    HoldFatigue(on),
});

words!(
    enum EngineOrder {
        EmergencyAstern,
        FullAstern,
        HalfAstern,
        SlowAstern,
        Stop,
        Slow,
        OneThird,
        Standard,
        Full,
        Flank,
    }
);

words!(
    enum RadioReport {
        Contact,
        Patrol,
        Weather,
    }
);

words!(
    enum TdcCommand {
        Bearing(v),
        Range(v),
        AngleOnBow(v),
        TargetSpeed(v),
        TargetCourse(v),
        AutoUpdate(on),
        OpticInput(on),
        ManualInput(on),
        Lock(u),
        Estimate(u),
        ManualTargeting(on),
        Reset,
        Depth(v),
        SpeedSetting(v),
        Pistol(p),
        Tube(t),
        Salvo(on),
        SalvoTubes(mask),
        Spread(v),
        Fire,
        StraightRun(v),
        PatternLeg(v),
        PatternStarboard(on),
        SecondGyro(v),
        PatternAngle(v),
    }
);

words!(
    enum Pistol {
        Impact,
        Magnetic,
    }
);

words!(enum CrewCommand {
    Man(c),
    Station(c),
    ToQuarters(c),
    MoveCompartment { from, to },
    MoveMember { member, to },
    BuryDead,
    Repair(c),
    Arrange(a),
});

words!(
    enum Arrangement {
        DamageControl,
        SubmergedAttack,
        SubmergedCruise,
        SurfaceAttack,
        SurfaceCruise,
        SurfaceAntiAir,
    }
);

words!(
    enum Compartment {
        Bridge,
        RadioRoom,
        CommandRoom,
        DieselEngines,
        ElectricEngines,
        BowTorpedo,
        BowQuarters,
        SternQuarters,
        SternTorpedo,
        DeckGun,
        Flak,
        DamageControl,
    }
);

words!(enum GunCommand {
    Man { station, manned },
    Target { station, target },
    TargetSite { station, site },
    Mode { station, mode },
    Range { station, range },
    Engage { station, range },
    Aim { station, aim },
    AirTargets { priority },
    Ammo { station, ammo },
    Lay { station, lay },
    Fire { station },
});

words!(
    enum GunStation {
        Deck,
        Flak,
    }
);
words!(
    enum FireMode {
        Hold,
        FireAtWill,
    }
);
words!(
    enum AimPoint {
        Hull,
        Waterline,
        CommandDeck,
        Weapons,
    }
);
words!(
    enum AirPriority {
        Any,
        Fighters,
        Bombers,
        Closing,
    }
);
words!(
    enum AmmoKind {
        ArmourPiercing,
        HighExplosive,
        AntiAircraft,
        Star,
    }
);
words!(struct GunLay { mount, bearing, elevation });

words!(enum WeaponsCommand {
    AutoLoading(on),
    Move { from, to },
    TubeDoor { tube, open },
});

words!(
    enum Store {
        Tube,
        ForeReserve,
        AftReserve,
        ForeExternal,
        AftExternal,
    }
);
words!(struct StorePlace { store, index });

words!(
    enum Scope {
        Attack,
        Observation,
    }
);

words!(enum RadarCommand {
    Power(on),
    Sweep,
    Focus { bearing },
});

words!(
    enum Fitting {
        Aerial,
        Hatches,
        Flag,
        CrewOnDeck,
    }
);

words!(
    enum DebugCommand {
        HoldWeather(w),
        ShiftClock(s),
        DataChanged(t),
    }
);

words!(struct HeldWeather { fog, clouds, precip, snow, wind_speed, wind_heading_deg });

words!(struct Order { unit, command });

/// One order as words (`3 Fire 2 1.5707963267948966 4 0`).
pub fn write(order: &Order) -> String {
    let mut out = String::new();
    order.put(&mut out);
    out
}

/// Reads one order written by `write`; every word must be used.
pub fn read(line: &str) -> Result<Order, OrderTextError> {
    let bad = |why: String| OrderTextError {
        line: line.to_string(),
        why,
    };
    let mut w = Words::new(line);
    let order = Order::take(&mut w).map_err(bad)?;
    match w.words.next() {
        None => Ok(order),
        Some(extra) => Err(bad(format!("`{extra}` left over"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn order(command: Command) -> Order {
        Order {
            unit: UnitId(3),
            command,
        }
    }

    /// One of every command shape reads back to the same order, bit for bit.
    #[test]
    fn orders_read_back_exactly() {
        let place = |store, index| StorePlace { store, index };
        let commands = [
            Command::Telegraph(EngineOrder::Flank),
            Command::Speed(-1.25),
            Command::Course(0.1 + 0.2),
            Command::Rudder(f64::MIN_POSITIVE),
            Command::Depth(f64::INFINITY),
            Command::CrashDive,
            Command::Fire {
                tube: 2,
                course: std::f64::consts::PI,
                depth: 4.0,
                speed_setting: 1,
            },
            Command::Tdc(TdcCommand::Lock(Some(UnitId(7)))),
            Command::Tdc(TdcCommand::Lock(None)),
            Command::Tdc(TdcCommand::StraightRun(None)),
            Command::Tdc(TdcCommand::Pistol(Pistol::Magnetic)),
            Command::Tdc(TdcCommand::SalvoTubes(0b1011)),
            Command::Crew(CrewCommand::MoveCompartment {
                from: Compartment::BowQuarters,
                to: Compartment::Flak,
            }),
            Command::Crew(CrewCommand::Repair(None)),
            Command::Guns(GunCommand::Lay {
                station: GunStation::Deck,
                lay: Some(GunLay {
                    mount: 1,
                    bearing: -0.5,
                    elevation: 0.02,
                }),
            }),
            Command::Guns(GunCommand::Range {
                station: GunStation::Flak,
                range: None,
            }),
            Command::Weapons(WeaponsCommand::Move {
                from: place(Store::ForeReserve, 3),
                to: place(Store::Tube, 0),
            }),
            Command::Periscope {
                scope: Scope::Observation,
                extension: 0.75,
            },
            Command::Radar(RadarCommand::Focus { bearing: 1.0 }),
            Command::Fitting {
                fitting: Fitting::CrewOnDeck,
                up: true,
            },
            Command::Report(RadioReport::Weather),
            Command::Debug(DebugCommand::HoldWeather(Some(HeldWeather {
                fog: 2,
                clouds: -1,
                precip: 0,
                snow: true,
                wind_speed: 7.5,
                wind_heading_deg: 270.0,
            }))),
            Command::Debug(DebugCommand::ShiftClock(-3600)),
            Command::HoldFatigue(false),
        ];
        for c in commands {
            let o = order(c);
            let text = write(&o);
            assert_eq!(read(&text).unwrap(), o, "{text}");
            assert!(!text.contains(['\n', ';', '=']), "{text}");
        }
        // NaN is not equal to itself: compare the bits.
        let text = write(&order(Command::Course(f64::NAN)));
        let Command::Course(v) = read(&text).unwrap().command else {
            panic!("{text}");
        };
        assert!(v.is_nan());
    }

    #[test]
    fn bad_lines_are_refused() {
        assert_eq!(write(&order(Command::CrashDive)), "3 CrashDive");
        for line in [
            "",
            "3",
            "x CrashDive",
            "3 Dive",
            "3 Fire 2 1.0 4",
            "3 CrashDive now",
            "3 Telegraph Fast",
        ] {
            assert!(read(line).is_err(), "{line}");
        }
    }
}
