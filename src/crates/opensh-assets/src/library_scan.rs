//! One read of a data set's library files for every reader that looks for a few controller
//! classes in them (`documentation/game/load-benchmark/README.md`): the gun, anti-submarine and air
//! libraries, the electronics' missing sets and the state-graph index each read every
//! `data/Library` file to find the few that hold their classes. The scan reads each file
//! once (on all cores, a bounded number of bytes at a time) and notes which of the
//! [`Mark`]s its bytes contain; a reader then reads only the files that may hold its
//! classes, and checks them as before. Shared per data set while held
//! ([`crate::shared`]): a load reads the library once.

use std::collections::HashMap;
use std::sync::Arc;

use opensh_vfs::Vfs;

/// A byte string a reader looks for in a library file (a controller class).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Mark {
    /// `wpn_Cannon` (guns).
    Cannon,
    /// `amun_Shell` (shells).
    Shell,
    /// `AmmoDamageInfo` (damage records).
    AmmoDamage,
    /// `amun_Bomb` (aircraft stores).
    Bomb,
    /// `amun_DepthCharge`.
    DepthCharge,
    /// `wpn_DCRack`.
    DcRack,
    /// `wpn_KGun`.
    KGun,
    /// `wpn_Hedgehog`.
    Hedgehog,
    /// `StateMachineClass` (state graphs).
    StateMachine,
    /// `SensorData` (electronic sets).
    SensorData,
    /// `SearchLightEffect` (searchlight lamps).
    SearchLight,
}

impl Mark {
    /// Every mark, in bit order.
    pub const ALL: [Mark; 11] = [
        Mark::Cannon,
        Mark::Shell,
        Mark::AmmoDamage,
        Mark::Bomb,
        Mark::DepthCharge,
        Mark::DcRack,
        Mark::KGun,
        Mark::Hedgehog,
        Mark::StateMachine,
        Mark::SensorData,
        Mark::SearchLight,
    ];

    /// The bytes looked for.
    pub fn needle(self) -> &'static [u8] {
        match self {
            Mark::Cannon => b"wpn_Cannon",
            Mark::Shell => b"amun_Shell",
            Mark::AmmoDamage => b"AmmoDamageInfo",
            Mark::Bomb => b"amun_Bomb",
            Mark::DepthCharge => b"amun_DepthCharge",
            Mark::DcRack => b"wpn_DCRack",
            Mark::KGun => b"wpn_KGun",
            Mark::Hedgehog => b"wpn_Hedgehog",
            Mark::StateMachine => opensh_formats::controllers::STATE_MACHINE_CLASS.as_bytes(),
            Mark::SensorData => b"SensorData",
            Mark::SearchLight => b"SearchLightEffect",
        }
    }

    fn bit(self) -> u16 {
        1 << self as u8
    }
}

/// The scans by data set.
static SHARED: crate::shared::Shared<LibraryScan> = crate::shared::Shared::new();

/// The library folder scanned.
pub const LIBRARY_DIR: &str = "data/Library";

/// The extensions of the library files scanned (those the readers look into).
const SCANNED: [&str; 3] = ["dat", "sim", "zon"];

/// The marks of every library file of a data set ([`LibraryScan::shared`]).
#[derive(Debug, Default)]
pub struct LibraryScan {
    /// Marks by normalised path.
    marks: HashMap<String, u16>,
}

impl LibraryScan {
    /// The scan of `vfs`'s library, shared by its users while held ([`crate::shared`]).
    pub fn shared(vfs: &Vfs) -> Arc<LibraryScan> {
        SHARED.get_or_build(vfs, || Self::scan(vfs))
    }

    /// The scan of `vfs`'s library if someone holds one; nothing is read.
    pub fn live(vfs: &Vfs) -> Option<Arc<LibraryScan>> {
        SHARED.get(&crate::textures::data_key(vfs))
    }

    /// Reads every `.dat`, `.sim` and `.zon` of [`LIBRARY_DIR`] once and notes its marks.
    pub fn scan(vfs: &Vfs) -> LibraryScan {
        let files: Vec<(String, u64)> = vfs
            .files_in(LIBRARY_DIR)
            .into_iter()
            .filter(|e| SCANNED.contains(&e.extension().as_str()))
            .map(|e| (e.path.clone(), e.size))
            .collect();
        let found = read_in_runs(vfs, &files, |_, bytes| {
            Mark::ALL
                .iter()
                .filter(|m| opensh_formats::search::contains(bytes, m.needle()))
                .fold(0u16, |acc, m| acc | m.bit())
        });
        let marks = files
            .iter()
            .zip(found)
            .filter_map(|((path, _), m)| Some((opensh_vfs::normalise(path), m?)))
            .collect();
        LibraryScan { marks }
    }

    /// Whether the library file `path` may hold any of `marks`: false only for a file the
    /// scan read and found without them (a file it did not read, outside the library or
    /// unreadable, may).
    pub fn may_hold(&self, path: &str, marks: &[Mark]) -> bool {
        self.marks
            .get(&opensh_vfs::normalise(path))
            .is_none_or(|m| marks.iter().any(|k| m & k.bit() != 0))
    }
}

/// The bytes of files read at once at most by [`read_in_runs`] (a larger file alone).
/// *Our choice*: a few files of the largest size, so a scan's heap stays near this while
/// it still uses the cores on the many small files.
pub(crate) const SCAN_RUN_BYTES: u64 = 160 << 20;

/// `f(path, bytes)` for every readable file of `files` (path, size), on all cores, in runs
/// of at most [`SCAN_RUN_BYTES`] (a larger file alone): all cores reading the largest
/// files at once held several hundred megabytes. The results in `files`' order, `None`
/// for a file that does not read. The threads charge their memory to the caller's
/// subsystem.
pub(crate) fn read_in_runs<R: Send>(
    vfs: &Vfs,
    files: &[(String, u64)],
    f: impl Fn(&str, &[u8]) -> R + Sync,
) -> Vec<Option<R>> {
    let tag = opensh_memtrack::current();
    let mut out = Vec::with_capacity(files.len());
    let mut start = 0;
    while start < files.len() {
        let mut end = start + 1;
        let mut bytes = files[start].1;
        while end < files.len() && bytes + files[end].1 <= SCAN_RUN_BYTES {
            bytes += files[end].1;
            end += 1;
        }
        out.extend(opensh_core::parallel::map(
            end - start,
            opensh_core::parallel::all_cores(),
            |k| {
                let _tag = opensh_memtrack::scope(tag);
                let path = &files[start + k].0;
                vfs.read(path).ok().map(|data| f(path, &data))
            },
        ));
        start = end;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_are_distinct_bits() {
        let all = Mark::ALL.iter().fold(0u16, |acc, m| {
            assert_eq!(acc & m.bit(), 0, "{m:?}");
            acc | m.bit()
        });
        assert_eq!(all.count_ones() as usize, Mark::ALL.len());
    }

    #[test]
    fn a_file_not_scanned_may_hold_anything() {
        let scan = LibraryScan {
            marks: HashMap::from([("data/library/a.sim".to_string(), Mark::Bomb.bit())]),
        };
        assert!(scan.may_hold("data/Library/A.sim", &[Mark::Cannon, Mark::Bomb]));
        assert!(!scan.may_hold("data/Library/A.sim", &[Mark::Cannon]));
        assert!(scan.may_hold("data/Library/b.sim", &[Mark::Cannon]));
    }
}
