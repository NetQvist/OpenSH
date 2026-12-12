//! Save types of a running patrol (ADR 0021 point 5; `documentation/saves.md`, "Patrol
//! saves"). **A skeleton**: the types, their document form and the capture from the
//! simulation exist; restoring a simulation from them, the crew roster and the stores do
//! not yet (the list of what remains is in `saves.md`).
//!
//! The save is built from these explicit types, never by dumping the simulation's tables:
//! units are named by their data class and their own name, positions are map metres
//! (`opensh_core::coords::WorldPos`: x east, y up, z south), angles degrees, speeds m/s,
//! and nothing refers to a runtime index. The randomness is the simulation's seed and its
//! position, the tick (the simulation derives every stream from the seed and the tick).
//!
//! Document (format [`PATROL_FORMAT`], kind `patrol`): `[patrol]` with `Time`, `Seed`,
//! `Tick`, `OriginX/Y/Z`, `Units`; then `[unit <i>]` per unit with `Class`, `Name`, `Kind`,
//! `Side`, `Player`, `Alive`, `X`, `Y`, `Z`, `Heading`, `Speed` and the optional parts:
//! orders (`OrderedSpeed`, `OrderedCourse`, `OrderedDepth`), damage (`Integrity`,
//! `Flooding` per compartment stern first, `System.<name>`), crew (`Crew<k>` =
//! `name|station|health|fatigue`), stores (`Torpedo.<type>`, `Shells.<gun>`, `Fuel`,
//! `Battery`).

use opensh_core::coords::WorldPos;
use opensh_save::{DocSection, Kind, SaveDoc, SaveError, SaveProfile, Schema};
use opensh_sim::damage::BoatSystem;
use opensh_sim::state::{Side, UnitKind};
use opensh_sim::{SimState, UnitId};

use super::iso;
use crate::time::CampaignTime;

/// The patrol save format this build writes and reads.
pub const PATROL_FORMAT: u32 = 1;

/// The patrol save's formats (one so far).
pub const SCHEMA: Schema = Schema {
    kind: Kind::Patrol,
    oldest: 1,
    current: PATROL_FORMAT,
    steps: &[],
    legacy_format: None,
};

/// A position in map metres (x east, y up, z south; ADR 0014).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct MapPos {
    /// East (m).
    pub x: f64,
    /// Up (m).
    pub y: f64,
    /// South (m).
    pub z: f64,
}

impl From<WorldPos> for MapPos {
    fn from(p: WorldPos) -> MapPos {
        MapPos {
            x: p.0.x,
            y: p.0.y,
            z: p.0.z,
        }
    }
}

impl From<MapPos> for WorldPos {
    fn from(p: MapPos) -> WorldPos {
        WorldPos::new(p.x, p.y, p.z)
    }
}

/// The simulation's randomness: the seed and its position.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RngSave {
    /// `SimState::seed`.
    pub seed: u64,
    /// The tick (the position of every stream derived from the seed).
    pub tick: u64,
}

/// Orders a unit is following.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct OrdersSave {
    /// Exact speed to hold (m/s), if ordered.
    pub speed_mps: Option<f64>,
    /// Course to hold (degrees true), if ordered.
    pub course_deg: Option<f64>,
    /// Depth to hold (m).
    pub depth_m: f64,
}

/// A unit's damage.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DamageSave {
    /// Hull integrity 0..1.
    pub integrity: f64,
    /// How full each compartment is (0..1), stern first.
    pub flooding: Vec<f64>,
    /// Boat systems by name ([`system_key`]) and their health 0..1.
    pub systems: Vec<(String, f64)>,
}

/// One crew member (not captured yet).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CrewMemberSave {
    /// The name.
    pub name: String,
    /// The station or compartment by its data name.
    pub station: String,
    /// Health 0..1.
    pub health: f64,
    /// Fatigue 0..1.
    pub fatigue: f64,
}

/// What a unit carries (only the battery is captured yet).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct StoresSave {
    /// Torpedoes aboard by the data's torpedo type name.
    pub torpedoes: Vec<(String, u32)>,
    /// Gun rounds by the gun's data name.
    pub shells: Vec<(String, u32)>,
    /// Fuel 0..1, if the unit has a fuel figure.
    pub fuel: Option<f64>,
    /// Battery charge 0..1, if the unit has a battery.
    pub battery: Option<f64>,
}

/// One unit.
#[derive(Debug, Clone, PartialEq)]
pub struct UnitSave {
    /// The data class name.
    pub class: String,
    /// The unit's own name.
    pub name: String,
    /// What it is.
    pub kind: UnitKind,
    /// Its side.
    pub side: Side,
    /// The player's boat.
    pub player: bool,
    /// Not sunk or spent.
    pub alive: bool,
    /// Where it is.
    pub position: MapPos,
    /// Heading (degrees true).
    pub heading_deg: f64,
    /// Speed through the water (m/s).
    pub speed_mps: f64,
    /// Its orders.
    pub orders: Option<OrdersSave>,
    /// Its damage (units with a hull).
    pub damage: Option<DamageSave>,
    /// Its crew (the player's boat; not captured yet).
    pub crew: Vec<CrewMemberSave>,
    /// Its stores.
    pub stores: StoresSave,
}

/// A running patrol.
#[derive(Debug, Clone, PartialEq)]
pub struct PatrolSave {
    /// The campaign clock.
    pub time: CampaignTime,
    /// The randomness.
    pub rng: RngSave,
    /// The mission frame's origin.
    pub origin: MapPos,
    /// The units in the scenario (removed ones left out).
    pub units: Vec<UnitSave>,
}

/// The save name of a boat system (fixed here, independent of the enum's spelling).
pub fn system_key(s: BoatSystem) -> &'static str {
    match s {
        BoatSystem::Hydrophone => "Hydrophone",
        BoatSystem::Sonar => "Sonar",
        BoatSystem::Diesels => "Diesels",
        BoatSystem::ElectricMotors => "ElectricMotors",
        BoatSystem::Batteries => "Batteries",
        BoatSystem::Pumps => "Pumps",
        BoatSystem::BowPlanes => "BowPlanes",
        BoatSystem::SternPlanes => "SternPlanes",
        BoatSystem::Rudder => "Rudder",
        BoatSystem::Propellers => "Propellers",
        BoatSystem::BowTubes => "BowTubes",
        BoatSystem::SternTubes => "SternTubes",
    }
}

fn kind_key(k: UnitKind) -> &'static str {
    match k {
        UnitKind::Submarine => "submarine",
        UnitKind::Ship => "ship",
        UnitKind::Torpedo => "torpedo",
        UnitKind::Aircraft => "aircraft",
    }
}

fn kind_of(s: &str) -> Option<UnitKind> {
    [
        UnitKind::Submarine,
        UnitKind::Ship,
        UnitKind::Torpedo,
        UnitKind::Aircraft,
    ]
    .into_iter()
    .find(|&k| kind_key(k) == s)
}

fn side_key(s: Side) -> &'static str {
    match s {
        Side::Axis => "axis",
        Side::Allies => "allies",
        Side::Neutral => "neutral",
    }
}

fn side_of(s: &str) -> Option<Side> {
    [Side::Axis, Side::Allies, Side::Neutral]
        .into_iter()
        .find(|&k| side_key(k) == s)
}

impl PatrolSave {
    /// Captures `state` at campaign time `time`: the units (removed ones left out) with
    /// their class, name, side, place, heading, speed, orders, hull damage and battery.
    /// Crew and the other stores are left empty for now.
    pub fn capture(state: &SimState, time: CampaignTime) -> PatrolSave {
        let origin = state.mission_origin.unwrap_or(WorldPos::ORIGIN);
        let units = state
            .units
            .iter()
            .enumerate()
            .filter(|(_, u)| !u.removed)
            .map(|(i, u)| {
                let id = UnitId(i as u32);
                let body = &state.bodies[i];
                let helm = state.physics.helm(id);
                let hull = state.damage.hull(id).is_some();
                let damage = hull.then(|| DamageSave {
                    integrity: state.damage.integrity(id),
                    flooding: state.damage.compartments(id),
                    systems: if u.kind == UnitKind::Submarine {
                        BoatSystem::ALL
                            .iter()
                            .map(|&s| {
                                (system_key(s).to_string(), state.damage.system_health(id, s))
                            })
                            .collect()
                    } else {
                        Vec::new()
                    },
                });
                UnitSave {
                    class: state.classes[u.class.0 as usize].name.clone(),
                    name: u.name.clone(),
                    kind: u.kind,
                    side: u.side,
                    player: u.player,
                    alive: u.alive,
                    position: origin.offset(body.position).into(),
                    heading_deg: body.heading.to_degrees().rem_euclid(360.0),
                    speed_mps: body.speed,
                    orders: (u.kind != UnitKind::Torpedo).then(|| OrdersSave {
                        speed_mps: helm.ordered_speed,
                        course_deg: helm
                            .ordered_course
                            .map(|c| c.to_degrees().rem_euclid(360.0)),
                        depth_m: helm.ordered_depth,
                    }),
                    damage,
                    crew: Vec::new(),
                    stores: StoresSave {
                        battery: (u.kind == UnitKind::Submarine).then(|| state.physics.battery(id)),
                        ..StoresSave::default()
                    },
                }
            })
            .collect();
        PatrolSave {
            time,
            rng: RngSave {
                seed: state.seed,
                tick: state.tick.0,
            },
            origin: origin.into(),
            units,
        }
    }

    /// The patrol's sections (without header and end marker).
    pub fn to_doc(&self) -> SaveDoc {
        let mut doc = SaveDoc::new();
        doc.section_mut("patrol")
            .set("Time", iso(self.time))
            .set("Seed", self.rng.seed)
            .set("Tick", self.rng.tick)
            .set("OriginX", self.origin.x)
            .set("OriginY", self.origin.y)
            .set("OriginZ", self.origin.z)
            .set("Units", self.units.len());
        for (i, u) in self.units.iter().enumerate() {
            write_unit(doc.section_mut(&format!("unit {i}")), u);
        }
        doc
    }

    /// Reads a patrol from its sections.
    pub fn from_doc(doc: &SaveDoc) -> Result<PatrolSave, SaveError> {
        let p = doc.require("patrol")?;
        let t = p.require("Time")?;
        let n: usize = p.parse("Units")?;
        Ok(PatrolSave {
            time: CampaignTime::parse(t).ok_or_else(|| p.bad("Time", t))?,
            rng: RngSave {
                seed: p.parse("Seed")?,
                tick: p.parse("Tick")?,
            },
            origin: MapPos {
                x: p.parse("OriginX")?,
                y: p.parse("OriginY")?,
                z: p.parse("OriginZ")?,
            },
            units: (0..n)
                .map(|i| doc.require(&format!("unit {i}")).and_then(read_unit))
                .collect::<Result<_, _>>()?,
        })
    }

    /// Save text (current format, sealed) made with `profile`.
    pub fn to_text(&self, profile: &SaveProfile) -> String {
        opensh_save::compose(&SCHEMA, profile, &self.to_doc())
    }

    /// Reads save text made with the `running` profile.
    pub fn from_text(text: &str, running: &SaveProfile) -> Result<PatrolSave, SaveError> {
        PatrolSave::from_doc(&opensh_save::load(text, &SCHEMA, running)?.doc)
    }
}

fn write_unit(s: &mut DocSection, u: &UnitSave) {
    s.set("Class", &u.class)
        .set("Name", &u.name)
        .set("Kind", kind_key(u.kind))
        .set("Side", side_key(u.side))
        .set("Player", u8::from(u.player))
        .set("Alive", u8::from(u.alive))
        .set("X", u.position.x)
        .set("Y", u.position.y)
        .set("Z", u.position.z)
        .set("Heading", u.heading_deg)
        .set("Speed", u.speed_mps);
    if let Some(o) = &u.orders {
        if let Some(v) = o.speed_mps {
            s.set("OrderedSpeed", v);
        }
        if let Some(v) = o.course_deg {
            s.set("OrderedCourse", v);
        }
        s.set("OrderedDepth", o.depth_m);
    }
    if let Some(d) = &u.damage {
        s.set("Integrity", d.integrity).set(
            "Flooding",
            d.flooding
                .iter()
                .map(f64::to_string)
                .collect::<Vec<_>>()
                .join(","),
        );
        for (name, h) in &d.systems {
            s.set(&format!("System.{name}"), h);
        }
    }
    for (k, c) in u.crew.iter().enumerate() {
        let f = |v: &str| v.replace('|', " ");
        s.set(
            &format!("Crew{k}"),
            format!(
                "{}|{}|{}|{}",
                f(&c.name),
                f(&c.station),
                c.health,
                c.fatigue
            ),
        );
    }
    for (t, n) in &u.stores.torpedoes {
        s.set(&format!("Torpedo.{t}"), n);
    }
    for (g, n) in &u.stores.shells {
        s.set(&format!("Shells.{g}"), n);
    }
    if let Some(v) = u.stores.fuel {
        s.set("Fuel", v);
    }
    if let Some(v) = u.stores.battery {
        s.set("Battery", v);
    }
}

/// The `(name, value)` pairs of keys `<prefix>.<name>` in order.
fn prefixed<T: std::str::FromStr>(
    s: &DocSection,
    prefix: &str,
) -> Result<Vec<(String, T)>, SaveError> {
    s.entries()
        .filter_map(|(k, v)| {
            let name = k.strip_prefix(prefix)?.strip_prefix('.')?;
            Some(
                v.trim()
                    .parse()
                    .map(|x| (name.to_string(), x))
                    .map_err(|_| s.bad(k, v)),
            )
        })
        .collect()
}

fn read_unit(s: &DocSection) -> Result<UnitSave, SaveError> {
    let kind = s.require("Kind")?;
    let side = s.require("Side")?;
    let flag = |k: &str| s.parse::<u8>(k).map(|v| v != 0);
    let orders = match s.parse_opt::<f64>("OrderedDepth")? {
        Some(depth_m) => Some(OrdersSave {
            speed_mps: s.parse_opt("OrderedSpeed")?,
            course_deg: s.parse_opt("OrderedCourse")?,
            depth_m,
        }),
        None => None,
    };
    let damage = match s.parse_opt::<f64>("Integrity")? {
        Some(integrity) => Some(DamageSave {
            integrity,
            flooding: match s.get("Flooding").unwrap_or("") {
                "" => Vec::new(),
                v => v
                    .split(',')
                    .map(|x| x.trim().parse().map_err(|_| s.bad("Flooding", v)))
                    .collect::<Result<_, _>>()?,
            },
            systems: prefixed(s, "System")?,
        }),
        None => None,
    };
    let crew = (0..)
        .map_while(|k| {
            let key = format!("Crew{k}");
            s.get(&key).map(|v| (key, v))
        })
        .map(|(key, v)| {
            let c: Vec<&str> = v.split('|').collect();
            match c.as_slice() {
                [name, station, health, fatigue] => Ok(CrewMemberSave {
                    name: name.to_string(),
                    station: station.to_string(),
                    health: health.parse().map_err(|_| s.bad(&key, v))?,
                    fatigue: fatigue.parse().map_err(|_| s.bad(&key, v))?,
                }),
                _ => Err(s.bad(&key, v)),
            }
        })
        .collect::<Result<_, _>>()?;
    Ok(UnitSave {
        class: s.require("Class")?.to_string(),
        name: s.get("Name").unwrap_or("").to_string(),
        kind: kind_of(kind).ok_or_else(|| s.bad("Kind", kind))?,
        side: side_of(side).ok_or_else(|| s.bad("Side", side))?,
        player: flag("Player")?,
        alive: flag("Alive")?,
        position: MapPos {
            x: s.parse("X")?,
            y: s.parse("Y")?,
            z: s.parse("Z")?,
        },
        heading_deg: s.parse("Heading")?,
        speed_mps: s.parse("Speed")?,
        orders,
        damage,
        crew,
        stores: StoresSave {
            torpedoes: prefixed(s, "Torpedo")?,
            shells: prefixed(s, "Shells")?,
            fuel: s.parse_opt("Fuel")?,
            battery: s.parse_opt("Battery")?,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> PatrolSave {
        PatrolSave {
            time: CampaignTime::parse("1941-06-01T12:00").unwrap(),
            rng: RngSave {
                seed: 0xdead_beef,
                tick: 123_456,
            },
            origin: MapPos {
                x: 834_000.5,
                y: 0.0,
                z: -6_030_000.25,
            },
            units: vec![
                UnitSave {
                    class: "SSB".into(),
                    name: "Our boat".into(),
                    kind: UnitKind::Submarine,
                    side: Side::Axis,
                    player: true,
                    alive: true,
                    position: MapPos {
                        x: 834_100.0,
                        y: -42.5,
                        z: -6_030_500.0,
                    },
                    heading_deg: 271.25,
                    speed_mps: 2.1,
                    orders: Some(OrdersSave {
                        speed_mps: None,
                        course_deg: Some(270.0),
                        depth_m: 40.0,
                    }),
                    damage: Some(DamageSave {
                        integrity: 0.9,
                        flooding: vec![0.0, 0.25, 0.0],
                        systems: vec![("Diesels".into(), 0.5), ("Rudder".into(), 1.0)],
                    }),
                    crew: vec![CrewMemberSave {
                        name: "Hans | Two".into(),
                        station: "Bow room".into(),
                        health: 1.0,
                        fatigue: 0.3,
                    }],
                    stores: StoresSave {
                        torpedoes: vec![("TI".into(), 10), ("TII".into(), 4)],
                        shells: vec![("Deck gun".into(), 200)],
                        fuel: Some(0.8),
                        battery: Some(0.65),
                    },
                },
                UnitSave {
                    class: "NKLC".into(),
                    name: "SS Example".into(),
                    kind: UnitKind::Ship,
                    side: Side::Allies,
                    player: false,
                    alive: false,
                    position: MapPos::default(),
                    heading_deg: 0.0,
                    speed_mps: 0.0,
                    orders: None,
                    damage: None,
                    crew: Vec::new(),
                    stores: StoresSave::default(),
                },
            ],
        }
    }

    #[test]
    fn a_patrol_round_trips() {
        let p = sample();
        let stock = SaveProfile::new("stock");
        let text = p.to_text(&stock);
        assert!(text.contains("[save]\nFormat=1\nKind=patrol\n"));
        let back = PatrolSave::from_text(&text, &stock).unwrap();
        let mut want = p.clone();
        want.units[0].crew[0].name = "Hans   Two".into();
        assert_eq!(back, want);
        // A patrol save is not a career save and the other way round.
        assert!(matches!(
            super::super::from_text(&text, &stock),
            Err(SaveError::WrongKind { .. })
        ));
    }

    #[test]
    fn missing_unit_fields_are_named() {
        let mut doc = sample().to_doc();
        doc.section_mut("unit 1").remove("Side");
        let e = PatrolSave::from_doc(&doc).unwrap_err();
        assert_eq!(e.to_string(), "save: missing `Side` in [unit 1]");
        let mut doc = sample().to_doc();
        doc.section_mut("patrol").set("Units", 3);
        let e = PatrolSave::from_doc(&doc).unwrap_err();
        assert!(matches!(e, SaveError::Missing { section, .. } if section == "unit 2"));
    }

    #[test]
    fn a_simulation_is_captured() {
        use opensh_sim::physics::ShipParams;
        use opensh_sim::state::{Body, ClassParams, UnitClass};
        let mut s = SimState::new(42);
        s.mission_origin = Some(WorldPos::new(1000.0, 0.0, -2000.0));
        let class = s.add_class(UnitClass {
            name: "NKLC".into(),
            model: String::new(),
            params: ClassParams::Ship(ShipParams::default()),
        });
        let body = Body {
            position: glam::DVec3::new(10.0, 0.0, -20.0),
            heading: std::f64::consts::FRAC_PI_2,
            speed: 4.0,
            ..Body::default()
        };
        s.spawn(
            "SS Example",
            UnitKind::Ship,
            Side::Allies,
            class,
            false,
            body,
        );
        let t = CampaignTime::parse("1940-01-01T00:00").unwrap();
        let p = PatrolSave::capture(&s, t);
        assert_eq!(p.rng, RngSave { seed: 42, tick: 0 });
        assert_eq!(
            p.origin,
            MapPos {
                x: 1000.0,
                y: 0.0,
                z: -2000.0
            }
        );
        let u = &p.units[0];
        assert_eq!((u.class.as_str(), u.name.as_str()), ("NKLC", "SS Example"));
        assert_eq!(
            (u.kind, u.side, u.player, u.alive),
            (UnitKind::Ship, Side::Allies, false, true)
        );
        assert_eq!(
            u.position,
            MapPos {
                x: 1010.0,
                y: 0.0,
                z: -2020.0
            }
        );
        assert!((u.heading_deg - 90.0).abs() < 1e-9);
        assert_eq!(u.speed_mps, 4.0);
        assert!(u.orders.is_some());
        assert_eq!(u.stores.battery, None);
        // What was captured reads back from text.
        let stock = SaveProfile::new("stock");
        assert_eq!(
            PatrolSave::from_text(&p.to_text(&stock), &stock).unwrap(),
            p
        );
    }
}
