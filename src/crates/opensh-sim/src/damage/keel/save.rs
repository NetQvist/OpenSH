//! Patrol-save of the keel table (part of `damage/save.rs`): when each unit's keel broke
//! and the strain each keel box has taken. Left out: the zones table and the per-class and
//! per-unit keel data (`Arc` tables read from the data when the unit is fitted).

#[cfg(test)]
mod tests {
    use super::super::KeelState;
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
