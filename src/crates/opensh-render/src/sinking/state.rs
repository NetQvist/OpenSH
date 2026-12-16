use super::*;

pub(super) fn hash_kind(seed: u32, i: u32) -> u32 {
    crate::effects::hash_triple(seed, i, 0x6b69_6e64)
}

/// An owned copy of a [`ShipsFrame`].
#[derive(Debug, Clone, Default)]
pub(crate) struct ShipsState {
    pub time: f64,
    pub wind: Vec3,
    pub ships: Vec<OwnedShip>,
}

/// A [`ShipVisual`] with its fires copied.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct OwnedShip {
    pub pose: Mat4,
    pub hull: HullBox,
    pub velocity: Vec3,
    pub loss: Option<ShipLoss>,
    pub since_loss: f32,
    pub damaged_for: f32,
    pub break_z: f32,
    pub fires: Vec<FireSpot>,
    pub oil: f32,
    pub seed: u32,
}

impl OwnedShip {
    pub(super) fn view(&self) -> ShipVisual<'_> {
        ShipVisual {
            pose: self.pose,
            hull: self.hull,
            velocity: self.velocity,
            loss: self.loss,
            since_loss: self.since_loss,
            damaged_for: self.damaged_for,
            break_z: self.break_z,
            fires: &self.fires,
            oil: self.oil,
            seed: self.seed,
        }
    }
}

impl ShipsState {
    /// Copies the frame, dropping ships with non-finite or meaningless values.
    #[cfg(test)]
    pub fn from_frame(frame: &ShipsFrame<'_>) -> Self {
        let mut s = Self::default();
        s.refill(Some(frame));
        s
    }

    /// Replaces this copy with `frame` (`None`: no ships), dropping ships with non-finite
    /// or meaningless values; the buffers are reused.
    pub fn refill(&mut self, frame: Option<&ShipsFrame<'_>>) {
        let frame = frame.copied().unwrap_or_default();
        let ok = |s: &&ShipVisual<'_>| {
            s.pose.is_finite()
                && s.hull.centre.is_finite()
                && [s.hull.length, s.hull.beam]
                    .iter()
                    .all(|v| v.is_finite() && *v > 0.0)
                && [s.hull.draught, s.hull.freeboard]
                    .iter()
                    .all(|v| v.is_finite() && *v >= 0.0)
                && s.velocity.is_finite()
                && s.since_loss.is_finite()
                && s.damaged_for.is_finite()
                && s.break_z.is_finite()
                && s.oil.is_finite()
        };
        self.time = if frame.time.is_finite() {
            frame.time
        } else {
            0.0
        };
        self.wind = if frame.wind.is_finite() {
            frame.wind
        } else {
            Vec3::ZERO
        };
        refill::rebuild(
            &mut self.ships,
            frame.ships.iter().filter(ok),
            |o| &mut o.fires,
            |s, fires| OwnedShip {
                pose: s.pose,
                hull: s.hull,
                velocity: s.velocity,
                loss: s.loss,
                since_loss: s.since_loss.max(0.0),
                damaged_for: s.damaged_for.max(0.0),
                break_z: s.break_z,
                fires: refill::refilled(
                    fires,
                    s.fires
                        .iter()
                        .filter(|f| {
                            f.position.is_finite()
                                && f.size.is_finite()
                                && f.size > 0.0
                                && f.intensity.is_finite()
                                && f.intensity > 0.0
                        })
                        .take(MAX_FIRES_PER_SHIP)
                        .copied(),
                ),
                oil: s.oil.clamp(0.0, 1.0),
                seed: s.seed,
            },
        );
    }

    pub fn is_empty(&self) -> bool {
        self.ships.is_empty()
    }
}

/// Kind of a sea-surface patch (`ocean.wgsl`, `sample_patches`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PatchKind {
    /// Foam and aerated water around a hull's waterline footprint.
    Waterline = 0,
    /// Boiling foam where a hull went under.
    Boil = 1,
    /// An oil slick.
    Oil = 2,
    /// The churned water right behind a working screw: narrow, stretched along the way the
    /// ship goes (`screws`).
    ScrewWash = 3,
}

/// A sea-surface patch (render frame, x and z).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Patch {
    pub kind: PatchKind,
    pub centre: Vec2,
    /// Unit axis of the half length.
    pub axis: Vec2,
    pub half_length: f32,
    pub half_width: f32,
    /// Foam strength (waterline, boil) or oil thickness (0 … 1).
    pub strength: f32,
    pub seed: u32,
}
