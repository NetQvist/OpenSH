//! The sea by position (`documentation/simulation/sensors-light-weather.md`, "Weather", Sea by position).
//!
//! The simulation's [`crate::sea::Sea`] is one wave field, built for the sea's wind at the
//! player's boat. Where the fronts ([`super::field`]) give another sea wind, the sea there
//! is that field scaled in height by the ratio of the two winds' significant heights on the
//! observed sea's curve (`opensh_ocean::observed_hs`), at most [`MAX_SCALE`]. The ratio is
//! blended over the world lattice of `opensh_core::sea_scale`, which the renderer draws
//! with too (the snapshot's [`sea_scale_grid`]), so a far ship rides the sea drawn round
//! it. The period and the direction of the waves stay the field's: a *simplification of our
//! own*, cheap (no second field), and close within the fronts' ±3 m/s of wind.

use glam::{DVec2, DVec3};
use opensh_core::sea_scale::{self, SeaScale};

use super::{Conditions, field};
use crate::state::{SimState, UnitId};

/// Largest height ratio of a sea to the field's (and the field's to a calmer sea's
/// reciprocal is not limited: a calmer sea scales towards 0). *Guess*: the waves keep the
/// field's lengths, so a far sea much rougher than the field's would be drawn too steep.
pub const MAX_SCALE: f64 = 3.0;
/// Below this significant height (m) of the field's wind there are no waves to scale.
const CALM_HS: f64 = 1.0e-3;

/// What the sea by position needs of the state (copied, so physics can read it while it
/// moves the bodies).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LocalSea {
    field: field::FieldState,
    now: Conditions,
    amplitude: f64,
    /// The field's wind's height on the observed curve (m).
    built: f64,
}

impl LocalSea {
    /// The sea by position of `state`; `None` where the sea is one everywhere (no dynamic
    /// weather, fixed or held weather, no modelled sea, a calm field).
    pub fn of(state: &SimState) -> Option<Self> {
        let w = state.weather.as_ref()?;
        let amplitude = w.field_amplitude();
        let wind = state.sea.sea_state()?.wind.speed;
        let built = opensh_ocean::observed_hs(wind);
        (amplitude > 0.0 && w.field.anchor.is_some() && built > CALM_HS).then_some(Self {
            field: w.field,
            now: w.now,
            amplitude,
            built,
        })
    }

    /// The sea's wind at world `p` (x, z; m/s).
    pub fn sea_wind_at(&self, p: DVec2) -> f64 {
        field::apply(&self.now, self.amplitude * self.field.anomaly(p)).sea_wind_speed
    }

    /// The exact ratio at `p` (a lattice corner's value).
    fn ratio(&self, p: DVec2) -> f64 {
        (opensh_ocean::observed_hs(self.sea_wind_at(p)) / self.built).clamp(0.0, MAX_SCALE)
    }

    /// The height scale of the field at world `p` (x, z), blended over the lattice.
    pub fn scale_at(&self, p: DVec2) -> f64 {
        sea_scale::interpolate(p, |c| self.ratio(c))
    }

    /// The lattice block round `centre` for the renderer.
    pub fn grid(&self, centre: DVec2) -> SeaScale {
        SeaScale::around(centre, |c| self.ratio(c))
    }
}

/// The height scale of the sea at `p` (1 where the sea is one everywhere).
pub fn sea_scale_at(state: &SimState, p: DVec3) -> f64 {
    LocalSea::of(state).map_or(1.0, |l| l.scale_at(DVec2::new(p.x, p.z)))
}

/// Significant wave height at `p` (m): the field's scaled by [`sea_scale_at`].
pub fn significant_height_at(state: &SimState, p: DVec3) -> f64 {
    state.sea.significant_height() * sea_scale_at(state, p)
}

/// Significant wave height where unit `id` is (m): the field's scaled by the hull's sea
/// scale, reviewed each simulated second (`physics::Physics::sea_scale`, saved), so the
/// sensors read the sea at each observer and target without evaluating the fronts per tick.
pub fn unit_significant_height(state: &SimState, id: UnitId) -> f64 {
    state.sea.significant_height() * state.physics.sea_scale(id)
}

/// The WMO (Douglas) sea state where unit `id` is ([`unit_significant_height`]); `None`
/// without a modelled sea (the sensors keep `SensorEnvironment::sea_state` then).
pub fn unit_sea_state(state: &SimState, id: UnitId) -> Option<f64> {
    state
        .sea
        .is_modelled()
        .then(|| crate::sea::douglas_sea_state(unit_significant_height(state, id)))
}

/// The lattice block round the player's boat (uniform without one, or where the sea is
/// one everywhere): what the snapshot hands the renderer.
pub fn sea_scale_grid(state: &SimState) -> SeaScale {
    sea_scale_grid_for(state, state.player())
}

/// [`sea_scale_grid`] round `viewer` (a multiplayer machine's own boat).
pub fn sea_scale_grid_for(state: &SimState, viewer: Option<UnitId>) -> SeaScale {
    let player = viewer.map(|p| state.bodies[p.index()].position);
    match (LocalSea::of(state), player) {
        (Some(l), Some(p)) => l.grid(DVec2::new(p.x, p.z)),
        _ => SeaScale::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mission::Weather as Levels;
    use crate::time::Tick;
    use crate::weather::{DynamicWeather, WeatherRules};

    fn patrol(seed: u64) -> SimState {
        let mut s = SimState::new(seed);
        let levels = Levels {
            wind_speed: 9.0,
            wind_heading_deg: 90.0,
            ..Levels::default()
        };
        s.set_weather(Some(DynamicWeather::new(levels, WeatherRules::patrol(5.0))));
        let mut events = Vec::new();
        s.tick = Tick(0);
        super::super::update(&mut s, &mut events);
        s
    }

    #[test]
    fn the_sea_varies_with_the_fronts_and_is_one_without_them() {
        let s = patrol(11);
        let local = LocalSea::of(&s).expect("a patrol varies by position");
        // Near 1 at the start (the field's anchor), different far away.
        assert!((local.scale_at(DVec2::ZERO) - 1.0).abs() < 0.05);
        let far: Vec<f64> = (1..30)
            .map(|k| local.scale_at(DVec2::new(k as f64 * 41_000.0, -k as f64 * 17_000.0)))
            .collect();
        let spread = far.iter().fold(0.0f64, |m, &v| m.max((v - 1.0).abs()));
        assert!(spread > 0.2, "{far:?}");
        assert!(far.iter().all(|&v| (0.0..=MAX_SCALE).contains(&v)));
        // Rougher where the sea's wind is higher.
        let (a, b) = (DVec2::new(123_000.0, 0.0), DVec2::new(-77_000.0, 50_000.0));
        assert_eq!(
            local.sea_wind_at(a) > local.sea_wind_at(b),
            local.scale_at(a) > local.scale_at(b)
        );
        // The renderer's block gives the same scale inside it.
        let grid = local.grid(DVec2::new(3_000.0, -4_000.0));
        for p in [
            DVec2::new(12_345.0, 6_789.0),
            DVec2::new(-20_000.0, 15_000.0),
        ] {
            assert!((grid.at(p) - local.scale_at(p)).abs() < 1e-5);
        }
        assert!(
            (significant_height_at(&s, glam::DVec3::new(a.x, 0.0, a.y))
                - s.sea.significant_height() * local.scale_at(a))
            .abs()
                < 1e-9
        );
        // Fixed weather, no weather: one sea.
        let mut fixed = SimState::new(11);
        fixed.set_weather(Some(DynamicWeather::new(
            Levels::default(),
            WeatherRules::default(),
        )));
        assert!(LocalSea::of(&fixed).is_none());
        assert_eq!(
            sea_scale_at(&SimState::new(3), glam::DVec3::new(9e4, 0.0, 0.0)),
            1.0
        );
        assert!(sea_scale_grid(&s).is_uniform(), "no player: no block");
    }

    #[test]
    fn a_unit_reads_the_sea_where_it_is() {
        let mut s = patrol(11);
        let local = LocalSea::of(&s).expect("varies");
        let class = s.add_class(crate::state::UnitClass {
            name: "ship".into(),
            model: String::new(),
            params: crate::state::ClassParams::Ship(crate::physics::ShipParams::default()),
        });
        let far = DVec2::new(123_000.0, -77_000.0);
        let ids: Vec<UnitId> = [DVec2::ZERO, far]
            .into_iter()
            .map(|p| {
                let body = crate::state::Body {
                    position: DVec3::new(p.x, 0.0, p.y),
                    ..Default::default()
                };
                s.spawn(
                    "s",
                    crate::state::UnitKind::Ship,
                    crate::state::Side::Allies,
                    class,
                    false,
                    body,
                )
            })
            .collect();
        // The hulls' scales are reviewed on the next whole second.
        let mut events = Vec::new();
        for _ in 0..crate::time::TICKS_PER_SECOND {
            crate::step(&mut s, &[], &mut events);
        }
        let hs = s.sea.significant_height();
        let scale = local.scale_at(far);
        assert!((unit_significant_height(&s, ids[1]) - hs * scale).abs() < 0.02 * hs);
        assert_eq!(
            unit_sea_state(&s, ids[1]),
            Some(crate::sea::douglas_sea_state(unit_significant_height(
                &s, ids[1]
            )))
        );
        assert!((unit_significant_height(&s, ids[0]) - hs).abs() < 0.05 * hs);
        // No modelled sea: no sea state.
        assert_eq!(unit_sea_state(&SimState::new(3), UnitId(0)), None);
    }
}
