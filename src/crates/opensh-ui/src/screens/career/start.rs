use super::*;

/// Menu strings of the career pages.
pub mod strings {
    /// "Reach grid %s" (a patrol's first objective).
    pub const REACH_GRID: u32 = 4212;
    /// CONTINUE CAREER.
    pub const CONTINUE: u32 = 899;
    /// NEW CAREER.
    pub const NEW: u32 = 900;
    /// SAVED CAREER.
    pub const SAVED: u32 = 901;
    /// Captain (label of the name box).
    pub const CAPTAIN: u32 = 200;
    /// Difficulty (label of the unused selector).
    pub const DIFFICULTY: u32 = 203;
    /// First year text (1939; the next years follow).
    pub const YEAR_TEXT: u32 = 260;
    /// First flotilla history (flotilla 0; the others follow).
    pub const FLOTILLA_TEXT: u32 = 270;
    /// The patrol orders template (type, departure, heading, grid, base, return base).
    pub const ORDERS: u32 = 46;
    /// Start.
    pub const START: u32 = 4010;
    /// Change Realism.
    pub const CHANGE_REALISM: u32 = 1968;
    /// Realism %d%%.
    pub const REALISM_FMT: u32 = 1969;
    /// The short name of flotilla 0 on the new-career chart (`1st`; the others follow,
    /// OAE and GWX `7th/13th` and the like).
    pub const FLOTILLA_SHORT: u32 = 1100;
}

/// The new-career chart's projection (`Page career main`'s chart picture): a base at
/// `lon`, `lat` degrees lies at canvas `x = lon.0 + lon.1 * lon`, `y = lat.0 + lat.1 *
/// lat` of the page (the profile's `[CAREER CHART]`, fitted per set: stock to the observed
/// markers, the packs to their charts' grid or coasts; `documentation/ui/screens/career.md`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChartProjection {
    /// Canvas x at longitude 0 and per degree east.
    pub lon: (f32, f32),
    /// Canvas y at latitude 0 and per degree north (negative: north is up).
    pub lat: (f32, f32),
}

impl ChartProjection {
    /// Canvas position of `lon`, `lat` (degrees).
    pub fn place(&self, lon: f64, lat: f64) -> (f32, f32) {
        (
            self.lon.0 + self.lon.1 * lon as f32,
            self.lat.0 + self.lat.1 * lat as f32,
        )
    }
}

/// The chart's marker items (`Page career main`): the base circles (bitmaps named `Fl1`),
/// the base labels `Base1..8`, the flotilla labels `Fl1..8` (buttons) and the boat
/// silhouettes `Sub1..8`.
#[derive(Debug, Default, Clone)]
pub(super) struct ChartMarkers {
    pub(super) circles: Vec<ItemId>,
    pub(super) bases: Vec<ItemId>,
    pub(super) flotillas: Vec<ItemId>,
    pub(super) subs: Vec<ItemId>,
}

impl ChartMarkers {
    pub(super) fn bind(cx: &ScreenCtx<'_>) -> ChartMarkers {
        let kind = |id: ItemId| cx.ui.tree.node(id).map(|n| cx.ui.tree.layout.items[n].kind);
        let named = |prefix: &str, want: ItemKind| -> Vec<ItemId> {
            (1..=8)
                .filter_map(|k| {
                    cx.items_named(&format!("{prefix}{k}"))
                        .find(|&id| kind(id) == Some(want))
                })
                .collect()
        };
        ChartMarkers {
            circles: cx
                .items_named("Fl1")
                .filter(|&id| kind(id) == Some(ItemKind::BitmapArray))
                .collect(),
            bases: named("Base", ItemKind::Button),
            flotillas: named("Fl", ItemKind::Button),
            subs: named("Sub", ItemKind::BitmapArray),
        }
    }

    pub(super) fn all(&self) -> impl Iterator<Item = ItemId> + '_ {
        self.circles
            .iter()
            .chain(&self.bases)
            .chain(&self.flotillas)
            .chain(&self.subs)
            .copied()
    }
}

/// A flotilla's row beside its base on the chart: the boat silhouette, then the short
/// name, ending left of the base circle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChartRow {
    /// The base's circle centre (canvas).
    pub at: (f32, f32),
    /// The row's vertical centre (canvas), moved off other rows.
    pub y: f32,
    /// The row's left and right edges (canvas).
    pub x: (f32, f32),
}

/// Spreads the flotilla rows vertically so that none overlaps another (rows of `height`
/// canvas units, sharing some of their width): from the lowest row up, each row above is
/// moved up until it clears the one below (*ours*, fitted to the observed 1939 and 1940
/// charts: Kiel's 7th above Wilhelmshaven's 1st, Brest's and Lorient's rows above St.
/// Nazaire's).
pub fn spread_rows(rows: &mut [ChartRow], height: f32) {
    let mut order: Vec<usize> = (0..rows.len()).collect();
    order.sort_by(|&a, &b| rows[b].y.total_cmp(&rows[a].y));
    for (k, &i) in order.iter().enumerate() {
        for &j in &order[..k] {
            let (a, b) = (rows[i], rows[j]);
            let shared = a.x.0 < b.x.1 && b.x.0 < a.x.1;
            if shared && b.y - a.y < height {
                rows[i].y = b.y - height;
            }
        }
    }
}

/// Stock ids of the new-career page.
pub(super) mod ids {
    pub const YEAR: u32 = 0x6400_0009;
    pub const FLOTILLA: u32 = 0x6400_0012;
    pub const DIFFICULTY: u32 = 0x6400_0013;
    pub const NAME_BOX: u32 = 0x6400_0006;
    pub const PROFILE: u32 = 0x6400_0010;
    /// The patrol page's orders sheet.
    pub const ORDERS: u32 = 0x1800_0003;
    /// The patrol page's "Mission completed" button.
    pub const DONE: u32 = 0x1800_0007;
}

/// A selectable career start: a flotilla's dated entry with its boat and base.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CareerStart {
    /// Flotilla index in `Flotilla.cfg`.
    pub flotilla: usize,
    /// Menu string of the flotilla name (`Flotilla<F>`).
    pub flotilla_string: u32,
    /// Start entry index of the flotilla.
    pub entry: usize,
    /// Start year and month.
    pub year: i32,
    /// 1..12.
    pub month: u32,
    /// The boat's version name (`IIA`, `VIIC/41`).
    pub boat: String,
    /// The boat's unit class (`SSTypeIIA`; versions share their type's class).
    pub class: String,
    /// Menu string of the base (`Base<F>_<B>`), and its name in the file.
    pub base_string: u32,
    /// The base name of the file (fallback).
    pub base_name: String,
    /// Departure point in mission metres (longitude, latitude axes).
    pub departure: (f64, f64),
    /// Departure heading (degrees).
    pub heading: f64,
    /// The first patrol's grid (drawn from [`CareerStart::pool`] for a new career).
    pub grid: Option<String>,
    /// The first row of the start month's patrol pool (the first patrol's choices).
    pub pool: Vec<String>,
    /// Starting renown.
    pub renown: f64,
    /// An ironman career (chosen on the new-career page, never switched off later): it
    /// keeps one patrol save (`documentation/game/saving.md`, "Ironman careers").
    pub ironman: bool,
}

impl CareerStart {
    /// Draws the first patrol's grid from the pool's first row (observed: two new careers
    /// with the same start got the row's first and last grid).
    pub fn draw_grid(&mut self, seed: u64) {
        if !self.pool.is_empty() {
            // SplitMix64 step: an even pick from any seed.
            let z = opensh_core::rng::splitmix64(seed);
            self.grid = Some(self.pool[(z % self.pool.len() as u64) as usize].clone());
        }
    }

    /// Departure longitude and latitude in degrees (the mission grid has 120 km per
    /// degree on both axes, `notes/content/rules/flotillas.md`).
    pub fn departure_degrees(&self) -> (f64, f64) {
        (self.departure.0 / 120_000.0, self.departure.1 / 120_000.0)
    }
}

/// A career launch: the start and the realism switches.
#[derive(Debug, Clone, PartialEq)]
pub struct CareerLaunch {
    /// The chosen start (a new career), or the next orders of a saved one.
    pub start: CareerStart,
    /// Realism switches in effect.
    pub realism: [bool; crate::settings::REALISM_OPTIONS],
    /// The save file of the career the patrol belongs to (`None`: a new career).
    pub career: Option<PathBuf>,
    /// The captain's name (the profile's) for a new career.
    pub captain: String,
    /// Text language (for the headquarters radio messages).
    pub language: String,
}

/// A seed for a new career's draws (the clock and a counter: two careers made in the same
/// run differ).
pub(super) fn fresh_seed() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as u64);
    t ^ COUNT
        .fetch_add(1, Ordering::Relaxed)
        .wrapping_mul(opensh_core::rng::GOLDEN)
}

/// A position in degrees and minutes: `8° 09' E`.
pub(super) fn dm(v: f64, pos: char, neg: char) -> String {
    let a = v.abs();
    let d = a.trunc();
    // Minutes cut, not rounded: 8.164° shows as 8° 09' (observed departure point).
    let m = ((a - d) * 60.0).floor().min(59.0);
    format!("{d:.0}\u{b0} {m:02.0}' {}", if v < 0.0 { neg } else { pos })
}
