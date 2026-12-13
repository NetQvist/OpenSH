//! Officers' posts and the orders that need a man at his post (`documentation/simulation/crew.md`,
//! "Crew"; `notes/observed/crew/crew-screen.md`).
//!
//! An officer's post is the roster's `Index` (`notes/content/rules/crew.md`): 5 the watch officer on
//! the bridge, 3 / 13 / 8 the command room's three posts, read as CE / NO / WP in that
//! order *(guess: the rosters list them so and the crew page's seats are CE, NO, WP)*.
//! Moved off his post on the crew page, the officer's orders are refused (the owner,
//! 2026-12-13, screenshots: with CE, NO and WP away a speed order is answered "No
//! officer at helms station!" and the telegraph stays put). A gun's fire order is refused
//! while the station is not crewed (the owner, 2026-12-13, confirmed in play: "Not enough
//! crew on Forward Deck room, sir!", "Flak Gun not active, sir!"). A refused order changes
//! nothing; the refusal is a [`SimEventKind::OrderRefused`] event.

use super::{Compartment, Crew, CrewMember, CrewRefusal, CrewType, System};
use crate::command::{Command, Order};
use crate::event::{SimEvent, SimEventKind};
use crate::guns::{FireMode, GunCommand, GunStation};
use crate::state::SimState;

/// An officer's post.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Post {
    /// The watch officer on the bridge (roster `Index` 5).
    Watch,
    /// The chief engineer's post in the command room: the helm (`Index` 3, *guess*).
    Helm,
    /// The navigator's post (`Index` 13, *guess*).
    Navigation,
    /// The weapons officer's post (`Index` 8, *guess*).
    Weapons,
}

impl Post {
    /// Every post.
    pub const ALL: [Post; 4] = [Post::Watch, Post::Helm, Post::Navigation, Post::Weapons];

    /// The roster `Index` of the post.
    pub fn index(self) -> u8 {
        match self {
            Post::Watch => 5,
            Post::Helm => 3,
            Post::Navigation => 13,
            Post::Weapons => 8,
        }
    }

    /// Where the post is.
    pub fn compartment(self) -> Compartment {
        match self {
            Post::Watch => Compartment::Bridge,
            _ => Compartment::CommandRoom,
        }
    }

    /// The post of a roster `Index`.
    pub fn of(index: u8) -> Option<Post> {
        Post::ALL.into_iter().find(|p| p.index() == index)
    }
}

impl Crew {
    /// The officer holding a post (`None`: the roster names none).
    pub fn post_holder(&self, post: Post) -> Option<&CrewMember> {
        self.members
            .iter()
            .find(|m| m.crew_type == CrewType::Officer && m.post == post.index())
    }

    /// Whether a post is held: its officer is alive and in the post's compartment. A post
    /// the roster gives nobody counts as held (rosters without posts keep every order).
    pub fn at_post(&self, post: Post) -> bool {
        self.post_holder(post)
            .is_none_or(|m| m.alive() && m.compartment == Some(post.compartment()))
    }
}

/// Whether an order is a helm order (engines, rudder, depth).
fn is_helm(command: &Command) -> bool {
    matches!(
        command,
        Command::Telegraph(_)
            | Command::Speed(_)
            | Command::Course(_)
            | Command::Rudder(_)
            | Command::Depth(_)
            | Command::CrashDive
            | Command::BlowBallast
    )
}

/// Why an order cannot be carried out by the crew, if it cannot.
pub fn refusal(state: &SimState, order: &Order) -> Option<CrewRefusal> {
    let crew = state.crew.get(order.unit)?;
    if is_helm(&order.command) {
        return (!crew.at_post(Post::Helm)).then_some(CrewRefusal::NoHelmsman);
    }
    let Command::Guns(GunCommand::Mode {
        station,
        mode: FireMode::FireAtWill,
    }) = order.command
    else {
        return None;
    };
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
        GunStation::Flak => CrewRefusal::FlakNotActive,
    })
}

/// Drops the orders the crew cannot carry out ([`refusal`]) and reports each. Runs before
/// the orders are applied.
pub fn refuse_orders(state: &SimState, orders: &mut Vec<Order>, events: &mut Vec<SimEvent>) {
    let tick = state.tick;
    orders.retain(|o| match refusal(state, o) {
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
        None => true,
    });
}
