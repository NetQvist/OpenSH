//! Officers' posts and the orders that need a man at his post (`documentation/simulation/crew.md`,
//! "Crew").
//!
//! An officer's post is the roster's `Index` (`notes/content/rules/crew.md`): 5 the watch officer on
//! the bridge, 3 / 13 / 8 the command room's three posts, read as CE / NO / WP in that
//! order *(guess: the rosters list them so and the crew page's seats are CE, NO, WP)*. The
//! sound man and the radioman are the radio room's two places (the data's compartment 1,
//! "radio and sonar", two places, two radiomen in every roster of the three sets): the
//! first man there the sound man (hydrophone and sonar), the second the radioman (radar,
//! radar warning receiver, direction finder; twoteam/crew_spec_two_team.md 7.3 (A?), read
//! from the senses' type numbers; an earlier reading had them the other way round).
//!
//! Every order of an officer needs his post held, else it is refused with his post's line
//! (strings 4970–4975: helm, charts, weapon officer, radioman, sound station, watch
//! officer; [`CrewRefusal::PostEmpty`]). The helm orders (telegraph, speed, course, rudder,
//! depth) are the chief engineer's, from whatever control they come: the observer's
//! screenshot of 2026-12-13 shows a speed order refused with "No officer at helms
//! station!" with the CE away, and the observer, 2026-12-14, takes it over the stock
//! manual's p. 28 (*our reading*: stock offers speed orders only on the dials and keys, so
//! they are checked too). A gun's fire order is refused while the station is not crewed
//! (the observer, 2026-12-13, confirmed in play: strings 647, 655; a flak with men too few
//! to work it 661, the observer, 2026-12-14). A refused order changes nothing; the
//! refusal is a [`SimEventKind::OrderRefused`] event.

use super::{Compartment, Crew, CrewMember, CrewRefusal, CrewType, System};
use crate::command::{Command, Order};
use crate::event::{SimEvent, SimEventKind};
use crate::guns::{FireMode, GunCommand, GunStation};
use crate::physics::SubmarineParams;
use crate::state::ClassParams;
use crate::state::SimState;

/// An officer's post (the six portraits of the bottom bar).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Post {
    /// The watch officer on the bridge (roster `Index` 5).
    Watch,
    /// The chief engineer's post in the command room: the helm (`Index` 3, *guess*).
    Helm,
    /// The navigator's post (`Index` 13, *guess*).
    Navigation,
    /// The weapons officer's post (`Index` 8, *guess*).
    Weapons,
    /// The radioman: the radio room's second place.
    Radio,
    /// The sound man: the radio room's first place.
    Sonar,
}

impl Post {
    /// Every post.
    pub const ALL: [Post; 6] = [
        Post::Watch,
        Post::Helm,
        Post::Navigation,
        Post::Weapons,
        Post::Radio,
        Post::Sonar,
    ];

    /// The roster `Index` of an officer's post (`None`: the radio room's places, held by
    /// whoever sits there).
    pub fn index(self) -> Option<u8> {
        match self {
            Post::Watch => Some(5),
            Post::Helm => Some(3),
            Post::Navigation => Some(13),
            Post::Weapons => Some(8),
            Post::Radio | Post::Sonar => None,
        }
    }

    /// Where the post is.
    pub fn compartment(self) -> Compartment {
        match self {
            Post::Watch => Compartment::Bridge,
            Post::Radio | Post::Sonar => Compartment::RadioRoom,
            _ => Compartment::CommandRoom,
        }
    }

    /// The post of a roster `Index`.
    pub fn of(index: u8) -> Option<Post> {
        Post::ALL.into_iter().find(|p| p.index() == Some(index))
    }

    /// The radio room's place of the post (the n-th man there).
    fn seat(self) -> Option<usize> {
        match self {
            Post::Sonar => Some(0),
            Post::Radio => Some(1),
            _ => None,
        }
    }

    /// Its man's refusal while the post is empty (strings 4970–4975).
    pub fn refusal(self) -> CrewRefusal {
        CrewRefusal::PostEmpty(self)
    }
}

impl Crew {
    /// The man holding a post: the officer of its roster `Index`, or the radio room's
    /// man in its place (`None`: nobody).
    pub fn post_holder(&self, post: Post) -> Option<&CrewMember> {
        match (post.index(), post.seat()) {
            (Some(index), _) => self
                .members
                .iter()
                .find(|m| m.crew_type == CrewType::Officer && m.post == index),
            (None, Some(seat)) => self
                .members
                .iter()
                .filter(|m| m.compartment == Some(post.compartment()))
                .nth(seat),
            (None, None) => None,
        }
    }

    /// The voice of each post's man (his roster `VoiceIdx`), in [`Post::ALL`] order: the
    /// voice the post's reports are said in (`None`: nobody there, or no voice given).
    pub fn post_voices(&self) -> [Option<u8>; 6] {
        Post::ALL.map(|p| self.post_holder(p).map(|m| m.voice).filter(|v| *v > 0))
    }

    /// Whether a post is held: its officer is alive and in the post's compartment. An
    /// officer's post the roster gives nobody counts as held (rosters without posts keep
    /// every order). Submerged the watch officer has gone below with the bridge watch and
    /// holds his post while aboard and alive: the original keeps his portrait in the
    /// bottom bar inside the boat (the observer, 2026-12-14, screenshot; *Likely*: the
    /// boat's depth on that shot is not known). The radio room's posts are held while a
    /// living man sits in the place (a boat without a radio room: held); a wounded or
    /// tired man still holds it (the observer, 2026-12-14: they change performance only).
    pub fn at_post(&self, post: Post) -> bool {
        if post.index().is_none() {
            return !self.layout.has(post.compartment())
                || self.post_holder(post).is_some_and(CrewMember::alive);
        }
        let submerged = self.surfaced == Some(false);
        self.post_holder(post).is_none_or(|m| {
            m.alive()
                && (m.compartment == Some(post.compartment())
                    || (post == Post::Watch && submerged && m.compartment.is_some()))
        })
    }
}

/// The post whose man carries out an order (`None`: the captain's own: fire, the TDC, the
/// crew page, the periscopes, the fittings).
pub fn post_of(command: &Command) -> Option<Post> {
    Some(match command {
        // The chief engineer: the helm (telegraph, speed, course, rudder, depth), the
        // emergency orders, propulsion, snorkel, silent running, decoys.
        Command::Telegraph(_)
        | Command::Speed(_)
        | Command::Course(_)
        | Command::Rudder(_)
        | Command::Depth(_)
        | Command::CrashDive
        | Command::BlowBallast
        | Command::Snorkel(_)
        | Command::SilentRunning(_)
        | Command::Propulsion { .. }
        | Command::LaunchDecoy => Post::Helm,
        // The navigator's echo sounder ("Depth under keel").
        Command::EchoSounding => Post::Navigation,
        // The sound man's active sonar.
        Command::SonarPing { .. } => Post::Sonar,
        // The radioman: radar, the warning receiver, reports to headquarters.
        Command::Radar(_) | Command::RadarWarning(_) | Command::Report(_) => Post::Radio,
        // The watch officer's guns.
        Command::Guns(_) => Post::Watch,
        _ => return None,
    })
}

/// Why an order cannot be carried out by the crew, if it cannot: its post empty
/// ([`post_of`]), a gun not crewed (the flak empty or with too few men), the chief
/// engineer's orders where the boat cannot carry them out (`engineer_refusal`).
pub fn refusal(state: &SimState, order: &Order) -> Option<CrewRefusal> {
    if let Some(crew) = state.crew.get(order.unit)
        && let Some(post) = post_of(&order.command)
        && !crew.at_post(post)
    {
        return Some(post.refusal());
    }
    if let Some(r) = engineer_refusal(state, order) {
        return Some(r);
    }
    state.crew.get(order.unit)?;
    let Command::Guns(GunCommand::Mode {
        station,
        mode: FireMode::FireAtWill,
    }) = order.command
    else {
        return None;
    };
    let crew = state.crew.get(order.unit)?;
    let (c, system) = match station {
        GunStation::Deck => (Compartment::DeckGun, System::DeckGun),
        GunStation::Flak => (Compartment::Flak, System::Flak),
    };
    let fitted = state
        .guns
        .mounts(order.unit)
        .iter()
        .any(|m| m.station == station);
    if !fitted || !crew.layout.has(c) || super::efficiency(state, order.unit, system) > 0.0 {
        return None;
    }
    Some(match station {
        GunStation::Deck => CrewRefusal::DeckGunNotCrewed,
        GunStation::Flak
            if !crew
                .members_in(c)
                .iter()
                .any(|&i| crew.members[usize::from(i)].alive()) =>
        {
            CrewRefusal::FlakNotActive
        }
        GunStation::Flak => CrewRefusal::FlakCrewShort,
    })
}

/// The chief engineer's orders the player's boat cannot carry out where she is (the stock
/// manual, p. 28): recharge mode only surfaced or snorkelling ("We have to surface,
/// sir!", 4408, *ours*); the snorkel only on a boat that has one and at its depth, the
/// keel no deeper than the snorkel head's line (`SubmarineParams::snorkel_line`; the
/// manual's "10 m or shallower"; "Snorkel not available!", 4417).
/// Lowering a raised snorkel always works.
fn engineer_refusal(state: &SimState, order: &Order) -> Option<CrewRefusal> {
    let unit = order.unit;
    if !state.units.get(unit.index()).is_some_and(|u| u.player) {
        return None;
    }
    let ClassParams::Submarine(p) = &state.class_of(unit).params else {
        return None;
    };
    let body = &state.bodies[unit.index()];
    match order.command {
        Command::Propulsion { recharge: true }
            if !SubmarineParams::surfaced(body) && !state.physics.snorkelling(unit) =>
        {
            Some(CrewRefusal::RechargeSubmerged)
        }
        Command::Snorkel(up)
            if !state.snorkel_fitted(unit) || (up && p.keel_depth(body) > p.snorkel_line()) =>
        {
            Some(CrewRefusal::SnorkelNotAvailable)
        }
        _ => None,
    }
}

/// Drops the orders the crew cannot carry out ([`refusal`]) and reports each. Runs before
/// the orders are applied.
pub fn refuse_orders(state: &SimState, orders: &mut Vec<Order>, events: &mut Vec<SimEvent>) {
    let tick = state.tick;
    // Guns sent to their station earlier in the same batch (the spotting dialog's "engage":
    // man, target, fire at will): their fire order stands and waits for the men.
    let mut sent: Vec<(crate::state::UnitId, GunStation)> = Vec::new();
    orders.retain(|o| {
        let reason = refusal(state, o).filter(|r| {
            let waits = matches!(
                r,
                CrewRefusal::DeckGunNotCrewed
                    | CrewRefusal::FlakNotActive
                    | CrewRefusal::FlakCrewShort
            ) && matches!(o.command, Command::Guns(GunCommand::Mode { station, .. })
                    if sent.contains(&(o.unit, station)));
            !waits
        });
        match reason {
            Some(reason) => {
                events.push(SimEvent {
                    tick,
                    kind: SimEventKind::OrderRefused {
                        unit: o.unit,
                        reason,
                    },
                });
                false
            }
            None => {
                if let Command::Guns(GunCommand::Man {
                    station,
                    manned: true,
                }) = o.command
                {
                    sent.push((o.unit, station));
                }
                true
            }
        }
    });
}
