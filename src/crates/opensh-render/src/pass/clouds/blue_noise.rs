//! Spatiotemporal blue noise for the cloud march's jitter (`documentation/rendering/clouds.md`,
//! "Jitter"): a tiling volume of [`SIZE`]² × [`SLICES`] values, each slice blue in space
//! (its error has little low-frequency energy, so the temporal resolve and the eye average it
//! away) and each texel's run over the slices blue in time (consecutive frames differ as much
//! as they can, so the history converges faster than with white noise).
//!
//! Made by our own code when the first march needs it, once per process: void-and-cluster
//! ranking (Ulichney 1993) with the separable energy of spatiotemporal blue noise masks
//! (Wolfe, Morrical, Akenine-Möller and Ramamoorthi 2022): a texel repels the others of its
//! slice by a Gaussian of their distance and the same texel of the other slices by a
//! Gaussian of their distance in time, both wrapping. The ranks are filled from empty into
//! the largest void each time (the least energy), which is void-and-cluster's second and
//! third phase: the tightest cluster of the unset texels is the largest void of the set ones.

use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::sync::{Arc, OnceLock};

/// Edge of a slice (texels; a power of two: the shader wraps by masking).
pub(super) const SIZE: usize = 64;
/// Slices (frames before the sequence repeats; the pass shifts the tile each cycle).
pub(super) const SLICES: usize = 16;
/// Width of the repelling Gaussians in space (texels) and in time (slices): the usual
/// choice for void-and-cluster.
const SIGMA_SPACE: f32 = 1.9;
const SIGMA_TIME: f32 = 1.9;
/// Reach of the spatial Gaussian (texels each way; beyond it is under 10⁻⁴).
const REACH: i32 = 8;

/// The volume's values (0 … 255), slice by slice, row by row; made on first use.
pub(super) fn volume() -> Arc<Vec<u8>> {
    static VOLUME: OnceLock<Arc<Vec<u8>>> = OnceLock::new();
    VOLUME.get_or_init(|| Arc::new(generate(0x5eed))).clone()
}

/// A total order on the energies for the heap.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Energy(f32);

impl Eq for Energy {}

impl PartialOrd for Energy {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Energy {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.0.total_cmp(&other.0)
    }
}

/// The ranks of all texels as values 0 … 255 (each value equally often).
pub(super) fn generate(seed: u32) -> Vec<u8> {
    let n = SIZE * SIZE * SLICES;
    let space: Vec<f32> = (-REACH..=REACH)
        .flat_map(|dy| {
            (-REACH..=REACH).map(move |dx| {
                (-((dx * dx + dy * dy) as f32) / (2.0 * SIGMA_SPACE * SIGMA_SPACE)).exp()
            })
        })
        .collect();
    let time: Vec<f32> = (0..SLICES)
        .map(|dt| {
            let d = dt.min(SLICES - dt) as f32;
            (-d * d / (2.0 * SIGMA_TIME * SIGMA_TIME)).exp()
        })
        .collect();
    let mut energy = vec![0.0f32; n];
    let mut set = vec![false; n];
    // Least energy first; equal energies in a hashed order (the first picks of an empty
    // volume). An entry whose energy has grown since it was pushed is pushed again with its
    // energy of now: energies only grow, so a popped entry that is current is the least.
    let mut heap: BinaryHeap<Reverse<(Energy, u32, u32)>> = (0..n as u32)
        .map(|i| Reverse((Energy(0.0), hash(i ^ seed), i)))
        .collect();
    let mut out = vec![0u8; n];
    let mut rank = 0usize;
    while let Some(Reverse((e, tie, i))) = heap.pop() {
        let at = i as usize;
        if set[at] {
            continue;
        }
        if e.0 < energy[at] {
            heap.push(Reverse((Energy(energy[at]), tie, i)));
            continue;
        }
        set[at] = true;
        out[at] = (rank * 256 / n) as u8;
        rank += 1;
        let (x, y, t) = (at % SIZE, at / SIZE % SIZE, at / (SIZE * SIZE));
        let mask = SIZE as i32 - 1;
        for dy in -REACH..=REACH {
            let row = t * SIZE * SIZE + ((y as i32 + dy) & mask) as usize * SIZE;
            for dx in -REACH..=REACH {
                let k = ((dy + REACH) * (2 * REACH + 1) + dx + REACH) as usize;
                energy[row + ((x as i32 + dx) & mask) as usize] += space[k];
            }
        }
        for (dt, g) in time.iter().enumerate().skip(1) {
            energy[(t + dt) % SLICES * SIZE * SIZE + y * SIZE + x] += g;
        }
    }
    out
}

/// A small integer hash (the order of equal energies).
fn hash(mut v: u32) -> u32 {
    v ^= v >> 16;
    v = v.wrapping_mul(0x7feb_352d);
    v ^= v >> 15;
    v = v.wrapping_mul(0x846c_a68b);
    v ^ (v >> 16)
}

/// The volume's 3D texture (`R8Unorm`, read texel by texel), empty until [`fill`].
pub(super) fn texture(device: &wgpu::Device) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("cloud blue noise"),
        size: extent(),
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D3,
        format: wgpu::TextureFormat::R8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

fn extent() -> wgpu::Extent3d {
    wgpu::Extent3d {
        width: SIZE as u32,
        height: SIZE as u32,
        depth_or_array_layers: SLICES as u32,
    }
}

/// Writes the volume's values into its texture.
pub(super) fn fill(queue: &wgpu::Queue, texture: &wgpu::Texture) {
    queue.write_texture(
        texture.as_image_copy(),
        &volume(),
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(SIZE as u32),
            rows_per_image: Some(SIZE as u32),
        },
        extent(),
    );
}

/// The tile's shift (texels) in cycle `cycle` of the slices, so the sequence does not
/// repeat every [`SLICES`] frames.
pub(super) fn cycle_shift(cycle: u32) -> (u32, u32) {
    let h = hash(cycle.wrapping_mul(0x9e37_79b9) ^ 0x2545_f491);
    (h % SIZE as u32, (h >> 8) % SIZE as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Mean power of slice `t`'s spectrum in the rings of `lo..hi` cycles per tile.
    fn band_power(v: &[u8], t: usize, lo: f32, hi: f32) -> f32 {
        let s = &v[t * SIZE * SIZE..(t + 1) * SIZE * SIZE];
        let mean = s.iter().map(|&b| f32::from(b)).sum::<f32>() / s.len() as f32;
        let tau = std::f32::consts::TAU / SIZE as f32;
        let (mut sum, mut count) = (0.0f32, 0u32);
        let half = (SIZE / 2) as i32;
        for ky in -half..half {
            for kx in 0..half {
                let r = ((kx * kx + ky * ky) as f32).sqrt();
                if r < lo || r >= hi {
                    continue;
                }
                let (mut re, mut im) = (0.0f32, 0.0f32);
                for y in 0..SIZE {
                    for x in 0..SIZE {
                        let a = tau * (kx as f32 * x as f32 + ky as f32 * y as f32);
                        let d = f32::from(s[y * SIZE + x]) - mean;
                        re += d * a.cos();
                        im -= d * a.sin();
                    }
                }
                sum += re * re + im * im;
                count += 1;
            }
        }
        sum / count.max(1) as f32
    }

    #[test]
    fn slices_are_blue_in_space() {
        // Little energy at low frequencies against the high ones (white noise: about equal).
        let v = volume();
        for t in [0, SLICES / 2, SLICES - 1] {
            let low = band_power(&v, t, 1.0, 6.0);
            let high = band_power(&v, t, 20.0, 32.0);
            assert!(low < 0.1 * high, "slice {t}: low {low} high {high}");
        }
    }

    #[test]
    fn texels_are_blue_in_time_and_values_even() {
        let v = volume();
        // Every value equally often.
        let mut count = [0u32; 256];
        for &b in v.iter() {
            count[usize::from(b)] += 1;
        }
        let each = (v.len() / 256) as u32;
        assert!(count.iter().all(|&c| c == each), "{count:?}");
        // A texel's value changes more from slice to slice than white noise's would (mean
        // absolute difference 1/3), and a texel's run covers the range evenly: the mean of
        // SLICES values lies nearer 0.5 than white noise's (deviation 0.29 / √SLICES).
        let plane = SIZE * SIZE;
        let (mut step, mut dev) = (0.0f64, 0.0f64);
        for p in 0..plane {
            let mut sum = 0.0f64;
            for t in 0..SLICES {
                let a = f64::from(v[t * plane + p]) / 255.0;
                let b = f64::from(v[(t + 1) % SLICES * plane + p]) / 255.0;
                step += (a - b).abs();
                sum += a;
            }
            dev += (sum / SLICES as f64 - 0.5).powi(2);
        }
        let step = step / (plane * SLICES) as f64;
        let dev = (dev / plane as f64).sqrt();
        assert!(step > 0.40, "mean step {step}");
        assert!(dev < 0.6 * 0.29 / (SLICES as f64).sqrt(), "deviation {dev}");
    }

    #[test]
    fn cycles_shift_the_tile() {
        assert_ne!(cycle_shift(0), cycle_shift(1));
        let (x, y) = cycle_shift(7);
        assert!(x < SIZE as u32 && y < SIZE as u32);
    }
}
