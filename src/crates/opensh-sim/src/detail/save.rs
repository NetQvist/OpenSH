//! Save of the detail table (`[sim detail]`): the rules' constants, the switch, every
//! unit's level and last check in play, and the convoys run as a group.

use opensh_save::persist::join;
use opensh_save::{DocSection, Persist, SaveError, persist_enum, persist_struct};

use super::{Detail, DetailConfig, DetailState};

persist_enum!(Detail {
    Full,
    Kinematic,
    Group
});
persist_struct!(DetailConfig {
    check_ticks,
    enter_margin,
    leave_margin,
    hold,
    shallow,
    hazard_margin,
    moving,
    alert_hold,
    group_settle,
    torpedo_margin
});

impl Persist for DetailState {
    fn save(&self, s: &mut DocSection, key: &str) {
        self.config.save(s, &join(key, "config"));
        self.force_full.save(s, &join(key, "force_full"));
        self.levels.save(s, &join(key, "levels"));
        self.last_in.save(s, &join(key, "last_in"));
        self.grouped.save(s, &join(key, "grouped"));
    }

    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        self.config.load(s, &join(key, "config"))?;
        self.force_full.load(s, &join(key, "force_full"))?;
        self.levels.load(s, &join(key, "levels"))?;
        self.last_in.load(s, &join(key, "last_in"))?;
        self.grouped.load(s, &join(key, "grouped"))
    }
}

#[cfg(test)]
mod tests {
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
        let mut b = DetailState::default();
        assert_eq!(round_trip(&a, &mut b).unwrap(), None);
        assert_eq!(b, a);
    }
}
