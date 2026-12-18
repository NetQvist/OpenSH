//! Escort surface-search radar (owner: asw): ships with a dated `.sns` radar (`Type271`,
//! `Type286`, `TypeSG`...; `AI_Sensors.dat` `MaxRange`, `MinSurface`) look for a surfaced
//! boat, or a raised periscope head, at their detection rounds with the enemy's rule
//! (`sensors::detect`; `Sim.cfg [Radar]`; twoteam/ai_escorts_spec_two_team.md 2.1–2.6 (A))
//! within the set's range, its smallest echo and the radar horizon. Model in
//! `documentation/simulation/escorts.md`, "Escorts and depth charges".

use glam::DVec3;

use crate::air::{RadarSet, radar_range};
use crate::sensors::acoustic::{Fix, hostile};
use crate::state::{ClassParams, SimState, UnitId, UnitKind};
use crate::time::{DT, Tick};

/// Visible height of a surfaced boat (m; as `sensors` and `air`).
const BOAT_HEIGHT: f64 = 2.5;
/// Radar horizon per square root of height (m per √m, 4/3 earth radius; as `air`).
const RADAR_HORIZON: f64 = 4120.0;
/// Aerial height as a share of the mast height. *Guess.*
const AERIAL_SHARE: f64 = 0.8;
/// Aerial height without a mast in the data (m). *Guess.*
const DEFAULT_AERIAL: f64 = 15.0;

/// One radar track.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(crate) struct RadarTrack {
    pub(crate) target: UnitId,
    pub(crate) progress: f64,
    pub(crate) held: bool,
    pub(crate) last_seen: Tick,
    pub(crate) position: DVec3,
    pub(crate) velocity: DVec3,
}

/// Echo area (m²) and height (m) of a boat above the water seen from `from`, if any: a
/// surfaced boat her length × [`BOAT_HEIGHT`]; a dived one her raised masts (and a tower
/// breaking the waves) by the seen area of the eyes' rule (`sensors::seen_area`;
/// twoteam/ai_escorts_spec_two_team.md 2.4 "The seen area", 2.14 (A): the radar's band
/// starts at the surface).
fn echo(state: &SimState, t: UnitId, from: DVec3) -> Option<(f64, f64)> {
    let ClassParams::Submarine(p) = &state.class_of(t).params else {
        return None;
    };
    let body = &state.bodies[t.index()];
    if crate::physics::SubmarineParams::surfaced(body) {
        Some((p.ship.hull.length * BOAT_HEIGHT, BOAT_HEIGHT))
    } else if p.keel_depth(body) <= p.depths.periscope
        && let Some((_, _, top)) = crate::sensors::periscope::exposure(state, t)
    {
        let area = crate::sensors::seen_area(state, t, from, 0.0);
        (area > 0.0).then_some((area, top))
    } else {
        None
    }
}

/// Radar range of `set` on an aerial `aerial` m high against an echo (area, height).
pub fn ship_radar_range(set: &RadarSet, aerial: f64, area: f64, height: f64) -> f64 {
    let horizon = RADAR_HORIZON * (aerial.max(0.0).sqrt() + height.max(0.0).sqrt());
    radar_range(set, area).min(horizon)
}

/// Sweeps the escorts' radars at their detection rounds (before they decide).
pub(crate) fn sweep(state: &mut SimState) {
    let tick = state.tick;
    let rows = state.asw.rows.len();
    let family = state.sensors.radar.family;
    let keys = crate::sensors::detect::AiKeys {
        detection_time: family.detection_time,
        sensitivity: family.sensitivity,
        waves: family.sim_waves,
        surface: family.surface,
        ..Default::default()
    };
    // A removed unit (not alive) sweeps nothing.
    for i in state.live_ids().map(|id| id.index()).filter(|&i| i < rows) {
        let me = UnitId(i as u32);
        let Some(round) = state.sensors.rounds.round(me, tick) else {
            continue;
        };
        let Some(set) = state.asw.rows[i].radar.clone() else {
            continue;
        };
        let info = &state.units[i];
        if !info.alive || info.player || !state.detail.full(me) {
            continue;
        }
        let aerial = match &state.class_of(me).params {
            ClassParams::Ship(p) => p.mast.map_or(DEFAULT_AERIAL, |m| m * AERIAL_SHARE),
            _ => DEFAULT_AERIAL,
        };
        let from = state.bodies[i].position;
        // The weather's clutter at the escort (`sensors::clutter`).
        let clutter = crate::sensors::clutter::at_unit(state, me, from);
        let sea_state = crate::weather::local_sea::unit_sea_state(state, me)
            .unwrap_or(state.sensors.environment.sea_state);
        // The wave figure (twoteam/ai_escorts_spec_two_team.md 2.4 (A)).
        let waves = crate::sensors::detect::wave_figure(
            crate::sensors::detect::significant_height_of(sea_state),
            state.sea.config().amplitude,
        );
        let band = crate::sensors::warning::Band::of_enemy_set(&set);
        let mut seen = std::mem::take(&mut state.scratch.asw.seen);
        seen.clear();
        for t in state.live_ids() {
            let ti = &state.units[t.index()];
            if !ti.alive || ti.kind != UnitKind::Submarine || !hostile(info.side, ti.side) {
                continue;
            }
            let Some((area, height)) = echo(state, t, from) else {
                continue;
            };
            let b = &state.bodies[t.index()];
            let d = b.position - from;
            let range = d.x.hypot(d.z);
            let area = clutter.through(band, area, range, aerial);
            // The limits (2.2 (A)): the set's range, the horizon; only the area beyond its
            // smallest echo counts, and one not exceeding it gives no chance (2.4 (A)).
            let horizon = RADAR_HORIZON * (aerial.max(0.0).sqrt() + height.max(0.0).sqrt());
            if range > set.max_range.min(horizon) || area <= set.min_surface {
                continue;
            }
            let look = crate::sensors::detect::AiLook {
                distance: range,
                band: (0.0, set.max_range),
                visibility: f64::INFINITY,
                light: 1.0,
                waves,
                area,
                min_surface: set.min_surface,
                target_speed: 0.0,
                own_speed: 0.0,
                noise: 1.0,
            };
            let s = keys.sensitivity;
            let rate = crate::sensors::detect::ai_rate(
                crate::sensors::detect::ai_strength(&keys, s, &look) * clutter.range_factor(band),
                s,
                keys.detection_time,
            );
            // Another sensor of the ship holding the boat helps (2.6 (A)).
            let a = &state.sensors.acoustic;
            let helped = a.hears(me, t) || a.sonar_fix(me, t).is_some();
            seen.push((t, rate, helped, b.position, b.forward() * b.speed));
        }
        let seed = state.seed;
        let row = &mut state.asw.rows[i];
        for &(t, rate, helped, position, velocity) in seen.iter() {
            use crate::sensors::detect::Known;
            let held = row.radar_tracks.iter().any(|k| k.target == t && k.held);
            let known = match (held, helped) {
                (true, _) => Known::Own,
                (false, true) => Known::Helped,
                _ => Known::No,
            };
            let chance = crate::sensors::detect::look_chance(rate, known, Some(round));
            let draw =
                crate::sensors::detect::draw(seed, tick, me, t, crate::sensors::detect::RADAR);
            if draw.partial_cmp(&chance) != Some(std::cmp::Ordering::Less) {
                continue;
            }
            match row.radar_tracks.iter_mut().find(|k| k.target == t) {
                Some(k) => {
                    k.held = true;
                    k.last_seen = tick;
                    k.position = position;
                    k.velocity = velocity;
                }
                None => row.radar_tracks.push(RadarTrack {
                    target: t,
                    progress: 0.0,
                    held: true,
                    last_seen: tick,
                    position,
                    velocity,
                }),
            }
        }
        // A contact the set no longer renews is kept the precise-contact decay time.
        row.radar_tracks
            .retain(|k| tick.0.saturating_sub(k.last_seen.0) as f64 * DT <= family.contact_decay);
        state.scratch.asw.seen = seen;
    }
}

/// The radar fix of `target` held by escort `id`.
pub(crate) fn fix(state: &SimState, id: UnitId, target: UnitId) -> Option<Fix> {
    let row = state.asw.rows.get(id.index())?;
    row.radar_tracks
        .iter()
        .find(|k| k.target == target && k.held)
        .map(|k| Fix {
            position: k.position,
            velocity: k.velocity,
            at: k.last_seen,
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn horizon_and_echo_limit_the_range() {
        let set = RadarSet {
            name: "Type271".into(),
            max_range: 10_000.0,
            min_surface: 0.3,
        };
        // A surfaced boat (67 m × 2.5 m): full range, capped by the horizon.
        let surfaced = ship_radar_range(&set, 16.0, 167.0, 2.5);
        assert!((surfaced - 10_000.0).abs() < 1.0, "{surfaced}");
        let low = ship_radar_range(&set, 1.0, 167.0, 0.0);
        assert!((low - 4120.0).abs() < 1.0, "{low}");
        // A periscope head is below this set's smallest echo.
        assert_eq!(
            ship_radar_range(&set, 16.0, crate::air::PERISCOPE_ECHO, 1.0),
            0.0
        );
    }
}
