//! The enemy contact's 3 s grace (twoteam/ai_escorts_spec_two_team.md 2.8, "The 3 s grace"
//! (A); answers_round9_sensors confA1 AI 2.8 / 2.9 and sonarsurface AI 2.2 (A)): the grace
//! belongs to the contact, not to one sensor. Each enemy sensor keeps its own catch only
//! [`detect::CONTACT_GRACE`] after it (the eyes, the hydrophone, the sonar and the radar
//! alike), which serves a round in which no sensor has the boat; in a round in which any
//! sensor has her, only that round's catches count, so this pass drops at once every other
//! sensor's contact on her whose last catch came in an earlier round. Part of [`super`].

use super::*;

/// After every sensor of the enemy units with a round this tick has looked (the radars in
/// `asw` earlier in the tick): for each boat or unit one of them caught this round, the
/// contacts of its other sensors from earlier rounds are dropped.
pub(super) fn update(state: &mut SimState, events: &mut Vec<SimEvent>) {
    let tick = state.tick;
    let observers: Vec<UnitId> = state
        .live_ids()
        .filter(|&id| {
            let u = &state.units[id.index()];
            !u.player && state.sensors.rounds.round(id, tick).is_some()
        })
        .collect();
    for o in observers {
        // Every target some sensor holds, with that sensor's last catch.
        let mut held: Vec<(UnitId, Tick)> = state.sensors.acoustic.held_catches(o);
        if let Some(row) = state.sensors.tracks.row(o.index()) {
            held.extend(
                row.iter()
                    .filter(|(_, k)| k.held)
                    .map(|(j, k)| (UnitId(j as u32), k.last_seen)),
            );
        }
        if let Some(r) = state.asw.rows.get(o.index()) {
            held.extend(
                r.radar_tracks
                    .iter()
                    .filter(|k| k.held)
                    .map(|k| (k.target, k.last_seen)),
            );
        }
        // The targets caught this round.
        let mut caught: Vec<UnitId> = held
            .iter()
            .filter(|&&(_, at)| at >= tick)
            .map(|&(t, _)| t)
            .collect();
        caught.sort_unstable_by_key(|t| t.0);
        caught.dedup();
        for t in caught {
            if !held.iter().any(|&(k, at)| k == t && at < tick) {
                continue;
            }
            state.sensors.acoustic.drop_older(o, t, tick);
            let eyes = state
                .sensors
                .tracks
                .get(o.index(), t.index())
                .is_some_and(|k| k.held && k.last_seen < tick);
            if eyes {
                let track = state.sensors.tracks.track_mut(o.index(), t.index());
                track.held = false;
                track.in_view = false;
                track.lost_at = Some(tick);
                events.push(SimEvent {
                    tick,
                    kind: SimEventKind::ContactLost {
                        observer: o,
                        target: t,
                    },
                });
            }
            if let Some(r) = state.asw.rows.get_mut(o.index()) {
                r.radar_tracks
                    .retain(|k| !(k.target == t && k.held && k.last_seen < tick));
            }
        }
    }
}
