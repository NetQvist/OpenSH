//! Replays: a mission or patrol recorded as its start and its tick-stamped orders, played
//! back by feeding the same orders at the same ticks (`documentation/game/replays.md`).
//!
//! The simulation is deterministic from its state plus the orders of each tick,
//! so a replay holds only
//! - the start: the patrol save body of the moment the recording began ([`crate::saves`]:
//!   the simulation, the campaign streaming, a career patrol's career) with what it is
//!   rebuilt from (`patrol`: the source and the seed);
//! - the orders and career requests given at each tick (`orders`, `requests`;
//!   [`opensh_sim::order_text`]);
//! - a hash of the state every [`HASH_EVERY`] ticks (`hashes`) and of the whole state at
//!   the end (`replay.final`), by which a playback knows it is still in step;
//! - the data it was made with: the save header's profile and layers (another profile or
//!   layer list is refused) and a fingerprint of the data's files (`replay.data`; a
//!   different one is warned about: the playback may part from the recording).
//!
//! The file is a save of kind `replay` (`opensh_save`: one JSON document with the header
//! members, versioned [`SCHEMA`]). Playback rebuilds the start as a patrol save is loaded, then runs
//! the ticks giving the recorded orders only; the cameras and the time compression stay the
//! viewer's (they never touch the world).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use anyhow::{Context, Result, anyhow};
use opensh_save::{Kind, SaveDoc, SaveError, SaveProfile, Schema};
use opensh_sim::{Order, SimState, Tick};
use opensh_vfs::Vfs;

use crate::campaign::PatrolStreamer;
use crate::saves::{PatrolFile, Source};
use crate::session::Loaded;
use opensh_hud::game_hud::PatrolRequest;

mod hash;
mod playback;
mod recording;
pub use hash::*;
pub use playback::*;
pub use recording::*;

/// The replay format this build writes and reads (the base version).
pub const REPLAY_FORMAT: u32 = 1;

/// The replay's formats (one so far).
pub const SCHEMA: Schema = Schema {
    kind: Kind::Replay,
    oldest: 1,
    current: REPLAY_FORMAT,
    steps: &[],
};

/// File extension of replays.
pub const EXTENSION: &str = "replay";
/// Folder of the game's own recordings, next to the saves folder.
pub const REPLAYS_FOLDER: &str = "replays";
/// File stem prefix of the game's own recordings (only these are pruned).
const RECORDING_PREFIX: &str = "game-";
/// The game's own recordings kept; older ones are removed when a new one is written.
pub const KEEP_RECORDINGS: usize = 20;
/// Ticks between two state hashes (30 s of simulation: a few lines a game hour).
pub const HASH_EVERY: u64 = 600;
/// State hashes per entry of `hashes`.
const HASHES_PER_LINE: usize = 32;

/// The replay's own member: the data fingerprint, the start and end ticks, the hashes'
/// interval and the end state's hash.
pub const REPLAY_SECTION: &str = "replay";
/// The orders, per tick that has any: `"<tick>": ["<order>", ...]`.
pub const ORDERS_SECTION: &str = "orders";
/// The career requests, per tick: `"<tick>": ["<request>", ...]`.
pub const REQUESTS_SECTION: &str = "requests";
/// The state hashes: `"<tick>": "<hash> <hash> ..."`, [`HASH_EVERY`] ticks apart from
/// `<tick>`.
pub const HASHES_SECTION: &str = "hashes";

/// The replay's own member as saved.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct SavedReplay {
    /// The data fingerprint (16 hex digits).
    data: String,
    start: u64,
    end: u64,
    hash_every: u64,
    /// The end state's hash (16 hex digits).
    #[serde(rename = "final")]
    final_hash: String,
}

/// A recorded mission or patrol (module docs).
#[derive(Debug, Clone, PartialEq)]
pub struct Replay {
    /// What the start is rebuilt from.
    pub source: Source,
    /// The seed the scenario is rebuilt with.
    pub seed: u64,
    /// The title shown (may be empty).
    pub title: String,
    /// The data's fingerprint ([`data_fingerprint`]).
    pub data: u64,
    /// The tick the recording starts at.
    pub start_tick: Tick,
    /// The last tick reached.
    pub end_tick: Tick,
    /// Ticks between two state hashes.
    pub hash_every: u64,
    /// The orders given at each tick (applied by the step from that tick).
    pub orders: BTreeMap<u64, Vec<Order>>,
    /// The career requests carried out after each tick's step.
    pub requests: BTreeMap<u64, Vec<PatrolRequest>>,
    /// [`state_hash`] after the step that reached each tick.
    pub hashes: BTreeMap<u64, u32>,
    /// [`full_hash`] at the end.
    pub final_hash: u64,
    /// The start: a patrol save's body (`sim`, `campaign`, a career's `career`).
    pub start: SaveDoc,
}

/// A request's name in the file.
fn request_name(r: PatrolRequest) -> &'static str {
    match r {
        PatrolRequest::NewGrid => "NewGrid",
        PatrolRequest::AbandonShip => "AbandonShip",
        PatrolRequest::EndAtPort => "EndAtPort",
        PatrolRequest::LeaveAtSea => "LeaveAtSea",
        PatrolRequest::ContactReport => "ContactReport",
        PatrolRequest::StatusReport => "StatusReport",
        PatrolRequest::WeatherReport => "WeatherReport",
        PatrolRequest::NearestContact => "NearestContact",
        PatrolRequest::ContinueMission => "ContinueMission",
    }
}

/// Every request ([`request_name`] reads them back).
const REQUESTS: [PatrolRequest; 9] = [
    PatrolRequest::NewGrid,
    PatrolRequest::AbandonShip,
    PatrolRequest::EndAtPort,
    PatrolRequest::LeaveAtSea,
    PatrolRequest::ContactReport,
    PatrolRequest::StatusReport,
    PatrolRequest::WeatherReport,
    PatrolRequest::NearestContact,
    PatrolRequest::ContinueMission,
];

impl Replay {
    /// The replay as file text, made with the data `profile`.
    pub fn compose(&self, profile: &SaveProfile) -> String {
        let mut doc = self.start.clone();
        doc.put(
            REPLAY_SECTION,
            &SavedReplay {
                data: format!("{:016x}", self.data),
                start: self.start_tick.0,
                end: self.end_tick.0,
                hash_every: self.hash_every,
                final_hash: format!("{:016x}", self.final_hash),
            },
        );
        doc.put(
            crate::saves::PATROL_SECTION,
            &crate::saves::SavedHead {
                source: self.source.saved(),
                seed: self.seed,
                title: self.title.clone(),
            },
        );
        let orders: BTreeMap<u64, Vec<String>> = self
            .orders
            .iter()
            .map(|(t, list)| (*t, list.iter().map(opensh_sim::order_text::write).collect()))
            .collect();
        doc.put(ORDERS_SECTION, &orders);
        let requests: BTreeMap<u64, Vec<&str>> = self
            .requests
            .iter()
            .map(|(t, list)| (*t, list.iter().map(|r| request_name(*r)).collect()))
            .collect();
        doc.put(REQUESTS_SECTION, &requests);
        let all: Vec<(u64, u32)> = self.hashes.iter().map(|(t, h)| (*t, *h)).collect();
        // An entry holds a run of hashes `hash_every` apart.
        let mut hashes: BTreeMap<u64, String> = BTreeMap::new();
        let mut i = 0;
        while i < all.len() {
            let first = all[i].0;
            let mut words = Vec::new();
            while i < all.len()
                && words.len() < HASHES_PER_LINE
                && all[i].0 == first + words.len() as u64 * self.hash_every
            {
                words.push(format!("{:08x}", all[i].1));
                i += 1;
            }
            hashes.insert(first, words.join(" "));
        }
        doc.put(HASHES_SECTION, &hashes);
        opensh_save::compose(&SCHEMA, profile, &doc)
    }

    /// Reads replay text made with the running data `profile` (another kind, a newer or an
    /// unknown format, other data: refused).
    pub fn parse(text: &str, running: &SaveProfile) -> Result<Replay, SaveError> {
        let mut doc = opensh_save::load(text, &SCHEMA, running)?.doc;
        let r: SavedReplay = doc.read(REPLAY_SECTION)?;
        let hex64 = |key: &str, v: &str| -> Result<u64, SaveError> {
            u64::from_str_radix(v, 16).map_err(|_| SaveError::Bad {
                section: REPLAY_SECTION.into(),
                key: key.into(),
                value: v.into(),
            })
        };
        let bad = |section: &str, key: &u64, value: &str| SaveError::Bad {
            section: section.into(),
            key: key.to_string(),
            value: value.into(),
        };
        let p: crate::saves::SavedHead = doc.read(crate::saves::PATROL_SECTION)?;
        let mut orders = BTreeMap::new();
        if doc.get(ORDERS_SECTION).is_some() {
            let saved: BTreeMap<u64, Vec<String>> = doc.read(ORDERS_SECTION)?;
            for (tick, list) in saved {
                let list = list
                    .iter()
                    .map(|o| opensh_sim::order_text::read(o))
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|e| SaveError::Restore(format!("{ORDERS_SECTION}.{tick}: {e}")))?;
                orders.insert(tick, list);
            }
        }
        let mut requests = BTreeMap::new();
        if doc.get(REQUESTS_SECTION).is_some() {
            let saved: BTreeMap<u64, Vec<String>> = doc.read(REQUESTS_SECTION)?;
            for (tick, list) in saved {
                let list = list
                    .iter()
                    .map(|n| {
                        REQUESTS
                            .into_iter()
                            .find(|r| request_name(*r) == n.trim())
                            .ok_or_else(|| bad(REQUESTS_SECTION, &tick, n))
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                requests.insert(tick, list);
            }
        }
        if r.hash_every == 0 {
            return Err(SaveError::Bad {
                section: REPLAY_SECTION.into(),
                key: "hash_every".into(),
                value: "0".into(),
            });
        }
        let mut hashes = BTreeMap::new();
        if doc.get(HASHES_SECTION).is_some() {
            let saved: BTreeMap<u64, String> = doc.read(HASHES_SECTION)?;
            for (first, line) in saved {
                for (j, w) in line.split_ascii_whitespace().enumerate() {
                    let h = u32::from_str_radix(w, 16)
                        .map_err(|_| bad(HASHES_SECTION, &first, &line))?;
                    hashes.insert(first + j as u64 * r.hash_every, h);
                }
            }
        }
        for name in [
            REPLAY_SECTION,
            crate::saves::PATROL_SECTION,
            ORDERS_SECTION,
            REQUESTS_SECTION,
            HASHES_SECTION,
        ] {
            doc.remove(name);
        }
        Ok(Replay {
            source: Source::of_saved(p.source),
            seed: p.seed,
            title: p.title,
            data: hex64("data", &r.data)?,
            start_tick: Tick(r.start),
            end_tick: Tick(r.end),
            hash_every: r.hash_every,
            orders,
            requests,
            hashes,
            final_hash: hex64("final", &r.final_hash)?,
            start: doc,
        })
    }

    /// Reads a replay file made with the running data `profile`.
    pub fn read(path: &Path, running: &SaveProfile) -> Result<Replay> {
        let text = opensh_save::read_text(path)?;
        Replay::parse(&text, running).with_context(|| format!("loading {}", path.display()))
    }

    /// Writes the replay atomically (creating the folder).
    pub fn write(&self, path: &Path, profile: &SaveProfile) -> Result<()> {
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
        }
        opensh_save::write_atomic(path, &self.compose(profile))?;
        Ok(())
    }

    /// The start as a patrol save, for [`crate::saves::rebuild`].
    fn patrol_file(&self) -> PatrolFile {
        PatrolFile {
            source: self.source.clone(),
            seed: self.seed,
            title: self.title.clone(),
            doc: self.start.clone(),
        }
    }

    /// The simulated time the replay covers, in seconds.
    pub fn seconds(&self) -> f64 {
        Tick(self.end_tick.0.saturating_sub(self.start_tick.0)).seconds()
    }
}

#[cfg(test)]
mod tests;
