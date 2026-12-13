//! Crew figures: assembled from the crew parts of the data, placed at the models' crew
//! sockets and animated with the station clips (`notes/content/presentation/interior-and-crew.md`;
//! morph layout `notes/formats/anm.md`, "Body morphs"; design `documentation/rendering/animation.md`,
//! "Crew figures").
//!
//! - **Parts** ([`CrewParts`]): one body (`data/Crew/Body/<BodyNN>/`), a head per set
//!   (`Head/OFF/…` officers, `Head/POS/…` everyone else), the headgear (`Helmet/OFF` peaked
//!   cap, `Helmet/POS` side cap), the headset (`HPhones`) and the binoculars of the library
//!   (`Library/Binocular01.dat` in the hand, `Library/HBinocular01.dat` hanging). The body's
//!   skin is chosen at run time from the `_D` textures of `<body>/OFF_TGA` or `POS_TGA`.
//! - **Look** ([`CrewLook`]): a roster member's `Type`, `HeadIdx`, `BodyIdx`, `BodyTgaIdx`,
//!   `HasHelmet` (`crew_config_<type>_<tier>.cfg`).
//! - **Sockets** ([`CrewSocket`]): `DMY_Soclu…` nodes of a model (rooms, conning towers,
//!   gun mounts), with the state graph (`StateMachineCtl.GraphName`) or the driving clip
//!   (`ExtAnimCtl`) the data gives them, read by [`crate::ModelBuilder`] into
//!   [`Model::crew_sockets`].
//! - **Animation**: a figure's pose is a vertex morph of the whole body (decoded here, see
//!   [`BodyMorph`]) plus node tracks for the head, headgear and binocular sockets. Clips are
//!   **baked** once per data set ([`BakedClip`]): the body at a fixed rate as ready meshes
//!   shared by every figure that plays the clip, so a figure only picks a frame and poses
//!   its few nodes each frame.
//! - **Reactions** ([`graph`]): a station's state graph is decoded and run per figure
//!   ([`graph::GraphRunner`]) from what happens on the boat ([`CrewCues`]: the boat's
//!   situation, orders, shocks, who is talking); clips change with a short cross-fade.
//!   Gun crews follow their gun through the socket's driver clip (the loader's `…_fire`
//!   clip from the last shot).
//! - **Faces** ([`face`]) and **lip-sync** ([`lips`]): expression and mouth morphs of the
//!   head, blinking, the mouth from the voice line's lip-sync keys.

pub mod eyes;
pub mod face;
pub mod graph;
pub mod lips;
pub mod ranks;
pub mod walk;

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use glam::{Mat4, Quat, Vec2, Vec3};
use opensh_formats::controllers::{self, ControllerBody, MorphFrames, Value};
use opensh_formats::ini::{Ini, Section};
use opensh_formats::scene::{Controller, Mesh};
use opensh_vfs::Vfs;

pub use face::{FaceRig, FaceState};
pub use graph::{
    AttackOutcome, BoatState, CompartmentMood, CrewCues, CrewOrder, GraphRunner, Speaking,
    StateGraph, Sweep, Watch,
};
pub use lips::MouthPose;
pub use walk::Walk;

use crate::AssetError;
use crate::anim::{Clip, ClipBinding, Driver, Pose, Wrap, binding_key};
use crate::model::{AssetCache, MeshAsset, Model, ModelBuilder, build_mesh};

/// Folder of the crew parts.
pub const CREW_DIR: &str = "data/Crew";
/// Controller class naming a socket's state graph.
pub const STATE_CONTROLLER_CLASS: &str = "StateMachineCtl";
/// Rate (frames per second) at which body morphs are baked. *Our choice*: the data's morph
/// keys are 0.04–0.16 s apart; 12 per second keeps the slow idle motion smooth at a few
/// MB per clip.
pub const BAKE_RATE: f64 = 12.0;
/// Steps between two baked frames at which the body is blended (*our choice*: with
/// [`BAKE_RATE`] about 100 poses a second, so the body moves smoothly at any frame rate
/// while a figure's mesh is rewritten at most that often).
pub const BODY_BLEND_STEPS: u8 = 8;
/// Most baked frames per clip (*our choice*; caps the memory of long clips).
pub const MAX_BAKED_FRAMES: usize = 64;
/// The body's socket for the head.
pub const HEAD_SOCKET: &str = "01_DMY_Head";
/// The head's socket for headgear (cap, headset).
pub const HELMET_SOCKET: &str = "01_DMY_Helmet";
/// The body's socket for binoculars held to the eyes.
pub const BINOCULAR_SOCKET: &str = "DMY_Binocular01";
/// The body's socket for binoculars hanging on the chest.
pub const HANGING_BINOCULAR_SOCKET: &str = "DMY_HBinocular01";
/// Library models of the binoculars (held, hanging).
pub const BINOCULAR_FILES: [&str; 2] = [
    "data/Library/Binocular01.dat",
    "data/Library/HBinocular01.dat",
];
/// State graphs are small files; bigger library files are not scanned for them.
const GRAPH_FILE_MAX_BYTES: u64 = 256 << 10;
/// Cross-fade between two clips (seconds). *Our choice*: long enough to hide a jump
/// between poses, short against the clips (0.4–12 s).
pub const FADE_SECONDS: f64 = 0.25;
/// Half-width of the bridge watch's sweep (`StartRotate`; degrees). *Our guess*: each
/// lookout covers his quarter.
pub const SWEEP_HALF_DEGREES: f32 = 45.0;
/// Turn rate back to the socket's heading (`RotateToRest`; degrees per second, *our
/// choice*).
pub const REST_TURN_DEGREES: f32 = 30.0;
/// Most voice lines a figure keeps until they are taken ([`CrewFigure::take_said`]).
const MAX_SAID: usize = 4;
/// Turn rate to a sighted contact (`RotateToTarget`; degrees per second, *our choice*).
pub const TARGET_TURN_DEGREES: f32 = 60.0;
/// Half-width of a lookout's sector for `IsContactTarget` (degrees; *our reading*: the
/// four lookouts each watch their quarter).
pub const LOOKOUT_SECTOR_HALF_DEGREES: f32 = 45.0;
/// How much slower a worn-out man plays his clips (fraction of the pace lost at full
/// fatigue; *guess*, the owner 2026-12-13: the men show their fatigue).
pub const TIRED_PACE: f64 = 0.2;

/// The figure sets of the data (`OFF` and `POS` folders).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum FigureSet {
    /// `OFF`: officers (roster `Type` 2).
    Officer,
    /// `POS`: petty officers and sailors (`Type` 0 and 1). *Likely*: the folder prefixes
    /// and the rank list; the data never pairs a `Type` with a folder.
    Sailor,
}

impl FigureSet {
    /// Folder name of the set.
    pub fn folder(self) -> &'static str {
        match self {
            FigureSet::Officer => "OFF",
            FigureSet::Sailor => "POS",
        }
    }
}

/// How a crew member looks (roster indices; resolved against the parts with wrap-around,
/// because some rosters index past the parts the data ships).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CrewLook {
    /// Officer or sailor parts.
    pub set: FigureSet,
    /// `HeadIdx`.
    pub head: u32,
    /// `BodyIdx`.
    pub body: u32,
    /// `BodyTgaIdx`: the body's skin.
    pub skin: u32,
    /// `HasHelmet`: wears the set's headgear.
    pub helmet: bool,
    /// `Grad`: rank grade 0..8 (sailors 0–2, petty officers 3–5, officers 6–8; the rank
    /// patch's cell, `Ranks.ini`).
    pub grade: u8,
    /// `Qualification0` when `NrQual` > 0 (the qualification patch's cell), else `None`.
    pub qualification: Option<u8>,
}

impl CrewLook {
    /// A default look for an empty station: officers with their cap, sailors bare-headed,
    /// the head chosen by `n` (*our choice*, so neighbouring figures differ).
    pub fn default_for(officer: bool, n: u32) -> Self {
        CrewLook {
            set: if officer {
                FigureSet::Officer
            } else {
                FigureSet::Sailor
            },
            head: n,
            body: 0,
            skin: 0,
            helmet: officer,
            grade: if officer { 6 } else { 0 },
            qualification: None,
        }
    }

    /// The default look of an empty station in a crew whose men are `roster`: the look of
    /// the `n`-th man of the same kind (officer or not, wrapping), so the data set's
    /// headgear and skins show; [`CrewLook::default_for`] when the roster has none.
    pub fn default_from(roster: &[RosterMan], officer: bool, n: u32) -> Self {
        let same: Vec<&RosterMan> = roster
            .iter()
            .filter(|m| (m.crew_type == 2) == officer)
            .collect();
        match same.get(n as usize % same.len().max(1)) {
            Some(m) => CrewLook {
                head: n,
                // Not the man's own rank and qualification.
                grade: CrewLook::default_for(officer, n).grade,
                qualification: None,
                ..m.look
            },
            None => CrewLook::default_for(officer, n),
        }
    }

    /// The look of a roster section (`[CREW_MEMBER_n]`).
    pub fn from_section(s: &Section) -> Self {
        let int = |k: &str| s.get_i64(k).unwrap_or(0).clamp(0, 255) as u32;
        CrewLook {
            set: if s.get_i64("Type") == Some(2) {
                FigureSet::Officer
            } else {
                FigureSet::Sailor
            },
            head: int("HeadIdx"),
            body: int("BodyIdx"),
            skin: int("BodyTgaIdx"),
            helmet: s.get_bool("HasHelmet").unwrap_or(false),
            // Missing: the lowest grade of the man's kind.
            grade: s.get_i64("Grad").map_or(
                match s.get_i64("Type") {
                    Some(2) => 6,
                    Some(1) => 3,
                    _ => 0,
                },
                |g| g.clamp(0, 8) as u8,
            ),
            qualification: (s.get_i64("NrQual").unwrap_or(0) > 0)
                .then(|| s.get_i64("Qualification0"))
                .flatten()
                .filter(|q| (0..=8).contains(q))
                .map(|q| q as u8),
        }
    }
}

/// A man of a roster as far as his figure goes.
#[derive(Debug, Clone, PartialEq)]
pub struct RosterMan {
    /// `[CREW_MEMBER_n]`.
    pub slot: u32,
    /// `Type`: 0 sailor, 1 petty officer, 2 officer.
    pub crew_type: u8,
    /// `Index`: the officer's post (5 bridge; 3, 13, 8 command room).
    pub post: i64,
    /// `NrComp`: compartment id (`notes/content/rules/crew.md`), -1 = not aboard.
    pub compartment: i64,
    /// His look.
    pub look: CrewLook,
}

/// The named members of a roster in slot order.
pub fn roster(ini: &Ini) -> Vec<RosterMan> {
    let mut out: Vec<RosterMan> = ini
        .sections
        .iter()
        .filter(|s| !s.get("Name").unwrap_or("").trim().is_empty())
        .filter_map(|s| {
            let slot = s.name.strip_prefix("CREW_MEMBER_")?.parse().ok()?;
            Some(RosterMan {
                slot,
                crew_type: s.get_i64("Type").unwrap_or(0).clamp(0, 2) as u8,
                post: s.get_i64("Index").unwrap_or(0),
                compartment: s.get_i64("NrComp").unwrap_or(-1),
                look: CrewLook::from_section(s),
            })
        })
        .collect();
    out.sort_by_key(|m| m.slot);
    out
}

/// Roster label of an interior boat type folder (`2` → `II`, …), as the roster files name
/// it (`crew_config_<label>_<tier>.cfg`).
pub fn roster_label(boat_type: &str) -> Option<&'static str> {
    Some(match boat_type {
        "2" => "II",
        "7" => "VII",
        "9" => "IX",
        "21" => "XXI",
        _ => return None,
    })
}

/// The roster label of a boat model path (`…/NSS_Uboat7c/…` → `VII`): the type number at
/// the start of the boat folder's name after `NSS_Uboat`. *Our reading* of the folder names;
/// `None` for other units.
pub fn roster_label_of_model(path: &str) -> Option<&'static str> {
    let folder = path.split(['/', '\\']).find_map(|p| {
        p.to_ascii_lowercase()
            .strip_prefix("nss_uboat")
            .map(str::to_owned)
    })?;
    let digits: String = folder.chars().take_while(char::is_ascii_digit).collect();
    roster_label(&digits)
}

/// Path of a roster.
pub fn roster_path(label: &str, tier: u8) -> String {
    format!("data/Cfg/crew_config_{label}_{tier}.cfg")
}

/// Reads a roster through `vfs` (empty when it is missing).
pub fn read_roster(vfs: &Vfs, path: &str) -> Vec<RosterMan> {
    match vfs.read(path) {
        Ok(bytes) => roster(&Ini::parse(&bytes, opensh_formats::ini::Comments::Inline)),
        Err(e) => {
            tracing::debug!("{path}: {e}");
            Vec::new()
        }
    }
}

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

    /// The sector a bridge figure watches (`IsContactTarget`): a lookout his quarter, named
    /// by his socket (`POS_NE` …; *our reading*: N the bow, E starboard), the watch officer
    /// all round from the bow.
    pub fn watch(self, socket_name: &str) -> Option<Watch> {
        use std::f32::consts::PI;
        match self {
            Station::WatchOfficer => Some(Watch {
                centre: 0.0,
                half: PI,
            }),
            Station::Lookout => {
                let n = socket_name.trim().to_ascii_lowercase();
                let centre = match n.rsplit('_').next()? {
                    "ne" => 45f32,
                    "se" => 135.0,
                    "sw" => 225.0,
                    "nw" => 315.0,
                    _ => return None,
                };
                Some(Watch {
                    centre: centre.to_radians(),
                    half: LOOKOUT_SECTOR_HALF_DEGREES.to_radians(),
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

/// A body's vertex-morph track decoded (`anm.md`, "Body morphs"): absolute positions of
/// the body mesh's vertices per frame, in the original frame and units.
#[derive(Debug, Clone, PartialEq)]
pub struct BodyMorph {
    /// (time, frame) keys sorted by time.
    pub keys: Vec<(f32, usize)>,
    /// Frames: one position per vertex of the body mesh.
    pub frames: Vec<Vec<[f32; 3]>>,
}

impl BodyMorph {
    /// Decodes a dense morph track body: frame `f` vertex `v` is `i16 × scale + offset`,
    /// with `scale` and `offset` the frame header's two `f32` and three packed values per
    /// vertex (x, y, z). `None` when the frames do not match `vertices` or are not
    /// decodable. Masked tracks: [`face::decode_morph`].
    pub fn decode(track: &controllers::MorphTrack, vertices: usize) -> Option<BodyMorph> {
        let MorphFrames::Frames {
            vertex_count,
            frames,
        } = &track.frames
        else {
            return None;
        };
        if *vertex_count as usize != vertices * 3 || frames.is_empty() {
            return None;
        }
        let frames: Vec<Vec<[f32; 3]>> = frames
            .iter()
            .map(|f| {
                let h = f.header;
                let scale = f32::from_le_bytes([h[0], h[1], h[2], h[3]]);
                let offset = f32::from_le_bytes([h[4], h[5], h[6], h[7]]);
                let (scale, offset) = if scale.is_finite() && offset.is_finite() {
                    (scale, offset)
                } else {
                    (0.0, 0.0)
                };
                f.data
                    .chunks_exact(3)
                    .map(|c| [c[0], c[1], c[2]].map(|v| f32::from(v as i16) * scale + offset))
                    .collect()
            })
            .collect();
        Self::from_frames(track, frames)
    }

    /// A morph from decoded frames and the track's keys (keys naming a missing frame are
    /// dropped); `None` without frames.
    pub fn from_frames(
        track: &controllers::MorphTrack,
        frames: Vec<Vec<[f32; 3]>>,
    ) -> Option<BodyMorph> {
        if frames.is_empty() {
            return None;
        }
        let mut keys: Vec<(f32, usize)> = track
            .keys
            .iter()
            .filter(|k| k.time.is_finite() && usize::from(k.frame) < frames.len())
            .map(|k| (k.time, usize::from(k.frame)))
            .collect();
        keys.sort_by(|a, b| a.0.total_cmp(&b.0));
        if keys.is_empty() {
            keys.push((0.0, 0));
        }
        Some(BodyMorph { keys, frames })
    }

    /// Positions at `t` seconds: linear between the keys' frames, held outside.
    pub fn sample(&self, t: f64) -> Vec<[f32; 3]> {
        let (first, last) = (self.keys[0], self.keys[self.keys.len() - 1]);
        if t <= f64::from(first.0) {
            return self.frames[first.1].clone();
        }
        if t >= f64::from(last.0) {
            return self.frames[last.1].clone();
        }
        let next = self.keys.partition_point(|k| f64::from(k.0) <= t);
        let (a, b) = (self.keys[next - 1], self.keys[next]);
        let span = f64::from(b.0 - a.0);
        let f = if span > 0.0 {
            ((t - f64::from(a.0)) / span) as f32
        } else {
            1.0
        };
        self.frames[a.1]
            .iter()
            .zip(&self.frames[b.1])
            .map(|(p, q)| [0, 1, 2].map(|k| p[k] + (q[k] - p[k]) * f))
            .collect()
    }
}

/// The body a clip's poses belong to: the built rest mesh (topology, UVs, submeshes), the
/// stored mesh (faces, for the normals) and per built vertex its stored position index.
#[derive(Debug, Clone)]
pub struct BodyRest {
    /// The built rest mesh.
    pub mesh: Arc<MeshAsset>,
    /// The stored mesh.
    pub raw: Mesh,
    /// Built vertex → stored position index.
    pub remap: Vec<u32>,
}

impl BodyRest {
    /// The rest of a stored mesh with `slots` materials; `None` when it has no positions.
    pub fn new(raw: Mesh, slots: usize) -> Option<BodyRest> {
        let slots: Vec<usize> = (0..slots.max(1)).collect();
        let mesh = Arc::new(build_mesh(&raw, &slots, slots.len(), None));
        // Built vertex → stored position: build once more with each position's index as
        // its coordinates and read it back.
        let unit = crate::frame::point([1.0, 0.0, 0.0]).x;
        let tagged = Mesh {
            positions: (0..raw.positions.len()).map(|i| [i as f32; 3]).collect(),
            ..raw.clone()
        };
        let remap: Vec<u32> = build_mesh(&tagged, &slots, slots.len(), None)
            .positions
            .iter()
            .map(|p| (p.x / unit).round().max(0.0) as u32)
            .collect();
        (remap.len() == mesh.positions.len()
            && remap.iter().all(|&r| (r as usize) < raw.positions.len()))
        .then_some(BodyRest { mesh, raw, remap })
    }

    /// Number of stored positions.
    pub fn count(&self) -> usize {
        self.raw.positions.len()
    }

    /// The built mesh for stored positions (engine frame): positions remapped, normals
    /// from the shape.
    pub fn mesh_for(&self, positions: &[Vec3]) -> Option<MeshAsset> {
        if positions.len() != self.count() {
            return None;
        }
        let normals = crate::model::angle_weighted_normals(positions, &self.raw);
        let pick = |v: &[Vec3]| {
            self.remap
                .iter()
                .map(|&r| v[r as usize])
                .collect::<Vec<_>>()
        };
        let positions = pick(positions);
        let normals = pick(&normals);
        let bounds = bounds_of(&positions).unwrap_or(self.mesh.bounds);
        Some(MeshAsset {
            positions,
            normals,
            bounds,
            ..(*self.mesh).clone()
        })
    }

    /// Bytes held.
    pub fn bytes(&self) -> usize {
        mesh_bytes(&self.mesh) + self.remap.len() * 4 + self.raw.positions.len() * 12
    }
}

/// One baked body pose: the stored positions (engine frame), quantised to 16 bits per
/// coordinate over the clip's bounds ([`BakedClip::quant`]).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BodyFrame {
    /// Quantised positions.
    pub positions: Vec<[u16; 3]>,
}

impl BodyFrame {
    /// Bytes held.
    pub fn bytes(&self) -> usize {
        self.positions.len() * 6
    }
}

/// A clip ready for figures: its node tracks and the body baked at [`BAKE_RATE`].
#[derive(Debug, Clone)]
pub struct BakedClip {
    /// The clip (node tracks: head, headgear, binocular sockets).
    pub clip: Arc<Clip>,
    /// Times of the baked frames (seconds, from 0 to the clip's duration).
    pub times: Vec<f64>,
    /// The body pose per baked frame (empty when the clip has no body morph: the figure
    /// keeps the rest body).
    pub bodies: Vec<BodyFrame>,
    /// Dequantisation of [`BodyFrame::positions`]: (offset, step) per axis.
    pub quant: (Vec3, Vec3),
    /// The body the poses belong to (shared by every clip of the kit).
    pub rest: Option<Arc<BodyRest>>,
}

impl BakedClip {
    /// The clip's length (seconds).
    pub fn duration(&self) -> f64 {
        self.clip.duration()
    }

    /// The baked frame nearest to `t` seconds into the clip.
    pub fn frame_at(&self, t: f64) -> usize {
        let n = self.times.len();
        if n < 2 {
            return 0;
        }
        let d = self.duration();
        if d <= 0.0 || !t.is_finite() {
            return 0;
        }
        (((t / d).clamp(0.0, 1.0) * (n - 1) as f64).round() as usize).min(n - 1)
    }

    /// The baked frames around `t` seconds into the clip and the weight of the second:
    /// `(i, j, w)` with `j = i + 1` between frames, `w` rounded to [`BODY_BLEND_STEPS`]ths
    /// (`w` 0 and `i == j` on a frame).
    pub fn frames_around(&self, t: f64) -> (usize, usize, f32) {
        let n = self.times.len();
        let d = self.duration();
        if n < 2 || d <= 0.0 || !t.is_finite() {
            return (0, 0, 0.0);
        }
        let x = (t / d).clamp(0.0, 1.0) * (n - 1) as f64;
        let steps = f64::from(BODY_BLEND_STEPS);
        let x = (x * steps).round() / steps;
        let i = (x.floor() as usize).min(n - 1);
        let w = (x - i as f64) as f32;
        if w <= 0.0 || i + 1 >= n {
            (i, i, 0.0)
        } else {
            (i, i + 1, w)
        }
    }

    /// The stored positions of frame `i` (engine frame).
    pub fn positions(&self, i: usize) -> Option<Vec<Vec3>> {
        let (offset, step) = self.quant;
        let f = self.bodies.get(i)?;
        Some(
            f.positions
                .iter()
                .map(|q| offset + Vec3::from_array(q.map(f32::from)) * step)
                .collect(),
        )
    }

    /// Quantises poses (stored positions, engine frame) over their bounds.
    pub fn quantise(poses: &[Vec<Vec3>]) -> (Vec<BodyFrame>, (Vec3, Vec3)) {
        let all: Vec<Vec3> = poses.iter().flatten().copied().collect();
        let Some((lo, hi)) = bounds_of(&all) else {
            return (Vec::new(), (Vec3::ZERO, Vec3::ZERO));
        };
        let step = ((hi - lo) / f32::from(u16::MAX)).max(Vec3::splat(1e-9));
        let frames = poses
            .iter()
            .map(|p| BodyFrame {
                positions: p
                    .iter()
                    .map(|v| {
                        ((*v - lo) / step)
                            .round()
                            .clamp(Vec3::ZERO, Vec3::splat(f32::from(u16::MAX)))
                            .to_array()
                            .map(|c| c as u16)
                    })
                    .collect(),
            })
            .collect();
        (frames, (lo, step))
    }

    /// The body mesh of baked frame `i`.
    pub fn body(&self, i: usize) -> Option<MeshAsset> {
        self.rest.as_ref()?.mesh_for(&self.positions(i)?)
    }

    /// Bytes held by the baked poses.
    pub fn bytes(&self) -> usize {
        self.bodies.iter().map(BodyFrame::bytes).sum()
    }
}

/// The bounds of some points (`None` when empty or not finite).
pub fn bounds_of(points: &[Vec3]) -> Option<(Vec3, Vec3)> {
    let lo = points.iter().fold(Vec3::splat(f32::MAX), |m, p| m.min(*p));
    let hi = points.iter().fold(Vec3::splat(f32::MIN), |m, p| m.max(*p));
    (lo.is_finite() && hi.is_finite() && !points.is_empty()).then_some((lo, hi))
}

/// Approximate bytes of a mesh asset.
pub fn mesh_bytes(m: &MeshAsset) -> usize {
    m.positions.len() * 32 + m.uv1.as_ref().map_or(0, |u| u.len() * 8) + m.indices.len() * 4
}

/// The crew part files of a data set.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CrewParts {
    /// Body `.dat` files (`Body/<dir>/<file>.dat`, sorted).
    pub bodies: Vec<String>,
    /// Head `.dat` files of the officer and sailor sets (sorted).
    pub heads: [Vec<String>; 2],
    /// Headgear of the officer and sailor sets.
    pub helmets: [Option<String>; 2],
    /// The headset.
    pub headset: Option<String>,
}

impl CrewParts {
    /// Finds the parts under [`CREW_DIR`].
    pub fn find(vfs: &Vfs) -> Self {
        let dats = |dir: &str| -> Vec<String> {
            vfs.files_in(&format!("{CREW_DIR}/{dir}"))
                .into_iter()
                .filter(|e| e.extension() == "dat")
                .map(|e| e.path.clone())
                .collect()
        };
        // Only `Body/<dir>/<file>.dat`: one mod also leaves a loose copy in `Body/`.
        let bodies = dats("Body")
            .into_iter()
            .filter(|p| p.matches('/').count() == 4)
            .collect();
        let set = |s: FigureSet| s as usize;
        let mut parts = CrewParts {
            bodies,
            headset: dats("HPhones").into_iter().next(),
            ..CrewParts::default()
        };
        for s in [FigureSet::Officer, FigureSet::Sailor] {
            parts.heads[set(s)] = dats(&format!("Head/{}", s.folder()));
            parts.helmets[set(s)] = dats(&format!("Helmet/{}", s.folder())).into_iter().next();
        }
        parts
    }

    /// The body file of a look (wrapping).
    pub fn body(&self, look: &CrewLook) -> Option<&str> {
        pick(&self.bodies, look.body)
    }

    /// The head file of a look (wrapping within the set).
    pub fn head(&self, look: &CrewLook) -> Option<&str> {
        pick(&self.heads[look.set as usize], look.head)
    }

    /// The skin texture of a look: the `_D` textures of `<body>/<set>_TGA/` sorted, the
    /// one numbered `BodyTgaIdx + 1` if present, else by position (wrapping).
    pub fn skin(&self, vfs: &Vfs, look: &CrewLook) -> Option<String> {
        let body = self.body(look)?;
        let dir = body.rsplit_once('/')?.0;
        let skins: Vec<String> = vfs
            .files_in(&format!("{dir}/{}_TGA", look.set.folder()))
            .into_iter()
            .filter(|e| e.path.to_ascii_lowercase().ends_with("_d.tga"))
            .map(|e| e.path.clone())
            .collect();
        let numbered = format!("{:02}_", look.skin + 1);
        skins
            .iter()
            .find(|p| file_name(p).starts_with(&numbered))
            .or_else(|| pick_ref(&skins, look.skin))
            .cloned()
    }
}

fn pick(list: &[String], i: u32) -> Option<&str> {
    pick_ref(list, i).map(String::as_str)
}

fn pick_ref(list: &[String], i: u32) -> Option<&String> {
    (!list.is_empty()).then(|| &list[i as usize % list.len()])
}

fn file_name(path: &str) -> &str {
    path.rsplit_once('/').map_or(path, |(_, f)| f)
}

/// Props a figure carries (decided by its station and clips).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, PartialOrd, Ord)]
pub struct Gear {
    /// The headset instead of the headgear.
    pub headset: bool,
    /// Binoculars in the hands (the clips drive [`BINOCULAR_SOCKET`]).
    pub binoculars: bool,
    /// Binoculars hanging on the chest (the clips drive [`HANGING_BINOCULAR_SOCKET`]).
    pub hanging_binoculars: bool,
}

/// An assembled figure: body, head, headgear and props in one model whose root is the body
/// file's root dummy.
#[derive(Debug, Clone)]
pub struct FigureModel {
    /// The model (parts, nodes; materials with the look's skin).
    pub model: Model,
    /// The body part (index into `model.parts`), replaced by the baked frames.
    pub body: Option<usize>,
    /// The head part (the face mesh; index into `model.parts`), replaced by the posed face.
    pub head: Option<usize>,
    /// The head's face morphs.
    pub face: Option<Arc<FaceRig>>,
    /// The eye nodes (index into `model.nodes`) and their limits.
    pub eyes: Vec<(usize, eyes::EyeBall)>,
    /// Figure model space → socket space: the inverse of the root dummy's own transform,
    /// which the socket replaces when the figure is placed (as mounted equipment's root,
    /// `notes/formats/dat/unit-assembly.md`, "Assembling a unit").
    pub base: Mat4,
}

/// A cross-fade from the pose a figure had when its clip changed.
#[derive(Debug, Clone)]
struct Fade {
    /// Node locals at the change.
    from: Vec<Mat4>,
    /// The body pose at the change: (clip, baked frame).
    body: Option<(usize, usize)>,
    /// Seconds since the change.
    elapsed: f64,
}

/// One figure placed on a socket, with its animation state.
#[derive(Debug, Clone)]
pub struct CrewFigure {
    /// Index into the host model's [`Model::crew_sockets`].
    pub socket: usize,
    /// The socket node of the host model.
    pub node: usize,
    /// The station.
    pub station: Station,
    /// The look.
    pub look: CrewLook,
    /// The assembled figure.
    pub figure: Arc<FigureModel>,
    /// The clips the figure can play (the ones its graph can reach; a gun crew's one
    /// driven clip).
    pub clips: Vec<(Arc<BakedClip>, ClipBinding)>,
    /// The socket's driver (gun crews: the clip follows the gun's elevation or bearing).
    pub driver: Option<Driver>,
    /// The driven clip is the loader's firing cycle (`…_fire`): its value is the seconds
    /// since the gun's last shot.
    pub fire: bool,
    /// Start offset into the first clip (seconds; *our choice*, from the socket index, so
    /// figures with the same loop are not in step).
    pub phase: f64,
    /// The station's state graph.
    pub graph: Option<Arc<StateGraph>>,
    /// The graph's state.
    pub runner: GraphRunner,
    /// Without a graph: the idle loop (indices into `clips`).
    idle: Vec<usize>,
    /// The clip playing (index into `clips`) and the time into it.
    playing: Option<usize>,
    clip_time: f64,
    /// Clips queued after the current one.
    queue: VecDeque<usize>,
    /// Time of the last update (`None` before the first).
    clock: Option<f64>,
    fade: Option<Fade>,
    /// Turn about the socket's vertical (radians; the bridge sweep, `StartRotate`).
    pub yaw: f32,
    sweep_dir: f32,
    /// The face now (figures with a face rig).
    face_state: Option<FaceState>,
    pose: Pose,
    /// (clip, baked frame) of the current pose.
    current: Option<(usize, usize)>,
    /// Between baked frames: the next frame of the clip and its weight.
    between: Option<(usize, f32)>,
    /// The player's eye in socket space, set by the host before each update (the eyes
    /// follow it when the graph says `EyeballSetTarget CrtCamera`).
    pub eye_target: Option<Vec3>,
    /// The eyes' turn now (x: left, y: up; radians).
    gaze: Vec2,
    /// Voice lines the graph said since they were last taken (`PlayPhrase`).
    said: Vec<String>,
    /// Coming to or leaving the seat ([`walk`]).
    pub walk: Walk,
}

impl CrewFigure {
    /// Length of the idle loop of a figure without a graph (seconds).
    pub fn cycle(&self) -> f64 {
        self.idle.iter().map(|&i| self.clips[i].0.duration()).sum()
    }

    /// Index of the clip called `name` (case-insensitive).
    pub fn clip_index(&self, name: &str) -> Option<usize> {
        self.clips
            .iter()
            .position(|(c, _)| c.clip.name.eq_ignore_ascii_case(name))
    }

    /// The name of the clip playing.
    pub fn playing(&self) -> Option<&str> {
        self.playing.map(|i| self.clips[i].0.clip.name.as_str())
    }

    /// Whether a cross-fade runs, and its weight of the new pose (0..1).
    pub fn fading(&self) -> Option<f32> {
        self.fade.as_ref().map(|f| fade_weight(f.elapsed))
    }

    /// Poses the figure at `time` seconds of the running clock: runs its graph on `cues`
    /// (or loops its idle clips), or follows the controlling `value` of its driver (gun
    /// crews: elevation or bearing in degrees; the loader: seconds since the shot).
    pub fn update(&mut self, time: f64, cues: &CrewCues, value: Option<f32>) {
        let dt = match self.clock {
            Some(c) if time.is_finite() => (time - c).clamp(0.0, 0.5),
            _ => 0.0,
        };
        let first = self.clock.is_none();
        if time.is_finite() {
            self.clock = Some(time);
        }
        if let Some(f) = self.fade.as_mut() {
            f.elapsed += dt;
            if f.elapsed >= FADE_SECONDS {
                self.fade = None;
            }
        }
        let at = if let Some(d) = self.driver {
            // A gun crew follows its gun; at rest without a value.
            self.playing = (!self.clips.is_empty()).then_some(0);
            let clip = self.clips.first().map(|c| c.0.clone());
            let t = match clip {
                Some(c) if self.fire => {
                    let d = c.duration();
                    value.map_or(d, |s| f64::from(s).clamp(0.0, d))
                }
                Some(c) => d.time_for(value.unwrap_or(d.min), &c.clip),
                None => 0.0,
            };
            self.clip_time = t;
            t
        } else if let Some(graph) = self.graph.clone() {
            if first {
                self.react(&graph, cues, true);
                // Figures with the same loop are not in step.
                if let Some(p) = self.playing {
                    self.clip_time = Wrap::Loop.apply(self.phase, self.clips[p].0.duration());
                }
            } else {
                let fatigue = cues
                    .mood(self.station.compartment())
                    .map_or(0.0, |m| f64::from(m.fatigue).clamp(0.0, 1.0));
                self.advance(&graph, cues, dt * (1.0 - TIRED_PACE * fatigue));
            }
            self.clip_time
        } else {
            let cycle = self.cycle();
            let mut t = Wrap::Loop.apply(time + self.phase, cycle);
            let mut k = 0;
            while k + 1 < self.idle.len() && t > self.clips[self.idle[k]].0.duration() {
                t -= self.clips[self.idle[k]].0.duration();
                k += 1;
            }
            self.playing = self.idle.get(k).copied();
            self.clip_time = t;
            t
        };
        self.sweep(dt as f32);
        self.pose_at(at);
        self.aim_eyes(dt as f32);
        if let Some(face) = &self.figure.face {
            let speaking = cues.speaking(self.station);
            let mood = cues.mood(self.station.compartment());
            let expression = self.runner.expression.to_ascii_lowercase();
            self.face_state = Some(FaceState {
                expression: face::mood_expression(&expression, mood.map(|m| m.morale)).to_string(),
                lips: self.runner.lips.to_ascii_lowercase(),
                closed: face
                    .blink
                    .closed_at(time + self.phase * 3.1, self.socket as u64 + 1)
                    .max(mood.map_or(0.0, |m| face::tired_lids(m.fatigue))),
                mouth: speaking.map_or(MouthPose::REST, |s| s.mouth),
            });
        }
    }

    /// One graph step of `dt` seconds: events first (they may interrupt), then the clip
    /// time, then the next clip or the graph's polled branches when the clip has played.
    fn advance(&mut self, graph: &StateGraph, cues: &CrewCues, dt: f64) {
        self.react(graph, cues, self.finished());
        self.clip_time += dt;
        for _ in 0..4 {
            let Some(p) = self.playing else {
                if !self.react(graph, cues, true) {
                    break;
                }
                continue;
            };
            let d = self.clips[p].0.duration();
            if self.clip_time <= d {
                break;
            }
            let over = self.clip_time - d;
            if let Some(next) = self.queue.pop_front() {
                self.start(next);
                self.clip_time = over.min(self.clips[next].0.duration());
                continue;
            }
            self.clip_time = d;
            if !self.react(graph, cues, true) {
                // Nothing to play: hold the last pose until the graph moves on.
                break;
            }
            if self.clip_time == 0.0 {
                // The next clip runs on from where the last one ended.
                let d = self.playing.map_or(0.0, |q| self.clips[q].0.duration());
                self.clip_time = over.min(d);
            }
        }
    }

    /// The clip has played and nothing is queued.
    fn finished(&self) -> bool {
        match self.playing {
            None => true,
            Some(p) => self.queue.is_empty() && self.clip_time >= self.clips[p].0.duration(),
        }
    }

    /// Runs the graph once; starts or queues the clips it asks for. True if a clip was
    /// started or queued.
    fn react(&mut self, graph: &StateGraph, cues: &CrewCues, idle: bool) -> bool {
        let mut out = self.runner.update(graph, cues, self.station, idle);
        self.said.append(&mut out.phrases);
        // Nobody takes them in some hosts (the museum): keep the latest few.
        let over = self.said.len().saturating_sub(MAX_SAID);
        self.said.drain(..over);
        let found: Vec<usize> = out
            .clips
            .iter()
            .filter_map(|n| {
                let i = self.clip_index(n);
                if i.is_none() {
                    tracing::trace!("crew {:?}: clip {n} not loaded", self.station);
                }
                i
            })
            .collect();
        if found.is_empty() {
            return false;
        }
        let mut found = found.into_iter();
        if out.interrupt || self.finished() {
            self.queue.clear();
            if let Some(first) = found.next() {
                self.start(first);
            }
        }
        self.queue.extend(found);
        true
    }

    /// Starts clip `i` from its beginning, cross-fading from the current pose.
    fn start(&mut self, i: usize) {
        if self.playing.is_some() {
            let from = (0..self.figure.model.nodes.len())
                .map(|n| self.pose.local(n).unwrap_or(Mat4::IDENTITY))
                .collect();
            self.fade = Some(Fade {
                from,
                body: self.current,
                elapsed: 0.0,
            });
        }
        self.playing = Some(i);
        self.clip_time = 0.0;
    }

    /// The bridge sweep (`StartRotate`): back and forth over ±[`SWEEP_HALF_DEGREES`].
    fn sweep(&mut self, dt: f32) {
        let half = SWEEP_HALF_DEGREES.to_radians();
        match self.runner.sweep {
            Sweep::Sweep(rate) => {
                if self.sweep_dir == 0.0 {
                    self.sweep_dir = 1.0;
                }
                self.yaw += self.sweep_dir * rate.abs().to_radians() * dt;
                if self.yaw.abs() >= half {
                    self.yaw = self.yaw.clamp(-half, half);
                    self.sweep_dir = -self.yaw.signum();
                }
            }
            Sweep::Rest => {
                let step = REST_TURN_DEGREES.to_radians() * dt;
                self.yaw -= self.yaw.clamp(-step, step);
            }
            Sweep::Target(offset) => {
                // Positive yaw turns to the left (port), the bearing runs clockwise (*our
                // reading* of the socket frame).
                let want = (-offset).clamp(-half, half);
                let step = TARGET_TURN_DEGREES.to_radians() * dt;
                self.yaw += (want - self.yaw).clamp(-step, step);
            }
            Sweep::Hold => {}
        }
    }

    /// Poses the nodes at `t` seconds of the playing clip (the body between its baked
    /// frames), blended with the pose the fade started from.
    fn pose_at(&mut self, t: f64) {
        let model = &self.figure.model;
        self.pose.reset(model);
        self.current = None;
        self.between = None;
        if let Some((baked, binding)) = self.playing.and_then(|p| self.clips.get(p)) {
            let (frame, next, w) = baked.frames_around(t);
            self.pose
                .apply(binding, t.clamp(0.0, baked.duration().max(0.0)));
            self.current = self.playing.map(|p| (p, frame));
            self.between = (next != frame).then_some((next, w));
        }
        if let Some(f) = &self.fade {
            let w = fade_weight(f.elapsed);
            for (n, from) in f.from.iter().enumerate() {
                if let Some(to) = self.pose.local(n) {
                    self.pose.set_local(n, blend(*from, to, w));
                }
            }
        }
        self.pose.compose(model);
    }

    /// Turns the eye nodes to [`CrewFigure::eye_target`] while the graph has the eyes on
    /// the player (back to straight ahead otherwise), within the head's `EyeBall` limits
    /// and at its speed. Straight ahead is the head's forward: from the eye's parent node
    /// to the eye, level (*our reading*).
    fn aim_eyes(&mut self, dt: f32) {
        let Some((first, eye)) = self.figure.eyes.first() else {
            return;
        };
        let model = &self.figure.model;
        let world = self.pose.world();
        let (Some(at), Some(parent)) = (
            world.get(*first).copied(),
            model.nodes[*first]
                .parent
                .and_then(|p| world.get(p).copied()),
        ) else {
            return;
        };
        // Socket space → figure model space (up is −Z in socket space).
        let to_model = (Mat4::from_rotation_z(-self.yaw) * self.figure.base).inverse();
        let Some(up) = to_model.transform_vector3(Vec3::NEG_Z).try_normalize() else {
            return;
        };
        let p = at.w_axis.truncate();
        let ahead = p - parent.w_axis.truncate();
        let Some(forward) = (ahead - up * ahead.dot(up)).try_normalize() else {
            return;
        };
        let want = match self.eye_target {
            Some(t) if self.runner.eyes_on_camera => {
                gaze_or_ahead(p, forward, up, to_model.transform_point3(t), eye)
            }
            _ => Vec2::ZERO,
        };
        let step = eye.rate() * dt.max(0.0);
        let d = want - self.gaze;
        self.gaze += if d.length() > step && step.is_finite() {
            d.normalize_or_zero() * step
        } else {
            d
        };
        if self.gaze.length_squared() < 1e-8 {
            return;
        }
        let eyes: Vec<usize> = self.figure.eyes.iter().map(|(n, _)| *n).collect();
        for n in eyes {
            let (Some(w), Some(pw)) = (
                self.pose.world().get(n).copied(),
                model.nodes[n]
                    .parent
                    .and_then(|q| self.pose.world().get(q).copied()),
            ) else {
                continue;
            };
            let turned = eyes::turned(w, forward, up, self.gaze);
            self.pose.set_local(n, pw.inverse() * turned);
        }
        self.pose.compose(model);
    }

    /// Takes the voice lines the graph said since the last call (`PlayPhrase`).
    pub fn take_said(&mut self) -> Vec<String> {
        std::mem::take(&mut self.said)
    }

    /// The body pose now: (clip, baked frame), and during a cross-fade the pose it
    /// started from with the weight of the current one. `None` when the clip has no body
    /// morph (the rest body shows).
    pub fn body_pose(&self) -> Option<BodyPose<'_>> {
        let (c, f) = self.current?;
        let clip = &self.clips.get(c)?.0;
        clip.bodies.get(f)?;
        clip.rest.as_ref()?;
        let from = self.fade.as_ref().and_then(|fade| {
            let (fc, ff) = fade.body?;
            let from = &self.clips.get(fc)?.0;
            from.bodies.get(ff)?;
            ((fc, ff) != (c, f)).then(|| ((&**from, ff), fade_weight(fade.elapsed)))
        });
        let between = self.between.filter(|&(n, _)| clip.bodies.get(n).is_some());
        Some(BodyPose {
            to: (clip, f),
            between,
            from,
            key: (c, f),
        })
    }

    /// The body mesh of the current pose (blended during a cross-fade), if the clip has a
    /// body morph.
    pub fn body_mesh(&self) -> Option<MeshAsset> {
        self.body_pose().and_then(|p| p.mesh())
    }

    /// What the face shows now (figures with a face rig, after an update).
    pub fn face_state(&self) -> Option<&FaceState> {
        self.face_state.as_ref()
    }

    /// Part transforms of the current pose in socket space (`model.parts` order).
    pub fn part_transforms(&self) -> impl Iterator<Item = Mat4> + '_ {
        // Up is −Z in socket space (the figure's root turns it upright).
        let base = Mat4::from_rotation_z(-self.yaw) * self.figure.base;
        self.pose
            .part_transforms(&self.figure.model)
            .map(move |m| base * m)
    }
}

/// The gaze at a target within the eye's limits; ahead when the target is behind him.
fn gaze_or_ahead(eye_at: Vec3, forward: Vec3, up: Vec3, target: Vec3, eye: &eyes::EyeBall) -> Vec2 {
    match eyes::gaze_to(eye_at, forward, up, target) {
        Some(g) if g.x.abs() < std::f32::consts::FRAC_PI_2 => eye.clamp(g),
        _ => Vec2::ZERO,
    }
}

/// Weight of the new pose `elapsed` seconds into a cross-fade (smooth step).
fn fade_weight(elapsed: f64) -> f32 {
    let x = (elapsed / FADE_SECONDS).clamp(0.0, 1.0) as f32;
    x * x * (3.0 - 2.0 * x)
}

/// Blends two local transforms (translation and scale linearly, rotation on the short
/// arc); `w` = weight of `b`.
pub fn blend(a: Mat4, b: Mat4, w: f32) -> Mat4 {
    if w <= 0.0 {
        return a;
    }
    if w >= 1.0 {
        return b;
    }
    let (sa, ra, ta) = a.to_scale_rotation_translation();
    let (sb, rb, tb) = b.to_scale_rotation_translation();
    let r: Quat = ra.slerp(rb, w);
    Mat4::from_scale_rotation_translation(sa.lerp(sb, w), r, ta.lerp(tb, w))
}

/// A figure's body pose ([`CrewFigure::body_pose`]).
#[derive(Debug, Clone, Copy)]
pub struct BodyPose<'a> {
    /// The current clip and baked frame.
    pub to: (&'a BakedClip, usize),
    /// Between baked frames: the clip's next frame and its weight.
    pub between: Option<(usize, f32)>,
    /// During a cross-fade: the pose it started from and the weight of `to`.
    pub from: Option<((&'a BakedClip, usize), f32)>,
    /// (clip index, frame) of `to`.
    pub key: (usize, usize),
}

impl BodyPose<'_> {
    /// The posed mesh; `None` if the pose does not fit the rest body.
    pub fn mesh(&self) -> Option<MeshAsset> {
        let rest = self.to.0.rest.as_ref()?;
        let mut positions = self.to.0.positions(self.to.1)?;
        if let Some((next, w)) = self.between
            && let Some(q) = self.to.0.positions(next)
            && q.len() == positions.len()
        {
            for (p, q) in positions.iter_mut().zip(q) {
                *p = p.lerp(q, w);
            }
        }
        if let Some(((clip, frame), w)) = self.from
            && let Some(from) = clip.positions(frame)
            && from.len() == positions.len()
        {
            for (p, q) in positions.iter_mut().zip(from) {
                *p = q.lerp(*p, w);
            }
        }
        rest.mesh_for(&positions)
    }
}

/// A set of placed figures (one host model: a room or a unit).
#[derive(Debug, Clone, Default)]
pub struct CrewSet {
    /// The figures.
    pub figures: Vec<CrewFigure>,
}

impl CrewSet {
    /// Poses every figure at `time` with the boat's `cues` (`values` gives the controlling
    /// value of a driven figure).
    pub fn update(
        &mut self,
        time: f64,
        cues: &CrewCues,
        values: impl Fn(&CrewFigure) -> Option<f32>,
    ) {
        for f in &mut self.figures {
            let v = values(f);
            f.update(time, cues, v);
        }
    }

    /// Which figures are manned with the living men per compartment of `cues`
    /// ([`CrewCues::men`]): in figure order, as many per compartment as it has men.
    pub fn manned(&self, cues: &CrewCues) -> Vec<bool> {
        let mut used: HashMap<i64, usize> = HashMap::new();
        self.figures
            .iter()
            .map(|f| {
                let c = f.station.compartment();
                let n = used.entry(c).or_insert(0);
                *n += 1;
                cues.men(c).is_none_or(|men| *n <= men)
            })
            .collect()
    }

    /// Walks the figures to and from their seats ([`walk::step`]): `wanted` per figure
    /// (e.g. [`CrewSet::manned`]), `seat` its seat in host space (`None`: no walking, e.g.
    /// gun crews), `entry` where men come from (`None`: the middle of the seats).
    pub fn walk(
        &mut self,
        dt: f64,
        wanted: &[bool],
        seat: impl Fn(&CrewFigure) -> Option<Vec3>,
        entry: Option<Vec3>,
    ) {
        let seats: Vec<Option<Vec3>> = self.figures.iter().map(&seat).collect();
        let entry = entry.unwrap_or_else(|| {
            let placed: Vec<Vec3> = seats.iter().flatten().copied().collect();
            placed.iter().sum::<Vec3>() / placed.len().max(1) as f32
        });
        let mut walks: Vec<Walk> = self.figures.iter().map(|f| f.walk).collect();
        walk::step(&mut walks, wanted, &seats, entry, dt as f32);
        for (f, w) in self.figures.iter_mut().zip(walks) {
            f.walk = w;
        }
    }

    /// Takes the voice lines the figures' graphs said (`PlayPhrase`), with their stations.
    pub fn take_phrases(&mut self) -> Vec<(Station, String)> {
        self.figures
            .iter_mut()
            .flat_map(|f| {
                let s = f.station;
                f.take_said().into_iter().map(move |p| (s, p))
            })
            .collect()
    }

    /// Distinct figure models (by identity).
    pub fn figure_models(&self) -> Vec<Arc<FigureModel>> {
        let mut out: Vec<Arc<FigureModel>> = Vec::new();
        for f in &self.figures {
            if !out.iter().any(|m| Arc::ptr_eq(m, &f.figure)) {
                out.push(f.figure.clone());
            }
        }
        out
    }

    /// Distinct baked clips (by identity).
    pub fn baked_clips(&self) -> Vec<Arc<BakedClip>> {
        let mut out: Vec<Arc<BakedClip>> = Vec::new();
        for f in &self.figures {
            for (c, _) in &f.clips {
                if !out.iter().any(|m| Arc::ptr_eq(m, c)) {
                    out.push(c.clone());
                }
            }
        }
        out
    }

    /// Bytes of the set's baked clips (each counted once).
    pub fn clip_bytes(&self) -> usize {
        self.baked_clips().iter().map(|c| c.bytes()).sum()
    }
}

/// Shared crew assets of a data set: part files, state graphs, assembled figures and baked
/// clips (each built once and shared by every figure that uses it).
#[derive(Debug, Default)]
pub struct CrewKit {
    parts: Option<CrewParts>,
    /// Graph name (lower case) → the decoded graph.
    graphs: Option<HashMap<String, Arc<StateGraph>>>,
    figures: HashMap<(CrewLook, Gear), Arc<FigureModel>>,
    clips: HashMap<String, Option<Arc<BakedClip>>>,
    /// The rest body mesh of the first body file (raw), for baking.
    body: Option<Option<Arc<BodyRest>>>,
    /// (file, node name) → mesh shared between figure models, with its submeshes'
    /// material indices and names (sharing needs the same materials at the same indices).
    meshes: HashMap<(String, String), (Arc<MeshAsset>, Vec<String>)>,
    /// Face rigs per head file.
    faces: face::FaceKit,
    /// Rank patch textures per (grade, qualification, atlas).
    ranks: HashMap<(u8, Option<u8>, usize), Arc<crate::TextureAsset>>,
    /// The rank tables per body folder.
    rank_tables: HashMap<String, Option<Arc<ranks::RankTable>>>,
}

impl CrewKit {
    /// An empty kit.
    pub fn new() -> Self {
        Self::default()
    }

    /// The part files.
    pub fn parts(&mut self, vfs: &Vfs) -> &CrewParts {
        self.parts.get_or_insert_with(|| CrewParts::find(vfs))
    }

    /// Bytes of the baked clips, figure meshes, face rigs and rank textures held
    /// (estimate; the other textures are counted by the texture cache).
    pub fn bytes(&self) -> usize {
        let clips: usize = self
            .clips
            .values()
            .flatten()
            .map(|c| c.bytes())
            .sum::<usize>()
            + self.body.iter().flatten().map(|b| b.bytes()).sum::<usize>();
        let meshes: usize = self.meshes.values().map(|(m, _)| mesh_bytes(m)).sum();
        let ranks: usize = self.ranks.values().map(|t| t.rgba.len()).sum();
        clips + meshes + self.faces.bytes() + ranks
    }

    /// Number of baked clips held.
    pub fn clip_count(&self) -> usize {
        self.clips.values().flatten().count()
    }

    /// The state graph `name` (case-insensitive), if a library file holds it.
    pub fn graph(
        &mut self,
        vfs: &Vfs,
        cache: &mut AssetCache,
        name: &str,
    ) -> Option<Arc<StateGraph>> {
        if self.graphs.is_none() {
            let mut index = HashMap::new();
            let paths: Vec<String> = vfs
                .files_in("data/Library")
                .into_iter()
                .filter(|e| {
                    e.size <= GRAPH_FILE_MAX_BYTES
                        && matches!(e.extension().as_str(), "dat" | "sim")
                })
                .map(|e| e.path.clone())
                .collect();
            for path in paths {
                let Ok(bytes) = vfs.read(&path) else { continue };
                if !contains(&bytes, controllers::STATE_MACHINE_CLASS.as_bytes()) {
                    continue;
                }
                let Ok(scene) = cache.scene(vfs, &path) else {
                    continue;
                };
                for c in &scene.controllers {
                    if c.class != controllers::STATE_MACHINE_CLASS {
                        continue;
                    }
                    if let Ok(ControllerBody::StateMachine(body)) = controllers::decode(c)
                        && let Some(g) = StateGraph::decode(&body)
                    {
                        index
                            .entry(g.name.to_ascii_lowercase())
                            .or_insert_with(|| Arc::new(g));
                    }
                }
            }
            self.graphs = Some(index);
        }
        self.graphs
            .as_ref()?
            .get(&name.to_ascii_lowercase())
            .cloned()
    }

    /// The baked clip `name` (any `.anm`), once per data set; `None` if there is no such
    /// clip.
    pub fn clip(
        &mut self,
        vfs: &Vfs,
        cache: &mut AssetCache,
        name: &str,
    ) -> Option<Arc<BakedClip>> {
        let key = name.to_ascii_lowercase();
        if let Some(c) = self.clips.get(&key) {
            return c.clone();
        }
        let baked = cache
            .anm_clip(vfs, name)
            .map(|clip| self.bake(vfs, cache, clip));
        self.clips.insert(key, baked.clone());
        baked
    }

    /// Bakes a clip's body morph (the first body file's mesh) at [`BAKE_RATE`].
    fn bake(&mut self, vfs: &Vfs, cache: &mut AssetCache, clip: Arc<Clip>) -> Arc<BakedClip> {
        let duration = clip.duration();
        let n = ((duration * BAKE_RATE).ceil() as usize + 1).clamp(2, MAX_BAKED_FRAMES);
        let times: Vec<f64> = (0..n)
            .map(|i| duration * i as f64 / (n - 1) as f64)
            .collect();
        let body = self.body_mesh(vfs, cache);
        let morph = body.as_ref().and_then(|b| {
            let node = clip.morphs.first()?.node.clone();
            face::clip_morph(vfs, cache, &clip, &node, &b.raw.positions)
        });
        let (bodies, quant, rest) = match (body, morph) {
            (Some(b), Some(m)) => {
                let poses: Vec<Vec<Vec3>> = times
                    .iter()
                    .map(|&t| m.sample(t).into_iter().map(crate::frame::point).collect())
                    .collect();
                let (frames, quant) = BakedClip::quantise(&poses);
                (frames, quant, Some(b))
            }
            _ => (Vec::new(), (Vec3::ZERO, Vec3::ZERO), None),
        };
        Arc::new(BakedClip {
            clip,
            times,
            bodies,
            quant,
            rest,
        })
    }

    /// The rest body of the first body file.
    fn body_mesh(&mut self, vfs: &Vfs, cache: &mut AssetCache) -> Option<Arc<BodyRest>> {
        if let Some(b) = &self.body {
            return b.clone();
        }
        let path = self.parts(vfs).bodies.first().cloned();
        let found = path.and_then(|p| {
            let scene = cache.scene(vfs, &p).ok()?;
            let node = scene.nodes.iter().find(|n| scene.mesh(n.mesh).is_some())?;
            let mesh = scene.mesh(node.mesh)?.clone();
            BodyRest::new(mesh, node.materials.len()).map(Arc::new)
        });
        self.body = Some(found.clone());
        found
    }

    /// The assembled figure of a look with its gear, once per data set.
    pub fn figure(
        &mut self,
        vfs: &Vfs,
        cache: &mut AssetCache,
        look: CrewLook,
        gear: Gear,
    ) -> Result<Arc<FigureModel>, AssetError> {
        if let Some(f) = self.figures.get(&(look, gear)) {
            return Ok(f.clone());
        }
        let parts = self.parts(vfs).clone();
        let mut figure = build_figure(vfs, cache, &parts, look, gear)?;
        self.share_meshes(&mut figure.0, &figure.1);
        if let Some(head) = parts.head(&look) {
            figure.0.face = self.faces.rig(vfs, cache, head);
        }
        if let Some(face) = &figure.0.face {
            let nodes = &figure.0.model.nodes;
            figure.0.eyes = face
                .eyes
                .iter()
                .filter_map(|e| {
                    let n = nodes
                        .iter()
                        .position(|n| binding_key(&n.name).eq_ignore_ascii_case(&e.node))?;
                    Some((n, e.clone()))
                })
                .collect();
        }
        self.rank_patches(vfs, &parts, &mut figure.0, &look);
        let f = Arc::new(figure.0);
        self.figures.insert((look, gear), f.clone());
        Ok(f)
    }

    /// Gives the body's rank-patch material the look's patches cut from the rank atlas
    /// ([`ranks`]).
    fn rank_patches(
        &mut self,
        vfs: &Vfs,
        parts: &CrewParts,
        figure: &mut FigureModel,
        look: &CrewLook,
    ) {
        let Some(body) = figure.body else { return };
        let Some(dir) = parts
            .body(look)
            .and_then(|p| p.rsplit_once('/'))
            .map(|(d, _)| d.to_string())
        else {
            return;
        };
        let table = self
            .rank_tables
            .entry(dir.to_ascii_lowercase())
            .or_insert_with(|| {
                ranks::RankTable::load(vfs, &format!("{dir}/Ranks.ini")).map(Arc::new)
            })
            .clone();
        let Some(table) = table else { return };
        let mats: Vec<usize> = figure.model.parts[body]
            .mesh
            .submeshes
            .iter()
            .map(|s| s.material)
            .collect();
        for m in mats {
            let Some(mat) = figure.model.materials.get(m) else {
                continue;
            };
            if !mat.name.to_ascii_lowercase().contains("rank") {
                continue;
            }
            let Some(atlas) = mat.base_texture.clone() else {
                continue;
            };
            let key = (look.grade, look.qualification, Arc::as_ptr(&atlas) as usize);
            let tex = self
                .ranks
                .entry(key)
                .or_insert_with(|| Arc::new(table.compose(&atlas, look)))
                .clone();
            if let Some(mat) = figure.model.materials.get_mut(m) {
                mat.base_texture = Some(tex);
                mat.alpha = crate::AlphaMode::Mask(0.5);
            }
        }
    }

    /// Replaces the figure's meshes by the kit's copies of the same file node when the
    /// materials match, so figures share their head, headgear and prop meshes.
    fn share_meshes(&mut self, figure: &mut FigureModel, sources: &[String]) {
        for (i, part) in figure.model.parts.iter_mut().enumerate() {
            let Some(file) = sources.get(i) else { continue };
            let names: Vec<String> = part
                .mesh
                .submeshes
                .iter()
                .map(|s| {
                    figure
                        .model
                        .materials
                        .get(s.material)
                        .map_or(String::new(), |m| {
                            // The index too: a shared mesh's submeshes index the material
                            // list of the figure that built it.
                            format!("{}:{}#{:p}", s.material, m.name, texture_ptr(m))
                        })
                })
                .collect();
            let key = (file.clone(), part.name.clone());
            match self.meshes.get(&key) {
                Some((mesh, n)) if *n == names => part.mesh = mesh.clone(),
                Some(_) => {}
                None => {
                    self.meshes.insert(key, (part.mesh.clone(), names));
                }
            }
        }
    }

    /// Places figures on the crew sockets of `host` (a room or a unit model): the men of
    /// `roster` on their stations ([`assign`]), defaults where `fill` says so. Sockets whose
    /// figure fails to build are left empty (logged).
    pub fn crew_for(
        &mut self,
        vfs: &Vfs,
        cache: &mut AssetCache,
        host: &Model,
        roster: &[RosterMan],
        fill: impl Fn(&CrewSocket) -> bool,
    ) -> CrewSet {
        self.crew_on(vfs, cache, &host.crew_sockets, roster, fill)
    }

    /// [`CrewKit::crew_for`] on a model's sockets ([`Model::crew_sockets`]).
    pub fn crew_on(
        &mut self,
        vfs: &Vfs,
        cache: &mut AssetCache,
        sockets: &[CrewSocket],
        roster: &[RosterMan],
        fill: impl Fn(&CrewSocket) -> bool,
    ) -> CrewSet {
        let mut set = CrewSet::default();
        for (i, look) in assign(sockets, roster, fill) {
            let socket = &sockets[i];
            match self.place(vfs, cache, socket, i, look) {
                Ok(f) => set.figures.push(f),
                Err(e) => tracing::warn!("crew socket {}: {e}", socket.name),
            }
        }
        set
    }

    /// One figure on a socket: its graph and every clip the graph can reach
    /// ([`StateGraph::reachable_clips`]), or the socket's driven clip.
    pub fn place(
        &mut self,
        vfs: &Vfs,
        cache: &mut AssetCache,
        socket: &CrewSocket,
        index: usize,
        look: CrewLook,
    ) -> Result<CrewFigure, AssetError> {
        let graph = match (&socket.clip, &socket.graph) {
            (None, Some(g)) => self.graph(vfs, cache, g),
            _ => None,
        };
        let names: Vec<String> = match (&socket.clip, &graph) {
            (Some((clip, _)), _) => vec![clip.clone()],
            (None, Some(g)) => g.reachable_clips(),
            (None, None) => Vec::new(),
        };
        let clips: Vec<Arc<BakedClip>> = names
            .iter()
            .filter_map(|n| {
                let c = self.clip(vfs, cache, n);
                if c.is_none() {
                    tracing::debug!("crew socket {}: clip {n} not found", socket.name);
                }
                c
            })
            .collect();
        let drives = |key: &str| {
            clips.iter().any(|c| {
                c.clip
                    .tracks
                    .iter()
                    .any(|t| binding_key(&t.node).eq_ignore_ascii_case(key))
            })
        };
        let gear = Gear {
            headset: socket.station.headset(),
            binoculars: drives(BINOCULAR_SOCKET),
            hanging_binoculars: drives(HANGING_BINOCULAR_SOCKET),
        };
        let figure = self.figure(vfs, cache, look, gear)?;
        let clips: Vec<(Arc<BakedClip>, ClipBinding)> = clips
            .into_iter()
            .filter_map(|c| {
                let mut b = ClipBinding::new(&figure.model, c.clip.clone(), 0, None)?;
                // A crew clip's transform tracks store the clip's first pose as their rest
                // values, not the body's stored (T-pose) sockets: no rest correction, or the
                // head would stay where the T-pose has it (`notes/formats/anm.md`).
                b.adjust.fill(Mat4::IDENTITY);
                Some((c, b))
            })
            .collect();
        let idle = match &graph {
            None => (0..clips.len()).collect(),
            Some(g) => g
                .idle_clips()
                .iter()
                .filter_map(|n| {
                    clips
                        .iter()
                        .position(|(c, _)| c.clip.name.eq_ignore_ascii_case(n))
                })
                .collect(),
        };
        let fire = socket
            .clip
            .as_ref()
            .is_some_and(|(c, _)| c.to_ascii_lowercase().ends_with("_fire"));
        let pose = Pose::new(&figure.model);
        let mut runner = GraphRunner::new(index as u64 + 1);
        runner.watch = socket.station.watch(&socket.name);
        Ok(CrewFigure {
            socket: index,
            node: socket.node,
            station: socket.station,
            look,
            figure,
            clips,
            driver: socket.clip.as_ref().map(|(_, d)| *d),
            fire,
            phase: index as f64 * 1.7,
            graph,
            runner,
            idle,
            playing: None,
            clip_time: 0.0,
            queue: VecDeque::new(),
            clock: None,
            fade: None,
            yaw: 0.0,
            sweep_dir: 0.0,
            face_state: None,
            pose,
            current: None,
            between: None,
            eye_target: None,
            gaze: Vec2::ZERO,
            said: Vec::new(),
            walk: Walk::Unset,
        })
    }
}

fn texture_ptr(m: &crate::MaterialAsset) -> *const crate::TextureAsset {
    m.base_texture
        .as_ref()
        .map_or(std::ptr::null(), Arc::as_ptr)
}

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && hay.windows(needle.len()).any(|w| w == needle)
}

/// Builds a figure model; also returns per part the file it came from (mesh sharing).
fn build_figure(
    vfs: &Vfs,
    cache: &mut AssetCache,
    parts: &CrewParts,
    look: CrewLook,
    gear: Gear,
) -> Result<(FigureModel, Vec<String>), AssetError> {
    let body_path = parts
        .body(&look)
        .ok_or_else(|| missing("crew body"))?
        .to_string();
    let skin = parts.skin(vfs, &look);
    let mut b = ModelBuilder::new(vfs, cache);
    b.add_file(&body_path, Mat4::IDENTITY)?;
    let mut sources = vec![body_path.clone(); b.model().parts.len()];
    let body_parts = b.model().parts.len();
    let mount = |b: &mut ModelBuilder<'_>, socket: &str, file: &str, sources: &mut Vec<String>| {
        let at = b
            .mount_points()
            .iter()
            .position(|m| binding_key(&m.name).eq_ignore_ascii_case(socket));
        match at {
            Some(at) => {
                if let Err(e) = b.mount_file(file, at) {
                    tracing::warn!("{file}: {e}");
                }
            }
            None => tracing::debug!("{body_path}: no socket {socket} for {file}"),
        }
        let n = b.model().parts.len();
        sources.resize(n, file.to_string());
    };
    let mut head_part = None;
    if let Some(head) = parts.head(&look) {
        let first = b.model().parts.len();
        mount(&mut b, HEAD_SOCKET, head, &mut sources);
        head_part = (b.model().parts.len() > first).then_some(first);
    }
    let headgear = if gear.headset {
        parts.headset.as_deref()
    } else if look.helmet {
        parts.helmets[look.set as usize].as_deref()
    } else {
        None
    };
    if let Some(h) = headgear {
        mount(&mut b, HELMET_SOCKET, h, &mut sources);
    }
    if gear.binoculars {
        mount(&mut b, BINOCULAR_SOCKET, BINOCULAR_FILES[0], &mut sources);
    }
    if gear.hanging_binoculars {
        mount(
            &mut b,
            HANGING_BINOCULAR_SOCKET,
            BINOCULAR_FILES[1],
            &mut sources,
        );
    }
    let mut model = b.finish();
    // Crew materials name their bump maps as `selfillu` maps (`_B` files): no light maps.
    // Untextured materials take the look's skin (the body) or the `_D` texture next to
    // their file (the side cap).
    let mut fixed = vec![false; model.materials.len()];
    for (i, part) in model.parts.iter().enumerate() {
        for s in &part.mesh.submeshes {
            let Some(m) = model.materials.get_mut(s.material) else {
                continue;
            };
            if std::mem::replace(&mut fixed[s.material], true) {
                continue;
            }
            m.light_map = None;
            if m.base_texture.is_some() {
                // A mesh without the map's UVs got a variant tinted by the map's mean level
                // (`ModelBuilder`); for a bump map that tint is meaningless.
                m.base_color = glam::Vec4::ONE;
                continue;
            }
            let file = if i < body_parts {
                body_texture(vfs, &m.name, &body_path, &skin, parts.head(&look))
            } else {
                // Only the crew folders keep one part per folder (`data/Library` does not).
                sources
                    .get(i)
                    .filter(|src| {
                        src.to_ascii_lowercase()
                            .starts_with(&CREW_DIR.to_ascii_lowercase())
                    })
                    .and_then(|src| folder_diffuse(vfs, src))
            };
            if let Some(file) = file {
                let name = file_name(&file).to_string();
                m.base_texture = cache.textures.resolve(vfs, &name, &file, None);
                if m.base_texture.is_some() {
                    m.base_color = glam::Vec4::ONE;
                }
            }
        }
    }
    let body = (body_parts > 0).then_some(0);
    let base = model
        .nodes
        .first()
        .filter(|n| n.parent.is_none())
        .map_or(Mat4::IDENTITY, |n| n.local.inverse());
    Ok((
        FigureModel {
            model,
            body,
            head: head_part,
            face: None,
            eyes: Vec::new(),
            base,
        },
        sources,
    ))
}

/// The texture of a body material: the rank patches take the rank atlas next to the body
/// (`Rank_Deco_ND.tga`), the neck (`Gat`) the head's skin, the rest the look's uniform skin.
/// *Our reading*: the material names, and the uniform skin putting hands where the neck's
/// UVs fall (`notes/content/presentation/interior-and-crew.md`, "Crew figures").
fn body_texture(
    vfs: &Vfs,
    material: &str,
    body: &str,
    skin: &Option<String>,
    head: Option<&str>,
) -> Option<String> {
    let name = material.to_ascii_lowercase();
    if name.contains("rank") {
        let dir = body.rsplit_once('/')?.0;
        return vfs
            .files_in(dir)
            .into_iter()
            .find(|e| file_name(&e.path).eq_ignore_ascii_case("Rank_Deco_ND.tga"))
            .map(|e| e.path.clone())
            .or_else(|| skin.clone());
    }
    if name == "gat" {
        return head
            .and_then(|h| folder_diffuse(vfs, h))
            .or_else(|| skin.clone());
    }
    skin.clone()
}

/// The first `_D.tga` in the folder of `file`.
fn folder_diffuse(vfs: &Vfs, file: &str) -> Option<String> {
    let dir = file.rsplit_once('/')?.0;
    vfs.files_in(dir)
        .into_iter()
        .filter(|e| e.path.matches('/').count() == file.matches('/').count())
        .find(|e| e.path.to_ascii_lowercase().ends_with("_d.tga"))
        .map(|e| e.path.clone())
}

fn missing(what: &str) -> AssetError {
    AssetError::Vfs(opensh_vfs::VfsError::NotFound(what.to_string()))
}

/// Rest transform of the crew sockets of `model` (model space).
pub fn socket_transforms(model: &Model) -> Vec<Mat4> {
    let pose = Pose::new(model);
    model
        .crew_sockets
        .iter()
        .map(|s| pose.world().get(s.node).copied().unwrap_or(Mat4::IDENTITY))
        .collect()
}

/// Centre of a figure's parts at its current pose, in socket space (for distance checks).
pub fn figure_centre(f: &CrewFigure) -> Vec3 {
    let n = f.figure.model.parts.len().max(1) as f32;
    f.part_transforms()
        .map(|m| m.w_axis.truncate())
        .sum::<Vec3>()
        / n
}

#[cfg(test)]
mod tests {
    use super::*;
    use graph::GraphBranch;
    use opensh_formats::controllers::{MorphFrame, MorphKey, MorphTrack};
    use opensh_formats::ini::Comments;

    #[test]
    fn roster_labels_from_model_paths() {
        assert_eq!(
            roster_label_of_model("data/Submarine/NSS_Uboat7c/NSS_Uboat7c.dat"),
            Some("VII")
        );
        assert_eq!(
            roster_label_of_model("data/Submarine/NSS_Uboat21/NSS_Uboat21.DAT"),
            Some("XXI")
        );
        assert_eq!(
            roster_label_of_model("data/Sea/NDD_Flower/NDD_Flower.dat"),
            None
        );
    }

    /// A clip moving node `Arm` from 0 to `X` over `duration` seconds.
    fn baked(name: &str, duration: f32) -> Arc<BakedClip> {
        let mut t = crate::anim::NodeTrack::new("Arm");
        t.positions = vec![
            crate::anim::Key {
                time: 0.0,
                value: Vec3::ZERO,
            },
            crate::anim::Key {
                time: duration,
                value: Vec3::X,
            },
        ];
        let clip = Arc::new(Clip {
            name: name.into(),
            source: "s".into(),
            tracks: vec![t],
            morphs: vec![],
            unresolved: vec![],
        });
        let n = 5;
        Arc::new(BakedClip {
            clip,
            times: (0..n)
                .map(|i| f64::from(duration) * i as f64 / (n - 1) as f64)
                .collect(),
            bodies: vec![],
            quant: (Vec3::ZERO, Vec3::ZERO),
            rest: None,
        })
    }

    fn branch(kind: i32, condition: &[&str], actions: &[(&str, &str)]) -> GraphBranch {
        GraphBranch {
            to: 0,
            kind,
            condition: condition.iter().map(|s| s.to_string()).collect(),
            actions: actions
                .iter()
                .map(|(c, a)| graph::GraphAction {
                    command: c.to_string(),
                    args: vec![a.to_string()],
                })
                .collect(),
        }
    }

    /// A figure with an `idle` loop and a `dive` clip that the order `CrashDive`
    /// interrupts with.
    fn figure(driver: Option<Driver>, fire: bool) -> CrewFigure {
        let mut model = Model {
            nodes: vec![
                crate::ModelNode {
                    name: "root".into(),
                    parent: None,
                    local: Mat4::IDENTITY,
                },
                crate::ModelNode {
                    name: "<Arm>".into(),
                    parent: Some(0),
                    local: Mat4::IDENTITY,
                },
            ],
            ..Model::default()
        };
        model.parts.push(crate::Part {
            name: "arm".into(),
            node: 1,
            transform: Mat4::IDENTITY,
            mesh: Arc::default(),
        });
        let figure = Arc::new(FigureModel {
            model,
            body: None,
            head: None,
            face: None,
            eyes: Vec::new(),
            base: Mat4::IDENTITY,
        });
        let clips: Vec<(Arc<BakedClip>, ClipBinding)> = [baked("idle", 1.0), baked("dive", 0.5)]
            .into_iter()
            .map(|c| {
                let b = ClipBinding::new(&figure.model, c.clip.clone(), 0, None).unwrap();
                (c, b)
            })
            .collect();
        let graph = StateGraph {
            name: "g".into(),
            states: vec![graph::GraphState {
                id: 0,
                name: "Stalker_Idle".into(),
                branches: vec![
                    branch(
                        graph::KIND_EVENT,
                        &["Order", "CrashDive"],
                        &[("PlayAnimIntr", "dive")],
                    ),
                    branch(graph::KIND_POLL, &["true"], &[("PlayAnim", "idle")]),
                ],
            }],
        };
        let pose = Pose::new(&figure.model);
        CrewFigure {
            socket: 0,
            node: 0,
            station: Station::Chief,
            look: CrewLook::default_for(true, 0),
            figure,
            clips,
            driver,
            fire,
            phase: 0.0,
            graph: driver.is_none().then(|| Arc::new(graph)),
            runner: GraphRunner::new(1),
            idle: vec![],
            playing: None,
            clip_time: 0.0,
            queue: VecDeque::new(),
            clock: None,
            fade: None,
            yaw: 0.0,
            sweep_dir: 0.0,
            face_state: None,
            pose,
            current: None,
            between: None,
            eye_target: None,
            gaze: Vec2::ZERO,
            said: Vec::new(),
            walk: Walk::Unset,
        }
    }

    fn arm_x(f: &CrewFigure) -> f32 {
        f.part_transforms().next().unwrap().w_axis.x
    }

    #[test]
    fn graph_figures_loop_idle_and_cross_fade_into_orders() {
        let mut f = figure(None, false);
        let calm = CrewCues::default();
        f.update(0.0, &calm, None);
        assert_eq!(f.playing(), Some("idle"));
        // The idle clip loops without a fade.
        for i in 1..=30 {
            f.update(f64::from(i) * 0.05, &calm, None);
        }
        assert_eq!(f.playing(), Some("idle"));
        assert!(f.fading().is_none());
        let before = arm_x(&f);
        // An order interrupts: the dive clip starts and the pose fades over.
        let order = CrewCues {
            orders: vec![CrewOrder {
                name: "CrashDive".into(),
                group: "AnyManeuver",
                value: None,
            }],
            ..CrewCues::default()
        };
        f.update(1.55, &order, None);
        assert_eq!(f.playing(), Some("dive"));
        let w = f.fading().expect("fades");
        assert!(w < 0.2, "{w}");
        // Shortly after the change the arm is still near where it was.
        assert!((arm_x(&f) - before).abs() < 0.2);
        // After the fade and the clip, back to idle.
        for i in 1..=20 {
            f.update(1.55 + f64::from(i) * 0.05, &calm, None);
        }
        assert!(f.fading().is_none() || f.playing() == Some("idle"));
        assert_eq!(f.playing(), Some("idle"));
    }

    #[test]
    fn blends_interpolate_transforms_and_meshes() {
        let a = Mat4::from_translation(Vec3::ZERO);
        let b = Mat4::from_rotation_translation(Quat::from_rotation_z(1.0), Vec3::X * 2.0);
        let m = blend(a, b, 0.5);
        assert!((m.w_axis.x - 1.0).abs() < 1e-5);
        let (_, r, _) = m.to_scale_rotation_translation();
        assert!((r.angle_between(Quat::from_rotation_z(0.5))).abs() < 1e-4);
        assert_eq!(blend(a, b, 0.0), a);
        assert_eq!(blend(a, b, 1.0), b);
        assert_eq!(fade_weight(0.0), 0.0);
        assert_eq!(fade_weight(FADE_SECONDS), 1.0);
        // Poses quantise to 16 bits over their bounds.
        let poses = vec![
            vec![Vec3::ZERO, Vec3::new(1.0, 2.0, -1.0)],
            vec![Vec3::new(0.5, 0.5, 0.5), Vec3::ONE],
        ];
        let (frames, quant) = BakedClip::quantise(&poses);
        let clip = BakedClip {
            clip: Arc::new(Clip {
                name: "c".into(),
                source: "s".into(),
                tracks: vec![],
                morphs: vec![],
                unresolved: vec![],
            }),
            times: vec![0.0, 1.0],
            bodies: frames,
            quant,
            rest: None,
        };
        for (i, pose) in poses.iter().enumerate() {
            for (p, q) in clip.positions(i).unwrap().iter().zip(pose) {
                assert!(p.distance(*q) < 1e-4, "{p} {q}");
            }
        }
        assert_eq!(clip.bytes(), 24);
        // A rest body: built vertices map back to the stored positions; a posed mesh
        // takes the positions and the normals of the shape.
        use opensh_formats::scene::Face;
        let raw = Mesh {
            id: opensh_formats::container::ObjectId(0),
            unknown8: 0,
            positions: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [1.0, 1.0, 0.0],
            ],
            faces: vec![
                Face {
                    positions: [0, 1, 2],
                    uvs: [0, 1, 2],
                    material: 0,
                },
                Face {
                    positions: [1, 3, 2],
                    uvs: [3, 1, 2],
                    material: 0,
                },
            ],
            uvs: vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [0.5, 0.5]],
            uv_channels: vec![],
            normals: None,
        };
        let rest = BodyRest::new(raw, 1).expect("rest");
        assert!(
            rest.mesh.positions.len() > rest.count(),
            "split at the UV seam"
        );
        let stored: Vec<Vec3> = rest
            .raw
            .positions
            .iter()
            .map(|&p| crate::frame::point(p))
            .collect();
        let m = rest.mesh_for(&stored).unwrap();
        assert_eq!(m.positions, rest.mesh.positions);
        let lifted: Vec<Vec3> = stored.iter().map(|p| *p + Vec3::Y).collect();
        let m = rest.mesh_for(&lifted).unwrap();
        assert!(
            m.positions
                .iter()
                .zip(&rest.mesh.positions)
                .all(|(a, b)| *a == *b + Vec3::Y)
        );
        assert!(m.normals.iter().all(|n| (n.length() - 1.0).abs() < 1e-4));
        assert!(rest.mesh_for(&lifted[..2]).is_none());
    }

    #[test]
    fn loaders_play_the_firing_cycle_from_the_shot() {
        let d = Driver {
            min: 0.0,
            max: 20.0,
        };
        let mut f = figure(Some(d), true);
        f.update(0.0, &CrewCues::default(), Some(0.25));
        assert_eq!(f.playing(), Some("idle"));
        assert!((arm_x(&f) - 0.25).abs() < 1e-4);
        // No shot yet: the end of the cycle (ready).
        f.update(0.1, &CrewCues::default(), None);
        assert!((arm_x(&f) - 1.0).abs() < 1e-4);
    }

    #[test]
    fn sweeps_turn_back_and_forth_and_return_to_rest() {
        let mut f = figure(None, false);
        f.runner.sweep = Sweep::Sweep(30.0);
        let calm = CrewCues::default();
        let mut max = 0.0f32;
        for i in 0..200 {
            f.update(f64::from(i) * 0.1, &calm, None);
            max = max.max(f.yaw.abs());
        }
        assert!((max - SWEEP_HALF_DEGREES.to_radians()).abs() < 1e-3);
        f.runner.sweep = Sweep::Rest;
        for i in 200..300 {
            f.update(f64::from(i) * 0.1, &calm, None);
        }
        assert_eq!(f.yaw, 0.0);
    }

    #[test]
    fn sockets_map_to_stations() {
        let s = |n: &str| CrewSocket::new(0, n, None, None).map(|s| (s.station, s.alternate));
        assert_eq!(s("DMY_Soclu_HA"), Some((Station::HelmAft, false)));
        assert_eq!(s("DMY_Soclu_N"), Some((Station::Navigator, false)));
        assert_eq!(s("DMY_Soclu_POS_NE"), Some((Station::Lookout, false)));
        assert_eq!(s("DMY_Soclu_POSR_SW"), Some((Station::Lookout, true)));
        assert_eq!(s("DMY_Soclu_UZOR"), Some((Station::WatchOfficer, true)));
        assert_eq!(s("DMY_Soclu_XYZ"), None);
        assert_eq!(s("DMY_Other"), None);
        let d = Driver {
            min: 0.0,
            max: 20.0,
        };
        let gun = |c: &str| {
            CrewSocket::new(0, "DMY_Soclu01_x", None, Some((c.into(), d))).map(|s| s.station)
        };
        assert_eq!(gun("POS_88_vert"), Some(Station::DeckGun));
        assert_eq!(gun("POS_AA_oriz"), Some(Station::Flak));
        assert!(Station::Chief.officer() && !Station::Pump.officer());
        assert_eq!(Station::Sonar.compartment(), 1);
        assert!(Station::Radio.headset() && Station::Radio.interior());
        assert!(!Station::Lookout.interior());
    }

    fn roster_text() -> &'static str {
        "[CREW_MEMBER_0]\nName=a\nType=2\nIndex=5\nNrComp=0\nHeadIdx=1\nHasHelmet=Yes\n\
         [CREW_MEMBER_1]\nName=\nType=0\nNrComp=2\n\
         [CREW_MEMBER_2]\nName=b\nType=2\nIndex=3\nNrComp=2\nHeadIdx=0\nBodyTgaIdx=1\n\
         [CREW_MEMBER_3]\nName=c\nType=0\nNrComp=2\nHeadIdx=4\n\
         [CREW_MEMBER_4]\nName=d\nType=1\nNrComp=0\nHeadIdx=2\n"
    }

    #[test]
    fn roster_reads_named_members_and_looks() {
        let r = roster(&Ini::parse_str(roster_text(), Comments::Inline));
        assert_eq!(r.len(), 4);
        assert_eq!(r[0].look.set, FigureSet::Officer);
        assert!(r[0].look.helmet && r[0].post == 5 && r[0].compartment == 0);
        assert_eq!(r[1].look.skin, 1);
        assert_eq!(r[3].look.set, FigureSet::Sailor);
        assert_eq!(r[3].crew_type, 1);
        assert_eq!(roster_label("7"), Some("VII"));
        assert_eq!(roster_path("VII", 1), "data/Cfg/crew_config_VII_1.cfg");
    }

    #[test]
    fn assign_puts_officers_and_men_on_their_stations() {
        let r = roster(&Ini::parse_str(roster_text(), Comments::Inline));
        let sock = |n: &str, i| CrewSocket::new(i, n, None, None).unwrap();
        let sockets = vec![
            sock("DMY_Soclu_HA", 0),
            sock("DMY_Soclu_CH", 1),
            sock("DMY_Soclu_N", 2),
            sock("DMY_Soclu_UZO", 3),
            sock("DMY_Soclu_UZOR", 4),
            sock("DMY_Soclu_POS_NE", 5),
            sock("DMY_Soclu_POS_NW", 6),
        ];
        // Fill the interior only.
        let a = assign(&sockets, &r, |s| s.station.interior());
        let looks: HashMap<usize, CrewLook> = a.into_iter().collect();
        // The command room officer (roster b) is the chief; the navigator is a default.
        assert_eq!(looks[&1].head, 0);
        assert_eq!(looks[&1].skin, 1);
        assert_eq!(looks[&2], CrewLook::default_for(true, 2));
        // Sailor c at the aft planes; officer a on the watch; petty officer d a lookout.
        assert_eq!(looks[&0].head, 4);
        assert_eq!(looks[&3].head, 1);
        assert_eq!(looks[&5].head, 2);
        // The alternate socket and the unmanned lookout post stay empty.
        assert!(!looks.contains_key(&4) && !looks.contains_key(&6));
    }

    #[test]
    fn morph_frames_decode_as_scaled_signed_positions() {
        let frame = |scale: f32, vals: [i16; 6]| MorphFrame {
            header: {
                let mut h = [0u8; 8];
                h[..4].copy_from_slice(&scale.to_le_bytes());
                h[4..].copy_from_slice(&0.5f32.to_le_bytes());
                h
            },
            data: vals.iter().map(|&v| v as u16).collect(),
        };
        let track = MorphTrack {
            keys: vec![
                MorphKey {
                    time: 0.0,
                    frame: 0,
                },
                MorphKey {
                    time: 1.0,
                    frame: 1,
                },
            ],
            frames: MorphFrames::Frames {
                vertex_count: 6,
                frames: vec![
                    frame(0.5, [2, -2, 0, 4, 4, 4]),
                    frame(1.0, [2, -2, 0, -4, 0, 2]),
                ],
            },
        };
        let m = BodyMorph::decode(&track, 2).expect("decodes");
        // i16 × scale + offset (offset 0.5).
        assert_eq!(m.frames[0], [[1.5, -0.5, 0.5], [2.5, 2.5, 2.5]]);
        assert_eq!(m.sample(-1.0), m.frames[0]);
        assert_eq!(m.sample(0.5)[0], [2.0, -1.0, 0.5]);
        assert_eq!(m.sample(0.5)[1], [-0.5, 1.5, 2.5]);
        assert_eq!(m.sample(9.0), m.frames[1]);
        // A vertex count that does not fit the mesh is refused.
        assert!(BodyMorph::decode(&track, 3).is_none());
    }

    #[test]
    fn baked_frames_are_picked_by_time() {
        let clip = Arc::new(Clip {
            name: "c".into(),
            source: "s".into(),
            tracks: vec![{
                let mut t = crate::anim::NodeTrack::new("n");
                t.positions = vec![
                    crate::anim::Key {
                        time: 0.0,
                        value: Vec3::ZERO,
                    },
                    crate::anim::Key {
                        time: 2.0,
                        value: Vec3::X,
                    },
                ];
                t
            }],
            morphs: vec![],
            unresolved: vec![],
        });
        let b = BakedClip {
            clip,
            times: vec![0.0, 0.5, 1.0, 1.5, 2.0],
            bodies: vec![],
            quant: (Vec3::ZERO, Vec3::ZERO),
            rest: None,
        };
        assert_eq!(b.frame_at(0.0), 0);
        assert_eq!(b.frame_at(0.7), 1);
        assert_eq!(b.frame_at(1.9), 4);
        assert_eq!(b.frame_at(5.0), 4);
        assert_eq!(b.frame_at(f64::NAN), 0);
        assert_eq!(b.frames_around(0.0), (0, 0, 0.0));
        assert_eq!(b.frames_around(0.75), (1, 2, 0.5));
        assert_eq!(b.frames_around(0.5625), (1, 2, 0.125));
        assert_eq!(b.frames_around(2.0), (4, 4, 0.0));
        assert_eq!(b.frames_around(9.0), (4, 4, 0.0));
    }
}
