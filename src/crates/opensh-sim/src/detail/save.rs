//! Save of the detail table (`[sim detail]`): the rules' constants, the switch, every
//! unit's level and last check in play, who watches and the last check with a reason to,
//! and the convoys run as a group.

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
    torpedo_margin,
    hazard_reach[if_saved]
});

impl Persist for DetailState {
    fn save(&self, s: &mut DocSection, key: &str) {
        self.config.save(s, &join(key, "config"));
        self.force_full.save(s, &join(key, "force_full"));
        self.levels.save(s, &join(key, "levels"));
        self.last_in.save(s, &join(key, "last_in"));
        self.grouped.save(s, &join(key, "grouped"));
        self.watching.save(s, &join(key, "watching"));
        self.last_watch.save(s, &join(key, "last_watch"));
    }

    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        self.config.load(s, &join(key, "config"))?;
        self.force_full.load(s, &join(key, "force_full"))?;
        self.levels.load(s, &join(key, "levels"))?;
        self.last_in.load(s, &join(key, "last_in"))?;
        self.grouped.load(s, &join(key, "grouped"))?;
        // Older saves have no watching table: every unit watches until the next check.
        let watching = join(key, "watching");
        if s.get(&join(&watching, "n")).is_some() {
            self.watching.load(s, &watching)?;
            self.last_watch.load(s, &join(key, "last_watch"))?;
        }
        Ok(())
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
        a.watching = vec![true, false, true];
        a.last_watch = vec![Some(Tick(20)), None, None];
        let mut b = DetailState::default();
        assert_eq!(round_trip(&a, &mut b).unwrap(), None);
        assert_eq!(b, a);
    }
}
