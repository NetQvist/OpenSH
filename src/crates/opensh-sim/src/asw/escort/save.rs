//! Patrol-save of the escort rows (part of `asw/save.rs`): mode and mode clock, the
//! contact hunted (target, datum, velocity, depth, fix time), the attack run and its
//! phase, runs started, the last course and speed, partner, the lead, the hedgehog clock
//! and salvos, star shells, any pending salvo, the alarm point and an alarm on its way, the
//! radar tracks, the launchers (ammunition) with the K-guns' reloads, whether the ship has
//! been damaged, and the crew skill.
//!
//! Left out: the radar set and the eyes (`Escort::radar`, `Escort::eye`, from the data)
//! and the spiral's last rudder (ordered again). The launchers load as saved, whatever the rebuilt fit has. Saves of
//! the earlier escort model load: its direct-steering mode becomes an attack, keys it
//! wrote that this model lacks are ignored, keys this model added default.

use glam::DVec3;
use opensh_save::persist::{join, load_option_with, load_vec_with, raw, save_option, save_slice};
use opensh_save::{DocSection, Persist, SaveError, persist_struct};

use super::{Escort, EscortMode, Phase, Run};
use crate::asw::Launcher;
use crate::asw::radar::RadarTrack;
use crate::state::UnitId;
use crate::time::Tick;

impl Persist for EscortMode {
    const LEAF: bool = true;
    fn save(&self, s: &mut DocSection, key: &str) {
        s.set(
            key,
            match self {
                EscortMode::Patrol => "Patrol",
                EscortMode::Investigate => "Investigate",
                EscortMode::Attack => "Attack",
                EscortMode::Search => "Search",
            },
        );
    }

    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        *self = match raw(s, key)? {
            "Patrol" => EscortMode::Patrol,
            "Investigate" => EscortMode::Investigate,
            // The earlier model's direct steering onto a held contact is an attack now.
            "Attack" | "Direct" => EscortMode::Attack,
            "Search" => EscortMode::Search,
            other => return Err(s.bad(key, other)),
        };
        Ok(())
    }
}

impl Default for Run {
    fn default() -> Self {
        Self {
            aim: DVec3::ZERO,
            dropped: 0,
            hedgehog: false,
        }
    }
}

impl Persist for Run {
    fn save(&self, s: &mut DocSection, key: &str) {
        let k = |f: &str| join(key, f);
        self.aim.save(s, &k("aim"));
        self.dropped.save(s, &k("dropped"));
        self.hedgehog.save(s, &k("hedgehog"));
    }

    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        let k = |f: &str| join(key, f);
        self.aim.load(s, &k("aim"))?;
        self.dropped.load(s, &k("dropped"))?;
        // Added with the specification's runs; an earlier save's run has none. The racks'
        // and K-guns' clocks of earlier saves (`next_drop`, `next_throw`) are ignored: they
        // roll on random clocks now.
        load_if_present(&mut self.hedgehog, s, &k("hedgehog"))
    }
}

/// Loads `value` from `key` when the save has it; leaves it as it is otherwise.
fn load_if_present<T: Persist>(value: &mut T, s: &DocSection, key: &str) -> Result<(), SaveError> {
    if s.get(key).is_some() {
        value.load(s, key)?;
    }
    Ok(())
}

impl Persist for Phase {
    fn save(&self, s: &mut DocSection, key: &str) {
        match self {
            Phase::Approach => {
                s.set(key, "approach");
            }
            Phase::Opening(point, distance) => {
                s.set(key, "opening");
                point.save(s, &join(key, "point"));
                distance.save(s, &join(key, "distance"));
            }
        }
    }

    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        *self = match raw(s, key)? {
            "approach" => Phase::Approach,
            "opening" => {
                let (mut point, mut distance) = (DVec3::ZERO, 0.0f64);
                point.load(s, &join(key, "point"))?;
                distance.load(s, &join(key, "distance"))?;
                Phase::Opening(point, distance)
            }
            other => return Err(s.bad(key, other)),
        };
        Ok(())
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
persist_struct!(RadarTrack {
    target,
    progress,
    held,
    last_seen,
    position,
    velocity,
});

impl Persist for Escort {
    fn save(&self, s: &mut DocSection, key: &str) {
        let k = |f: &str| join(key, f);
        save_slice(s, &k("launchers"), &self.launchers);
        self.mode.save(s, &k("mode"));
        self.skill.0.save(s, &k("skill"));
        self.radar_tracks.save(s, &k("radar_tracks"));
        save_option(s, &k("target"), &self.target);
        self.datum.save(s, &k("datum"));
        self.velocity.save(s, &k("velocity"));
        self.depth.save(s, &k("depth"));
        self.fix_at.save(s, &k("fix_at"));
        self.since.save(s, &k("since"));
        self.alarm.save(s, &k("alarm"));
        self.queued_alarm.save(s, &k("queued_alarm"));
        self.phase.save(s, &k("phase"));
        self.run.save(s, &k("run"));
        self.attacks.save(s, &k("attacks"));
        self.sonar_range.save(s, &k("sonar_range"));
        self.last_course.save(s, &k("last_course"));
        self.last_speed.save(s, &k("last_speed"));
        save_option(s, &k("partner"), &self.partner);
        self.lead.save(s, &k("lead"));
        self.approach_since.save(s, &k("approach_since"));
        self.hedgehog_ready.save(s, &k("hedgehog_ready"));
        self.hedgehog_salvos.save(s, &k("hedgehog_salvos"));
        self.stars_fired.save(s, &k("stars_fired"));
        self.next_star.save(s, &k("next_star"));
        self.reloads.save(s, &k("reloads"));
        self.damaged.save(s, &k("damaged"));
        match &self.pending_salvo {
            None => {
                s.set(&k("pending_salvo"), "");
            }
            Some((point, launcher)) => {
                s.set(&k("pending_salvo"), "1");
                point.save(s, &k("pending_salvo.point"));
                launcher.save(s, &k("pending_salvo.launcher"));
            }
        }
    }

    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        let k = |f: &str| join(key, f);
        // The launchers as saved (every field is): a ship that joined a campaign patrol is
        // fitted again with the patrol's start date on loading, which may give another set.
        load_vec_with(
            s,
            &k("launchers"),
            &mut self.launchers,
            Launcher::stock_rack,
        )?;
        self.mode.load(s, &k("mode"))?;
        self.skill.0.load(s, &k("skill"))?;
        self.radar_tracks.load(s, &k("radar_tracks"))?;
        load_option_with(s, &k("target"), &mut self.target, || UnitId(0))?;
        self.datum.load(s, &k("datum"))?;
        self.velocity.load(s, &k("velocity"))?;
        self.depth.load(s, &k("depth"))?;
        self.fix_at.load(s, &k("fix_at"))?;
        self.since.load(s, &k("since"))?;
        self.alarm.load(s, &k("alarm"))?;
        self.queued_alarm.load(s, &k("queued_alarm"))?;
        self.phase.load(s, &k("phase"))?;
        self.run.load(s, &k("run"))?;
        self.attacks.load(s, &k("attacks"))?;
        self.sonar_range.load(s, &k("sonar_range"))?;
        self.last_course.load(s, &k("last_course"))?;
        self.last_speed.load(s, &k("last_speed"))?;
        load_option_with(s, &k("partner"), &mut self.partner, || UnitId(0))?;
        load_if_present(&mut self.lead, s, &k("lead"))?;
        self.approach_since.load(s, &k("approach_since"))?;
        self.hedgehog_ready.load(s, &k("hedgehog_ready"))?;
        self.hedgehog_salvos.load(s, &k("hedgehog_salvos"))?;
        self.stars_fired.load(s, &k("stars_fired"))?;
        self.next_star.load(s, &k("next_star"))?;
        // Added with the answered specification (K-gun reloads, 4.5 (A); the first damage,
        // 8.2 (A)); an earlier save has none.
        if s.get(&k("reloads.n")).is_some() {
            self.reloads.load(s, &k("reloads"))?;
        }
        load_if_present(&mut self.damaged, s, &k("damaged"))?;
        if raw(s, &k("pending_salvo"))?.is_empty() {
            self.pending_salvo = None;
        } else {
            let mut point = DVec3::ZERO;
            point.load(s, &k("pending_salvo.point"))?;
            let mut l = super::Launcher::stock_rack();
            l.load(s, &k("pending_salvo.launcher"))?;
            self.pending_salvo = Some((point, l));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::Launcher;
    use super::*;
    use crate::save::round_trip;

    #[test]
    fn saved_launchers_replace_the_rebuilt_fit() {
        let mut a = Escort::new(vec![Launcher::stock_rack(), Launcher::stock_thrower()]);
        a.launchers[1].ammo = 7;
        let mut doc = opensh_save::SaveDoc::default();
        a.save(doc.section_mut("e"), "x");
        let mut b = Escort::new(vec![Launcher::stock_rack()]);
        b.load(doc.section("e").unwrap(), "x").unwrap();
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
        a.radar_tracks = vec![RadarTrack::default()];
        a.pending_salvo = Some((DVec3::new(1.0, 2.0, 3.0), Launcher::stock_thrower()));
        a.reloads = vec![Tick(0), Tick(77)];
        a.damaged = true;
        let mut b = fresh();
        assert_eq!(round_trip(&a, &mut b).unwrap(), None);
    }

    #[test]
    fn an_earlier_direct_mode_loads_as_an_attack() {
        let mut doc = opensh_save::SaveDoc::default();
        doc.section_mut("e").set("m", "Direct");
        let mut m = EscortMode::Patrol;
        m.load(doc.section("e").unwrap(), "m").unwrap();
        assert_eq!(m, EscortMode::Attack);
    }
}
