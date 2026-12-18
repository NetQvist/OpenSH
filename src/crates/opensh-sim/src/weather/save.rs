//! The weather's part of a patrol save (`crate::save`, `documentation/saves.md`): every
//! field of `DynamicWeather` (derived), the rules included (a patrol's
//! rules are set by the game, not by the rebuilt scenario).

#[cfg(test)]
mod tests {
    use super::super::{DynamicWeather, WeatherRules};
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
            DynamicWeather::new(start, WeatherRules::patrol()).with_region(Some(150), Some(11));
        w.force(Tick(400), crate::mission::Weather::default());
        let mut s = SimState::new(4);
        s.set_weather(Some(w));
        let mut events = Vec::new();
        for t in (0..20 * 3600 * 7).step_by(1200) {
            s.tick = Tick(t);
            super::super::update(&mut s, &mut events);
        }
        let w = s.weather.unwrap();
        let mut back = DynamicWeather::default();
        assert_eq!(crate::save::round_trip(&w, &mut back).unwrap(), None);
        assert_eq!(back, w);
    }
}
