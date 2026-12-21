//! Save of a unit's wave motion row: the last sample tick, the two excitation samples
//! being interpolated, the response states, the drawn and the hull's surface heights and the
//! slope and the last displacement of the detailed sea (the next warm start), the ticks to
//! the next sample.
//! Left out:
//! `response` (the hull's natural periods, set from the class at spawn).

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)]
mod tests {
    use super::super::*;
    #[allow(unused_imports)]
    use super::*;

    #[test]
    fn wave_row_round_trip() {
        let mut a = WaveRow::default();
        a.sampled = Some(crate::time::Tick(77));
        a.motion[1] = (0.1, -0.3);
        a.next.surface_motion = [0.5, 0.25, -0.125];
        a.surface = 1.0 / 3.0;
        a.hull_surface = 1.0 / 6.0;
        a.drawn = Some([(0.5, -1.25), (0.1, 0.2), (-3.0, 7.75)]);
        a.every = 40;
        let mut b = WaveRow::default();
        assert_eq!(crate::save::round_trip(&a, &mut b).unwrap(), None);
        assert_eq!(a, b);
    }
}
