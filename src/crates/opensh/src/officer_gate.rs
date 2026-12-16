//! Which officer orders are carried out now (`documentation/ui/officer-orders.md`, "When an
//! order is refused"; `notes/observed/ui/officers-bar.md`).
//!
//! Every order of an officer needs his post held, else it is refused with his post's own
//! line (strings 4970–4975: helm, charts, weapon officer, radioman, sound station, watch
//! officer; the observer, 2026-12-14: the matching line, the helm's for speed, course,
//! rudder and depth as the screenshot of 2026-12-13 shows); only the captain's own screens
//! and periscopes need nobody. Beyond the post, an order needs what it works with: a
//! missing deck gun, flak or active sonar is refused with the data's line, a missing radar
//! does nothing (the observer, 2026-12-14); the radio at radio depth, the guns surfaced
//! and with rounds. The orders that become simulation commands are checked again by the
//! simulation (`opensh_sim::crew::posts`: the helm, recharge, snorkel, decoys).

use opensh_sim::crew::{CrewRefusal, Post};
use opensh_sim::guns::{GunStation, StationView};
use opensh_sim::snapshot::PlayerView;
use opensh_ui::hud::Officer;

/// "Could not send report!" (the radio deeper than radio depth).
pub const REPORT_FAILED: u32 = 4812;
/// "No more ammunition!" (a gun ordered to fire with no rounds left).
pub const NO_AMMUNITION: u32 = 654;

/// Why an officer's order is not carried out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// The crew's refusal, reported as the simulation's are (the speaker's prefix and
    /// voice where the data has them).
    Crew(CrewRefusal),
    /// A line of the data, logged without a speaker.
    Line(u32),
    /// Nothing happens and nothing is said (a radar order without a radar).
    Silent,
}

/// What the gate looks at: the player's boat and its gun stations.
#[derive(Debug, Clone, Copy)]
pub struct Boat<'a> {
    /// The player's boat.
    pub player: &'a PlayerView,
    /// Its gun stations (`opensh_sim::guns::station_views`).
    pub guns: &'a [StationView],
}

impl Boat<'_> {
    /// The boat has a gun at the station.
    pub fn has_gun(&self, station: GunStation) -> bool {
        self.guns.iter().any(|g| g.station == station)
    }
}

/// The refusal of a gun order to a station the boat lacks: "No deck gun available!"
/// (4522), "No flak gun available!" (4523).
pub fn no_gun(station: GunStation) -> CrewRefusal {
    match station {
        GunStation::Deck => CrewRefusal::NoDeckGun,
        GunStation::Flak => CrewRefusal::NoFlakGun,
    }
}

/// The post of an officer.
pub fn post(officer: Officer) -> Post {
    match officer {
        Officer::ChiefEngineer => Post::Helm,
        Officer::Navigator => Post::Navigation,
        Officer::Weapons => Post::Weapons,
        Officer::Sonar => Post::Sonar,
        Officer::Radio => Post::Radio,
        Officer::Watch => Post::Watch,
    }
}

/// The officer of a post.
pub fn officer(post: Post) -> Officer {
    match post {
        Post::Helm => Officer::ChiefEngineer,
        Post::Navigation => Officer::Navigator,
        Post::Weapons => Officer::Weapons,
        Post::Sonar => Officer::Sonar,
        Post::Radio => Officer::Radio,
        Post::Watch => Officer::Watch,
    }
}

/// A menu entry's name as the gate reads it: lower case, without `&` and the leading
/// officer tag the layouts give some entries (`CE `, `WP `, `WA `, `NO `).
fn plain(order: &str) -> String {
    let n = order
        .trim()
        .trim_start_matches(['&', '>'])
        .to_ascii_lowercase();
    for tag in ["ce ", "wp ", "wa ", "no "] {
        if let Some(rest) = n.strip_prefix(tag) {
            return rest.trim().to_string();
        }
    }
    n
}

/// The captain's own orders, which need nobody at a post: his screens and periscopes (the
/// course tool, the attack map, the pages, the bunk view). *Ours*: which menu entries are
/// the captain's.
fn captains_own(n: &str) -> bool {
    matches!(
        n,
        "captains bed view"
            | "plot course"
            | "solution on map"
            | "rise obs periscope"
            | "lower obs periscope"
            | "rise atk periscope"
            | "lower atk periscope"
    ) || n.starts_with("page ")
        || n.starts_with(">page ")
}

/// The radioman's radar orders (his radar row, `RO Radar`, in each set).
fn radar(n: &str) -> bool {
    matches!(n, "one sweep" | "continuous sweep" | "turn off")
}

/// The radioman's orders that go out over the radio (reports and requests to
/// headquarters, the nearest radio contact heard).
fn radio(n: &str) -> bool {
    matches!(
        n,
        "send contact report"
            | "send patrol report"
            | "send weather report"
            | "report contacts"
            | "abandon"
            | "request new grid"
            | "request_new_grid"
    )
}

/// The watch officer's deck work: his targets, crew on deck and the gun orders.
fn deck_work(n: &str) -> bool {
    n.starts_with("dguns")
        || n.starts_with("aaguns")
        || n.starts_with("target ")
        || (n.starts_with("man the") && (n.contains("gun") || n.contains("flak")))
}

/// The refusal of an officer's order now, or `None` when it is carried out. `order` is
/// the menu entry's layout name (or the keyed command's entry).
pub fn refusal(officer: Officer, order: &str, boat: Boat<'_>) -> Option<Refusal> {
    let n = plain(order);
    let p = boat.player;
    let away = p
        .crew
        .as_ref()
        .is_some_and(|c| c.away.contains(&post(officer)));
    if away && !captains_own(&n) {
        return Some(Refusal::Crew(CrewRefusal::PostEmpty(post(officer))));
    }
    if let Some(missing) = missing_gun(officer, &n, boat) {
        return Some(Refusal::Crew(no_gun(missing)));
    }
    match officer {
        Officer::Radio if radar(&n) && p.radar.is_none() => Some(Refusal::Silent),
        Officer::Radio if radio(&n) && !at_radio_depth(p) => Some(Refusal::Line(REPORT_FAILED)),
        Officer::Sonar if n.ends_with("range to contact") && !p.sonar_fitted => {
            Some(Refusal::Crew(CrewRefusal::SonarOff))
        }
        Officer::Watch if deck_work(&n) && !p.surfaced => {
            Some(Refusal::Crew(CrewRefusal::Submerged))
        }
        Officer::Watch if n.contains("fire at will") && !rounds_left(&n, boat.guns) => {
            Some(Refusal::Line(NO_AMMUNITION))
        }
        _ => None,
    }
}

/// The gun a gun order needs and the boat lacks: every station the order names is
/// missing (an order to both guns goes to the one fitted); the watch officer's targets
/// are the deck gun's.
fn missing_gun(officer: Officer, n: &str, boat: Boat<'_>) -> Option<GunStation> {
    let mut stations: Vec<GunStation> = crate::guns_ui::officer_order(n)
        .into_iter()
        .map(|g| g.station())
        .collect();
    if officer == Officer::Watch && n.starts_with("target ") {
        stations.push(GunStation::Deck);
    }
    let first = *stations.first()?;
    (!stations.iter().any(|&s| boat.has_gun(s))).then_some(first)
}

/// The boat is at radio depth (`Depths::radio_depth`).
pub fn at_radio_depth(p: &PlayerView) -> bool {
    p.surfaced || p.depths.radio_depth(p.keel_depth)
}

/// A fire order's guns have rounds: the deck gun's (`DGuns`), the flak's (`AAGuns`), or
/// either for an entry naming neither.
fn rounds_left(n: &str, guns: &[StationView]) -> bool {
    let wanted = if n.starts_with("dguns") {
        Some(GunStation::Deck)
    } else if n.starts_with("aaguns") {
        Some(GunStation::Flak)
    } else {
        None
    };
    guns.iter()
        .filter(|g| wanted.is_none_or(|w| g.station == w))
        .any(|g| g.rounds.iter().any(|(_, n)| *n > 0))
}

#[cfg(test)]
mod tests;
