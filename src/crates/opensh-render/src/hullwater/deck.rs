//! Retained crest water on the two halves of each casing station.
//! A local free-surface reservoir per rail, separate from the calm
//! surfacing film. Only the presentation's game clock advances it.

use super::*;

/// Our fits: largest retained depth (m), fill response (s), longest
/// continuous sample interval and largest integration step (s).
pub const RETAINED_MAX: f32 = 0.18;
const FILL_TIME: f32 = 0.18;
const MAX_GAP: f64 = 1.0;
const STEP_SECONDS: f32 = 0.05;
/// Shallow water under this depth drains completely (m).
const DRY: f32 = 0.001;

#[derive(Debug, Default, Clone)]
pub struct DeckWater {
    time: Option<f64>,
    depth: [[f32; 2]; STATIONS],
}

impl DeckWater {
    /// Advance once per game time even if several cameras draw the boat.
    /// A time jump discards stale pools. The instantaneous wave still
    /// covers the deck on the first frame.
    pub fn advance(&mut self, time: f64, hull: &mut HullWater) {
        let Some(cut) = &mut hull.cut else {
            *self = Self::default();
            return;
        };
        let dt = self.time.replace(time).map_or(0.0, |prev| time - prev);
        if !(0.0..=MAX_GAP).contains(&dt) {
            self.depth.fill([0.0; 2]);
        } else if dt > 0.0 {
            let steps = (dt as f32 / STEP_SECONDS).ceil() as usize;
            let step = dt as f32 / steps as f32;
            let slope = hull.roll.sin() * hull.pitch.cos();
            for (s, depth) in cut.stations.iter().zip(&mut self.depth) {
                if s.deck < 0.0 || s.half_breadth <= 0.0 {
                    *depth = [0.0; 2];
                    continue;
                }
                let supply = [-s.cross_wave, s.cross_wave].map(|side| {
                    let wave = s.wave + side;
                    let free = s.deck - wave;
                    (crest_rise(wave, free) - free).clamp(0.0, RETAINED_MAX)
                });
                let width = s.half_breadth.min(DECK_SHARE * hull.beam).max(0.1);
                for _ in 0..steps {
                    for (h, target) in depth.iter_mut().zip(supply) {
                        let tau = if target > *h {
                            FILL_TIME
                        } else {
                            drain_time(*h, hull.speed, hull.beam)
                        };
                        *h += (target - *h) * (1.0 - (-step / tau).exp());
                    }
                    redistribute(depth, width, slope, step);
                }
                for h in depth {
                    if *h < DRY {
                        *h = 0.0;
                    }
                }
            }
        }
        for (s, depth) in cut.stations.iter_mut().zip(self.depth) {
            s.retained = depth;
        }
    }
}

/// Transfer only the available water from the higher free surface.
/// Limit flow to equilibrium and the receiving rail's capacity.
fn redistribute(depth: &mut [f32; 2], width: f32, slope: f32, dt: f32) {
    let head = depth[0] - depth[1] + slope * width;
    let from = usize::from(head < 0.0);
    let to = 1 - from;
    let speed = (2.0 * G * head.abs()).sqrt();
    let transfer = (dt * speed / width * depth[from])
        .min(depth[from])
        .min(0.5 * head.abs())
        .min(RETAINED_MAX - depth[to]);
    depth[from] -= transfer;
    depth[to] += transfer;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roll_transfers_water_downhill_without_creating_any() {
        let mut depth = [0.08, 0.08];
        redistribute(&mut depth, 1.5, 0.2, 0.05);
        assert!(depth[1] > depth[0]);
        assert!((depth.iter().sum::<f32>() - 0.16).abs() < 1e-6);
        redistribute(&mut depth, 1.5, -0.3, 5.0);
        assert!(depth[0] > depth[1] && depth[1] >= 0.0);
        assert!((depth.iter().sum::<f32>() - 0.16).abs() < 1e-6);
    }
}
