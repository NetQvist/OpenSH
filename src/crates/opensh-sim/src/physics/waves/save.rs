//! Save of a unit's wave motion row: the last sample tick, the two excitation samples
//! being interpolated, the response states, the surface height and slope and the last
//! displacement of the detailed sea (the next warm start), the ticks to the next sample.
//! Left out:
//! `response` (the hull's natural periods, set from the class at spawn).

use opensh_save::persist_struct;

use super::{Excitation, WaveRow};

persist_struct!(Excitation {
    surface_motion,
    surface,
});
persist_struct!(WaveRow {
    sampled,
    prev,
    next,
    motion,
    surface,
    slope[if_saved],
    drawn[if_saved],
    every[if_saved],
} [skip: response]);

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)]
mod tests {
    use super::*;

    #[test]
    fn wave_row_round_trip() {
        let mut a = WaveRow::default();
        a.sampled = Some(crate::time::Tick(77));
        a.motion[1] = (0.1, -0.3);
        a.next.surface_motion = [0.5, 0.25, -0.125];
        a.surface = 1.0 / 3.0;
        a.drawn = Some([(0.5, -1.25), (0.1, 0.2), (-3.0, 7.75)]);
        a.every = 40;
        let mut b = WaveRow::default();
        assert_eq!(crate::save::round_trip(&a, &mut b).unwrap(), None);
        assert_eq!(a, b);
    }
}
