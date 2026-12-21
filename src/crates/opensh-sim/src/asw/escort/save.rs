//! Patrol-save of the escort rows (part of `asw/save.rs`): mode and mode clock, the
//! contact hunted (target, datum, velocity, depth, fix time), the attack run and its
//! phase, runs started, the last course and speed, partner, the lead, the hedgehog clock
//! and salvos, star shells, any pending salvo, the alarm point, an alarm and an aircraft's
//! passed-on contact on their way, the radar tracks, the launchers (ammunition) with the
//! K-guns' reloads, whether the ship has been damaged, the crew skill, the plan's clock, the
//! night sweep's points and the boat its own sensors held at the last tick, whether a run is
//! committed and a reacquiring escort draws off, the racks' stick of the run and whether it
//! is its attack plan's listener.
//!
//! Left out: the radar set and the eyes (`Escort::radar`, `Escort::eye`, from the data)
//! and the spiral's last rudder (ordered again). The launchers load as saved, whatever the
//! rebuilt fit has.
//! Keys a save lacks take the defaults of a new escort; unknown keys are ignored.

use glam::DVec3;

use super::{Escort, Run};
use crate::asw::radar::RadarTrack;
use crate::state::UnitId;
use crate::time::Tick;

impl Escort {
    /// The defaults of a saved escort's missing keys (no launchers).
    pub(crate) fn blank() -> Self {
        Self::new(Vec::new())
    }
}

impl Default for Run {
    fn default() -> Self {
        Self {
            aim: DVec3::ZERO,
            dropped: 0,
            hedgehog: false,
            slot: 0,
            slots: 0,
            spacing: 0.0,
        }
    }
}

impl Default for RadarTrack {
    fn default() -> Self {
        Self {
            target: UnitId(0),
            progress: 0.0,
            held: false,
            last_seen: Tick(0),
            position: DVec3::ZERO,
            velocity: DVec3::ZERO,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{EscortMode, Launcher, Phase};
    use super::*;
    use crate::save::round_trip;

    #[test]
    fn saved_launchers_replace_the_rebuilt_fit() {
        let mut a = Escort::new(vec![Launcher::stock_rack(), Launcher::stock_thrower()]);
        a.launchers[1].ammo = 7;
        let saved = opensh_save::to_value(&a);
        let mut b = Escort::new(vec![Launcher::stock_rack()]);
        opensh_save::load_into(&mut b, &saved).unwrap();
        assert_eq!(b.launchers, a.launchers);
    }

    #[test]
    fn hunting_escort_round_trips() {
        let fresh = || Escort::new(vec![Launcher::stock_rack(), Launcher::stock_thrower()]);
        let mut a = fresh();
        a.launchers[0].ammo = 31;
        a.mode = EscortMode::Search;
        a.target = Some(UnitId(4));
        a.datum = DVec3::new(10.5, 0.0, -20.25);
        a.depth = Some(88.0);
        a.fix_at = Some(Tick(120));
        a.run = Some(Run {
            dropped: 3,
            aim: DVec3::new(5.0, 0.0, -7.0),
            ..Run::default()
        });
        a.phase = Phase::Opening(DVec3::new(1.0, 0.0, 2.0), 300.0);
        a.partner = Some(UnitId(2));
        a.lead = true;
        a.alarm = Some(DVec3::X);
        a.queued_alarm = Some((Tick(400), DVec3::Z));
        a.queued_contact = Some(super::super::share::PassedContact {
            due: Tick(410),
            boat: UnitId(4),
            fix: DVec3::new(100.0, 0.0, -50.0),
            velocity: DVec3::X,
        });
        a.radar_tracks = vec![RadarTrack::default()];
        a.pending_salvo = Some((DVec3::new(1.0, 2.0, 3.0), Launcher::stock_thrower()));
        a.reloads = vec![Tick(0), Tick(77)];
        a.damaged = true;
        a.listener = true;
        let mut b = fresh();
        assert_eq!(round_trip(&a, &mut b).unwrap(), None);
    }
}
