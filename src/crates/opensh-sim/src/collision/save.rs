//! Save of the hull contacts (`sim.collisions`): the pairs of units touching. Nothing is
//! left out.

#[cfg(test)]
mod tests {
    use super::super::*;
    #[allow(unused_imports)]
    use super::*;
    use crate::state::UnitId;

    #[test]
    fn contacts_round_trip() {
        let mut a = Contacts::default();
        a.pairs.push((UnitId(0), UnitId(3)));
        let mut b = Contacts::default();
        assert_eq!(crate::save::round_trip(&a, &mut b).unwrap(), None);
        assert!(b.touching(UnitId(3), UnitId(0)));
    }
}
