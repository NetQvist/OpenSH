//! Bloom settings and chain sizing (`documentation/rendering/lighting.md`, "Bloom"). The passes are
//! `shaders/bloom.wgsl`; the renderer records them between the forward and tonemap passes.

/// Bloom quality. `strength == 0` (or `levels == 0`) turns bloom off (no passes at all).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BloomSettings {
    /// Share of the blurred image in the final colour (0 = off; physically plausible
    /// camera glare is a few percent).
    pub strength: f32,
    /// Mip levels of the chain (the first is half the output size); more levels give a
    /// wider glow. Limited so the smallest level stays at least 2 pixels high.
    pub levels: u32,
}

impl Default for BloomSettings {
    fn default() -> Self {
        Self {
            strength: 0.04,
            levels: 7,
        }
    }
}

impl BloomSettings {
    /// Bloom off.
    pub const OFF: Self = Self {
        strength: 0.0,
        levels: 0,
    };

    /// `true` if bloom passes run.
    pub fn enabled(&self) -> bool {
        self.strength > 0.0 && self.levels > 0
    }
}

/// Most levels the chain may have for an output of `width`×`height` (the smallest level
/// stays at least 2 pixels on its short side).
pub(crate) fn chain_levels(width: u32, height: u32, wanted: u32) -> u32 {
    let short = (width.min(height) / 2).max(1);
    // Level i has the short side short >> i; keep it >= 2.
    let max = if short < 2 { 0 } else { short.ilog2() };
    wanted.min(max)
}

/// Size of chain level `i` (level 0 is half the output size).
pub(crate) fn level_size(width: u32, height: u32, i: u32) -> (u32, u32) {
    (((width / 2) >> i).max(1), ((height / 2) >> i).max(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chain_stays_above_two_pixels() {
        assert_eq!(chain_levels(1280, 720, 7), 7);
        // Short side 360: level 7 is 2 pixels high, level 8 would be 1.
        assert_eq!(chain_levels(1280, 720, 20), 8);
        let levels = chain_levels(1280, 720, 20);
        assert!(level_size(1280, 720, levels - 1).1 >= 2);
        assert_eq!(chain_levels(64, 64, 7), 5);
        assert_eq!(chain_levels(2, 2, 7), 0);
        assert_eq!(level_size(1280, 720, 0), (640, 360));
        assert_eq!(level_size(1280, 720, 3), (80, 45));
    }

    #[test]
    fn off_is_off() {
        assert!(!BloomSettings::OFF.enabled());
        assert!(BloomSettings::default().enabled());
    }
}
