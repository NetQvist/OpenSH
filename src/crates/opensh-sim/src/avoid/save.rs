//! Save of the collision avoidance memory (`sim.avoid`): per unit the wanted and the
//! last ordered course and speed, the active flag and whether it was judged dodging, and the
//! coast routing's side, last judged course, backing flag and dead end. Nothing is left out.

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)]
mod tests {
    use super::super::*;
    #[allow(unused_imports)]
    use super::*;

    #[test]
    fn avoid_round_trip() {
        let mut a = AvoidState::default();
        a.rows = vec![
            Row::default(),
            Row {
                want_course: Some(1.5),
                want_speed: None,
                course: Some(0.1),
                speed: Some(3.0),
                active: true,
                dodging: true,
            },
        ];
        a.coast = vec![
            Coast::default(),
            Coast {
                side: -1.0,
                course: 0.5,
                astern: true,
                dead_end: Some(DeadEnd {
                    x: 10.0,
                    z: -20.0,
                    heading: 0.25,
                }),
            },
        ];
        let mut b = AvoidState::default();
        assert_eq!(crate::save::round_trip(&a, &mut b).unwrap(), None);
        assert_eq!(a.rows, b.rows);
        assert_eq!(a.coast, b.coast);
    }
}
