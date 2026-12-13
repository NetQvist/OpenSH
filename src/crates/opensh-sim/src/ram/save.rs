//! Save of the ramming merchants (`[sim ram]`): per unit the unit it rams and whether it
//! opens out. Nothing is left out.

use opensh_save::persist::{join, load_option_with, parse_key, save_option};
use opensh_save::{DocSection, Persist, SaveError};

use super::RamState;
use crate::state::UnitId;

impl Persist for RamState {
    fn save(&self, s: &mut DocSection, key: &str) {
        s.set(&join(key, "targets.n"), self.targets.len());
        for (i, t) in self.targets.iter().enumerate() {
            save_option(s, &join(key, &format!("targets.{i}")), t);
        }
        self.opening.save(s, &join(key, "opening"));
    }

    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        let n: usize = parse_key(s, &join(key, "targets.n"))?;
        self.targets.clear();
        self.targets.resize(n, None);
        for (i, t) in self.targets.iter_mut().enumerate() {
            load_option_with(s, &join(key, &format!("targets.{i}")), t, || UnitId(0))?;
        }
        self.opening.load(s, &join(key, "opening"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ram_round_trip() {
        let mut a = RamState::default();
        a.set(UnitId(2), Some(UnitId(0)), true);
        let mut b = RamState::default();
        assert_eq!(crate::save::round_trip(&a, &mut b).unwrap(), None);
        assert_eq!(b.target(UnitId(2)), Some(UnitId(0)));
        assert!(b.opening(UnitId(2)));
        assert_eq!(b.target(UnitId(1)), None);
    }
}
