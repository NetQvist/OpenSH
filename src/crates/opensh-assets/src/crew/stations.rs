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

    /// Wears the headset (the radio and sound men).
    pub fn headset(self) -> bool {
        matches!(self, Station::Radio | Station::Sonar)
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
    /// One of the storm set of bridge sockets (`POSR_…`, `UZOR`, graphs `…R`): the bridge
    /// watch's places in rough weather; one set is manned at a time
    /// ([`CrewSet::set_storm`]).
    pub alternate: bool,
    /// `StateMachineCtl.GraphName`, if the socket has one.
    pub graph: Option<String>,
    /// The `ExtAnimCtl` clip and range driving the figure (gun crews).
    pub clip: Option<(String, Driver)>,
    /// The socket's `WatchMan` record (the bridge watch's sector and sweep).
    pub watch_man: Option<WatchMan>,
}

/// Controller class of a bridge man's watch.
pub const WATCH_MAN_CLASS: &str = "WatchMan";

/// A bridge man's watch as his socket's `WatchMan` record gives it *(data: every bridge
/// socket of every conning tower in the three sets; stock type VIIC: the four lookouts
/// 0–90°, 90–180°, 180–270° and 270–360°, the watch officer 0–360°, the storm set
/// repeating them)*. Headings are degrees in the conning tower's frame: bearings from the
/// bow, clockwise ([`Watch`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WatchMan {
    /// The sector's first limit (`LeftLimit`, degrees).
    pub left: f32,
    /// The sector's second limit (`RightLimit`, degrees; at or past `left`).
    pub right: f32,
    /// The heading he starts at (`IniAngle`, degrees; clamped into the sector).
    pub start: f32,
    /// His own sweep speed (`RotSpeed`, degrees per second) until a `StartRotate` gives
    /// another.
    pub speed: f32,
    /// He sweeps from the start (`Active`).
    pub active: bool,
}

impl WatchMan {
    /// The record of a `WatchMan` controller; `None` if it does not decode or lacks a
    /// limit.
    pub fn from_controller(c: &Controller) -> Option<Self> {
        let body = controllers::decode(c).ok()?;
        let tree = body.tree()?;
        let f = |k: &str| {
            tree.get(k)
                .and_then(Value::as_f32)
                .filter(|v| v.is_finite())
        };
        Some(WatchMan {
            left: f("LeftLimit")?,
            right: f("RightLimit")?,
            start: f("IniAngle").unwrap_or(0.0),
            speed: f("RotSpeed").unwrap_or(0.0),
            active: tree.get("Active").and_then(Value::as_bool).unwrap_or(false),
        })
    }

    /// The watch it gives a man whose socket faces `centre` at rest (a bearing from the
    /// bow, radians, clockwise; [`Watch::facing`]).
    pub fn watch(&self, centre: f32) -> Watch {
        let left = self.left.to_radians();
        // A sector given backwards is read from its first limit clockwise to its second.
        let mut right = self.right.to_radians();
        if right < left {
            right += std::f32::consts::TAU * ((left - right) / std::f32::consts::TAU).ceil();
        }
        Watch {
            centre,
            left,
            right,
            start: self.start.to_radians(),
            speed: self.speed.max(0.0),
            active: self.active,
            post: 0,
            storm: false,
        }
    }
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
            watch_man: None,
        })
    }

    /// The bridge post the socket stands for, the same for both sets (`pos_ne` for
    /// `DMY_Soclu_POS_NE` and `DMY_Soclu_POSR_NE`, `uzo` for `UZO` and `UZOR`); `None` for a
    /// socket of no bridge post.
    pub fn post(&self) -> Option<String> {
        if !matches!(self.station, Station::Lookout | Station::WatchOfficer) {
            return None;
        }
        let lower = self.name.trim().to_ascii_lowercase();
        let code = lower.strip_prefix("dmy_soclu")?.trim_start_matches('_');
        Some(match code {
            "uzor" => "uzo".to_string(),
            c => c
                .strip_prefix("posr_")
                .map_or_else(|| c.to_string(), |rest| format!("pos_{rest}")),
        })
    }

    /// The watch of a bridge man on this socket ([`WatchMan::watch`]) with his rest
    /// heading not yet known (0: the bow; [`CrewSet::face_watch`] sets it from the
    /// socket's transform); `None` for a socket without a `WatchMan` record.
    pub fn watch(&self) -> Option<Watch> {
        let mut w = self.watch_man?.watch(0.0);
        w.post = self.post().map_or(0, |p| post_number(&p));
        w.storm = self.alternate;
        Some(w)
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
        let mut watch_man = None;
        for c in controllers {
            if c.class == WATCH_MAN_CLASS {
                watch_man = watch_man.or_else(|| WatchMan::from_controller(c));
            } else if c.class == STATE_CONTROLLER_CLASS {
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
        let mut socket = CrewSocket::new(node, name, graph, clip)?;
        socket.watch_man = watch_man;
        Some(socket)
    }
}

/// A number for a bridge post key ([`CrewSocket::post`]; FNV-1a, never 0).
fn post_number(key: &str) -> u32 {
    let h = key.bytes().fold(0x811c_9dc5u32, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
    });
    h.max(1)
}

/// A string property of a controller's property tree (trimmed, non-empty).
fn tree_str(c: &Controller, key: &str) -> Option<String> {
    let body = controllers::decode(c).ok()?;
    let s = body.tree()?.get(key)?.as_str()?.trim().to_string();
    (!s.is_empty()).then_some(s)
}

/// Which sockets get a figure: the station's crew from the roster, in roster order, the
/// officers by post onto the officer stations, the others onto the rest; a station without
/// a man of its compartment gets a default look when `fill` says so. A socket of the
/// bridge's storm set gets the look of the same post's normal socket (the same man stands
/// there in rough weather; [`CrewSet::set_storm`]), none if that post is empty or either
/// socket lacks its `WatchMan` record (the change of sets goes by the watch). Returns
/// (socket index, look) pairs in socket order.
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
    // The storm set: the same men as the normal posts. Only posts whose two sockets both
    // carry a watch (`WatchMan`) can change over; any other storm socket stays empty (its
    // man would stand beside the post's man).
    let storm: Vec<(usize, CrewLook)> = (0..sockets.len())
        .filter(|&i| sockets[i].alternate && sockets[i].watch_man.is_some())
        .filter_map(|i| {
            let post = sockets[i].post()?;
            out.iter()
                .find(|(j, _)| {
                    let s = &sockets[*j];
                    !s.alternate && s.watch_man.is_some() && s.post().as_ref() == Some(&post)
                })
                .map(|(_, look)| (i, *look))
        })
        .collect();
    out.extend(storm);
    out.sort_by_key(|(i, _)| *i);
    out
}
