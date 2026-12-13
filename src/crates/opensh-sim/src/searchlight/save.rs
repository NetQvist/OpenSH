//! Saving the searchlights (`documentation/saves.md`, `[sim searchlights]`).

use opensh_save::persist_struct;

use super::{Searchlight, SearchlightState};

persist_struct!(Searchlight {
    unit,
    site,
    node,
    target,
    since,
});
persist_struct!(SearchlightState { lights });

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
                },
                Searchlight {
                    unit: None,
                    site: Some(7),
                    node: String::new(),
                    target: None,
                    since: Tick(0),
                },
            ],
        };
        let mut back = SearchlightState::default();
        assert_eq!(crate::save::round_trip(&s, &mut back).unwrap(), None);
        assert_eq!(back.lights, s.lights);
    }
}
