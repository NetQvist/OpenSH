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
mod tests {
    use super::*;
    use opensh_sim::crew::CrewView;
    use opensh_sim::guns::FireMode;

    fn crew(away: &[Post]) -> Option<CrewView> {
        Some(CrewView {
            compartments: Vec::new(),
            members: Vec::new(),
            ashore: 0,
            refusal: None,
            away: away.to_vec(),
            labels: Vec::new(),
            voices: [None; 6],
        })
    }

    fn boat(p: &PlayerView) -> Boat<'_> {
        Boat {
            player: p,
            guns: &[],
        }
    }

    fn gun(station: GunStation, rounds: u32) -> StationView {
        StationView {
            station,
            guns: vec!["gun".into()],
            manned: true,
            ready: true,
            mode: FireMode::Hold,
            target: None,
            ammo: None,
            range: None,
            engage: None,
            aim: Default::default(),
            air: Default::default(),
            rounds: vec![(opensh_sim::guns::AmmoKind::HighExplosive, rounds)],
            firing: false,
            clip: 1,
            loaded: 1.0,
            mounts: Vec::new(),
        }
    }

    /// The line of a post's refusal.
    fn line(r: Option<Refusal>) -> Option<u32> {
        r.map(|r| match r {
            Refusal::Crew(CrewRefusal::PostEmpty(p)) => opensh_gamesound::messages::post_refusal(p),
            other => panic!("not a post's refusal: {other:?}"),
        })
    }

    #[test]
    fn each_empty_post_refuses_with_its_own_line() {
        let all = [
            (Officer::ChiefEngineer, "Leave decoys", 4970),
            (Officer::ChiefEngineer, "CE Periscope depth", 4970),
            (Officer::ChiefEngineer, "Rudder left", 4970),
            (Officer::ChiefEngineer, "CE maintain depth", 4970),
            (Officer::ChiefEngineer, "Heading to view", 4970),
            (Officer::Navigator, "Depth under keel", 4971),
            (Officer::Weapons, "WP Identify target", 4972),
            (Officer::Radio, "Play", 4973),
            (Officer::Sonar, "Normal sweep", 4974),
            (Officer::Watch, "WA Nearest visual contact", 4975),
        ];
        for (o, order, id) in all {
            let p = PlayerView {
                crew: crew(&[post(o)]),
                ..PlayerView::default()
            };
            assert_eq!(line(refusal(o, order, boat(&p))), Some(id), "{order}");
            // Another officer's empty post does not matter.
            let other = PlayerView {
                crew: crew(&[Post::ALL.into_iter().find(|q| *q != post(o)).unwrap()]),
                ..PlayerView::default()
            };
            assert_eq!(refusal(o, order, boat(&other)), None, "{order}");
        }
    }

    #[test]
    fn only_the_captains_own_orders_need_nobody() {
        let p = PlayerView {
            crew: crew(&Post::ALL),
            ..PlayerView::default()
        };
        for (o, order) in [
            (Officer::Navigator, "Plot course"),
            (Officer::Weapons, "WP Solution on map"),
            (Officer::ChiefEngineer, "CE Captains bed view"),
            (Officer::Weapons, ">Page torpedo"),
        ] {
            assert_eq!(refusal(o, order, boat(&p)), None, "{order}");
        }
    }

    #[test]
    fn the_radio_works_down_to_periscope_or_snorkel_depth() {
        let mut p = PlayerView::default();
        p.depths.periscope = 12.0;
        p.depths.snorkel = 10.0;
        let send = |p: &PlayerView| refusal(Officer::Radio, "&Send patrol report", boat(p));
        assert_eq!(send(&p), None, "surfaced");
        p.surfaced = false;
        p.keel_depth = 12.5;
        assert_eq!(send(&p), None, "periscope depth");
        p.keel_depth = 20.0;
        assert_eq!(send(&p), Some(Refusal::Line(REPORT_FAILED)));
        // The gramophone does not need the aerial.
        assert_eq!(refusal(Officer::Radio, "Play", boat(&p)), None);
    }

    #[test]
    fn missing_equipment_is_refused_with_its_line() {
        let p = PlayerView::default();
        let crew_line = |o, order| refusal(o, order, boat(&p));
        assert_eq!(
            crew_line(Officer::Sonar, "Precise range to contact"),
            Some(Refusal::Crew(CrewRefusal::SonarOff))
        );
        for order in [
            "&Man the deck gun",
            "DGuns Fire at will",
            "&DGuns Medium range",
        ] {
            assert_eq!(
                crew_line(Officer::Watch, order),
                Some(Refusal::Crew(CrewRefusal::NoDeckGun)),
                "{order}"
            );
        }
        for order in [
            "&Man the flak guns",
            "AAGuns Hold fire",
            "AAGuns Aim fighters",
        ] {
            assert_eq!(
                crew_line(Officer::Watch, order),
                Some(Refusal::Crew(CrewRefusal::NoFlakGun)),
                "{order}"
            );
        }
        // An order to both guns goes to the one fitted.
        let deck = [gun(GunStation::Deck, 10)];
        let fitted = Boat {
            player: &p,
            guns: &deck,
        };
        assert_eq!(refusal(Officer::Watch, "Hold fire", fitted), None);
        assert_eq!(
            refusal(Officer::Watch, "AAGuns Fire at will", fitted),
            Some(Refusal::Crew(CrewRefusal::NoFlakGun))
        );
    }

    #[test]
    fn a_radar_order_without_a_radar_does_nothing_silently() {
        let p = PlayerView::default();
        for order in ["&One sweep", "&Continuous sweep", "&Turn off"] {
            assert_eq!(
                refusal(Officer::Radio, order, boat(&p)),
                Some(Refusal::Silent),
                "{order}"
            );
        }
        // His post empty: his line first.
        let away = PlayerView {
            crew: crew(&[Post::Radio]),
            ..PlayerView::default()
        };
        assert_eq!(
            line(refusal(Officer::Radio, "&One sweep", boat(&away))),
            Some(4973)
        );
    }

    #[test]
    fn deck_work_needs_the_boat_surfaced_and_rounds() {
        let p = PlayerView {
            surfaced: false,
            ..PlayerView::default()
        };
        let deck = [gun(GunStation::Deck, 0)];
        let b = Boat {
            player: &p,
            guns: &deck,
        };
        assert_eq!(
            refusal(Officer::Watch, "&Man the deck gun", b),
            Some(Refusal::Crew(CrewRefusal::Submerged))
        );
        let up = PlayerView::default();
        let b = Boat {
            player: &up,
            guns: &deck,
        };
        assert_eq!(
            refusal(Officer::Watch, "DGuns Fire at will", b),
            Some(Refusal::Line(NO_AMMUNITION))
        );
    }
}
