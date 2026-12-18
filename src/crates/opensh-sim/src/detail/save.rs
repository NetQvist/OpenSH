//! Save of the detail table (`sim.detail`): the rules' constants, the switch, every
//! unit's level and last check in play, who watches and the last check with a reason to,
//! and the convoys run as a group.

#[cfg(test)]
mod tests {
    use super::super::*;
    #[allow(unused_imports)]
    use super::*;
    use crate::save::round_trip;
    use crate::time::Tick;

    #[test]
    fn detail_state_round_trips() {
        let mut a = DetailState::default();
        a.config.hold = 99.5;
        a.force_full = true;
        a.levels = vec![Detail::Full, Detail::Kinematic, Detail::Group];
        a.last_in = vec![None, Some(Tick(40)), Some(Tick(7))];
        a.grouped = vec![true, false];
        a.watching = vec![true, false, true];
        a.last_watch = vec![Some(Tick(20)), None, None];
        let mut b = DetailState::default();
        assert_eq!(round_trip(&a, &mut b).unwrap(), None);
        assert_eq!(b, a);
    }
}
