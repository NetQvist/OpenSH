//! A set of wave grids prepared for the GPU off the render thread ([`OceanSet`]), and the
//! blend of two sets a frame shows ([`OceanBlend`]; `documentation/rendering/ocean/grids.md`,
//! "Upload").
//!
//! The caller's sea worker builds an [`OceanSet`] once per evaluated grid set with an
//! [`OceanUploader`]: the mip chains (2×2 box), the texels in the GPU's format (`f32` or
//! packed `f16`) written into a mapped upload buffer of the renderer's ring ([`Staging`],
//! from the worker thread: the render thread copies no bytes), the variance tables and
//! foam samples, a CPU copy of the heights and the slopes' second moments. The first
//! frame that blends a set copies its upload buffer into the set's own GPU buffer on the
//! GPU; then, each frame that draws the sea, a compute pass blends the two sets around the
//! shown time into the textures the ocean samples (the box filter is linear, so the blend
//! of the mips is the mip of the blend, up to rounding).

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use glam::DVec2;

use super::{
    FoamRamp, HeightProbe, MAX_OCEAN_CASCADES, OceanFrame, OceanInputError, PreparedCascade,
    VARIANCE_LEVELS, foam_ramp_of, foam_samples, mip_levels, whitecap_coverage,
};

/// Texel format of the ocean's wave grids on the GPU ([`crate::Renderer::ocean_texels`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OceanTexels {
    /// `Rgba32Float` (the adapter filters 32-bit floats).
    #[default]
    F32,
    /// `Rgba16Float`, packed on the CPU.
    F16,
}

impl OceanTexels {
    /// Bytes per texel.
    pub fn size(self) -> usize {
        match self {
            Self::F32 => 16,
            Self::F16 => 8,
        }
    }

    pub(crate) fn format(self) -> wgpu::TextureFormat {
        match self {
            Self::F32 => wgpu::TextureFormat::Rgba32Float,
            Self::F16 => wgpu::TextureFormat::Rgba16Float,
        }
    }
}

/// What builds [`OceanSet`]s for a renderer on another thread
/// ([`crate::Renderer::ocean_uploader`]): its device, the ocean's texel format, the
/// renderer's pool of set buffers (`SetPool`) and its ring of upload buffers
/// (`Staging`).
#[derive(Debug, Clone)]
pub struct OceanUploader {
    device: wgpu::Device,
    texels: OceanTexels,
    pool: SetPool,
    staging: StagingRing,
}

/// The GPU buffers of dropped [`OceanSet`]s, kept for the next sets (shared by a
/// renderer's uploaders). The sea worker makes a set every frame or two; a buffer
/// created and freed for each (8.4 MB at 4 × 256² `f32`) cost the render thread about
/// 1 ms a frame in the device's maintenance (`documentation/rendering/frame-cost.md`).
pub(crate) type SetPool = Arc<Mutex<Vec<wgpu::Buffer>>>;

/// Most buffers [`SetPool`] keeps: a set is dropped about as often as one is made, so a
/// few spare buffers cover the sea worker's pace.
const POOL_MAX: usize = 4;

/// The upload buffers of the sets' texels (`MAP_WRITE | COPY_SRC`), kept mapped between
/// uses. The sets' bytes went through `queue.write_buffer` before (8.4 MB a set, about 45
/// sets a second): the device's handling of those writes (a staging allocation per write,
/// freed after the submission) cost the render thread's `queue.submit` about 1 ms a frame
/// (`documentation/rendering/frame-cost.md`). Now the worker writes into a mapped buffer
/// of this ring; the frame that first blends the set copies it on the GPU
/// ([`OceanSet::record_upload`]); after that frame's submission the buffer is mapped again
/// ([`Staging::remap`]) and comes back here when the GPU is done with it.
#[derive(Debug, Default)]
pub(crate) struct Staging {
    /// Mapped and free.
    ready: Vec<wgpu::Buffer>,
    /// Unmapped: copied from in a submitted frame, or never copied (their set dropped
    /// first); mapped again by [`Staging::remap`].
    used: Vec<wgpu::Buffer>,
}

/// The renderer's [`Staging`] ring, shared by its uploaders and its sets.
pub(crate) type StagingRing = Arc<Mutex<Staging>>;

/// Most mapped buffers [`Staging`] keeps free: a set is made every frame or two and its
/// buffer comes back a frame or two after it was copied, so a few cover the worker's pace
/// (more are made when they run short, and the extra ones freed as they come back).
const STAGING_MAX: usize = 6;

impl Staging {
    /// An upload buffer holding `bytes`, unmapped: a free one of that size, else a new one.
    fn take(ring: &StagingRing, device: &wgpu::Device, size: u64, bytes: &[u8]) -> wgpu::Buffer {
        let free = {
            let mut s = ring.lock().unwrap_or_else(|e| e.into_inner());
            let at = s.ready.iter().position(|b| b.size() == size);
            at.map(|i| s.ready.swap_remove(i))
        };
        let write = |b: &wgpu::Buffer| {
            let written = b
                .slice(..)
                .get_mapped_range_mut()
                .map(|mut view| view.copy_from_slice(bytes))
                .is_ok();
            b.unmap();
            written
        };
        if let Some(b) = free.filter(|b| write(b)) {
            return b;
        }
        let b = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ocean grid set upload"),
            size,
            usage: wgpu::BufferUsages::MAP_WRITE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: true,
        });
        write(&b);
        b
    }

    /// Maps the used buffers again (call after a submission: a buffer copied from in a
    /// frame not yet submitted must not be mapped). Each comes back to the free list when
    /// its mapping completes (after the GPU's copy), during a later poll or submission.
    pub(crate) fn remap(ring: &StagingRing) {
        let used = std::mem::take(&mut ring.lock().unwrap_or_else(|e| e.into_inner()).used);
        for buffer in used {
            let (back, home) = (buffer.clone(), Arc::downgrade(ring));
            buffer.map_async(wgpu::MapMode::Write, .., move |r| {
                if let (Ok(()), Some(ring)) = (r, home.upgrade()) {
                    let mut s = ring.lock().unwrap_or_else(|e| e.into_inner());
                    if s.ready.len() < STAGING_MAX {
                        s.ready.push(back);
                    }
                }
            });
        }
    }
}

/// A set's texels waiting in an upload buffer for the GPU copy into the set's buffer.
#[derive(Debug)]
struct Upload {
    staging: wgpu::Buffer,
    ring: StagingRing,
}

impl OceanUploader {
    pub(crate) fn new(
        device: wgpu::Device,
        texels: OceanTexels,
        pool: SetPool,
        staging: StagingRing,
    ) -> Self {
        Self {
            device,
            texels,
            pool,
            staging,
        }
    }

    /// The set's buffer of `bytes.len()` bytes (one from the pool when it has one of that
    /// size, else a new one) and the mapped upload buffer `bytes` are written into, ready
    /// for the GPU copy. A pooled buffer an earlier frame read is safe to fill again: the
    /// copy runs in a later submission.
    fn buffers(&self, bytes: &[u8]) -> (wgpu::Buffer, Upload) {
        let size = bytes.len() as u64;
        let pooled = {
            let mut pool = self.pool.lock().unwrap_or_else(|e| e.into_inner());
            let at = pool.iter().position(|b| b.size() == size);
            at.map(|i| pool.swap_remove(i))
        };
        let buffer = pooled.unwrap_or_else(|| {
            self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("ocean grid set"),
                size,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        });
        let staging = Staging::take(&self.staging, &self.device, size, bytes);
        let upload = Upload {
            staging,
            ring: Arc::clone(&self.staging),
        };
        (buffer, upload)
    }

    /// The texel format the sets are packed in.
    pub fn texels(&self) -> OceanTexels {
        self.texels
    }
}

/// Per-set statistics the ocean's uniforms are made from.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SetStats {
    pub patches: [f64; MAX_OCEAN_CASCADES],
    pub unresolved: [[f32; VARIANCE_LEVELS]; MAX_OCEAN_CASCADES],
    /// Mean `h²` summed over the cascades.
    pub height_variance: f32,
    /// Slope variance the grids hold (summed over the cascades).
    pub grid_slope_variance: f32,
    pub foam: FoamRamp,
    pub coverage: f32,
    pub wind_speed: f32,
}

/// One evaluated grid set on the GPU (built on the caller's worker thread).
#[derive(Debug)]
pub struct OceanSet {
    id: u64,
    pub(crate) texels: OceanTexels,
    pub(crate) resolution: u32,
    pub(crate) count: usize,
    /// Texels of every `(cascade, grid, level)` in that order ([`texel_offset`]); `None`
    /// only while the set is prepared.
    pub(crate) buffer: Option<wgpu::Buffer>,
    /// The texels in an upload buffer until the first frame that blends the set copies
    /// them into [`Self::buffer`] ([`Self::record_upload`]).
    upload: Mutex<Option<Upload>>,
    /// Where the buffer goes when the set is dropped.
    pool: Option<SetPool>,
    pub(crate) stats: SetStats,
    pub(crate) probe: HeightProbe,
    /// The foam ramp's samples ([`foam_samples`]), for the ramp of a blend.
    foam_samples: Vec<[f32; 3]>,
    /// `(∂h/∂x, ∂h/∂z)` of every cascade and mip level (in [`texel_offset`]'s order of one
    /// grid per cascade), for the moments against the next set.
    slopes: Vec<[f32; 2]>,
    /// The grids' second moments, and those against the set built before it (its id),
    /// for the exact variances of a blend of the two.
    moments: Moments,
    cross: Option<(u64, Moments)>,
}

/// Second moments of one grid set, or mixed ones of two (`E[a·b]`), per cascade: the mean
/// square slope `(∂h/∂x)² + (∂h/∂z)²` per mip level and the mean square height.
#[derive(Debug, Clone, Copy)]
struct Moments {
    slope: [[f64; VARIANCE_LEVELS]; MAX_OCEAN_CASCADES],
    height: [f64; MAX_OCEAN_CASCADES],
}

impl Moments {
    /// `E[x·y]` of two sets' grids (the same set: its own moments).
    fn of(x: &OceanSet, y: &OceanSet) -> Self {
        let mut m = Moments {
            slope: [[0.0; VARIANCE_LEVELS]; MAX_OCEAN_CASCADES],
            height: [0.0; MAX_OCEAN_CASCADES],
        };
        let n = x.resolution as usize;
        let per = texels_per_grid(x.resolution);
        let mut start = 0;
        for c in 0..x.count {
            for level in 0..mip_levels(x.resolution) as usize {
                let len = (n >> level).pow(2);
                let range = start..start + len;
                let sum: f64 = x.slopes[range.clone()]
                    .iter()
                    .zip(&y.slopes[range])
                    .map(|(a, b)| {
                        f64::from(a[0]) * f64::from(b[0]) + f64::from(a[1]) * f64::from(b[1])
                    })
                    .sum();
                m.slope[c][level] = sum / len as f64;
                start += len;
            }
            let (p, q) = (&x.probe.cascades[c].2, &y.probe.cascades[c].2);
            let sum: f64 = p
                .iter()
                .zip(q)
                .map(|(a, b)| f64::from(a[1]) * f64::from(b[1]))
                .sum();
            m.height[c] = sum / (n * n) as f64;
        }
        debug_assert_eq!(start, x.count * per);
        m
    }
}

/// Texels of one grid with all its mip levels.
fn texels_per_grid(resolution: u32) -> usize {
    (0..mip_levels(resolution))
        .map(|l| ((resolution as usize) >> l).pow(2))
        .sum()
}

/// Index of the first texel of `(cascade, grid, level)` in a set's buffer (grid 0
/// displacement, 1 derivatives; levels from full resolution down to 1×1, tightly packed).
pub(crate) fn texel_offset(resolution: u32, cascade: usize, grid: usize, level: u32) -> usize {
    let n = resolution as usize;
    (cascade * 2 + grid) * texels_per_grid(resolution)
        + (0..level).map(|l| (n >> l).pow(2)).sum::<usize>()
}

/// Source of [`OceanSet`] ids.
static NEXT_SET: AtomicU64 = AtomicU64::new(1);

impl Drop for OceanSet {
    /// Gives the buffer back to the renderer's pool (`SetPool`, up to `POOL_MAX`) and
    /// an upload buffer never copied back to its ring.
    fn drop(&mut self) {
        let upload = self
            .upload
            .get_mut()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        if let Some(Upload { staging, ring }) = upload {
            let mut s = ring.lock().unwrap_or_else(|e| e.into_inner());
            s.used.push(staging);
        }
        if let (Some(buffer), Some(pool)) = (self.buffer.take(), self.pool.take()) {
            let mut pool = pool.lock().unwrap_or_else(|e| e.into_inner());
            if pool.len() < POOL_MAX {
                pool.push(buffer);
            }
        }
    }
}

impl OceanSet {
    /// Prepares `frame`'s grids (its origin and sea level are not used) and copies them
    /// to the GPU, with the mixed moments against `prev` (the set built before, which a
    /// frame will blend this one with) for exact blended variances.
    pub fn build(
        frame: &OceanFrame<'_>,
        uploader: &OceanUploader,
        prev: Option<&OceanSet>,
    ) -> Result<Self, OceanInputError> {
        let (bytes, mut set) = Self::prepare(frame, uploader.texels)?;
        let (buffer, upload) = uploader.buffers(&bytes);
        set.buffer = Some(buffer);
        *set.upload.get_mut().unwrap_or_else(|e| e.into_inner()) = Some(upload);
        set.pool = Some(Arc::clone(&uploader.pool));
        if let Some(p) = prev.filter(|p| {
            (p.resolution, p.count, p.texels) == (set.resolution, set.count, set.texels)
        }) {
            set.cross = Some((p.id, Moments::of(p, &set)));
        }
        Ok(set)
    }

    /// The packed texels and the set (without its buffer).
    fn prepare(
        frame: &OceanFrame<'_>,
        texels: OceanTexels,
    ) -> Result<(Vec<u8>, Self), OceanInputError> {
        frame.validate()?;
        let count = frame.cascades.len();
        let n = frame.cascades[0].resolution;
        let per_grid = texels_per_grid(n);
        let mut bytes = Vec::with_capacity(count * 2 * per_grid * texels.size());
        let mut slopes = Vec::with_capacity(count * per_grid);
        let coverage = whitecap_coverage(frame.wind_speed);
        let samples = foam_samples(frame);
        let mut stats = SetStats {
            patches: [0.0; MAX_OCEAN_CASCADES],
            unresolved: [[0.0; VARIANCE_LEVELS]; MAX_OCEAN_CASCADES],
            height_variance: 0.0,
            grid_slope_variance: 0.0,
            foam: foam_ramp_of(&samples, None, coverage, &mut Vec::new()),
            coverage,
            wind_speed: frame.wind_speed,
        };
        let mut prepared = PreparedCascade::default();
        for (i, c) in frame.cascades.iter().enumerate() {
            prepared.prepare(c);
            stats.patches[i] = c.patch_size;
            stats.unresolved[i] = prepared.unresolved;
            stats.height_variance += prepared.height_variance;
            stats.grid_slope_variance += prepared.total_slope_variance();
            for (grid, (level0, mips)) in [
                (c.displacement, &prepared.displacement_mips),
                (c.derivatives, &prepared.derivative_mips),
            ]
            .into_iter()
            .enumerate()
            {
                for data in std::iter::once(level0).chain(mips.iter().map(Vec::as_slice)) {
                    push_texels(&mut bytes, data, texels);
                    if grid == 1 {
                        slopes.extend(data.iter().map(|t| [t[0], t[1]]));
                    }
                }
            }
        }
        let mut probe = HeightProbe::default();
        probe.update(frame);
        let zero = Moments {
            slope: [[0.0; VARIANCE_LEVELS]; MAX_OCEAN_CASCADES],
            height: [0.0; MAX_OCEAN_CASCADES],
        };
        let mut set = Self {
            id: NEXT_SET.fetch_add(1, Ordering::Relaxed),
            texels,
            resolution: n,
            count,
            buffer: None,
            upload: Mutex::new(None),
            pool: None,
            stats,
            probe,
            foam_samples: samples,
            slopes,
            moments: zero,
            cross: None,
        };
        set.moments = Moments::of(&set, &set);
        Ok((bytes, set))
    }

    /// Records the copy of the set's texels from its upload buffer into its own buffer
    /// (before the first blend that reads it); nothing once done. The upload buffer goes
    /// to its ring's used list, mapped again after the submission ([`Staging::remap`]).
    pub(crate) fn record_upload(&self, encoder: &mut wgpu::CommandEncoder) {
        let upload = self.upload.lock().unwrap_or_else(|e| e.into_inner()).take();
        let (Some(Upload { staging, ring }), Some(buffer)) = (upload, &self.buffer) else {
            return;
        };
        encoder.copy_buffer_to_buffer(&staging, 0, buffer, 0, buffer.size());
        ring.lock()
            .unwrap_or_else(|e| e.into_inner())
            .used
            .push(staging);
    }

    /// Unique id of this set (for the GPU's cache of blends).
    pub fn id(&self) -> u64 {
        self.id
    }

    /// Texel format the set was packed in.
    pub fn texels(&self) -> OceanTexels {
        self.texels
    }
}

fn push_texels(out: &mut Vec<u8>, data: &[[f32; 4]], texels: OceanTexels) {
    match texels {
        OceanTexels::F32 => out.extend_from_slice(bytemuck::cast_slice(data)),
        OceanTexels::F16 => {
            for v in data.iter().flatten() {
                out.extend_from_slice(&crate::sky::f32_to_f16(*v).to_le_bytes());
            }
        }
    }
}

/// The sea a frame shows: set `a` blended towards set `b` by `w` (`a` alone when they are
/// the same set or `w` is 0), placed like [`OceanFrame`].
#[derive(Debug, Clone)]
pub struct OceanBlend {
    pub a: Arc<OceanSet>,
    pub b: Arc<OceanSet>,
    /// Weight of `b`, 0 … 1.
    pub w: f32,
    /// World `(x, z)` of the render frame's local origin ([`OceanFrame::origin`]).
    pub origin: DVec2,
    /// Local `y` of the mean sea surface.
    pub sea_level: f32,
}

impl OceanBlend {
    /// The one set `set`, unblended.
    pub fn single(set: Arc<OceanSet>, origin: DVec2, sea_level: f32) -> Self {
        Self {
            a: Arc::clone(&set),
            b: set,
            w: 0.0,
            origin,
            sea_level,
        }
    }

    /// Checks that the sets fit together and the values are finite.
    pub fn validate(&self) -> Result<(), OceanInputError> {
        if (self.a.resolution, self.a.count) != (self.b.resolution, self.b.count) {
            return Err(OceanInputError::Resolution {
                cascade: 0,
                resolution: self.b.resolution,
            });
        }
        if !(self.w.is_finite() && (0.0..=1.0).contains(&self.w)) {
            return Err(OceanInputError::BadValue("w"));
        }
        if !self.origin.is_finite() {
            return Err(OceanInputError::BadValue("origin"));
        }
        if !self.sea_level.is_finite() {
            return Err(OceanInputError::BadValue("sea_level"));
        }
        Ok(())
    }

    /// Whether only `a` is shown.
    pub(crate) fn is_single(&self) -> bool {
        self.a.id == self.b.id || self.w == 0.0
    }

    /// The statistics of the blend, as of the blended grids: the foam ramp from the blended
    /// samples, the variances from the sets' own and mixed second moments (sets not built
    /// one after the other: blended linearly). `scratch` holds the foam's Jacobians.
    pub(crate) fn stats(&self, scratch: &mut Vec<f32>) -> SetStats {
        let (a, b) = (&self.a.stats, &self.b.stats);
        if self.is_single() {
            return *a;
        }
        let w = self.w;
        let mut s = *b;
        let cross = [(&self.a, &self.b), (&self.b, &self.a)]
            .into_iter()
            .find_map(|(x, y)| y.cross.filter(|(id, _)| *id == x.id).map(|(_, m)| m));
        if let Some(ab) = cross {
            // E[(a + w(b − a))²] = (1 − w)² E[a²] + 2w(1 − w) E[ab] + w² E[b²].
            let (ma, mb) = (&self.a.moments, &self.b.moments);
            let w = f64::from(w);
            let mix = |a2: f64, ab: f64, b2: f64| {
                (1.0 - w).powi(2) * a2 + 2.0 * w * (1.0 - w) * ab + w * w * b2
            };
            let levels = mip_levels(self.b.resolution) as usize;
            s.height_variance = 0.0;
            s.grid_slope_variance = 0.0;
            for c in 0..self.b.count {
                let msq = |l: usize| mix(ma.slope[c][l], ab.slope[c][l], mb.slope[c][l]);
                let total = msq(0);
                let mut last = 0.0;
                for (l, v) in s.unresolved[c].iter_mut().enumerate() {
                    if l >= 1 && l < levels {
                        last = (total - msq(l)).max(0.0) as f32;
                    }
                    *v = last;
                }
                s.height_variance += mix(ma.height[c], ab.height[c], mb.height[c]) as f32;
                s.grid_slope_variance += s.unresolved[c][VARIANCE_LEVELS - 1];
            }
        } else {
            // Not built one after the other: the values blended linearly (those of the
            // blended grids are lower by a term in w(1 − w) times the squared change).
            let mix = |x: f32, y: f32| x + (y - x) * w;
            for i in 0..MAX_OCEAN_CASCADES {
                for l in 0..VARIANCE_LEVELS {
                    s.unresolved[i][l] = mix(a.unresolved[i][l], b.unresolved[i][l]);
                }
            }
            s.height_variance = mix(a.height_variance, b.height_variance);
            s.grid_slope_variance = mix(a.grid_slope_variance, b.grid_slope_variance);
        }
        s.foam = foam_ramp_of(
            &self.a.foam_samples,
            Some((&self.b.foam_samples, w)),
            b.coverage,
            scratch,
        );
        s
    }

    /// The whitecaps' foam ramp of the blended surface for another `coverage` than its
    /// sets' own (a set's onset, `ocean::whitecap_coverage_above`).
    pub(crate) fn foam_ramp(&self, coverage: f32, scratch: &mut Vec<f32>) -> FoamRamp {
        let other = (!self.is_single()).then_some((self.b.foam_samples.as_slice(), self.w));
        foam_ramp_of(&self.a.foam_samples, other, coverage, scratch)
    }

    /// Displacement `(Dx, h, Dz)` of the blended surface's point whose undisplaced
    /// reference point is world `(x, z)` (one read of the grids, no search).
    pub(crate) fn displacement_at(&self, world: DVec2) -> [f32; 3] {
        let a = self.a.probe.displacement(world);
        if self.is_single() {
            return a;
        }
        let b = self.b.probe.displacement(world);
        std::array::from_fn(|i| a[i] + (b[i] - a[i]) * self.w)
    }

    /// Height of the blended surface above the mean sea level at world `(x, z)`.
    pub(crate) fn height_at(&self, world: DVec2) -> f32 {
        if self.is_single() {
            return self.a.probe.height_at(world);
        }
        HeightProbe::height_at_mix(&self.a.probe, &self.b.probe, self.w, world)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ocean::OceanCascade;

    fn frame<'a>(d: &'a [[f32; 4]], g: &'a [[f32; 4]], n: u32) -> OceanFrame<'a> {
        OceanFrame {
            cascades: vec![
                OceanCascade {
                    patch_size: 100.0,
                    resolution: n,
                    displacement: d,
                    derivatives: g,
                },
                OceanCascade {
                    patch_size: 30.0,
                    resolution: n,
                    displacement: d,
                    derivatives: g,
                },
            ],
            origin: DVec2::ZERO,
            sea_level: 0.0,
            wind_speed: 9.0,
        }
    }

    #[test]
    fn sets_pack_every_level_and_blend_their_stats() {
        let n = 16u32;
        let len = (n * n) as usize;
        let d: Vec<[f32; 4]> = (0..len)
            .map(|i| [0.1, (i % 7) as f32 * 0.2, 0.0, 0.01])
            .collect();
        let g: Vec<[f32; 4]> = (0..len)
            .map(|i| [(i % 5) as f32 * 0.05, 0.02, -0.01 * (i % 3) as f32, 0.0])
            .collect();
        let (bytes, a) = OceanSet::prepare(&frame(&d, &g, n), OceanTexels::F32).unwrap();
        let (half, h) = OceanSet::prepare(&frame(&d, &g, n), OceanTexels::F16).unwrap();
        // 2 cascades × 2 grids × (256 + 64 + 16 + 4 + 1) texels.
        assert_eq!(bytes.len(), 4 * 341 * 16);
        assert_eq!(half.len(), 4 * 341 * 8);
        assert_eq!(texel_offset(n, 1, 1, 4), 4 * 341 - 1);
        assert_eq!(texel_offset(n, 0, 1, 0), 341);
        assert_eq!(a.slopes.len(), 2 * 341);
        assert_ne!(a.id(), h.id());
        // Level 0 is the grid itself.
        let first: &[[f32; 4]] = bytemuck::cast_slice(&bytes[..256 * 16]);
        assert_eq!(first, &d[..]);
        // The own moments give the variance tables.
        let total = a.moments.slope[0][0];
        let kept = a.moments.slope[0][2];
        assert!(((total - kept) as f32 - a.stats.unresolved[0][2]).abs() < 1e-6);
        // Blending a set with itself changes nothing; halfway the height variance is that
        // of the blended grids (heights scaled by 1.5: 2.25 times the first set's).
        let a = Arc::new(a);
        let d2: Vec<[f32; 4]> = d.iter().map(|t| [t[0], t[1] * 2.0, t[2], t[3]]).collect();
        let (_, mut b) = OceanSet::prepare(&frame(&d2, &g, n), OceanTexels::F32).unwrap();
        b.cross = Some((a.id, Moments::of(&a, &b)));
        let b = Arc::new(b);
        let one = OceanBlend::single(Arc::clone(&a), DVec2::ZERO, 0.0);
        assert!(one.validate().is_ok());
        let mut scratch = Vec::new();
        assert_eq!(
            one.stats(&mut scratch).height_variance,
            a.stats.height_variance
        );
        let mid = OceanBlend {
            w: 0.5,
            b: Arc::clone(&b),
            ..one
        };
        let want = 2.25 * a.stats.height_variance;
        let got = mid.stats(&mut scratch).height_variance;
        assert!((got - want).abs() < 1e-4 * want, "{got} vs {want}");
        let p = DVec2::new(13.0, 7.0);
        let hm = mid.height_at(p);
        let (ha, hb) = (a.probe.height_at(p), b.probe.height_at(p));
        assert!(
            hm > ha.min(hb) - 1e-4 && hm < ha.max(hb) + 1e-4,
            "{ha} {hm} {hb}"
        );
    }
}
