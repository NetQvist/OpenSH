//! A hull's shape along its length, taken once per class from its model
//! (`documentation/rendering/hulls-in-water.md`, "The cut"): where its keel and deck are and
//! how broad it is at each height, slice by slice from the stem to the stern, and its tower.
//! Built by `opensh_fxdata::hull::hull_profile`; posed and cut against the sea every frame
//! ([`super::cut_hull`]).

/// Slices of a profile, evenly spaced from the stem (0) to the stern (last).
pub const PROFILE_SLICES: usize = 125;
/// Heights at which a slice keeps its half breadth, evenly between its keel and its deck.
pub const PROFILE_LEVELS: usize = 8;
/// Stations along a hull that carry its cut to the map ([`super::HullCutStations`]): every
/// [`SLICES_PER_STATION`]-th slice of its profile, the stem and the stern included.
pub const STATIONS: usize = 32;
/// Profile slices from one station to the next.
pub const SLICES_PER_STATION: usize = (PROFILE_SLICES - 1) / (STATIONS - 1);
const _: () = assert!(SLICES_PER_STATION * (STATIONS - 1) == PROFILE_SLICES - 1);

/// One slice across a hull (model frame, metres; `documentation/simulation/depth/datum-and-buoyancy.md`: the
/// origin on the surfaced waterline, the bow towards −z).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HullSlice {
    /// The hull's lowest point here (model y).
    pub keel: f32,
    /// The top of the hull and casing here (model y): the deck, the tower left out.
    pub deck: f32,
    /// Half breadth at [`PROFILE_LEVELS`] heights from the keel to the deck, level `j` at
    /// `keel + (j + ½) / PROFILE_LEVELS · (deck − keel)`.
    pub widths: [f32; PROFILE_LEVELS],
}

impl HullSlice {
    /// Height (model y) of level `j`.
    pub fn level(&self, j: usize) -> f32 {
        self.keel + (j as f32 + 0.5) / PROFILE_LEVELS as f32 * (self.deck - self.keel)
    }

    /// Half breadth (m) at model height `y`, between the levels (the lowest and highest
    /// held beyond them).
    pub fn half_breadth(&self, y: f32) -> f32 {
        let span = self.deck - self.keel;
        if span <= 0.0 {
            return self.widths[0];
        }
        let s = ((y - self.keel) / span * PROFILE_LEVELS as f32 - 0.5)
            .clamp(0.0, (PROFILE_LEVELS - 1) as f32);
        let j = (s.floor() as usize).min(PROFILE_LEVELS - 2);
        let f = s - j as f32;
        self.widths[j] + (self.widths[j + 1] - self.widths[j]) * f
    }

    /// The widest half breadth (m).
    pub fn widest(&self) -> f32 {
        self.widths.iter().copied().fold(0.0, f32::max)
    }
}

/// The tower (superstructure) standing above the deck (model frame).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HullTower {
    /// Model z of its front and back.
    pub front: f32,
    pub back: f32,
    /// Model y of its top (the bridge's rim; masts, periscopes and guns left out).
    pub top: f32,
    /// Its half breadth halfway up (m).
    pub half_beam: f32,
}

/// A hull's profile ([`PROFILE_SLICES`] slices from `stem` to `stern`).
#[derive(Debug, Clone, PartialEq)]
pub struct HullProfile {
    /// Model x of the centre line.
    pub centre_x: f32,
    /// Model z of the stem (the first slice) and of the stern (the last).
    pub stem: f32,
    pub stern: f32,
    pub slices: Vec<HullSlice>,
    pub tower: Option<HullTower>,
}

impl HullProfile {
    /// Length (m).
    pub fn length(&self) -> f32 {
        self.stern - self.stem
    }

    /// Model z of slice `k`.
    pub fn slice_z(&self, k: usize) -> f32 {
        self.stem + self.length() * k as f32 / (self.slices.len().max(2) - 1) as f32
    }

    /// Model z of the middle between stem and stern.
    pub fn middle(&self) -> f32 {
        0.5 * (self.stem + self.stern)
    }

    /// The deck's height (model y) at model `z`, between the slices.
    pub fn deck_at(&self, z: f32) -> f32 {
        let n = self.slices.len();
        if n == 0 {
            return 0.0;
        }
        let s =
            ((z - self.stem) / self.length().max(1e-3) * (n - 1) as f32).clamp(0.0, (n - 1) as f32);
        let k = (s.floor() as usize).min(n.saturating_sub(2));
        let f = s - k as f32;
        let a = self.slices[k].deck;
        let b = self.slices[(k + 1).min(n - 1)].deck;
        a + (b - a) * f
    }

    /// Whether the profile has the slices the cut expects.
    pub fn is_complete(&self) -> bool {
        self.slices.len() == PROFILE_SLICES && self.length() > 0.5
    }
}
