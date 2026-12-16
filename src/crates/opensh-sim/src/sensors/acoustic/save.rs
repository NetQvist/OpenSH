//! Patrol-save of the hydrophone and sonar tables (ADR 0021; `crate::save`).
//!
//! Saved: whether each sonar is pinging and each boat running silent, the hydrophone and
//! sonar tracks, the water disturbances, the last ping and ping-report ticks, the sound reports, the
//! manual pings and what the player's hydrophone hears this tick (`heard`; a save without
//! it loads as nothing heard).
//!
//! Left out: the constants (`config`: from the data) and the sets (`hydrophones`,
//! `sonars`: made at spawn and fitted again by the scenario's equipping).

use opensh_save::persist::{join, parse_key};
use opensh_save::{DocSection, Persist, SaveError, persist_enum};

use super::*;

persist_enum!(SpeedClass {
    Stationary,
    Slow,
    Medium,
    Fast,
    VeryFast,
});
persist_enum!(RangeClass {
    Short,
    Medium,
    Long,
});

opensh_save::persist_struct!(HydrophoneSignal {
    target,
    bearing,
    range,
    reach,
});

impl Persist for AcousticState {
    fn save(&self, s: &mut DocSection, key: &str) {
        let k = |f: &str| join(key, f);
        self.sonar_active.save(s, &k("sonar_active"));
        self.silent.save(s, &k("silent"));
        self.hydro.save(s, &k("hydro"));
        self.sonar.save(s, &k("sonar"));
        self.disturbances.save(s, &k("disturbances"));
        self.last_pinged.save(s, &k("last_pinged"));
        let reports = k("reports");
        s.set(&join(&reports, "n"), self.reports.len());
        for (i, ((a, b), (speed, closing, range, at))) in self.reports.iter().enumerate() {
            let at_key = join(&reports, &i.to_string());
            a.save(s, &join(&at_key, "listener"));
            b.save(s, &join(&at_key, "target"));
            speed.save(s, &join(&at_key, "speed"));
            closing.save(s, &join(&at_key, "closing"));
            range.save(s, &join(&at_key, "range"));
            at.save(s, &join(&at_key, "at"));
        }
        self.pings.save(s, &k("pings"));
        self.heard.save(s, &k("heard"));
        // The other player boats' (multiplayer only: a single-player save is unchanged).
        if !self.heard_others.is_empty() {
            let (boats, signals): (Vec<UnitId>, Vec<HydrophoneSignal>) =
                self.heard_others.iter().copied().unzip();
            boats
                .iter()
                .map(|b| b.0)
                .collect::<Vec<u32>>()
                .save(s, &k("heard_others_boat"));
            signals.save(s, &k("heard_others"));
        }
        self.last_ping.save(s, &k("last_ping"));
    }

    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        let k = |f: &str| join(key, f);
        self.sonar_active.load(s, &k("sonar_active"))?;
        self.silent.load(s, &k("silent"))?;
        self.hydro.load(s, &k("hydro"))?;
        self.sonar.load(s, &k("sonar"))?;
        self.disturbances.load(s, &k("disturbances"))?;
        self.last_pinged.load(s, &k("last_pinged"))?;
        let reports = k("reports");
        let n: usize = parse_key(s, &join(&reports, "n"))?;
        self.reports.clear();
        for i in 0..n {
            let at_key = join(&reports, &i.to_string());
            let (mut a, mut b) = (0u32, 0u32);
            let (mut speed, mut closing, mut range, mut at) =
                (SpeedClass::Stationary, false, RangeClass::Short, Tick(0));
            a.load(s, &join(&at_key, "listener"))?;
            b.load(s, &join(&at_key, "target"))?;
            speed.load(s, &join(&at_key, "speed"))?;
            closing.load(s, &join(&at_key, "closing"))?;
            range.load(s, &join(&at_key, "range"))?;
            at.load(s, &join(&at_key, "at"))?;
            self.reports.insert((a, b), (speed, closing, range, at));
        }
        self.pings.load(s, &k("pings"))?;
        // Saves before `heard` was kept: nothing heard until the next tick.
        self.heard.clear();
        if s.get(&join(&k("heard"), "n")).is_some() {
            self.heard.load(s, &k("heard"))?;
        }
        self.heard_others.clear();
        if s.get(&join(&k("heard_others"), "n")).is_some() {
            let mut boats: Vec<u32> = Vec::new();
            let mut signals: Vec<HydrophoneSignal> = Vec::new();
            boats.load(s, &k("heard_others_boat"))?;
            signals.load(s, &k("heard_others"))?;
            self.heard_others = boats.into_iter().map(UnitId).zip(signals).collect();
        }
        // Saves before the pings were timed: each pinging sonar pings again at once.
        self.last_ping = vec![None; self.last_pinged.len()];
        if s.get(&join(&k("last_ping"), "n")).is_some() {
            self.last_ping.load(s, &k("last_ping"))?;
        }
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)]
mod tests {
    use super::*;
    use crate::save::round_trip;

    #[test]
    fn acoustic_state_round_trips() {
        let mut a = AcousticState::default();
        a.sonar_active = vec![false, true];
        a.silent = vec![true, false];
        let t = Track {
            held: true,
            last_seen: Tick(3),
            last_position: DVec3::new(1.0, 2.0, 3.0),
            ..Track::default()
        };
        a.hydro = vec![vec![t], Vec::new()].into();
        a.sonar = vec![Vec::new(), vec![Track::default(), t]].into();
        a.disturbances = vec![(DVec3::new(5.0, -30.0, 9.0), Tick(100))];
        a.last_pinged = vec![None, Some(Tick(42))];
        a.last_ping = vec![Some(Tick(40)), None];
        a.reports
            .insert((1, 0), (SpeedClass::Fast, true, RangeClass::Long, Tick(8)));
        a.reports.insert(
            (0, 1),
            (SpeedClass::Slow, false, RangeClass::Short, Tick(9)),
        );
        a.pings.insert((0, 1), 3);
        a.heard = vec![HydrophoneSignal {
            target: UnitId(2),
            bearing: 1.5,
            range: 4000.0,
            reach: 6000.0,
        }];
        let mut b = AcousticState::default();
        assert_eq!(round_trip(&a, &mut b).unwrap(), None);
    }
}
