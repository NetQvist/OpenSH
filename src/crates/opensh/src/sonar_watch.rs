//! The hydrophone operator's orders (the sonar operator's menu, strings 2883–2890, and the
//! packs' keys; `documentation/game/controls.md`): report the nearest (warship) contact,
//! follow contacts, back to the normal sweep, repeat the last report.
//!
//! The sound man's lines are the data's (strings 4900, 4912–4923, `HydrophoneReport`).
//! Following (twoteam/crew_reports_spec_two_team.md 6.1–6.4 (A)): he looks every
//! [`LOOK_SECONDS`] of game time. With no contact followed he takes the nearest one within
//! [`FOLLOW_RANGE`] heard within the last [`RENEWED_SECONDS`] ("Following contact", 4919),
//! or says "No sound contact!" and stops following. While the followed contact is heard
//! he reports it again ("now on bearing", 4920) only when its bearing in whole degrees
//! changed or its speed changed by more than [`SPEED_CHANGE_KN`] since the look before;
//! not heard for [`RENEWED_SECONDS`] or gone, it is lost (4921) and the next look takes a
//! new one. A blocked hydrophone (`PlayerView::hydrophone_blocked`, the packs' block)
//! ends the following at once without a line, and a follow order given while it is blocked
//! gets "No sound contact!" (*ours*). The order is not saved (a loaded patrol starts on the
//! normal sweep).

use std::collections::HashMap;

use opensh_gamesound::speech::{HydrophoneReport, Report};
use opensh_sim::UnitId;
use opensh_sim::sensors::acoustic::{SoundContactView, SpeedChange};
use opensh_sim::snapshot::Snapshot;

/// Game seconds between two looks of the following sound man
/// (twoteam/crew_reports_spec_two_team.md 6.1 (A)).
pub const LOOK_SECONDS: f64 = 10.0;
/// The farthest contact he starts to follow (m; twoteam/crew_reports_spec_two_team.md 6.2
/// (A)).
pub const FOLLOW_RANGE: f64 = 25_000.0;
/// A contact not heard for this long is not taken, and a followed one is lost (game
/// seconds; twoteam/crew_reports_spec_two_team.md 6.2, 6.4 (A)).
pub const RENEWED_SECONDS: f64 = 30.0;
/// A speed change from one look to the next larger than this is reported (knots;
/// twoteam/crew_reports_spec_two_team.md 6.3 (A)).
pub const SPEED_CHANGE_KN: f64 = 1.0;
/// m/s to knots.
const KNOTS_PER_MS: f64 = 1.943_844;

pub use opensh_player::reports::SonarOrder;

/// The contact being followed.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Followed {
    /// As last reported.
    last: SoundContactView,
    /// The bearing last said (whole degrees, cut off).
    said: i64,
    /// Its speed at the last look (knots), if known.
    speed_kn: Option<f64>,
}

/// The sound man's standing order and his last answer.
#[derive(Debug, Clone, Default)]
pub struct SonarWatch {
    /// Following contacts (warships only if `true`).
    mode: Option<bool>,
    follow: Option<Followed>,
    /// Game time of the next look while following.
    next_look: f64,
    /// When each unit was last heard (game seconds).
    heard: HashMap<UnitId, f64>,
    last: Option<HydrophoneReport>,
    /// The speed (knots) of whatever he looked at last, any contact: the change word of a
    /// newly followed contact compares with it (twoteam/crew_reports_spec_two_team.md 6.5
    /// (A): right after a switch it compares two different ships).
    look_speed: Option<f64>,
}

/// The player's hydrophone is blocked (`PlayerView::hydrophone_blocked`).
fn blocked(snap: &Snapshot) -> bool {
    snap.player.as_ref().is_some_and(|p| p.hydrophone_blocked)
}

/// A bearing in whole degrees, cut off (twoteam/crew_reports_spec_two_team.md 3.2 (A)).
fn whole(bearing: f64) -> i64 {
    opensh_core::angle::compass_degrees(bearing).floor() as i64
}

/// A unit's speed (knots), if the snapshot has it.
fn speed_kn(snap: &Snapshot, target: UnitId) -> Option<f64> {
    snap.unit(target).map(|u| u.speed.abs() * KNOTS_PER_MS)
}

impl SonarWatch {
    /// Carries out an order on the latest snapshot; the sound man's answer.
    pub fn order(&mut self, order: SonarOrder, snap: &Snapshot) -> Report {
        let now = snap.tick.seconds();
        self.note_heard(snap);
        let r = match order {
            SonarOrder::Sweep => {
                self.mode = None;
                self.follow = None;
                HydrophoneReport::Sweeping
            }
            SonarOrder::Report { warship } => match nearest(snap, warship, |_| true) {
                Some(contact) => HydrophoneReport::Nearest { contact, warship },
                None => HydrophoneReport::NoContact { warship },
            },
            SonarOrder::Follow { warship } if blocked(snap) => {
                self.mode = None;
                self.follow = None;
                HydrophoneReport::NoContact { warship }
            }
            SonarOrder::Follow { warship } => {
                self.mode = Some(warship);
                self.follow = None;
                self.next_look = now + LOOK_SECONDS;
                self.pick(snap, warship)
            }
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

    /// Notes the units the hydrophone hears now.
    fn note_heard(&mut self, snap: &Snapshot) {
        let now = snap.tick.seconds();
        if let Some(p) = snap.player.as_ref() {
            for h in &p.hydrophone {
                self.heard.insert(h.target, now);
            }
        }
        self.heard.retain(|_, t| now - *t <= RENEWED_SECONDS);
    }

    /// Heard within [`RENEWED_SECONDS`].
    fn renewed(&self, target: UnitId) -> bool {
        self.heard.contains_key(&target)
    }

    /// Takes the nearest contact to follow: "Following contact", or "No sound contact!"
    /// and the following ends.
    fn pick(&mut self, snap: &Snapshot, warship: bool) -> HydrophoneReport {
        match nearest(snap, warship, |c| self.renewed(c.target)) {
            Some(c) => {
                let speed = speed_kn(snap, c.target);
                let change = match (speed, self.look_speed) {
                    (Some(a), Some(b)) if a - b > SPEED_CHANGE_KN => SpeedChange::Increasing,
                    (Some(a), Some(b)) if b - a > SPEED_CHANGE_KN => SpeedChange::Slowing,
                    _ => SpeedChange::Constant,
                };
                self.look_speed = speed;
                self.follow = Some(Followed {
                    last: c,
                    said: whole(c.bearing),
                    speed_kn: speed,
                });
                HydrophoneReport::Following(c, change)
            }
            None => {
                self.mode = None;
                self.follow = None;
                HydrophoneReport::NoContact { warship }
            }
        }
    }

    /// Follows contacts on a new snapshot: the sound man's report, if any.
    pub fn observe(&mut self, snap: &Snapshot) -> Option<Report> {
        self.note_heard(snap);
        if blocked(snap) {
            self.mode = None;
            self.follow = None;
            return None;
        }
        let warship = self.mode?;
        let now = snap.tick.seconds();
        if now < self.next_look {
            return None;
        }
        self.next_look = now + LOOK_SECONDS;
        let r = match self.follow {
            None => self.pick(snap, warship),
            Some(f) => {
                let held = snap
                    .player
                    .as_ref()
                    .and_then(|p| p.sound_contacts.iter().find(|c| c.target == f.last.target))
                    .filter(|c| self.renewed(c.target));
                match held {
                    None => {
                        self.follow = None;
                        HydrophoneReport::Lost {
                            class: f.last.class,
                            bearing: f.last.bearing,
                        }
                    }
                    Some(c) => {
                        let speed = speed_kn(snap, c.target);
                        self.look_speed = speed;
                        let sped = match (speed, f.speed_kn) {
                            (Some(a), Some(b)) => (a - b).abs() > SPEED_CHANGE_KN,
                            _ => false,
                        };
                        let said = whole(c.bearing);
                        let changed = said != f.said || sped;
                        self.follow = Some(Followed {
                            last: if changed { *c } else { f.last },
                            said: if changed { said } else { f.said },
                            speed_kn: speed,
                        });
                        if !changed {
                            return None;
                        }
                        HydrophoneReport::NowOn(*c)
                    }
                }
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

/// The nearest held sound contact that `take` accepts (warships only if `warship`), within
/// [`FOLLOW_RANGE`] where the snapshot places it: the distance first, then the range word.
fn nearest(
    snap: &Snapshot,
    warship: bool,
    take: impl Fn(&SoundContactView) -> bool,
) -> Option<SoundContactView> {
    use opensh_sim::sensors::acoustic::ContactClass;
    let p = snap.player.as_ref()?;
    let me = snap.unit(p.id).map(|u| u.position);
    // Where the snapshot does not place it: counted as in reach, after the placed ones.
    let dist = |c: &SoundContactView| match (me, snap.unit(c.target)) {
        (Some(me), Some(u)) => Some((u.position - me).length()),
        _ => None,
    };
    let key = |c: &SoundContactView| dist(c).unwrap_or(f64::MAX);
    p.sound_contacts
        .iter()
        .filter(|c| !warship || c.class == ContactClass::Warship)
        .filter(|c| take(c))
        .filter(|c| dist(c).is_none_or(|d| d <= FOLLOW_RANGE))
        .min_by(|a, b| key(a).total_cmp(&key(b)).then(a.range.cmp(&b.range)))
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
            aspect: opensh_sim::sensors::acoustic::Aspect::Closing,
            range,
        }
    }

    fn snap(seconds: u64, contacts: Vec<SoundContactView>) -> Snapshot {
        let mut s = Snapshot::capture(&opensh_sim::SimState::new(1));
        s.tick = Tick(seconds * u64::from(opensh_sim::time::TICKS_PER_SECOND));
        let hydrophone = contacts
            .iter()
            .map(|c| opensh_sim::sensors::acoustic::HydrophoneSignal {
                target: c.target,
                bearing: c.bearing,
                range: 1000.0,
                reach: 2000.0,
            })
            .collect();
        s.player = Some(PlayerView {
            sound_contacts: contacts,
            hydrophone,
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
            Report::Hydrophone(HydrophoneReport::Following(w, SpeedChange::Constant))
        );
        assert_eq!(s.following(), Some(UnitId(2)));
        // Within the look's 10 s: nothing; the same whole degree: nothing; a new
        // degree at the next look: reported.
        let w3 = contact(2, ContactClass::Warship, 200.5, RangeClass::Long);
        assert_eq!(s.observe(&snap(5, vec![w3])), None);
        assert_eq!(s.observe(&snap(10, vec![w3])), None);
        let w1 = contact(2, ContactClass::Warship, 201.2, RangeClass::Long);
        assert_eq!(s.observe(&snap(15, vec![w1])), None);
        assert_eq!(
            s.observe(&snap(20, vec![w1])),
            Some(Report::Hydrophone(HydrophoneReport::NowOn(w1)))
        );
        // Held but not heard for 30 s: lost; the next look takes the merchant (not a
        // warship: none, and the following ends).
        let quiet = |t: u64| {
            let mut q = snap(t, vec![]);
            if let Some(p) = q.player.as_mut() {
                p.sound_contacts = vec![w1, m];
            }
            q
        };
        assert_eq!(s.observe(&quiet(40)), None);
        assert!(matches!(
            s.observe(&quiet(60)),
            Some(Report::Hydrophone(HydrophoneReport::Lost { .. }))
        ));
        assert_eq!(
            s.observe(&snap(70, vec![m])),
            Some(Report::Hydrophone(HydrophoneReport::NoContact {
                warship: true
            }))
        );
        assert_eq!(s.observe(&snap(80, vec![m])), None);
        assert_eq!(
            s.order(SonarOrder::Repeat, &first),
            Report::Hydrophone(HydrophoneReport::NoContact { warship: true })
        );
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

    #[test]
    fn a_hydrophone_block_ends_the_following() {
        let w = contact(2, ContactClass::Warship, 200.0, RangeClass::Long);
        let mut s = SonarWatch::default();
        assert_eq!(
            s.order(SonarOrder::Follow { warship: true }, &snap(0, vec![w])),
            Report::Hydrophone(HydrophoneReport::Following(w, SpeedChange::Constant))
        );
        let blocked = |t: u64| {
            let mut b = snap(t, vec![w]);
            if let Some(p) = b.player.as_mut() {
                p.hydrophone_blocked = true;
            }
            b
        };
        // Blocked: the order ends at once, without a line, and the next looks say nothing.
        assert_eq!(s.observe(&blocked(3)), None);
        assert_eq!(s.following(), None);
        assert_eq!(s.observe(&snap(10, vec![w])), None);
        assert_eq!(s.observe(&snap(20, vec![w])), None);
        // A follow order while blocked: no contact.
        assert_eq!(
            s.order(SonarOrder::Follow { warship: false }, &blocked(25)),
            Report::Hydrophone(HydrophoneReport::NoContact { warship: false })
        );
        assert_eq!(s.observe(&snap(40, vec![w])), None);
        assert_eq!(s.following(), None);
    }
}
