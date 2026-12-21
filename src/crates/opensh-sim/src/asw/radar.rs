//! Escort surface-search radar (owner: asw): ships with a dated `.sns` radar (`Type271`,
//! `Type286`, `TypeSG`...; `AI_Sensors.dat` `MaxRange`, `MinSurface`) look for a surfaced
//! boat, or a raised periscope head, at their detection rounds with the enemy's rule
//! (`sensors::detect`; `Sim.cfg [Radar]`)
//! within the set's range and its smallest echo (no radar horizon). Model in
//! `documentation/simulation/escorts/contacts-and-crews.md`, "Escorts and depth charges".

use glam::DVec3;

use crate::air::{RadarSet, radar_range};
use crate::sensors::acoustic::Fix;
use crate::state::{ClassParams, SimState, UnitId, UnitKind};
use crate::time::{DT, Tick};

/// Aerial height as a share of the mast height, for the weather's clutter. *Guess.*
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

/// Echo area (m²) of a boat above the water seen from `from` by a set whose band starts
/// `low` m above the sea, if any: surfaced or dived, the seen area of the eyes' rule
/// (`sensors::seen_area`: hull side, end and deck by the angle off her bow, the tower
/// stacked on her main box's top, the raised masts, each inside the band;
/// bow-on she shows her breadth only).
fn echo(state: &SimState, t: UnitId, from: DVec3, low: f64) -> Option<f64> {
    let ClassParams::Submarine(p) = &state.class_of(t).params else {
        return None;
    };
    let body = &state.bodies[t.index()];
    let shows = state.on_surface(t)
        || (p.keel_depth(body) <= p.depths.periscope
            && crate::sensors::periscope::exposure(state, t).is_some());
    if !shows {
        return None;
    }
    let area = crate::sensors::seen_area(state, t, from, low);
    (area > 0.0).then_some(area)
}

/// Radar range of `set` against an echo of `area` m²: no radar horizon limits it.
pub fn ship_radar_range(set: &RadarSet, area: f64) -> f64 {
    radar_range(set, area)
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
        // The sea figure (m; `sensors::detect::wave_figure`).
        let waves = crate::sensors::detect::wave_figure_of(sea_state);
        let band = crate::sensors::warning::Band::of_enemy_set(&set);
        // The set's own band's lower edge (`MinHeight`).
        let low = state
            .asw
            .library
            .as_ref()
            .and_then(|l| l.radar_low.get(&set.name.to_ascii_lowercase()).copied())
            .unwrap_or(0.0);
        let mut seen = std::mem::take(&mut state.scratch.asw.seen);
        seen.clear();
        for t in state.live_ids() {
            let ti = &state.units[t.index()];
            if !ti.alive || ti.kind != UnitKind::Submarine || !super::hostile_units(state, me, t) {
                continue;
            }
            let Some(area) = echo(state, t, from, low) else {
                continue;
            };
            let b = &state.bodies[t.index()];
            let d = b.position - from;
            let range = d.x.hypot(d.z);
            let area = clutter.through(band, area, range, aerial);
            // The limits: the set's range, no horizon; only the area beyond its
            // smallest echo counts, and one not exceeding it gives no chance.
            if range > set.max_range || area <= set.min_surface {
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
            // A boat the set does not hold is found faster near where the hunt reckons it is.
            let held = state.asw.rows[i]
                .radar_tracks
                .iter()
                .any(|k| k.target == t && k.held);
            let rate = if held {
                rate
            } else {
                rate * super::escort::regain_factor(state, me, t)
            };
            // Any other sensor of the ship holding the boat helps: her lookouts, her
            // hydrophone or her sonar.
            let a = &state.sensors.acoustic;
            let helped =
                state.sensors.holds(me, t) || a.hears(me, t) || a.sonar_fix(me, t).is_some();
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
        // A contact the set no longer renews is kept only the 3 s grace
        // (`Contacts.cfg`'s decay times are
        // the player's map contacts'; `sensors::grace` drops it sooner once another sensor
        // has the boat in a later round).
        row.radar_tracks.retain(|k| {
            tick.0.saturating_sub(k.last_seen.0) as f64 * DT < crate::sensors::detect::CONTACT_GRACE
        });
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
    fn the_echo_limits_the_range_and_no_horizon_does() {
        let set = RadarSet {
            name: "Type271".into(),
            max_range: 10_000.0,
            min_surface: 0.3,
        };
        // A surfaced boat (67 m × 2.5 m): the full range, whatever the aerial's height
        // (no horizon).
        let surfaced = ship_radar_range(&set, 167.0);
        assert!((surfaced - 10_000.0).abs() < 1.0, "{surfaced}");
        // A periscope head is below this set's smallest echo.
        assert_eq!(
            ship_radar_range(&set, crate::sensors::radar::PERISCOPE_ECHO),
            0.0
        );
    }

    /// The share of `n` seeds in which an escort's radar finds a surfaced boat 9 km off in
    /// one round, with or without her lookouts holding the boat.
    fn found(seen: bool, side: crate::state::Side, offender: bool, n: u64) -> f64 {
        use crate::physics::SubmarineParams;
        use crate::state::{Body, Side, UnitClass};
        let mut count = 0;
        for seed in 0..n {
            let mut state = SimState::new(seed);
            let escort_class = state.add_class(crate::asw::stand_in_escort_class());
            let boat_class = state.add_class(UnitClass {
                name: "boat".into(),
                model: String::new(),
                params: ClassParams::Submarine(SubmarineParams::default()),
            });
            let mut spawn = |kind, side, class, player, z: f64| {
                let body = Body {
                    position: DVec3::new(0.0, 0.0, z),
                    heading: std::f64::consts::FRAC_PI_2,
                    ..Body::default()
                };
                state.spawn("u", kind, side, class, player, body)
            };
            let escort = spawn(UnitKind::Ship, side, escort_class, false, 0.0);
            let boat = spawn(UnitKind::Submarine, Side::Axis, boat_class, true, -9000.0);
            state.detail.set_force_full(true);
            state.asw.rows[escort.index()].radar = Some(RadarSet {
                name: "Type271".into(),
                max_range: 10_000.0,
                min_surface: 0.3,
            });
            if seen {
                state.sensors.force_hold(escort, boat);
            }
            if offender {
                state.asw.offenders.push((boat, Tick(1000)));
            }
            state.sensors.rounds.begin(seed, escort, state.tick, false);
            sweep(&mut state);
            count += u32::from(fix(&state, escort, boat).is_some());
        }
        f64::from(count) / n as f64
    }

    #[test]
    fn a_lookouts_sighting_helps_the_radar() {
        use crate::state::Side;
        let alone = found(false, Side::Allies, false, 200);
        let helped = found(true, Side::Allies, false, 200);
        assert!(alone < 0.1, "alone {alone}");
        assert!(
            helped > 0.5 && helped > 10.0 * alone,
            "helped {helped}, alone {alone}"
        );
    }

    #[test]
    fn a_neutral_escorts_radar_looks_for_a_boat_that_attacked_neutrals() {
        use crate::state::Side;
        assert_eq!(found(true, Side::Neutral, false, 20), 0.0, "at peace");
        assert!(found(true, Side::Neutral, true, 20) > 0.5);
    }
}
