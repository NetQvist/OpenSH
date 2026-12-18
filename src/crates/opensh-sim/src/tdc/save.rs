//! Patrol-save of the TDC table (ADR 0021; `crate::save`).
//!
//! Saved: the config (`manual_targeting`), every boat's TDC (target data, lock, torpedo
//! settings, tube selection, salvo, spread, pattern dials) and the pending salvo shots
//! (unit, due tick, tube, fan offset and the TDC settings they fire with).
//!
//! Nothing is left out: the notepad, plot and solution modules are pure functions of the
//! state saved here and of the boats' bodies.

#[cfg(test)]
mod tests {
    use super::super::*;
    #[allow(unused_imports)]
    use super::*;
    use crate::save::round_trip;

    #[test]
    fn tdc_state_round_trips() {
        let mut a = TdcState {
            config: TdcConfig {
                manual_targeting: true,
            },
            ..TdcState::default()
        };
        a.rows = vec![
            None,
            Some(Tdc {
                bearing: 1.25,
                range: 1234.5,
                lock: Some(UnitId(3)),
                pattern: PatternSettings {
                    leg: Some(800.0),
                    ..PatternSettings::default()
                },
                pistol: Pistol::Magnetic,
                ..Tdc::default()
            }),
        ];
        a.pending.push(PendingShot {
            unit: UnitId(1),
            at: Tick(77),
            tube: 2,
            offset: -0.1,
            tdc: a.rows[1].unwrap(),
        });
        let mut b = TdcState {
            rows: vec![None, None],
            ..TdcState::default()
        };
        assert_eq!(round_trip(&a, &mut b).unwrap(), None);
    }
}
