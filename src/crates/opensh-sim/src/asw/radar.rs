//! Escort surface-search radar (owner: asw): ships with a dated `.sns` radar (`Type271`,
//! `Type286`, `TypeSG`...; `AI_Sensors.dat` `MaxRange`, `MinSurface`) see a surfaced boat,
//! or a raised periscope head, out to the range of `air::radar_range` (the aircraft's radar
//! equation and constants) within the radar horizon. Model in
//! `documentation/simulation/escorts.md`, "Escorts and depth charges".

use glam::DVec3;

use crate::air::{PERISCOPE_ECHO, RadarSet, radar_range};
use crate::sensors::acoustic::{Fix, hostile};
use crate::state::{ClassParams, SimState, UnitId, UnitKind};
use crate::time::{DT, Tick};

/// Sweeps every this many ticks per escort (staggered by id).
const SWEEP_TICKS: u64 = 20;
/// Detection time at zero range (s), growing with range as the aircraft's. *Guess* (as
/// `air::RADAR_TIME`).
const RADAR_TIME: f64 = crate::air::RADAR_TIME;
/// A track not swept for this long is dropped (s). *Guess.*
const LOST_TIME: f64 = 30.0;
/// Visible height of a surfaced boat (m; as `sensors` and `air`).
const BOAT_HEIGHT: f64 = 2.5;
/// Radar horizon per square root of height (m per √m, 4/3 earth radius; as `air`).
const RADAR_HORIZON: f64 = 4120.0;
/// Aerial height as a share of the mast height. *Guess.*
const AERIAL_SHARE: f64 = 0.8;
/// Aerial height without a mast in the data (m). *Guess.*
const DEFAULT_AERIAL: f64 = 15.0;

/// One radar track.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct RadarTrack {
    pub(crate) target: UnitId,
    pub(crate) progress: f64,
    pub(crate) held: bool,
    pub(crate) last_seen: Tick,
    pub(crate) position: DVec3,
    pub(crate) velocity: DVec3,
}

/// Echo area (m²) and height (m) of a boat above the water, if any.
fn echo(state: &SimState, t: UnitId) -> Option<(f64, f64)> {
    let ClassParams::Submarine(p) = &state.class_of(t).params else {
        return None;
    };
    let body = &state.bodies[t.index()];
    if crate::physics::SubmarineParams::surfaced(body) {
        Some((p.ship.hull.length * BOAT_HEIGHT, BOAT_HEIGHT))
    } else if p.keel_depth(body) <= p.depths.periscope
        && crate::sensors::periscope::head_exposed(state, t)
    {
        Some((PERISCOPE_ECHO, 1.0))
    } else {
        None
    }
}

/// Radar range of `set` on an aerial `aerial` m high against an echo (area, height).
pub fn ship_radar_range(set: &RadarSet, aerial: f64, area: f64, height: f64) -> f64 {
    let horizon = RADAR_HORIZON * (aerial.max(0.0).sqrt() + height.max(0.0).sqrt());
    radar_range(set, area).min(horizon)
}

/// Sweeps the escorts' radars (before they decide).
pub(crate) fn sweep(state: &mut SimState) {
    let tick = state.tick;
    let rows = state.asw.rows.len();
    // A removed unit (not alive) sweeps nothing.
    for i in state.live_ids().map(|id| id.index()).filter(|&i| i < rows) {
        if !(tick.0 + i as u64).is_multiple_of(SWEEP_TICKS) {
            continue;
        }
        let Some(set) = state.asw.rows[i].radar.clone() else {
            continue;
        };
        let me = UnitId(i as u32);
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
        let band = crate::sensors::warning::Band::of_enemy_set(&set);
        let mut seen = std::mem::take(&mut state.scratch.asw.seen);
        seen.clear();
        for t in state.live_ids() {
            let ti = &state.units[t.index()];
            if !ti.alive || ti.kind != UnitKind::Submarine || !hostile(info.side, ti.side) {
                continue;
            }
            let Some((area, height)) = echo(state, t) else {
                continue;
            };
            let b = &state.bodies[t.index()];
            let d = b.position - from;
            let range = d.x.hypot(d.z);
            let area = clutter.through(band, area, range, aerial);
            let r = ship_radar_range(&set, aerial, area, height) * clutter.range_factor(band);
            if r > 0.0 && range <= r {
                seen.push((
                    t,
                    RADAR_TIME * (1.0 + range / r),
                    b.position,
                    b.forward() * b.speed,
                ));
            }
        }
        let row = &mut state.asw.rows[i];
        let step = SWEEP_TICKS as f64 * DT;
        for &(t, time, position, velocity) in seen.iter() {
            match row.radar_tracks.iter_mut().find(|k| k.target == t) {
                Some(k) => {
                    k.progress = (k.progress + step / time).min(1.0);
                    k.held |= k.progress >= 1.0;
                    k.last_seen = tick;
                    k.position = position;
                    k.velocity = velocity;
                }
                None => row.radar_tracks.push(RadarTrack {
                    target: t,
                    progress: step / time,
                    held: step / time >= 1.0,
                    last_seen: tick,
                    position,
                    velocity,
                }),
            }
        }
        row.radar_tracks
            .retain(|k| tick.0.saturating_sub(k.last_seen.0) as f64 * DT <= LOST_TIME);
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
        assert_eq!(ship_radar_range(&set, 16.0, PERISCOPE_ECHO, 1.0), 0.0);
    }
}
