//! Crew stations: what a socket is for, the sockets of a model, and which gets a figure.

use super::*;

/// What a crew socket is for (socket name suffix after `DMY_Soclu`; mapping of the codes in
/// `notes/content/presentation/interior-and-crew.md`, "Crew stations").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Station {
    /// `CH`: chief engineer at the diving station (graph `chief_helsman`).
    Chief,
    /// `HA`: aft planesman (graph `helm_aft`).
    HelmAft,
    /// `HF`: fore planesman (graph `helm_fore`).
    HelmFore,
    /// `N`: navigator (graph `navigator_officer`).
    Navigator,
    /// `PM`: pump/trim man (graph `pump_sailor`).
    Pump,
    /// `WP`: weapons officer (graph `weapon_officer`).
    Weapons,
    /// `RA`: radio operator (graph `po_ra`).
    Radio,
    /// `SN`: sound man (graphs `of_sn`, `sn_type2`).
    Sonar,
    /// `POS_<NE|NW|SE|SW>`: lookout on the bridge (graph `POSWatch`).
    Lookout,
    /// `UZO`: watch officer on the bridge (graph `UzoOfficer`).
    WatchOfficer,
    /// A deck gun's crew (driver clips `POS_88_…`).
    DeckGun,
    /// A flak gun's crew (driver clips `POS_AA_…`, `POS_20mmTwin…`).
    Flak,
}

impl Station {
    /// Compartment id of the roster and simulation (`notes/content/rules/crew.md`): bridge 0, radio 1,
    /// command room 2, deck gun 9, flak 10.
    pub fn compartment(self) -> i64 {
        match self {
            Station::Lookout | Station::WatchOfficer => 0,
            Station::Radio | Station::Sonar => 1,
            Station::DeckGun => 9,
            Station::Flak => 10,
            _ => 2,
        }
    }

    /// An officer's station.
    pub fn officer(self) -> bool {
        matches!(
            self,
            Station::Chief | Station::Navigator | Station::Weapons | Station::WatchOfficer
        )
    }

    /// Inside the boat (always manned in the rooms).
    pub fn interior(self) -> bool {
        self.compartment() == 1 || self.compartment() == 2
    }

    /// Wears the headset (the radio and sound men; observed in the radio room,
    /// `notes/observed/presentation/interior.md`).
    pub fn headset(self) -> bool {
        matches!(self, Station::Radio | Station::Sonar)
    }

    /// The sector a bridge figure watches (`IsContactTarget`, `RotateToTarget`): a lookout
    /// his quarter, the watch officer all round. The centre is the way the man faces at
    /// rest: from the socket's transform when known ([`Watch::facing`]), else by the
    /// socket's name as the stock conning towers have them (`POS_NE` the bow, `SE` the
    /// starboard beam, `SW` the stern, `NW` the port beam: their sockets' facings, read
    /// from the data).
    pub fn watch(self, socket_name: &str) -> Option<Watch> {
        use std::f32::consts::PI;
        match self {
            Station::WatchOfficer => Some(Watch {
                centre: 0.0,
                half: PI,
                scan: 0.0,
            }),
            Station::Lookout => {
                let n = socket_name.trim().to_ascii_lowercase();
                let centre = match n.rsplit('_').next()? {
                    "ne" => 0f32,
                    "se" => 90.0,
                    "sw" => 180.0,
                    "nw" => 270.0,
                    _ => return None,
                };
                Some(Watch {
                    centre: centre.to_radians(),
                    half: LOOKOUT_SECTOR_HALF_DEGREES.to_radians(),
                    scan: 0.0,
                })
            }
            _ => None,
        }
    }

    /// Order in which officers of a compartment take the stations (*our choice*: roster
    /// order onto chief, navigator, weapons officer, the order of the crew screen's
    /// CE / NO / WP posts).
    fn officer_rank(self) -> usize {
        match self {
            Station::Chief | Station::WatchOfficer => 0,
            Station::Navigator => 1,
            Station::Weapons => 2,
            _ => 3,
        }
    }
}

/// A crew socket of a model (`DMY_Soclu…` node).
#[derive(Debug, Clone, PartialEq)]
pub struct CrewSocket {
    /// The socket node (index into [`Model::nodes`]).
    pub node: usize,
    /// Node name.
    pub name: String,
    /// What it is for.
    pub station: Station,
    /// One of the second set of bridge sockets (`POSR_…`, `UZOR`, graphs `…R`): the same
    /// posts for the figures with the mirrored animations; one set is manned at a time.
    pub alternate: bool,
    /// `StateMachineCtl.GraphName`, if the socket has one.
    pub graph: Option<String>,
    /// The `ExtAnimCtl` clip and range driving the figure (gun crews).
    pub clip: Option<(String, Driver)>,
}

impl CrewSocket {
    /// A socket from a node name and its controllers' graph and clip; `None` for a node that
    /// is no crew socket.
    pub fn new(
        node: usize,
        name: &str,
        graph: Option<String>,
        clip: Option<(String, Driver)>,
    ) -> Option<Self> {
        let lower = name.trim().to_ascii_lowercase();
        let rest = lower.strip_prefix("dmy_soclu")?;
        let code = rest.trim_start_matches('_');
        let (station, alternate) = if let Some((c, _)) = &clip {
            let c = c.to_ascii_lowercase();
            (
                if c.contains("_88") {
                    Station::DeckGun
                } else {
                    Station::Flak
                },
                false,
            )
        } else {
            match code {
                "ch" => (Station::Chief, false),
                "ha" => (Station::HelmAft, false),
                "hf" => (Station::HelmFore, false),
                "n" | "na" => (Station::Navigator, false),
                "pm" => (Station::Pump, false),
                "wp" | "wo" => (Station::Weapons, false),
                "ra" => (Station::Radio, false),
                "sn" => (Station::Sonar, false),
                "uzo" => (Station::WatchOfficer, false),
                "uzor" => (Station::WatchOfficer, true),
                c if c.starts_with("posr_") => (Station::Lookout, true),
                c if c.starts_with("pos_") => (Station::Lookout, false),
                _ => return None,
            }
        };
        Some(CrewSocket {
            node,
            name: name.to_string(),
            station,
            alternate,
            graph,
            clip,
        })
    }

    /// The socket of a node from its scene controllers (`ModelBuilder`).
    pub(crate) fn from_scene(
        node: usize,
        name: &str,
        controllers: &mut dyn Iterator<Item = &Controller>,
    ) -> Option<Self> {
        if !name
            .trim()
            .get(..9)
            .is_some_and(|p| p.eq_ignore_ascii_case("dmy_soclu"))
        {
            return None;
        }
        let mut graph = None;
        let mut clip = None;
        for c in controllers {
            if c.class == STATE_CONTROLLER_CLASS {
                graph = graph.or_else(|| tree_str(c, "GraphName"));
            } else if c.class == crate::anim::DRIVER_CLASS
                && let Some(name) = tree_str(c, "AnimName")
            {
                let tree = controllers::decode(c).ok();
                let value = |k: &str| {
                    tree.as_ref()
                        .and_then(|b| b.tree())
                        .and_then(|t| t.get(k).and_then(Value::as_f32))
                        .unwrap_or(0.0)
                };
                clip = Some((
                    name,
                    Driver {
                        min: value("MinValue"),
                        max: value("MaxValue"),
                    },
                ));
            }
        }
        CrewSocket::new(node, name, graph, clip)
    }
}

/// A string property of a controller's property tree (trimmed, non-empty).
fn tree_str(c: &Controller, key: &str) -> Option<String> {
    let body = controllers::decode(c).ok()?;
    let s = body.tree()?.get(key)?.as_str()?.trim().to_string();
    (!s.is_empty()).then_some(s)
}

/// Which sockets get a figure: the station's crew from the roster, in roster order, the
/// officers by post onto the officer stations, the others onto the rest; a station without
/// a man of its compartment gets a default look when `fill` says so. Of the two bridge
/// socket sets only the first is used. Returns (socket index, look) pairs.
pub fn assign(
    sockets: &[CrewSocket],
    roster: &[RosterMan],
    fill: impl Fn(&CrewSocket) -> bool,
) -> Vec<(usize, CrewLook)> {
    let mut used = vec![false; roster.len()];
    let mut order: Vec<usize> = (0..sockets.len())
        .filter(|&i| !sockets[i].alternate)
        .collect();
    // Officer stations first, in the crew screen's order; then the others in socket order.
    order.sort_by_key(|&i| {
        let s = sockets[i].station;
        (!s.officer(), s.officer_rank(), i)
    });
    let mut out = Vec::new();
    for i in order {
        let s = &sockets[i];
        let officer = s.station.officer();
        let comp = s.station.compartment();
        let man = roster
            .iter()
            .enumerate()
            .position(|(k, m)| !used[k] && m.compartment == comp && (m.crew_type == 2) == officer);
        let look = match man {
            Some(k) => {
                used[k] = true;
                Some(roster[k].look)
            }
            None if fill(s) => Some(CrewLook::default_from(roster, officer, i as u32)),
            None => None,
        };
        if let Some(look) = look {
            out.push((i, look));
        }
    }
    out.sort_by_key(|(i, _)| *i);
    out
}
