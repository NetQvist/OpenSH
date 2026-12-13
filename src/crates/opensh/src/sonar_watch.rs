//! The hydrophone operator's orders (the sonar operator's menu, strings 2883–2890, and the
//! packs' keys; `documentation/game/controls.md`): report the nearest (warship) contact,
//! follow it, back to the normal sweep, repeat the last report.
//!
//! The sound man's lines are the data's (strings 4900, 4912–4923, `HydrophoneReport`);
//! when he reports again while following is *our choice*: when the followed contact's
//! bearing has moved [`FOLLOW_STEP_DEG`] or its speed or aspect words changed, at most
//! once per [`FOLLOW_MIN_SECONDS`] of game time; "lost" once it is no longer held. The
//! order is not saved (a loaded patrol starts on the normal sweep).

use opensh_gamesound::speech::{HydrophoneReport, Report};
use opensh_sim::UnitId;
use opensh_sim::sensors::acoustic::SoundContactView;
use opensh_sim::snapshot::Snapshot;

/// The followed contact is reported again once its bearing moved this far (degrees).
/// *Our choice.*
pub const FOLLOW_STEP_DEG: f64 = 5.0;
/// … but not sooner than this after the last report (game seconds). *Our choice.*
pub const FOLLOW_MIN_SECONDS: f64 = 60.0;

/// An order to the sound man.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SonarOrder {
    /// "Normal sweep" (`Hydrophone_normal_sweep`): stop following, sweep all round.
    Sweep,
    /// "Follow nearest (warship) sound contact" (`Follow_nearest_sound_contact`,
    /// `Follow_nearest_warship_sound_contact`).
    Follow {
        /// Warships only.
        warship: bool,
    },
    /// "Report on nearest (warship) contact" (`Report_nearest_sound_contact`,
    /// `Report_nearest_warship_sound_contact`).
    Report {
        /// Warships only.
        warship: bool,
    },
    /// "Repeat last report" (`Repeat_last_report`).
    Repeat,
}

/// The contact being followed.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Followed {
    /// As last reported.
    last: SoundContactView,
    /// When last reported (game seconds).
    at: f64,
}

/// The sound man's standing order and his last answer.
#[derive(Debug, Clone, Default)]
pub struct SonarWatch {
    follow: Option<Followed>,
    last: Option<HydrophoneReport>,
}

impl SonarWatch {
    /// Carries out an order on the latest snapshot; the sound man's answer.
    pub fn order(&mut self, order: SonarOrder, snap: &Snapshot) -> Report {
        let now = snap.tick.seconds();
        let r = match order {
            SonarOrder::Sweep => {
                self.follow = None;
                HydrophoneReport::Sweeping
            }
            SonarOrder::Report { warship } => match nearest(snap, warship) {
                Some(contact) => HydrophoneReport::Nearest { contact, warship },
                None => HydrophoneReport::NoContact { warship },
            },
            SonarOrder::Follow { warship } => match nearest(snap, warship) {
                Some(c) => {
                    self.follow = Some(Followed { last: c, at: now });
                    HydrophoneReport::Following(c)
                }
                None => HydrophoneReport::NoContact { warship },
            },
            SonarOrder::Repeat => {
                return Report::Hydrophone(
                    self.last
                        .unwrap_or(HydrophoneReport::NoContact { warship: false }),
                );
            }
        };
        self.last = Some(r);
        Report::Hydrophone(r)
    }

    /// Follows the contact on a new snapshot: its reports, if any.
    pub fn observe(&mut self, snap: &Snapshot) -> Option<Report> {
        let f = self.follow?;
        let now = snap.tick.seconds();
        let held = snap
            .player
            .as_ref()
            .and_then(|p| p.sound_contacts.iter().find(|c| c.target == f.last.target));
        let r = match held {
            None => {
                self.follow = None;
                HydrophoneReport::Lost {
                    class: f.last.class,
                    bearing: f.last.bearing,
                }
            }
            Some(c) => {
                let moved = opensh_core::angle::angle_diff(c.bearing, f.last.bearing)
                    .abs()
                    .to_degrees();
                let changed = moved >= FOLLOW_STEP_DEG
                    || c.speed != f.last.speed
                    || c.closing != f.last.closing;
                if !changed || now - f.at < FOLLOW_MIN_SECONDS {
                    return None;
                }
                self.follow = Some(Followed { last: *c, at: now });
                HydrophoneReport::NowOn(*c)
            }
        };
        self.last = Some(r);
        Some(Report::Hydrophone(r))
    }

    /// The contact followed, if any.
    pub fn following(&self) -> Option<UnitId> {
        self.follow.map(|f| f.last.target)
    }
}

/// The nearest held sound contact (warships only if `warship`): the nearest range word
/// first, then the distance.
fn nearest(snap: &Snapshot, warship: bool) -> Option<SoundContactView> {
    use opensh_sim::sensors::acoustic::ContactClass;
    let p = snap.player.as_ref()?;
    let me = snap.units.get(p.id.index()).map(|u| u.position);
    let dist = |c: &SoundContactView| match (me, snap.units.get(c.target.index())) {
        (Some(me), Some(u)) => (u.position - me).length(),
        _ => f64::MAX,
    };
    p.sound_contacts
        .iter()
        .filter(|c| !warship || c.class == ContactClass::Warship)
        .min_by(|a, b| a.range.cmp(&b.range).then(dist(a).total_cmp(&dist(b))))
        .copied()
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_sim::sensors::acoustic::{ContactClass, RangeClass, SpeedClass};
    use opensh_sim::snapshot::PlayerView;
    use opensh_sim::time::Tick;

    fn contact(
        target: u32,
        class: ContactClass,
        bearing_deg: f64,
        range: RangeClass,
    ) -> SoundContactView {
        SoundContactView {
            target: UnitId(target),
            bearing: bearing_deg.to_radians(),
            class,
            speed: SpeedClass::Slow,
            closing: true,
            range,
        }
    }

    fn snap(seconds: u64, contacts: Vec<SoundContactView>) -> Snapshot {
        let mut s = Snapshot::capture(&opensh_sim::SimState::new(1));
        s.tick = Tick(seconds * u64::from(opensh_sim::time::TICKS_PER_SECOND));
        s.player = Some(PlayerView {
            sound_contacts: contacts,
            ..PlayerView::default()
        });
        s
    }

    #[test]
    fn reports_the_nearest_and_follows_it() {
        let m = contact(1, ContactClass::Merchant, 10.0, RangeClass::Short);
        let w = contact(2, ContactClass::Warship, 200.0, RangeClass::Long);
        let mut s = SonarWatch::default();
        let first = snap(0, vec![w, m]);
        assert_eq!(
            s.order(SonarOrder::Report { warship: false }, &first),
            Report::Hydrophone(HydrophoneReport::Nearest {
                contact: m,
                warship: false
            })
        );
        assert_eq!(
            s.order(SonarOrder::Follow { warship: true }, &first),
            Report::Hydrophone(HydrophoneReport::Following(w))
        );
        assert_eq!(s.following(), Some(UnitId(2)));
        // Moved 3°: nothing; 8° after a minute: reported.
        let w3 = contact(2, ContactClass::Warship, 203.0, RangeClass::Long);
        assert_eq!(s.observe(&snap(90, vec![w3])), None);
        let w8 = contact(2, ContactClass::Warship, 208.0, RangeClass::Long);
        assert_eq!(s.observe(&snap(30, vec![w8])), None);
        assert_eq!(
            s.observe(&snap(90, vec![w8])),
            Some(Report::Hydrophone(HydrophoneReport::NowOn(w8)))
        );
        // Gone: lost, then nothing more.
        assert!(matches!(
            s.observe(&snap(200, vec![m])),
            Some(Report::Hydrophone(HydrophoneReport::Lost { .. }))
        ));
        assert_eq!(s.observe(&snap(300, vec![m])), None);
        assert!(matches!(
            s.order(SonarOrder::Repeat, &first),
            Report::Hydrophone(HydrophoneReport::Lost { .. })
        ));
        assert_eq!(
            s.order(SonarOrder::Follow { warship: true }, &snap(0, vec![m])),
            Report::Hydrophone(HydrophoneReport::NoContact { warship: true })
        );
        assert_eq!(
            s.order(SonarOrder::Sweep, &first),
            Report::Hydrophone(HydrophoneReport::Sweeping)
        );
        assert_eq!(s.following(), None);
    }
}
