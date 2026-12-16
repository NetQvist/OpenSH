//! Replays: a mission or patrol recorded as its start and its tick-stamped orders, played
//! back by feeding the same orders at the same ticks (`documentation/game/replays.md`).
//!
//! The simulation is deterministic from its state plus the orders of each tick (ADR 0016),
//! so a replay holds only
//! - the start: the patrol save body of the moment the recording began ([`crate::saves`]:
//!   the simulation, the campaign streaming, a career patrol's career) with what it is
//!   rebuilt from (`[patrol]`: the source and the seed);
//! - the orders and career requests given at each tick (`[replay orders]`,
//!   `[replay requests]`; [`opensh_sim::order_text`]);
//! - a hash of the state every [`HASH_EVERY`] ticks (`[replay hashes]`) and of the whole
//!   state at the end (`[replay] Final`), by which a playback knows it is still in step;
//! - the data it was made with: the save header's profile and layers (another profile or
//!   layer list is refused) and a fingerprint of the data's files (`[replay] Data`; a
//!   different one is warned about: the playback may part from the recording).
//!
//! The file is a save of kind `replay` (`opensh_save`: header, versioned [`SCHEMA`], end
//! marker and checksum). Playback rebuilds the start as a patrol save is loaded, then runs
//! the ticks giving the recorded orders only; the cameras and the time compression stay the
//! viewer's (they never touch the world, ADR 0010).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use anyhow::{Context, Result, anyhow};
use opensh_save::{Kind, SaveDoc, SaveError, SaveProfile, Schema};
use opensh_sim::{Order, SimState, Tick};
use opensh_vfs::Vfs;

use crate::campaign::PatrolStreamer;
use crate::campaign::career::PatrolRequest;
use crate::saves::{PatrolFile, Source};
use crate::session::Loaded;

mod hash;
mod playback;
mod recording;
pub use hash::*;
pub use playback::*;
pub use recording::*;

/// The replay format this build writes and reads (the base version, ADR 0021
/// "Development phase").
pub const REPLAY_FORMAT: u32 = 1;

/// The replay's formats (one so far).
pub const SCHEMA: Schema = Schema {
    kind: Kind::Replay,
    oldest: 1,
    current: REPLAY_FORMAT,
    steps: &[],
    legacy_format: None,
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
/// State hashes per line of `[replay hashes]`.
const HASHES_PER_LINE: usize = 32;

/// The replay's own section: the data fingerprint, the start and end ticks, the hashes'
/// interval and the end state's hash.
pub const REPLAY_SECTION: &str = "replay";
/// The orders, one line per tick that has any: `<tick>=<order>;<order>...`.
pub const ORDERS_SECTION: &str = "replay orders";
/// The career requests, one line per tick: `<tick>=<request>;<request>...`.
pub const REQUESTS_SECTION: &str = "replay requests";
/// The state hashes: `<tick>=<hash> <hash> ...`, [`HASH_EVERY`] ticks apart from `<tick>`.
pub const HASHES_SECTION: &str = "replay hashes";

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
    /// The start: a patrol save's body (`[sim ...]`, `[game campaign]`, a career's
    /// `[game career]` and `[career ...]`).
    pub start: SaveDoc,
}

/// A request's name in the file.
fn request_name(r: PatrolRequest) -> &'static str {
    match r {
        PatrolRequest::NewGrid => "NewGrid",
        PatrolRequest::AbandonShip => "AbandonShip",
        PatrolRequest::EndAtPort => "EndAtPort",
        PatrolRequest::ContactReport => "ContactReport",
        PatrolRequest::StatusReport => "StatusReport",
        PatrolRequest::WeatherReport => "WeatherReport",
        PatrolRequest::NearestContact => "NearestContact",
    }
}

/// Every request ([`request_name`] reads them back).
const REQUESTS: [PatrolRequest; 7] = [
    PatrolRequest::NewGrid,
    PatrolRequest::AbandonShip,
    PatrolRequest::EndAtPort,
    PatrolRequest::ContactReport,
    PatrolRequest::StatusReport,
    PatrolRequest::WeatherReport,
    PatrolRequest::NearestContact,
];

impl Replay {
    /// The replay as file text, made with the data `profile`.
    pub fn compose(&self, profile: &SaveProfile) -> String {
        let mut doc = SaveDoc::new();
        doc.section_mut(REPLAY_SECTION)
            .set("Data", format!("{:016x}", self.data))
            .set("Start", self.start_tick.0)
            .set("End", self.end_tick.0)
            .set("HashEvery", self.hash_every)
            .set("Final", format!("{:016x}", self.final_hash));
        let p = doc.section_mut(crate::saves::PATROL_SECTION);
        self.source.write(p);
        p.set("Seed", self.seed).set("Title", &self.title);
        let orders = doc.section_mut(ORDERS_SECTION);
        for (tick, list) in &self.orders {
            let line: Vec<String> = list.iter().map(opensh_sim::order_text::write).collect();
            orders.set(&tick.to_string(), line.join(";"));
        }
        let requests = doc.section_mut(REQUESTS_SECTION);
        for (tick, list) in &self.requests {
            let line: Vec<&str> = list.iter().map(|r| request_name(*r)).collect();
            requests.set(&tick.to_string(), line.join(";"));
        }
        let hashes = doc.section_mut(HASHES_SECTION);
        let all: Vec<(u64, u32)> = self.hashes.iter().map(|(t, h)| (*t, *h)).collect();
        // A line holds a run of hashes `hash_every` apart.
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
            hashes.set(&first.to_string(), words.join(" "));
        }
        for s in self.start.sections() {
            doc.push_section(s.clone());
        }
        opensh_save::compose(&SCHEMA, profile, &doc)
    }

    /// Reads replay text made with the running data `profile` (another kind, a newer or an
    /// unknown format, other data: refused).
    pub fn parse(text: &str, running: &SaveProfile) -> Result<Replay, SaveError> {
        let mut doc = opensh_save::load(text, &SCHEMA, running)?.doc;
        let r = doc
            .remove_section(REPLAY_SECTION)
            .ok_or_else(|| SaveError::Missing {
                section: REPLAY_SECTION.into(),
                key: String::new(),
            })?;
        let hex64 = |key: &str| -> Result<u64, SaveError> {
            let v = r.require(key)?;
            u64::from_str_radix(v, 16).map_err(|_| r.bad(key, v))
        };
        let p = doc
            .remove_section(crate::saves::PATROL_SECTION)
            .ok_or_else(|| SaveError::Missing {
                section: crate::saves::PATROL_SECTION.into(),
                key: String::new(),
            })?;
        let mut orders = BTreeMap::new();
        if let Some(s) = doc.remove_section(ORDERS_SECTION) {
            for (k, v) in s.entries() {
                let tick: u64 = k.parse().map_err(|_| s.bad(k, v))?;
                let list = v
                    .split(';')
                    .map(opensh_sim::order_text::read)
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|e| SaveError::Restore(format!("[{ORDERS_SECTION}] {k}: {e}")))?;
                orders.insert(tick, list);
            }
        }
        let mut requests = BTreeMap::new();
        if let Some(s) = doc.remove_section(REQUESTS_SECTION) {
            for (k, v) in s.entries() {
                let tick: u64 = k.parse().map_err(|_| s.bad(k, v))?;
                let list = v
                    .split(';')
                    .map(|n| {
                        REQUESTS
                            .into_iter()
                            .find(|r| request_name(*r) == n.trim())
                            .ok_or_else(|| s.bad(k, v))
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                requests.insert(tick, list);
            }
        }
        let hash_every: u64 = r.parse("HashEvery")?;
        if hash_every == 0 {
            return Err(r.bad("HashEvery", "0"));
        }
        let mut hashes = BTreeMap::new();
        if let Some(s) = doc.remove_section(HASHES_SECTION) {
            for (k, v) in s.entries() {
                let first: u64 = k.parse().map_err(|_| s.bad(k, v))?;
                for (j, w) in v.split_ascii_whitespace().enumerate() {
                    let h = u32::from_str_radix(w, 16).map_err(|_| s.bad(k, v))?;
                    hashes.insert(first + j as u64 * hash_every, h);
                }
            }
        }
        Ok(Replay {
            source: Source::read(&p)?,
            seed: p.parse("Seed")?,
            title: p.get("Title").unwrap_or_default().to_string(),
            data: hex64("Data")?,
            start_tick: Tick(r.parse("Start")?),
            end_tick: Tick(r.parse("End")?),
            hash_every,
            orders,
            requests,
            hashes,
            final_hash: hex64("Final")?,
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
