//! Patrol-save of the keel table (part of `damage/save.rs`): when each unit's keel broke
//! and the strain each keel box has taken. Left out: the zones table and the per-class and
//! per-unit keel data (`Arc` tables read from the data when the unit is fitted).

use opensh_save::persist::join;
use opensh_save::{DocSection, Persist, SaveError};

use super::KeelState;

impl Persist for KeelState {
    fn save(&self, s: &mut DocSection, key: &str) {
        self.loss_at.save(s, &join(key, "loss_at"));
        self.taken.save(s, &join(key, "taken"));
    }

    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        self.loss_at.load(s, &join(key, "loss_at"))?;
        self.taken.load(s, &join(key, "taken"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::save::round_trip;
    use crate::time::Tick;

    #[test]
    fn strain_and_loss_round_trip() {
        let mut a = KeelState::default();
        a.on_spawn();
        a.on_spawn();
        a.loss_at[1] = Some(Tick(8));
        a.taken[0] = vec![0.1, 0.9];
        let mut b = KeelState::default();
        b.on_spawn();
        b.on_spawn();
        assert_eq!(round_trip(&a, &mut b).unwrap(), None);
    }
}
