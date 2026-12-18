//! Save of the sea (`sim.sea`): whether it is modelled, the wave keys, the sea state
//! (wind, fetch, optional swell) and the field seed: what is needed to rebuild the model
//! identically. On load the sea is rebuilt (`Sea::new`) only if it differs from the one the
//! scenario was rebuilt with, so an unchanged sea keeps its built sampler.

use opensh_ocean::SeaState;
use serde::{Deserialize, Serialize};

use super::{Sea, WaveConfig};

/// The sea as saved: the wave keys and, when modelled, the field seed and the sea state.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedSea {
    config: WaveConfig,
    #[serde(default)]
    model: Option<SavedModel>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedModel {
    seed: u64,
    state: SeaState,
}

impl opensh_save::Mirror for Sea {
    type Saved = SavedSea;

    fn to_saved(&self) -> SavedSea {
        SavedSea {
            config: self.config,
            model: match (self.sea_state(), self.seed()) {
                (Some(state), Some(seed)) => Some(SavedModel { seed, state }),
                _ => None,
            },
        }
    }

    fn load_saved(&mut self, saved: SavedSea) -> Result<(), String> {
        self.config = saved.config;
        let Some(m) = saved.model else {
            self.model = None;
            return Ok(());
        };
        if self.sea_state() != Some(m.state) || self.seed() != Some(m.seed) {
            *self = Sea::new(m.state, m.seed, self.config);
        }
        Ok(())
    }

    fn blank() -> Sea {
        Sea::default()
    }
}

opensh_save::mirror_serde!(Sea);

#[cfg(test)]
mod tests {
    use super::super::*;
    #[allow(unused_imports)]
    use super::*;
    use glam::DVec2;
    use opensh_ocean::Swell;

    #[test]
    fn sea_round_trip_and_rebuild() {
        let mut state = SeaState::observed(9.0, DVec2::new(0.6, 0.8));
        state.swell = Some(Swell::new(1.5, 11.0, DVec2::Y));
        let a = Sea::new(
            state,
            99,
            WaveConfig {
                amplitude: 0.7,
                attenuation: 0.06,
            },
        );
        let mut b = Sea::default();
        assert_eq!(crate::save::round_trip(&a, &mut b).unwrap(), None);
        assert_eq!(b.sea_state(), Some(state));
        assert_eq!(b.seed(), Some(99));
        // An unmodelled sea turns a modelled one off.
        let mut c = a.clone();
        assert_eq!(
            crate::save::round_trip(&Sea::default(), &mut c).unwrap(),
            None
        );
        assert!(!c.is_modelled());
        // The same sea keeps its model.
        let mut d = a.clone();
        d.prepare();
        crate::save::round_trip(&a, &mut d).unwrap();
        assert!(d.sampler().is_some());
    }
}
