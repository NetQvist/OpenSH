//! Patrol-save of the periscope masts (ADR 0021; `crate::save`).
//!
//! Saved: each submarine's two masts (extension and ordered extension).
//!
//! Left out: the masts' figures (`specs`) and depth limits (`limits`), set from the data
//! when the unit is spawned.

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)]
mod tests {
    use super::super::*;
    #[allow(unused_imports)]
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
