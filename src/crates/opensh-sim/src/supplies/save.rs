//! Save of the supplies table (`[sim supplies]`): per unit the fuel, the air aboard (CO2,
//! oxygen, bottled oxygen) and the two diesel flags. Nothing is left out. The table's
//! length is saved too (rows are made on first use; a unit without a row is full).

use opensh_save::persist_struct;

use super::atmosphere::Atmosphere;
use super::{Row, SuppliesState};

persist_struct!(Atmosphere {
    co2,
    oxygen,
    bottled
});
persist_struct!(Row {
    fuel,
    air,
    diesels,
    seen,
});
persist_struct!(SuppliesState { rows } [skip: items]);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::UnitId;

    #[test]
    fn supplies_round_trip() {
        let mut a = SuppliesState::default();
        a.set_fuel(UnitId(2), 0.337_000_000_000_1);
        a.set_atmosphere(
            UnitId(1),
            Atmosphere {
                co2: 0.25,
                oxygen: 19.5,
                bottled: 0.4,
            },
        );
        a.row_mut(UnitId(1)).seen = true;
        let mut b = SuppliesState::default();
        assert_eq!(crate::save::round_trip(&a, &mut b).unwrap(), None);
        assert_eq!(b.fuel(UnitId(2)), a.fuel(UnitId(2)));
    }
}
