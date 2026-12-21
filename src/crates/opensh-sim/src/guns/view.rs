//! What the gun stations show: each mount's loading and the stations' views; and what the
//! drawn guns show: each mount's last round and last finished reload ([`MountMotion`]).

use super::*;

/// When a mount last fired and last finished a reload (simulation ticks): the drawn gun's
/// barrel recoils from the round, the loader's reload clip starts at the reload's end. The
/// snapshot publishes it per mount ([`mount_motions`]); the renderer works the recoil and
/// the clip out as functions of its own time from these ticks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct MountMotion {
    /// The last round's tick (`None` before the first).
    pub shot: Option<Tick>,
    /// The tick the last reload finished (`None` before the first): the wait a reload
    /// starts (the gun's reload, with the crew's pause, a change of round kind's reload
    /// cycle) ran out. It runs down only while the mount is manned, laid and above the
    /// water, at the crew's rate (the mount's countdown), so damage and a slow crew
    /// stretch it.
    pub reloaded: Option<Tick>,
}

/// A mount's [`MountMotion`] and whether a reload's wait is running (saved with the mount).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(crate) struct MotionClock {
    motion: MountMotion,
    pub(super) reloading: bool,
    /// The wait running holds the reload cycle of a change of round kind
    /// ([`Mount::change_ammo`]).
    pub(super) changing: bool,
}

impl Mount {
    /// Runs the wait for the next round down by `by` seconds at `tick`; a reload whose
    /// wait runs out finishes then ([`MountMotion::reloaded`]).
    pub(super) fn count_down(&mut self, by: f64, tick: Tick) {
        self.cooldown -= by;
        if self.cooldown > 0.0 {
            return;
        }
        self.clock.changing = false;
        if self.clock.reloading {
            self.clock.reloading = false;
            self.clock.motion.reloaded = Some(tick);
        }
    }

    /// Counts a round fired at `tick` ([`MountMotion::shot`]).
    pub(super) fn note_round(&mut self, tick: Tick) {
        self.fired += 1;
        self.clock.motion.shot = Some(tick);
    }

    /// The mount's last round and last finished reload.
    pub fn motion(&self) -> MountMotion {
        self.clock.motion
    }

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

/// Every mount's [`MountMotion`] of unit `id`, in mount order (empty without mounts).
pub fn mount_motions(state: &SimState, id: UnitId) -> Vec<MountMotion> {
    state.guns.mounts(id).iter().map(Mount::motion).collect()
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A one-round-clip deck gun (4 s reload): the round is noted at its tick, the reload
    /// it starts finishes when its wait has run out at the crew's rate; rounds within a
    /// clip start none, a change of round kind does.
    #[test]
    fn rounds_and_finished_reloads_are_noted_at_their_ticks() {
        let mut m = Mount::new(Arc::new(GunParams::stand_in_deck_gun()));
        assert_eq!(m.motion(), MountMotion::default());
        m.note_round(Tick(100));
        after_round(&mut m, 0.0, false);
        assert_eq!(m.motion().shot, Some(Tick(100)));
        assert_eq!(m.fired, 1);
        // At full rate the 4 s run out after 80 ticks; at half rate after 160.
        let finish = |m: &mut Mount, from: u64, rate: f64| {
            (from + 1..from + 1000).find_map(|t| {
                m.count_down(DT * rate, Tick(t));
                m.motion().reloaded.filter(|r| r.0 == t)
            })
        };
        let at = finish(&mut m, 100, 1.0).expect("reloaded").0;
        assert!((180..=181).contains(&at), "{at}");
        m.note_round(Tick(200));
        after_round(&mut m, 0.0, false);
        let mut slow = m.clone();
        let at = finish(&mut slow, 200, 0.5).expect("reloaded").0;
        assert!((360..=361).contains(&at), "{at}");
        // A 20-round clip: the first round starts no reload.
        let mut flak = Mount::new(Arc::new(GunParams::stand_in_flak()));
        flak.note_round(Tick(5));
        after_round(&mut flak, 0.0, false);
        for t in 6..20 {
            flak.count_down(DT, Tick(t));
        }
        assert_eq!(flak.motion().reloaded, None);
        // A change of round kind loads anew: a reload cycle that finishes.
        flak.loaded_kind = Some(AmmoKind::ArmourPiercing);
        flak.change_ammo(AmmoKind::AntiAircraft);
        let at = finish(&mut flak, 20, 1.0).expect("reloaded");
        assert!(at.0 > 21, "{at:?}");
        assert_eq!(mount_motions(&SimState::new(1), UnitId(0)), Vec::new());
    }
}
