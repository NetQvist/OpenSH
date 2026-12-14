//! Save of the sea (`[sim sea]`): whether it is modelled, the wave keys, the sea state
//! (wind, fetch, optional swell) and the field seed: what is needed to rebuild the model
//! identically. On load the sea is rebuilt (`Sea::new`) only if it differs from the one the
//! scenario was rebuilt with, so an unchanged sea keeps its built sampler.

use glam::DVec2;
use opensh_ocean::{Fetch, SeaState, Swell, WindSea};
use opensh_save::persist::join;
use opensh_save::{DocSection, Persist, SaveError};

use super::{Sea, WaveConfig};

opensh_save::persist_struct!(WaveConfig {
    amplitude,
    attenuation
});

fn save_state(st: &SeaState, s: &mut DocSection, key: &str) {
    let k = |n: &str| join(key, n);
    st.wind.speed.save(s, &k("wind_speed"));
    st.wind.direction.save(s, &k("wind_direction"));
    match st.wind.fetch {
        Fetch::FullyDeveloped | Fetch::Observed => Option::<f64>::None.save(s, &k("fetch")),
        Fetch::Limited { metres } => Some(metres).save(s, &k("fetch")),
    }
    // Absent in older saves (a fully developed sea).
    if st.wind.fetch == Fetch::Observed {
        true.save(s, &k("observed"));
    }
    match &st.swell {
        None => {
            s.set(&k("swell"), "");
        }
        Some(w) => {
            s.set(&k("swell"), "1");
            w.significant_height.save(s, &k("swell.significant_height"));
            w.peak_period.save(s, &k("swell.peak_period"));
            w.direction.save(s, &k("swell.direction"));
            w.gamma.save(s, &k("swell.gamma"));
            w.spreading.save(s, &k("swell.spreading"));
        }
    }
}

fn load_state(s: &DocSection, key: &str) -> Result<SeaState, SaveError> {
    let k = |n: &str| join(key, n);
    let mut speed = 0.0f64;
    speed.load(s, &k("wind_speed"))?;
    let mut direction = DVec2::X;
    direction.load(s, &k("wind_direction"))?;
    let mut fetch: Option<f64> = None;
    fetch.load(s, &k("fetch"))?;
    let mut observed = false;
    if s.get(&k("observed")).is_some() {
        observed.load(s, &k("observed"))?;
    }
    let swell = if opensh_save::persist::raw(s, &k("swell"))?.is_empty() {
        None
    } else {
        let mut w = Swell::new(0.0, 0.0, DVec2::X);
        w.significant_height
            .load(s, &k("swell.significant_height"))?;
        w.peak_period.load(s, &k("swell.peak_period"))?;
        w.direction.load(s, &k("swell.direction"))?;
        w.gamma.load(s, &k("swell.gamma"))?;
        w.spreading.load(s, &k("swell.spreading"))?;
        Some(w)
    };
    Ok(SeaState {
        wind: WindSea {
            speed,
            direction,
            fetch: match fetch {
                Some(metres) => Fetch::Limited { metres },
                None if observed => Fetch::Observed,
                None => Fetch::FullyDeveloped,
            },
        },
        swell,
    })
}

impl Persist for Sea {
    fn save(&self, s: &mut DocSection, key: &str) {
        let k = |n: &str| join(key, n);
        self.config.save(s, &k("config"));
        match (self.sea_state(), self.seed()) {
            (Some(st), Some(seed)) => {
                true.save(s, &k("modelled"));
                seed.save(s, &k("seed"));
                save_state(&st, s, &k("state"));
            }
            _ => false.save(s, &k("modelled")),
        }
    }

    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        let k = |n: &str| join(key, n);
        self.config.load(s, &k("config"))?;
        let mut modelled = false;
        modelled.load(s, &k("modelled"))?;
        if !modelled {
            self.model = None;
            return Ok(());
        }
        let mut seed = 0u64;
        seed.load(s, &k("seed"))?;
        let st = load_state(s, &k("state"))?;
        if self.sea_state() != Some(st) || self.seed() != Some(seed) {
            *self = Sea::new(st, seed, self.config);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
