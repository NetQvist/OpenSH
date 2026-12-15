//! Memory accounting for reports and budgets (`documentation/architecture.md`, "Memory").
//!
//! Two measures:
//! - [`Tracking`], a counting global allocator that charges every live heap byte to the
//!   subsystem ([`Tag`]) that was current on the allocating thread ([`scope`]). An
//!   executable or test opts in with `#[global_allocator] static A: Tracking = Tracking;`
//!   (the game behind its `memtrack` feature); without it [`report`] reads zero and
//!   [`installed`] is false, and [`scope`] costs one thread-local write.
//! - [`private_bytes`]: the process's private (committed, unshared) memory from the
//!   operating system, which also holds what the graphics driver and system libraries
//!   allocate outside the Rust heap.
//!
//! This is the workspace's one crate with `unsafe` code (justified here): a global
//! allocator is an `unsafe` trait, and the process counters are an operating-system call.
//! Both are small and self-contained; every other crate keeps `unsafe_code = "forbid"`.

#![cfg_attr(test, allow(clippy::float_cmp))]
#![deny(unsafe_code)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::fmt;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicUsize, Ordering};

/// A subsystem that live heap bytes are charged to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Tag(u8);

impl Tag {
    /// Not in any tagged scope.
    pub const OTHER: Tag = Tag(0);
    /// Campaign data: layers, groups, roster, routes, the naval grid.
    pub const CAMPAIGN: Tag = Tag(1);
    /// The scenario and the simulation state: units, their parameters, sensors, weapons.
    pub const SIM: Tag = Tag(2);
    /// Unit and weapon models (meshes, the world's model table).
    pub const MODELS: Tag = Tag(3);
    /// Decoded textures (CPU copies).
    pub const TEXTURES: Tag = Tag(4);
    /// The world's terrain data: relief rasters, land mask, coastlines.
    pub const TERRAIN: Tag = Tag(5);
    /// Streamed terrain tiles (the workers and their cell cache).
    pub const LAND: Tag = Tag(6);
    /// Navigation and attack maps: chart rasters, tiles, map art.
    pub const MAP: Tag = Tag(7);
    /// Sound: banks, decoded sounds, voices, music.
    pub const SOUND: Tag = Tag(8);
    /// The original's HUD, menus and 2D pages.
    pub const HUD: Tag = Tag(9);
    /// The renderer's CPU side and frame work no other tag claims.
    pub const RENDER: Tag = Tag(10);
    /// Sea wave grids.
    pub const SEA: Tag = Tag(11);
    /// Effects: wakes, tracks, smoke, sinking ships.
    pub const EFFECTS: Tag = Tag(12);
    /// Harbours and settlements built from the library pieces.
    pub const HARBOURS: Tag = Tag(13);
    /// Parsed scene files held by the asset caches.
    pub const SCENES: Tag = Tag(14);
    /// The animation clip index over the `.anm` files.
    pub const ANIM: Tag = Tag(15);

    /// Every tag, in report order.
    pub const ALL: [Tag; 16] = [
        Tag::CAMPAIGN,
        Tag::SIM,
        Tag::MODELS,
        Tag::TEXTURES,
        Tag::TERRAIN,
        Tag::LAND,
        Tag::MAP,
        Tag::SOUND,
        Tag::HUD,
        Tag::RENDER,
        Tag::SEA,
        Tag::EFFECTS,
        Tag::HARBOURS,
        Tag::SCENES,
        Tag::ANIM,
        Tag::OTHER,
    ];

    /// The subsystem's name in reports.
    pub fn name(self) -> &'static str {
        match self.0 {
            1 => "campaign",
            2 => "sim",
            3 => "models",
            4 => "textures",
            5 => "terrain",
            6 => "land tiles",
            7 => "map",
            8 => "sound",
            9 => "hud",
            10 => "render",
            11 => "sea",
            12 => "effects",
            13 => "harbours",
            14 => "scenes",
            15 => "anim",
            _ => "other",
        }
    }
}

/// Number of counter slots (tags are below this).
const SLOTS: usize = 16;

#[allow(clippy::declare_interior_mutable_const)]
const ZERO: AtomicIsize = AtomicIsize::new(0);
static LIVE: [AtomicIsize; SLOTS] = [ZERO; SLOTS];
static TOTAL: AtomicIsize = AtomicIsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);
#[allow(clippy::declare_interior_mutable_const)]
const ZERO_PEAK: AtomicUsize = AtomicUsize::new(0);
/// Each tag's own highest live bytes (not at the same moment as [`PEAK`]).
static TAG_PEAK: [AtomicUsize; SLOTS] = [ZERO_PEAK; SLOTS];
static INSTALLED: AtomicBool = AtomicBool::new(false);

thread_local! {
    static CURRENT: Cell<u8> = const { Cell::new(0) };
    /// Allocations (and growing reallocations) made by this thread and their bytes.
    static MADE: Cell<(u64, u64)> = const { Cell::new((0, 0)) };
}

/// The allocations the calling thread has made so far and their bytes (reallocations
/// count as one, with the bytes they grew by); `(0, 0)` when [`Tracking`] is not
/// installed. Per frame: the difference of two readings (`opensh::perf`).
pub fn thread_allocations() -> (u64, u64) {
    MADE.try_with(Cell::get).unwrap_or((0, 0))
}

fn count_made(bytes: usize) {
    let _ = MADE.try_with(|m| {
        let (n, b) = m.get();
        m.set((n + 1, b + bytes as u64));
    });
}

/// The tag of the calling thread.
pub fn current() -> Tag {
    Tag(CURRENT.try_with(Cell::get).unwrap_or(0))
}

/// Charges the calling thread's allocations to `tag` until the guard drops (then the
/// previous tag is current again).
pub fn scope(tag: Tag) -> TagGuard {
    let previous = CURRENT.try_with(|c| c.replace(tag.0)).unwrap_or(0);
    TagGuard { previous }
}

/// Runs `f` with allocations charged to `tag`.
pub fn with_tag<R>(tag: Tag, f: impl FnOnce() -> R) -> R {
    let _guard = scope(tag);
    f()
}

/// Restores the previous tag when dropped ([`scope`]).
#[derive(Debug)]
#[must_use = "the tag holds only while the guard lives"]
pub struct TagGuard {
    previous: u8,
}

impl Drop for TagGuard {
    fn drop(&mut self) {
        let _ = CURRENT.try_with(|c| c.set(self.previous));
    }
}

/// True when [`Tracking`] is the global allocator (it has served an allocation).
pub fn installed() -> bool {
    INSTALLED.load(Ordering::Relaxed)
}

/// Live heap bytes per tag, their total and the total's peak, at one moment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    /// Live bytes per tag in [`Tag::ALL`] order.
    pub by_tag: Vec<(Tag, usize)>,
    /// All live heap bytes.
    pub total: usize,
    /// The highest total so far.
    pub peak: usize,
    /// Each tag's highest live bytes so far in [`Tag::ALL`] order (each its own moment).
    pub peak_by_tag: Vec<(Tag, usize)>,
}

impl Report {
    /// Live bytes charged to `tag`.
    pub fn bytes(&self, tag: Tag) -> usize {
        self.by_tag
            .iter()
            .find(|(t, _)| *t == tag)
            .map_or(0, |(_, b)| *b)
    }
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (tag, bytes) in &self.by_tag {
            writeln!(f, "  {:<12} {:>9.1} MB", tag.name(), mb(*bytes))?;
        }
        write!(
            f,
            "  {:<12} {:>9.1} MB (peak {:.1} MB)",
            "heap total",
            mb(self.total),
            mb(self.peak)
        )
    }
}

/// Bytes as megabytes (10⁶) for reports.
pub fn mb(bytes: usize) -> f64 {
    bytes as f64 / 1e6
}

/// The live heap now (all zero when [`Tracking`] is not installed).
pub fn report() -> Report {
    let read = |a: &AtomicIsize| a.load(Ordering::Relaxed).max(0) as usize;
    Report {
        by_tag: Tag::ALL
            .iter()
            .map(|t| (*t, read(&LIVE[t.0 as usize])))
            .collect(),
        total: read(&TOTAL),
        peak: PEAK.load(Ordering::Relaxed),
        peak_by_tag: Tag::ALL
            .iter()
            .map(|t| (*t, TAG_PEAK[t.0 as usize].load(Ordering::Relaxed)))
            .collect(),
    }
}

/// Starts the peaks (the total's and each tag's) again from the live heap now (peaks per
/// phase, `opensh::bench`).
pub fn reset_peak() {
    for (live, peak) in LIVE.iter().zip(&TAG_PEAK) {
        peak.store(
            live.load(Ordering::Relaxed).max(0) as usize,
            Ordering::Relaxed,
        );
    }
    PEAK.store(
        TOTAL.load(Ordering::Relaxed).max(0) as usize,
        Ordering::Relaxed,
    );
}

/// A counting allocator over the system's: every block carries its tag in a small header
/// so its bytes leave the same tag's counter when it is freed. Overhead: one header of at
/// least 8 bytes per block (the block's alignment when larger), not counted in reports.
#[derive(Debug, Clone, Copy, Default)]
pub struct Tracking;

/// Header in front of a block: at least 8 bytes, and a multiple of the alignment so the
/// block stays aligned. The tag is its last byte.
fn header(layout: Layout) -> usize {
    layout.align().max(8)
}

fn charge(tag: u8, delta: isize) {
    let slot = usize::from(tag) % SLOTS;
    let live = LIVE[slot].fetch_add(delta, Ordering::Relaxed) + delta;
    let total = TOTAL.fetch_add(delta, Ordering::Relaxed) + delta;
    if delta > 0 {
        PEAK.fetch_max(total.max(0) as usize, Ordering::Relaxed);
        TAG_PEAK[slot].fetch_max(live.max(0) as usize, Ordering::Relaxed);
    }
}

// SAFETY: every block handed out is the system allocator's block shifted by `header`
// bytes, allocated with the caller's alignment, so it is aligned and at least `size` bytes;
// `dealloc`/`realloc` undo the shift with the same layout-derived header before calling
// the system allocator with the matching enlarged layout.
#[allow(unsafe_code)]
unsafe impl GlobalAlloc for Tracking {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let head = header(layout);
        let Ok(full) = Layout::from_size_align(layout.size() + head, layout.align()) else {
            return std::ptr::null_mut();
        };
        // SAFETY: `full` has a non-zero size (head ≥ 8).
        let base = unsafe { System.alloc(full) };
        if base.is_null() {
            return base;
        }
        let tag = CURRENT.try_with(Cell::get).unwrap_or(0);
        // SAFETY: `base` is valid for `full.size()` bytes and head ≤ that size.
        let user = unsafe { base.add(head) };
        // SAFETY: the byte before `user` lies inside the header.
        unsafe { user.sub(1).write(tag) };
        INSTALLED.store(true, Ordering::Relaxed);
        charge(tag, layout.size() as isize);
        count_made(layout.size());
        user
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        let head = header(layout);
        // SAFETY: `ptr` came from `alloc`/`realloc` with this layout: the header precedes it.
        let tag = unsafe { ptr.sub(1).read() };
        charge(tag, -(layout.size() as isize));
        // SAFETY: undoes the shift; the full layout is the one allocated.
        unsafe {
            System.dealloc(
                ptr.sub(head),
                Layout::from_size_align_unchecked(layout.size() + head, layout.align()),
            )
        };
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let head = header(layout);
        // SAFETY: as in `dealloc`.
        let tag = unsafe { ptr.sub(1).read() };
        // SAFETY: the block and its full layout are the system allocator's; the header
        // keeps its size because the alignment does not change, and it moves with the data.
        let base = unsafe {
            System.realloc(
                ptr.sub(head),
                Layout::from_size_align_unchecked(layout.size() + head, layout.align()),
                new_size + head,
            )
        };
        if base.is_null() {
            return base;
        }
        charge(tag, new_size as isize - layout.size() as isize);
        count_made(new_size.saturating_sub(layout.size()));
        // SAFETY: `base` is valid for `new_size + head` bytes.
        unsafe { base.add(head) }
    }
}

/// The process's private bytes as the operating system counts them (Windows: the commit
/// charge; Linux: resident anonymous memory plus swap); `None` where unknown.
pub fn private_bytes() -> Option<usize> {
    os::private_bytes()
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod os {
    /// `PROCESS_MEMORY_COUNTERS_EX` (psapi).
    #[repr(C)]
    #[derive(Default)]
    struct Counters {
        cb: u32,
        page_fault_count: u32,
        peak_working_set_size: usize,
        working_set_size: usize,
        quota_peak_paged_pool_usage: usize,
        quota_paged_pool_usage: usize,
        quota_peak_non_paged_pool_usage: usize,
        quota_non_paged_pool_usage: usize,
        pagefile_usage: usize,
        peak_pagefile_usage: usize,
        private_usage: usize,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> isize;
        fn K32GetProcessMemoryInfo(process: isize, counters: *mut Counters, cb: u32) -> i32;
    }

    pub fn private_bytes() -> Option<usize> {
        let mut c = Counters {
            cb: size_of::<Counters>() as u32,
            ..Counters::default()
        };
        // SAFETY: the pseudo-handle of the own process; `c` is a writable struct of the
        // size passed, laid out as the API expects.
        let ok = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb) };
        (ok != 0).then_some(c.private_usage)
    }
}

#[cfg(target_os = "linux")]
mod os {
    pub fn private_bytes() -> Option<usize> {
        let status = std::fs::read_to_string("/proc/self/status").ok()?;
        let kb = |key: &str| {
            status
                .lines()
                .find_map(|l| l.strip_prefix(key))
                .and_then(|v| v.trim().trim_end_matches("kB").trim().parse::<usize>().ok())
        };
        Some((kb("RssAnon:")? + kb("VmSwap:").unwrap_or(0)) * 1024)
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod os {
    pub fn private_bytes() -> Option<usize> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[global_allocator]
    static ALLOC: Tracking = Tracking;

    #[test]
    fn charges_and_frees_by_tag() {
        assert!(installed());
        let before = report().bytes(Tag::SEA);
        let block = with_tag(Tag::SEA, || vec![0u8; 1 << 20]);
        assert!(report().bytes(Tag::SEA) >= before + (1 << 20));
        // Freed under another tag: still leaves the tag it was charged to.
        drop(block);
        assert!(report().bytes(Tag::SEA) < before + (1 << 20));
    }

    #[test]
    fn growth_stays_with_the_first_tag() {
        let mut v: Vec<u64> = with_tag(Tag::EFFECTS, || Vec::with_capacity(16));
        let base = report().bytes(Tag::EFFECTS);
        v.extend(0..100_000u64);
        assert!(report().bytes(Tag::EFFECTS) >= base + 700_000);
        drop(v);
    }

    #[test]
    fn over_aligned_blocks_stay_aligned() {
        #[repr(align(64))]
        struct Wide([u8; 64]);
        let b = Box::new(Wide([1; 64]));
        assert_eq!((&*b as *const Wide as usize) % 64, 0);
        assert_eq!(b.0[63], 1);
    }

    #[test]
    fn scopes_nest() {
        let _a = scope(Tag::MAP);
        {
            let _b = scope(Tag::HUD);
            assert_eq!(current(), Tag::HUD);
        }
        assert_eq!(current(), Tag::MAP);
    }

    #[test]
    fn private_bytes_are_known_here() {
        if cfg!(any(windows, target_os = "linux")) {
            assert!(private_bytes().unwrap_or(0) > 0);
        }
    }
}
