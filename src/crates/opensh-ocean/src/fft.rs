//! Radix-2 complex FFT in `f32` with a fixed operation order (ADR 0013, ADR 0015).
//!
//! Iterative decimation in time (Cooley–Tukey 1965, as in any signal-processing textbook):
//! bit-reversal permutation, then `log2 N` butterfly stages. Twiddles are computed once per
//! plan in `f64` and rounded to `f32`. The 2D transform runs rows, transposes, runs rows
//! again and transposes back; rows are independent, so splitting them over threads gives
//! bit-identical results for any thread count.

use std::ops::{Add, Mul, Sub};

/// A complex number in `f32` (plain data; `[re, im]` layout).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
#[repr(C)]
pub struct Complex {
    /// Real part.
    pub re: f32,
    /// Imaginary part.
    pub im: f32,
}

impl Complex {
    /// Zero.
    pub const ZERO: Self = Self { re: 0.0, im: 0.0 };

    /// From real and imaginary parts.
    pub const fn new(re: f32, im: f32) -> Self {
        Self { re, im }
    }

    /// Complex conjugate.
    pub fn conj(self) -> Self {
        Self::new(self.re, -self.im)
    }

    /// Multiplication by the imaginary unit.
    pub fn mul_i(self) -> Self {
        Self::new(-self.im, self.re)
    }

    /// Multiplication by a real number.
    pub fn scale(self, s: f32) -> Self {
        Self::new(self.re * s, self.im * s)
    }

    /// Squared magnitude.
    pub fn norm_sqr(self) -> f32 {
        self.re * self.re + self.im * self.im
    }
}

impl Add for Complex {
    type Output = Self;
    fn add(self, o: Self) -> Self {
        Self::new(self.re + o.re, self.im + o.im)
    }
}

impl Sub for Complex {
    type Output = Self;
    fn sub(self, o: Self) -> Self {
        Self::new(self.re - o.re, self.im - o.im)
    }
}

impl Mul for Complex {
    type Output = Self;
    fn mul(self, o: Self) -> Self {
        Self::new(
            self.re * o.re - self.im * o.im,
            self.re * o.im + self.im * o.re,
        )
    }
}

/// A precomputed plan for inverse transforms of one power-of-two length.
#[derive(Debug, Clone)]
pub struct FftPlan {
    n: usize,
    bits: u32,
    /// `e^{+2πi j / n}` for `j < n/2`.
    twiddles: Vec<Complex>,
}

impl FftPlan {
    /// Plan for length `n`; `None` unless `n` is a power of two ≥ 2.
    pub fn new(n: usize) -> Option<Self> {
        if n < 2 || !n.is_power_of_two() {
            return None;
        }
        let twiddles = (0..n / 2)
            .map(|j| {
                let a = std::f64::consts::TAU * j as f64 / n as f64;
                Complex::new(a.cos() as f32, a.sin() as f32)
            })
            .collect();
        Some(Self {
            n,
            bits: n.trailing_zeros(),
            twiddles,
        })
    }

    /// Transform length.
    pub fn len(&self) -> usize {
        self.n
    }

    /// Always false (a plan has length ≥ 2); present for API symmetry with `len`.
    pub fn is_empty(&self) -> bool {
        false
    }

    /// Unnormalised inverse DFT in place: `x[j] = Σ_k X[k] e^{+2πi jk/n}`.
    ///
    /// # Panics
    /// If `data.len() != self.len()` (a programming error, not a data error).
    pub fn inverse(&self, data: &mut [Complex]) {
        assert_eq!(data.len(), self.n, "FFT length mismatch");
        let shift = usize::BITS - self.bits;
        for i in 0..self.n {
            let j = i.reverse_bits() >> shift;
            if j > i {
                data.swap(i, j);
            }
        }
        let mut half = 1;
        while half < self.n {
            let step = self.n / (2 * half);
            for block in data.chunks_exact_mut(2 * half) {
                let (lo, hi) = block.split_at_mut(half);
                let twiddles = self.twiddles.iter().step_by(step);
                for ((a, b), &w) in lo.iter_mut().zip(hi.iter_mut()).zip(twiddles) {
                    let t = *b * w;
                    *b = *a - t;
                    *a = *a + t;
                }
            }
            half *= 2;
        }
    }

    /// Unnormalised 2D inverse DFT of a row-major `n × n` grid, rows split over `threads`
    /// (results are identical for every thread count; the operations per row never change).
    pub fn inverse_2d(&self, data: &mut [Complex], threads: usize) {
        assert_eq!(data.len(), self.n * self.n, "2D FFT size mismatch");
        self.rows(data, threads);
        transpose(data, self.n);
        self.rows(data, threads);
        transpose(data, self.n);
    }

    fn rows(&self, data: &mut [Complex], threads: usize) {
        let threads = threads.clamp(1, self.n);
        if threads == 1 {
            data.chunks_mut(self.n).for_each(|row| self.inverse(row));
            return;
        }
        let rows_per = self.n.div_ceil(threads);
        std::thread::scope(|s| {
            for block in data.chunks_mut(rows_per * self.n) {
                s.spawn(move || block.chunks_mut(self.n).for_each(|row| self.inverse(row)));
            }
        });
    }
}

/// In-place square transpose in 32 × 32 blocks (cache friendly; pure data movement).
fn transpose(data: &mut [Complex], n: usize) {
    const B: usize = 32;
    for bi in (0..n).step_by(B) {
        for bj in (bi..n).step_by(B) {
            for i in bi..(bi + B).min(n) {
                let start = if bi == bj { i + 1 } else { bj };
                for j in start..(bj + B).min(n) {
                    data.swap(i * n + j, j * n + i);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::gaussian_pair;

    fn random(n: usize, seed: u64) -> Vec<Complex> {
        (0..n)
            .map(|i| {
                let (a, b) = gaussian_pair(seed, i as u64, 0);
                Complex::new(a as f32, b as f32)
            })
            .collect()
    }

    fn naive(x: &[Complex]) -> Vec<(f64, f64)> {
        let n = x.len();
        (0..n)
            .map(|j| {
                x.iter().enumerate().fold((0.0, 0.0), |(re, im), (k, v)| {
                    let a = std::f64::consts::TAU * ((j * k) % n) as f64 / n as f64;
                    let (s, c) = a.sin_cos();
                    let (vr, vi) = (f64::from(v.re), f64::from(v.im));
                    (re + vr * c - vi * s, im + vr * s + vi * c)
                })
            })
            .collect()
    }

    #[test]
    fn matches_naive_dft() {
        for n in [2, 4, 8, 64, 256] {
            let x = random(n, n as u64);
            let mut y = x.clone();
            FftPlan::new(n).unwrap().inverse(&mut y);
            let tol = 2e-6 * n as f64;
            for (a, b) in y.iter().zip(naive(&x)) {
                assert!((f64::from(a.re) - b.0).abs() < tol, "n {n}");
                assert!((f64::from(a.im) - b.1).abs() < tol, "n {n}");
            }
        }
    }

    #[test]
    fn two_d_matches_naive_and_threads_agree() {
        let n = 16;
        let x = random(n * n, 5);
        let plan = FftPlan::new(n).unwrap();
        let mut one = x.clone();
        plan.inverse_2d(&mut one, 1);
        for threads in [2, 3, 7, 16, 64] {
            let mut many = x.clone();
            plan.inverse_2d(&mut many, threads);
            assert_eq!(one, many, "threads {threads}");
        }
        // Naive 2D: rows then columns.
        let mut rows: Vec<(f64, f64)> = Vec::new();
        for r in 0..n {
            rows.extend(naive(&x[r * n..(r + 1) * n]));
        }
        for c in 0..n {
            let col: Vec<Complex> = (0..n)
                .map(|r| Complex::new(rows[r * n + c].0 as f32, rows[r * n + c].1 as f32))
                .collect();
            for (r, v) in naive(&col).into_iter().enumerate() {
                let got = one[r * n + c];
                assert!((f64::from(got.re) - v.0).abs() < 1e-3);
                assert!((f64::from(got.im) - v.1).abs() < 1e-3);
            }
        }
    }

    #[test]
    fn rejects_bad_lengths() {
        assert!(FftPlan::new(0).is_none());
        assert!(FftPlan::new(1).is_none());
        assert!(FftPlan::new(12).is_none());
    }
}
