//! The weather's part of a patrol save (`crate::save`, `documentation/saves.md`): every
//! field of [`DynamicWeather`] that changes while it runs, the rules included (a patrol's
//! rules are set by the game, not by the rebuilt scenario).

use super::{Conditions, Drift, DynamicWeather, Variation, WeatherRules};

opensh_save::persist_struct!(crate::mission::Weather {
    fog,
    clouds,
    precip,
    wind_heading_deg,
    wind_speed,
});
opensh_save::persist_struct!(Conditions {
    fog_visibility_m,
    cloud_cover,
    deck,
    precip_intensity,
    wind_speed,
    wind_heading_deg,
    sea_wind_speed,
    sea_wind_heading_deg,
});
opensh_save::persist_enum!(Variation {
    None as "none",
    Small as "small",
    Large as "large",
});
opensh_save::persist_enum!(Drift {
    Mission as "mission",
    Patrol as "patrol",
});
opensh_save::persist_struct!(WeatherRules {
    interval_s,
    fog,
    clouds,
    precip,
    wind,
    drift,
});
opensh_save::persist_struct!(DynamicWeather {
    rules,
    start,
    target,
    now,
    sea_type,
    month,
    next_change,
    changes,
    fog_run,
    storm_run,
    forced,
    sea_built,
    applied,
    last_update,
    field,
    held [if_saved],
});

/// The field's state. Saves from before weather by position lack it: loading keeps the
/// default, and the field anchors afresh at the next update.
impl opensh_save::Persist for super::field::FieldState {
    fn save(&self, s: &mut opensh_save::DocSection, key: &str) {
        use opensh_save::persist::join;
        self.offset.x.save(s, &join(key, "offset_x"));
        self.offset.y.save(s, &join(key, "offset_z"));
        self.anchor.save(s, &join(key, "anchor"));
        self.at.x.save(s, &join(key, "at_x"));
        self.at.y.save(s, &join(key, "at_z"));
        self.seed.save(s, &join(key, "seed"));
        self.patch_anchor.save(s, &join(key, "patch_anchor"));
    }
    fn load(
        &mut self,
        s: &opensh_save::DocSection,
        key: &str,
    ) -> Result<(), opensh_save::SaveError> {
        use opensh_save::persist::join;
        if s.get(&join(key, "offset_x")).is_none() {
            return Ok(());
        }
        self.offset.x.load(s, &join(key, "offset_x"))?;
        self.offset.y.load(s, &join(key, "offset_z"))?;
        self.anchor.load(s, &join(key, "anchor"))?;
        self.at.x.load(s, &join(key, "at_x"))?;
        self.at.y.load(s, &join(key, "at_z"))?;
        self.seed.load(s, &join(key, "seed"))?;
        // Saves from before the fog patches lack it: anchored afresh at the next update.
        if s.get(&join(key, "patch_anchor")).is_some() {
            self.patch_anchor.load(s, &join(key, "patch_anchor"))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use opensh_save::{DocSection, Persist};

    use super::*;
    use crate::state::SimState;
    use crate::time::Tick;

    #[test]
    fn the_weather_round_trips() {
        let start = crate::mission::Weather {
            fog: 1,
            clouds: 2,
            precip: 1,
            wind_heading_deg: 135.0,
            wind_speed: 9.5,
        };
        let mut w =
            DynamicWeather::new(start, WeatherRules::patrol(5.0)).with_region(Some(150), Some(11));
        w.force(Tick(400), crate::mission::Weather::default());
        let mut s = SimState::new(4);
        s.set_weather(Some(w));
        let mut events = Vec::new();
        for t in (0..20 * 3600 * 7).step_by(1200) {
            s.tick = Tick(t);
            super::super::update(&mut s, &mut events);
        }
        let w = s.weather.unwrap();
        let mut sec = DocSection::new("sim weather");
        w.save(&mut sec, "");
        let mut back = DynamicWeather::default();
        back.load(&sec, "").unwrap();
        assert_eq!(back, w);
    }
}
