//! The weather limit for work on deck: manning the guns and moving torpedoes between the
//! deck containers and the rooms (`weapons::stores`).
//!
//! Each boat's `.cfg` has `[Properties] StormConditions=<max wind m/s>,<max rain 0..1>`
//! *(data: stock 7, 0.1 on every boat; OAE 7–13; GWX 8–13; the data's own comment names the
//! two values, and the sets' readme calls them the boats' storm parameters)*. Reading:
//! above that wind the crew will not man the guns ("Cannot man the deck gun! Sea is too
//! rough, sir!", string 712; the observer, 2026-12-12, from play: one cutoff, no gradual
//! penalty) and no deck work is done *(Likely for the guns, guess for deck transfers)*.
//! Both read the weather at the boat (`crate::weather`, by position): its wind, not the
//! sea's lagging one, and its precipitation intensity against the rain value. Without the
//! data or any wind the old rule applies: WMO sea state 4 and above
//! ([`super::GUN_SEA_LIMIT`]).

use opensh_formats::ini::{Comments, Ini};
use opensh_vfs::Vfs;

use crate::state::{SimState, UnitId};

/// A boat's storm limit (`StormConditions`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StormLimit {
    /// Highest wind (m/s) at which men work on deck.
    pub max_wind: f64,
    /// Highest precipitation intensity, 0..1 (the weather's, at the boat).
    pub max_rain: f64,
}

impl StormLimit {
    /// Parses `<wind>,<rain>` (the comment already stripped).
    pub fn parse(value: &str) -> Option<Self> {
        let mut parts = value.split(',').map(|s| s.trim().parse::<f64>());
        let max_wind = parts.next()?.ok()?;
        let max_rain = parts.next().and_then(Result::ok).unwrap_or(1.0);
        (max_wind.is_finite() && max_wind >= 0.0).then_some(Self { max_wind, max_rain })
    }
}

/// Reads the storm limit from the `.cfg` beside a unit's model (`<folder>/<name>.dat` →
/// `<name>.cfg`); `None` (logged) if missing.
pub fn load_storm_limit(vfs: &Vfs, model: &str) -> Option<StormLimit> {
    let stem = model.rsplit_once('.').map_or(model, |(s, _)| s);
    let path = format!("{stem}.cfg");
    let bytes = vfs.read(&path).ok()?;
    let ini = Ini::parse(&bytes, Comments::Inline);
    let limit = ini
        .get("Properties", "StormConditions")
        .and_then(StormLimit::parse);
    if limit.is_none() {
        tracing::debug!(%path, "no StormConditions; the sea-state rule applies");
    }
    limit
}

/// The storm limit of a unit, if its data has one.
pub fn storm_limit(state: &SimState, id: UnitId) -> Option<StormLimit> {
    state.guns.rows.get(id.index())?.storm
}

impl super::GunState {
    /// Sets a unit's storm limit (tests, mods; [`super::equip`] reads it from the data).
    pub fn set_storm_limit(&mut self, id: UnitId, limit: Option<StormLimit>) {
        if let Some(r) = self.rows.get_mut(id.index()) {
            r.storm = limit;
        }
    }
}

/// Whether the weather at the boat is above its storm limit: the wind there (the
/// weather's own, `weather::wind_at`, else the modelled sea's) above the limit's wind, or
/// the rain there above its rain. `None` without the limit or any wind.
pub fn deck_too_rough(state: &SimState, id: UnitId) -> Option<bool> {
    let limit = storm_limit(state, id)?;
    let at = state.bodies.get(id.index())?.position;
    let wind = crate::weather::wind_at(state, at)?;
    let rain = crate::weather::conditions_at(state, at).map_or(0.0, |c| c.precip_intensity);
    Some(wind > limit.max_wind || rain > limit.max_rain)
}

/// Whether the crew refuses to man the guns: the wind above the boat's storm limit, else
/// (no data) a sea of WMO state [`super::GUN_SEA_LIMIT`] or more.
pub fn guns_too_rough(state: &SimState, id: UnitId) -> bool {
    deck_too_rough(state, id).unwrap_or_else(|| super::sea_state(state) >= super::GUN_SEA_LIMIT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_storm_conditions() {
        let l = StormLimit::parse("7,0.1").unwrap();
        assert_eq!((l.max_wind, l.max_rain), (7.0, 0.1));
        assert_eq!(StormLimit::parse(" 13 , 0.6 ").unwrap().max_wind, 13.0);
        assert!(StormLimit::parse("x,1").is_none());
        assert_eq!(StormLimit::parse("9").unwrap().max_rain, 1.0);
    }
}
