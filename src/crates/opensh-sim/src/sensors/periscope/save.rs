//! Patrol-save of the periscope masts (ADR 0021; `crate::save`).
//!
//! Saved: each submarine's two masts (extension and ordered extension).
//!
//! Left out: the masts' figures (`specs`) and depth limits (`limits`), set from the data
//! when the unit is spawned.

use opensh_save::persist::join;
use opensh_save::{DocSection, Persist, SaveError, persist_struct};

use super::*;

persist_struct!(Mast {
    extension,
    ordered,
    wash[if_saved],
});

impl Persist for PeriscopeState {
    fn save(&self, s: &mut DocSection, key: &str) {
        self.rows.save(s, &join(key, "rows"));
    }

    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        self.rows.load(s, &join(key, "rows"))
    }
}

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)]
mod tests {
    use super::*;
    use crate::save::round_trip;

    #[test]
    fn masts_round_trip() {
        let mut a = PeriscopeState::default();
        a.rows = vec![
            None,
            Some([
                Mast {
                    extension: 0.37,
                    ordered: 1.0,
                    wash: 0.5,
                },
                Mast::default(),
            ]),
        ];
        let mut b = PeriscopeState::default();
        assert_eq!(round_trip(&a, &mut b).unwrap(), None);
    }
}
