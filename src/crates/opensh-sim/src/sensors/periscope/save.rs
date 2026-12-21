//! Patrol-save of the periscope masts (`crate::save`).
//!
//! Saved: each submarine's two masts (extension, ordered extension, the optic's wash and
//! whether the mast is destroyed; a mast saved without the destroyed flag loads as not
//! destroyed, and the next tick sets it again from the damage), and each unit's snorkel
//! mast (level, ordered level, destroyed; a save without the snorkels loads them stowed).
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
                    destroyed: false,
                },
                Mast {
                    destroyed: true,
                    ..Mast::default()
                },
            ]),
        ];
        a.snorkels = vec![
            SnorkelMast::default(),
            SnorkelMast {
                level: 0.42,
                ordered: 1.0,
                destroyed: false,
            },
        ];
        let mut b = PeriscopeState::default();
        assert_eq!(round_trip(&a, &mut b).unwrap(), None);
        assert_eq!(b.snorkel(crate::state::UnitId(1)).level, 0.42);
    }

    /// A save without the snorkel masts loads them stowed.
    #[test]
    fn a_save_without_the_snorkels_loads_them_stowed() {
        let mut b = PeriscopeState::default();
        b.rows = vec![None, Some([Mast::default(); 2])];
        b.snorkels = vec![
            SnorkelMast::default(),
            SnorkelMast {
                level: 1.0,
                ordered: 1.0,
                destroyed: false,
            },
        ];
        let value = opensh_save::parse_value(r#"{"rows":[null,[{},{}]]}"#).expect("parses");
        opensh_save::json::load_into(&mut b, &value).expect("loads");
        assert_eq!(b.snorkel(crate::state::UnitId(1)), SnorkelMast::default());
    }

    /// A mast saved without the destroyed flag loads as not destroyed.
    #[test]
    fn a_mast_without_the_destroyed_flag_loads_whole() {
        let text = r#"{"extension":0.25,"ordered":1.0,"wash":0.0}"#;
        let value = opensh_save::parse_value(text).expect("parses");
        let m: Mast = opensh_save::json::from_value(&value).expect("the mast loads");
        assert_eq!((m.extension, m.ordered), (0.25, 1.0));
        assert!(!m.destroyed);
    }
}
