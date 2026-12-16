//! What the gun stations show: each mount's loading and the stations' views.

use super::*;

impl Mount {
    /// (rounds ready, loading 0..1) for the gun page.
    pub(super) fn load_state(&self) -> (u32, f32) {
        if self.cooldown <= 0.0 {
            return (self.in_clip, 1.0);
        }
        let interval = self.gun.round_interval.max(1e-3);
        // Within a clip the wait is at most one round interval; longer is a reload.
        let reloading = self.cooldown > interval + 1e-6;
        let total = if !reloading {
            interval
        } else if self.gun.clip <= 1 {
            self.gun.reload.max(interval)
        } else {
            interval + self.gun.reload
        };
        let loaded = (1.0 - self.cooldown / total.max(1e-3)).clamp(0.0, 1.0) as f32;
        (if reloading { 0 } else { self.in_clip }, loaded)
    }
}

/// The player's gun stations (empty without mounts).
pub fn station_views(state: &SimState, id: UnitId) -> Vec<StationView> {
    let Some(row) = state.guns.rows.get(id.index()) else {
        return Vec::new();
    };
    [GunStation::Deck, GunStation::Flak]
        .into_iter()
        .filter(|s| row.mounts.iter().any(|m| m.station == *s))
        .map(|s| {
            let mounts: Vec<&Mount> = row.mounts.iter().filter(|m| m.station == s).collect();
            let mut rounds: Vec<(AmmoKind, u32)> = Vec::new();
            for m in &mounts {
                for (slot, left) in m.gun.ammo.iter().zip(&m.ammo) {
                    match rounds.iter_mut().find(|(k, _)| *k == slot.kind) {
                        Some((_, n)) => *n += left,
                        None => rounds.push((slot.kind, *left)),
                    }
                }
            }
            rounds.sort();
            let (clip, loaded) = mounts.first().map_or((0, 0.0), |m| m.load_state());
            StationView {
                station: s,
                guns: mounts.iter().map(|m| m.gun.name.clone()).collect(),
                manned: manned(state, id, s),
                ready: usable(state, id, s),
                mode: row.mode[s.index()],
                target: row.ordered[s.index()],
                ammo: row.ammo[s.index()],
                range: row.laid[s.index()],
                engage: row.engage[s.index()],
                aim: row.aim[s.index()],
                air: row.air,
                rounds,
                firing: mounts
                    .iter()
                    .any(|m| m.target.is_some() && state.tick.0 >= m.laid_at.0)
                    || row.hand[s.index()].is_some_and(|h| state.tick.0 < h.trigger.0),
                clip,
                loaded,
                mounts: hand::poses(row, s),
            }
        })
        .collect()
}
