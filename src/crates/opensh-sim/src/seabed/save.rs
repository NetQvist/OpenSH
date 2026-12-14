//! Save of the sea floor contact table (`[sim seabed]`): per unit the last floor samples,
//! the contact and aground flags and the exemption. Left out: the floor source (an
//! `Arc<dyn SeabedSource>` the caller sets again after restoring).

use opensh_save::persist::{join, load_slice, save_slice};
use opensh_save::{DocSection, Persist, SaveError, persist_struct};

use super::{Row, SeabedState};

persist_struct!(Row {
    sampled,
    floor,
    contact,
    aground,
    exempt,
    aground_for[if_saved],
});

impl Persist for SeabedState {
    fn save(&self, s: &mut DocSection, key: &str) {
        save_slice(s, &join(key, "rows"), &self.rows);
    }

    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        load_slice(s, &join(key, "rows"), &mut self.rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::UnitId;
    use glam::DVec2;

    #[test]
    fn seabed_rows_round_trip() {
        let mut a = SeabedState::default();
        a.on_spawn(UnitId(0));
        a.on_spawn(UnitId(1));
        a.rows[1] = Row {
            sampled: Some((DVec2::new(1.5, -2.25), 0.7)),
            floor: [Some(30.0), None, Some(31.5)],
            contact: true,
            aground: false,
            exempt: Some(true),
            aground_for: 2.5,
        };
        let mut b = SeabedState::default();
        b.on_spawn(UnitId(0));
        b.on_spawn(UnitId(1));
        assert_eq!(crate::save::round_trip(&a, &mut b).unwrap(), None);
        assert_eq!(a.rows, b.rows);
    }
}
