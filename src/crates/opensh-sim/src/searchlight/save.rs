//! Saving the searchlights (`documentation/saves.md`, `[sim searchlights]`).

use opensh_save::persist_struct;

use super::{Searchlight, SearchlightState};

persist_struct!(Searchlight {
    unit,
    site,
    node,
    target,
    since,
    reach [if_saved],
    cone_deg [if_saved],
    color [if_saved],
} [skip: yaw, elev, trained, offset, dir, rate, level]);
persist_struct!(SearchlightState { lights } [skip: lamps]);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::time::Tick;

    #[test]
    fn searchlights_round_trip() {
        let s = SearchlightState {
            lights: vec![
                Searchlight {
                    unit: Some(4),
                    site: None,
                    node: "L02".into(),
                    target: Some(0),
                    since: Tick(1234),
                    reach: 4000.0,
                    cone_deg: 5.0,
                    color: 0xFFFFFF,
                    ..Searchlight::default()
                },
                Searchlight {
                    unit: None,
                    site: Some(7),
                    node: String::new(),
                    target: None,
                    since: Tick(0),
                    reach: 0.0,
                    cone_deg: 0.0,
                    color: 0,
                    ..Searchlight::default()
                },
            ],
            lamps: None,
        };
        let mut back = SearchlightState::default();
        assert_eq!(crate::save::round_trip(&s, &mut back).unwrap(), None);
        assert_eq!(back.lights, s.lights);
    }
}
