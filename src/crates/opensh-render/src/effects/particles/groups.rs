use super::*;

/// The puffs of a group that shade the others ([`group_light`]), one list per field.
#[derive(Debug, Default)]
pub(crate) struct Occluders {
    index: Vec<usize>,
    x: Vec<f32>,
    y: Vec<f32>,
    z: Vec<f32>,
    radius2: Vec<f32>,
    coverage: Vec<f32>,
}

/// Puffs lit together in [`group_light`] (independent sums side by side, which the
/// compiler turns into vector instructions; each sum adds its terms in the same order as
/// one puff at a time, so the result is the same to the bit).
const LANES: usize = 8;

/// Self-shadowing inside one group: summed coverage of the puffs between each puff and
/// the sun, and above it (sky), turned into transmittances, one `(sun, sky)` per puff
/// passed to `out` in order.
pub(super) fn group_light(
    group: &[Particle],
    sun: Vec3,
    occ: &mut Occluders,
    mut out: impl FnMut(f32, f32),
) {
    // Occluders: large groups use every k-th puff with k times the weight (fixed order,
    // deterministic), so the cost stays O(n · 64).
    let stride = group.len().div_ceil(MAX_OCCLUDERS).max(1);
    let Occluders {
        index,
        x,
        y,
        z,
        radius2,
        coverage,
    } = occ;
    for v in [&mut *x, &mut *y, &mut *z, &mut *radius2, &mut *coverage] {
        v.clear();
    }
    index.clear();
    for (j, q) in group.iter().enumerate().step_by(stride) {
        let c = q.opacity * q.occlusion * q.extinction * stride as f32;
        if c > 0.0 {
            index.push(j);
            x.push(q.pos.x);
            y.push(q.pos.y);
            z.push(q.pos.z);
            radius2.push((0.5 * q.size).powi(2));
            coverage.push(c);
        }
    }
    for (first, chunk) in group.chunks(LANES).enumerate() {
        let first = first * LANES;
        let lane = |f: fn(&Particle) -> f32| {
            std::array::from_fn::<f32, LANES, _>(|l| chunk.get(l).map_or(0.0, f))
        };
        let (px, py, pz) = (lane(|p| p.pos.x), lane(|p| p.pos.y), lane(|p| p.pos.z));
        let (mut od_sun, mut od_up) = ([0.0f32; LANES], [0.0f32; LANES]);
        for o in 0..index.len() {
            let (ox, oy, oz, r2, c) = (x[o], y[o], z[o], radius2[o], coverage[o]);
            // (The puff itself is no occluder of its own: its radius² zero there.)
            let mut r2s = [r2; LANES];
            if let Some(own) = r2s.get_mut(index[o].wrapping_sub(first)) {
                *own = 0.0;
            }
            for l in 0..LANES {
                let (vx, vy, vz) = (ox - px[l], oy - py[l], oz - pz[l]);
                let len2 = vx * vx + vy * vy + vz * vz;
                // Towards the sun.
                let along = vx * sun.x + vy * sun.y + vz * sun.z;
                let perp2 = len2 - along * along;
                let perp2 = if perp2 > 0.0 { perp2 } else { 0.0 };
                let term = c * (1.0 - perp2 / r2);
                od_sun[l] += if along > 0.0 && perp2 < r2s[l] {
                    term
                } else {
                    0.0
                };
                // Straight up.
                let perp2 = len2 - vy * vy;
                let perp2 = if perp2 > 0.0 { perp2 } else { 0.0 };
                let term = c * (1.0 - perp2 / r2);
                od_up[l] += if vy > 0.0 && perp2 < r2s[l] {
                    term
                } else {
                    0.0
                };
            }
        }
        for l in 0..chunk.len() {
            out((-od_sun[l]).exp(), (-0.4 * od_up[l]).exp().max(0.3));
        }
    }
}

/// Particle groups kept between frames: started and filled each frame, cleared, not freed.
#[derive(Debug, Default)]
pub(crate) struct ParticleGroups {
    groups: Vec<Vec<Particle>>,
    len: usize,
}

impl ParticleGroups {
    /// Forgets the groups (keeping their lists).
    pub fn clear(&mut self) {
        self.len = 0;
    }

    /// Starts a group: an empty list to fill (end it with [`Self::finish`]).
    pub fn start(&mut self) -> &mut Vec<Particle> {
        if self.len == self.groups.len() {
            self.groups.push(Vec::new());
        }
        self.len += 1;
        let group = &mut self.groups[self.len - 1];
        group.clear();
        group
    }

    /// Ends the group last started, dropping it if it stayed empty.
    pub fn finish(&mut self) {
        if self.len > 0 && self.groups[self.len - 1].is_empty() {
            self.len -= 1;
        }
    }

    /// Adds copies of `groups` (the empty ones left out).
    pub fn extend_from(&mut self, groups: &[Vec<Particle>]) {
        for g in groups {
            self.start().extend_from_slice(g);
            self.finish();
        }
    }

    /// The groups of this frame.
    pub fn as_slice(&self) -> &[Vec<Particle>] {
        &self.groups[..self.len]
    }
}

/// All particles of the frame, lit, with aerial perspective, sorted back to front and
/// packed for the GPU (at most [`MAX_PARTICLES`], the nearest kept).
#[cfg(test)]
pub(crate) fn build(
    state: &EffectsState,
    time: f64,
    ship_smoke: &[SmokeEmitter],
    ships: &[ShipParticles],
    density: f32,
    camera: Vec3,
    lighting: &Lighting,
) -> Vec<ParticleRaw> {
    build_with(
        state,
        time,
        ship_smoke,
        ships,
        &[],
        density,
        camera,
        lighting,
        None,
    )
}

/// [`build`] with extra groups of ready-made particles and the sea level
/// ([`ParticleSources`]).
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn build_with(
    state: &EffectsState,
    time: f64,
    ship_smoke: &[SmokeEmitter],
    ships: &[ShipParticles],
    extra: &[Vec<Particle>],
    density: f32,
    camera: Vec3,
    lighting: &Lighting,
    sea_level: Option<f32>,
) -> Vec<ParticleRaw> {
    let mut buffers = ParticleBuffers::default();
    build_into(
        &mut buffers,
        &ParticleSources {
            state,
            time,
            ship_smoke,
            ships,
            extra,
            density,
            camera,
            lighting,
            sea_level,
            view: None,
            lens_reach: LensSprayReach::DEFAULT,
        },
    );
    buffers.out
}

/// What a frame's particles are made from ([`build_into`]).
#[derive(Debug, Clone, Copy)]
pub(crate) struct ParticleSources<'a> {
    /// The effects of the frame.
    pub state: &'a EffectsState,
    /// The effects clock.
    pub time: f64,
    /// Smoke of damaged ships.
    pub ship_smoke: &'a [SmokeEmitter],
    /// Bubbles and spray of damaged ships.
    pub ships: &'a [ShipParticles],
    /// Ready-made groups (gunfire and air combat, `crate::combat`; screws, launches,
    /// draining decks, bow wash), each shaded as one group.
    pub extra: &'a [Vec<Particle>],
    /// Particle density setting.
    pub density: f32,
    /// Eye position.
    pub camera: Vec3,
    /// The frame's light.
    pub lighting: &'a Lighting,
    /// Sea level (render frame; blasts under water light the sea above them and their
    /// bubbles burst there).
    pub sea_level: Option<f32>,
    /// The view's clip volume: groups wholly outside it are not lit, sorted or drawn
    /// (`None`: every group). Presentation only: what the effects are does not depend on
    /// it.
    pub view: Option<&'a crate::cull::Frustum>,
    /// How near spray must come to the eye to wet the lens ([`lens_spray`]).
    pub lens_reach: LensSprayReach,
}

/// How near water particles must come to the eye to splash the lens (m), by source
/// (`documentation/rendering/storm.md`, "Lens droplets"): the packs'
/// `EffectsProximityCtrl` distances where they have them, else [`LensSprayReach::DEFAULT`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LensSprayReach {
    /// Thrown droplets ([`SpriteLayer::Droplets`]: the bow's spray), any source.
    pub droplets: f32,
    /// The spray of a water column ([`PointEffectKind::WaterColumn`]).
    pub column: f32,
    /// The spray of a dome over a blast under water ([`PointEffectKind::Dome`]).
    pub dome: f32,
    /// The spray of a shell's splash ([`PointEffectKind::ShellSplash`]).
    pub splash: f32,
    /// Other spray: the crests' in a storm, the hulls' and the damaged ships'.
    pub spray: f32,
    /// How fast each source wets the lens relative to ordinary spray, in the order of the
    /// reaches above (thrown droplets, column, dome, splash, other spray): the packs'
    /// `DropletsPerSec` over [`LENS_DROPS_PER_S`]; 1 without data.
    pub rate: [f32; 5],
    /// How long (s, the lens clock) the spray's water takes to run off: the packs'
    /// `DropletsMaxDuration`, else [`crate::storm::LENS_SPRAY_DRY_S`].
    pub dry_s: f32,
    /// The drops' size factor on the lens (the packs' `DropletsSizeScale`; 1 without data).
    pub drop_scale: f32,
}

/// The drops a second of ordinary spray on the lens, the reference of
/// [`LensSprayReach::rate`]: the packs' `DropletsPerSec` of the bow's thrown droplets and
/// the hulls' water (3), the sources that kept [`LENS_SPRAY_FULL`](crate::storm::LENS_SPRAY_FULL)'s
/// tuning. *Our choice* of reference.
pub const LENS_DROPS_PER_S: f32 = 3.0;

impl LensSprayReach {
    /// *Our choice*: a thrown drop lands on the lens when it passes within a metre and a
    /// half; spray hangs wider, the more the bigger the burst.
    pub const DEFAULT: Self = Self {
        droplets: 1.5,
        column: 15.0,
        dome: 10.0,
        splash: 6.0,
        spray: 4.0,
        rate: [1.0; 5],
        dry_s: crate::storm::LENS_SPRAY_DRY_S,
        drop_scale: 1.0,
    };
}

impl Default for LensSprayReach {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// The water of a group of `particles` reaching the eye at `camera`: per water particle
/// (spray and thrown droplets, not the sheets lying on the sea) its opacity × how far
/// inside its reach its nearest edge comes (1 at the eye, 0 at the reach; `droplets` for
/// thrown droplets, `spray` for spray); summed, per unit of the particle density
/// (`density`), so the setting does not change how wet the lens gets.
pub(crate) fn lens_spray(
    particles: &[Particle],
    camera: Vec3,
    (droplets, spray): (f32, f32),
    density: f32,
) -> f32 {
    let sum: f32 = particles
        .iter()
        .filter(|p| p.sheet == Vec3::ZERO)
        .filter_map(|p| {
            let r = match p.layer {
                SpriteLayer::Droplets => droplets,
                SpriteLayer::Spray => spray,
                _ => return None,
            };
            let d = (p.pos.distance(camera) - 0.5 * p.size).max(0.0);
            (r > 0.0 && d < r && p.opacity.is_finite())
                .then(|| p.opacity.clamp(0.0, 1.0) * (1.0 - d / r))
        })
        .sum();
    sum / density.max(0.05)
}

/// Whether any of `group`'s sprites can reach into `view`: the box round their centres
/// grown by the farthest a sprite's corner lies from its centre (a rotated square, a
/// streak or a sheet), and by a hundredth of its distance (the temporal jitter moves the
/// image by under a pixel). Particles not drawn anyway (not finite) are left out.
pub(super) fn group_in_view(group: &[Particle], camera: Vec3, view: &crate::cull::Frustum) -> bool {
    let (mut min, mut max) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
    for p in group {
        let reach = p.size.abs() + p.streak.length() + p.sheet.length();
        if p.pos.is_finite() && reach.is_finite() {
            min = min.min(p.pos - reach);
            max = max.max(p.pos + reach);
        }
    }
    if min.cmpgt(max).any() {
        return false;
    }
    let margin = 0.01 * (0.5 * (min + max)).distance(camera);
    view.intersects(&crate::bounds::Aabb::new(min - margin, max + margin))
}
