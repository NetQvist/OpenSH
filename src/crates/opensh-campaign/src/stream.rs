//! Streaming: which campaign groups come into and go out of a radius around the player
//! as time passes (`documentation/campaign/layers.md`, "Streaming").

use std::collections::BTreeSet;

use opensh_core::coords::{GeoPos, WorldPos};

use crate::area::Area;
use crate::campaign::Campaign;
use crate::spawn::{GroupKey, SpawnGroup};
use crate::time::CampaignTime;

/// Hysteresis: a group leaves only beyond this multiple of the enter radius, so a group
/// on the edge does not flicker in and out.
pub const LEAVE_FACTOR: f64 = 1.2;

/// How far from the centre, as a multiple of the enter radius, the campaign is asked
/// whether it still has a group the game moved away from its dead reckoning (*ours*: the
/// sim's courses part from the campaign's by tens of kilometres at most).
pub const STILL_THERE_FACTOR: f64 = 3.0;

/// A unit of a group in play farther than this from its station in the formation (without
/// one: from the formation's centre) has fallen out of the group ([`stragglers`]; map
/// metres, *ours*; the tunable `stream.straggle_distance`).
pub const STRAGGLE_DISTANCE_M: f64 = 5000.0;

/// A unit of a group in play slower than this while its formation sails on has stopped
/// ([`stragglers`]; m/s, about half a knot, *ours*; the tunable `stream.stopped_speed`).
pub const STOPPED_SPEED_MS: f64 = 0.25;

/// Where the game has an active group's units (`Streamer::update_with`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct InPlay {
    /// The mean position of its units in play (the living, else the wrecks).
    pub position: WorldPos,
    /// Some of its units are alive (a group of wrecks only is the game's alone).
    pub alive: bool,
    /// The player holds one of its living units: a contact of one of the boat's sensors,
    /// or within the reach of her eyes, radar, hydrophone or sonar. Such a group never
    /// leaves play, wherever its centre is and whether or not the campaign still has it.
    pub held: bool,
}

/// One unit of a group in play as the game has it ([`stragglers`]).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct UnitInPlay {
    /// Where it is (map metres).
    pub position: WorldPos,
    /// It is afloat (else a wreck).
    pub alive: bool,
    /// The game took it out of its formation: it straggles (after its first damage, or
    /// fallen behind) or its convoy scattered.
    pub fallen_out: bool,
    /// Its speed (m/s, ahead or astern alike).
    pub speed: f64,
    /// Where its station in the formation is now, while it keeps one (map metres).
    pub station: Option<WorldPos>,
}

/// When a unit has fallen out of its group in play ([`stragglers`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StraggleRule {
    /// Farther than this from its station, else from the formation's centre (map metres).
    pub distance_m: f64,
    /// Slower than this while the formation sails on (m/s).
    pub stopped_ms: f64,
}

impl Default for StraggleRule {
    fn default() -> Self {
        StraggleRule {
            distance_m: STRAGGLE_DISTANCE_M,
            stopped_ms: STOPPED_SPEED_MS,
        }
    }
}

/// The units of a group in play that have fallen out of it (indices into `units`,
/// ascending): each then streams as a group of its own, by its own position
/// ([`Streamer::split_stays`]), sailing on or lying stopped independent of its group.
///
/// The formation is the living units the game keeps in it (not fallen out) that have not
/// stopped ([`StraggleRule::stopped_ms`]); its centre is the median of their positions (east
/// and north apart, so one unit far off does not move it). While it has
/// any, a living unit falls out when the game took it out of the formation, when it has
/// stopped, or when it lies farther than [`StraggleRule::distance_m`] from its station
/// ([`UnitInPlay::station`]; so the formation's own size does not count), or without a station
/// from that centre, and every wreck falls out (it stays where it sank). A group whose living units are all out
/// of formation or stopped (a scattered convoy, a group lying still) has the median of its
/// living units as its centre and splits by the distance alone; a group of wrecks only
/// splits not at all. The group always keeps one living unit: when every one would go,
/// the one nearest the centre stays (the first of equals). *Ours.*
pub fn stragglers(units: &[UnitInPlay], rule: &StraggleRule) -> Vec<usize> {
    let living: Vec<usize> = (0..units.len()).filter(|&i| units[i].alive).collect();
    let out_of_line = |u: &UnitInPlay| u.fallen_out || u.speed < rule.stopped_ms;
    let formation: Vec<usize> = living
        .iter()
        .copied()
        .filter(|&i| !out_of_line(&units[i]))
        .collect();
    let core = if formation.is_empty() {
        &living
    } else {
        &formation
    };
    if core.is_empty() {
        return Vec::new();
    }
    let median = |axis: fn(&WorldPos) -> f64| {
        let mut v: Vec<f64> = core.iter().map(|&i| axis(&units[i].position)).collect();
        v.sort_by(f64::total_cmp);
        let n = v.len();
        0.5 * (v[(n - 1) / 2] + v[n / 2])
    };
    let centre = WorldPos::new(median(|p| p.0.x), 0.0, median(|p| p.0.z));
    let off = |i: usize| units[i].position.horizontal_distance(centre);
    let astray = |u: &UnitInPlay| {
        u.position.horizontal_distance(u.station.unwrap_or(centre)) > rule.distance_m
    };
    let mut out: Vec<usize> = (0..units.len())
        .filter(|&i| {
            let u = &units[i];
            !u.alive || (!formation.is_empty() && out_of_line(u)) || astray(u)
        })
        .collect();
    if living.iter().all(|i| out.contains(i))
        && let Some(keep) = living
            .iter()
            .copied()
            .min_by(|&a, &b| off(a).total_cmp(&off(b)).then(a.cmp(&b)))
    {
        out.retain(|&i| i != keep);
    }
    out
}

/// Changes since the previous [`Streamer::update`].
#[derive(Debug, Clone, PartialEq, Default)]
pub struct StreamUpdate {
    /// Groups now inside the enter radius that were not active before, placed at the
    /// update time.
    pub entered: Vec<SpawnGroup>,
    /// Active groups now beyond the leave radius, or no longer in the campaign at all
    /// (route ended, exit date passed).
    pub left: Vec<GroupKey>,
}

/// Tracks the groups near a moving centre.
#[derive(Debug, Clone)]
pub struct Streamer {
    radius_m: f64,
    seed: u64,
    active: BTreeSet<GroupKey>,
}

impl Streamer {
    /// A streamer that brings groups in within `radius_m` map metres and lets them go
    /// beyond `radius_m * LEAVE_FACTOR`; `seed` is the campaign seed.
    pub fn new(radius_m: f64, seed: u64) -> Self {
        Streamer {
            radius_m,
            seed,
            active: BTreeSet::new(),
        }
    }

    /// Keys of the groups currently active.
    pub fn active(&self) -> impl Iterator<Item = &GroupKey> {
        self.active.iter()
    }

    /// Sets the active groups (restoring a patrol save: the groups in play when it was
    /// saved).
    pub fn set_active(&mut self, keys: impl IntoIterator<Item = GroupKey>) {
        self.active = keys.into_iter().collect();
    }

    /// Marks a group as no longer active without a `left` report (e.g. the game removed it
    /// after it was sunk). The next update offers it again under the same key while it is
    /// still inside the radius, so the caller filters what it removed for good (the game
    /// uses [`Self::update_with`] and leaves sunk ships out itself).
    pub fn forget(&mut self, key: &GroupKey) {
        self.active.remove(key);
    }

    /// Updates for time `t` and centre `centre`, every group judged by the campaign's own
    /// dead reckoning ([`Self::update_with`] without the game's positions).
    pub fn update(&mut self, campaign: &Campaign, t: CampaignTime, centre: GeoPos) -> StreamUpdate {
        self.update_with(campaign, t, centre, |_| None)
    }

    /// Updates for time `t` and centre `centre`. Once a group has entered, the game owns
    /// its units (the sim moves, damages and sinks them), and `in_play` says where they are:
    /// such a group leaves when they are beyond the leave radius, or when the campaign no
    /// longer has it (route ended, exit date passed) while some of them live; a group of
    /// wrecks only leaves by its wrecks' position; a group the player holds
    /// ([`InPlay::held`]) never leaves. A group the game has nothing of (`None`) is judged
    /// by the campaign's dead reckoning.
    pub fn update_with(
        &mut self,
        campaign: &Campaign,
        t: CampaignTime,
        centre: GeoPos,
        in_play: impl Fn(GroupKey) -> Option<InPlay>,
    ) -> StreamUpdate {
        let outer = Area::around(centre, self.radius_m * LEAVE_FACTOR);
        let near = campaign.spawns_in(t, &outer, self.seed);
        let inner = Area::around(centre, self.radius_m);
        let mut update = StreamUpdate::default();
        let mut still = BTreeSet::new();
        let near_keys: BTreeSet<GroupKey> = near.iter().map(|g| g.key).collect();
        // Groups the game moved out of the campaign's reach near here: asked once.
        let mut wide: Option<BTreeSet<GroupKey>> = None;
        for &key in &self.active {
            let Some(p) = in_play(key) else {
                if near_keys.contains(&key) {
                    still.insert(key);
                }
                continue;
            };
            // What the player holds never leaves play.
            if p.held {
                still.insert(key);
                continue;
            }
            if !outer.contains(p.position.east(), p.position.north()) {
                continue;
            }
            let exists = !p.alive
                || near_keys.contains(&key)
                || wide
                    .get_or_insert_with(|| {
                        let area = Area::around(centre, self.radius_m * STILL_THERE_FACTOR);
                        campaign
                            .spawns_in(t, &area, self.seed)
                            .into_iter()
                            .map(|g| g.key)
                            .collect()
                    })
                    .contains(&key);
            if exists {
                still.insert(key);
            }
        }
        for g in near {
            if !self.active.contains(&g.key)
                && inner.contains(g.position.east(), g.position.north())
            {
                still.insert(g.key);
                update.entered.push(g);
            }
        }
        update.left = self.active.difference(&still).copied().collect();
        self.active = still;
        update
    }

    /// Whether a group split off a group in play ([`stragglers`]; the game's alone, the
    /// campaign has no such group) stays in play with the player's boat at `centre`: while
    /// the player holds it, else while it lies within the leave radius. It never enters again
    /// on its own: once gone, its unit comes back with its campaign group.
    pub fn split_stays(&self, centre: GeoPos, p: &InPlay) -> bool {
        p.held
            || Area::around(centre, self.radius_m * LEAVE_FACTOR)
                .contains(p.position.east(), p.position.north())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layers::tests::RND;
    use crate::layers::{Layer, parse_layer};
    use crate::roster::Roster;
    use opensh_core::coords::METRES_PER_DEGREE;

    #[test]
    fn groups_enter_and_leave() {
        let file = parse_layer(RND.as_bytes(), Layer::Random).unwrap();
        let c = Campaign::from_layers(vec![(Layer::Random, file)], Roster::default());
        // Watch a point 300 km along the route (the route runs east along 50 N).
        let centre = GeoPos::new(300_000.0 / METRES_PER_DEGREE, 50.0, 0.0);
        let mut s = Streamer::new(50_000.0, 1);
        let mut entered = 0;
        let mut left = 0;
        let mut t = CampaignTime::from_codes(19410101, 0).unwrap();
        let end = CampaignTime::from_codes(19410110, 0).unwrap();
        while t < end {
            let u = s.update(&c, t, centre);
            entered += u.entered.len();
            left += u.left.len();
            t = t.plus_minutes(30.0);
        }
        // One convoy a day passes the point: about nine in nine days.
        assert!((8..=9).contains(&entered), "{entered}");
        assert!(left + s.active().count() == entered);
    }

    #[test]
    fn a_group_in_play_leaves_by_where_the_game_has_it() {
        let file = parse_layer(RND.as_bytes(), Layer::Random).unwrap();
        let c = Campaign::from_layers(vec![(Layer::Random, file)], Roster::default());
        let centre = GeoPos::new(300_000.0 / METRES_PER_DEGREE, 50.0, 0.0);
        let mut s = Streamer::new(50_000.0, 1);
        let mut t = CampaignTime::from_codes(19410101, 0).unwrap();
        let key = loop {
            if let Some(g) = s.update(&c, t, centre).entered.first() {
                break g.key;
            }
            t = t.plus_minutes(30.0);
        };
        // Two days on its reckoning is far away; its wrecks lie here: it stays.
        let wrecks = |k: GroupKey| {
            (k == key).then_some(InPlay {
                position: WorldPos::from_geo(centre),
                alive: false,
                held: false,
            })
        };
        let later = t.plus_minutes(2.0 * 24.0 * 60.0);
        let u = s.update_with(&c, later, centre, wrecks);
        assert!(!u.left.contains(&key) && s.active().any(|k| *k == key));
        // Without the game's units it goes by the reckoning.
        let u = s.update_with(&c, later, centre, |_| None);
        assert!(u.left.contains(&key));
    }

    /// The first group to enter around `centre` (the test layer's convoy) and its time.
    fn first_entry(s: &mut Streamer, c: &Campaign, centre: GeoPos) -> (GroupKey, CampaignTime) {
        let mut t = CampaignTime::from_codes(19410101, 0).unwrap();
        loop {
            if let Some(g) = s.update(c, t, centre).entered.first() {
                return (g.key, t);
            }
            t = t.plus_minutes(30.0);
        }
    }

    #[test]
    fn a_group_the_player_holds_never_leaves() {
        let file = parse_layer(RND.as_bytes(), Layer::Random).unwrap();
        let c = Campaign::from_layers(vec![(Layer::Random, file)], Roster::default());
        let centre = GeoPos::new(300_000.0 / METRES_PER_DEGREE, 50.0, 0.0);
        let mut s = Streamer::new(50_000.0, 1);
        let (key, t) = first_entry(&mut s, &c, centre);
        // Its living units' centre is far beyond the leave radius, and the campaign no
        // longer has it there; one of them lies in the boat's sight: it stays.
        let far = WorldPos::from_geo(GeoPos::new(10.0, 50.0, 0.0));
        let held = |k: GroupKey| {
            (k == key).then_some(InPlay {
                position: far,
                alive: true,
                held: true,
            })
        };
        let later = t.plus_minutes(30.0 * 24.0 * 60.0);
        let u = s.update_with(&c, later, centre, held);
        assert!(!u.left.contains(&key) && s.active().any(|k| *k == key));
        // Out of the boat's reach it goes.
        let lost = |k: GroupKey| {
            (k == key).then_some(InPlay {
                position: far,
                alive: true,
                held: false,
            })
        };
        assert!(s.update_with(&c, later, centre, lost).left.contains(&key));
    }

    fn unit(east: f64, speed: f64) -> UnitInPlay {
        UnitInPlay {
            position: WorldPos::new(east, 0.0, 0.0),
            alive: true,
            fallen_out: false,
            speed,
            station: None,
        }
    }

    #[test]
    fn units_that_fall_out_of_their_group_split_off() {
        let rule = StraggleRule::default();
        let formation = [unit(0.0, 4.0), unit(600.0, 4.0), unit(1200.0, 4.0)];
        assert!(stragglers(&formation, &rule).is_empty());
        // Taken out of the formation by the game, stopped, too far off, a wreck.
        let mut units = formation.to_vec();
        units.push(UnitInPlay {
            fallen_out: true,
            ..unit(900.0, 3.0)
        });
        units.push(unit(300.0, 0.1));
        units.push(unit(9000.0, 4.0));
        units.push(UnitInPlay {
            alive: false,
            ..unit(100.0, 0.0)
        });
        assert_eq!(stragglers(&units, &rule), vec![3, 4, 5, 6]);
        // A scattered convoy splits by the distance alone; a group lying still stays one.
        let scattered = [
            UnitInPlay {
                fallen_out: true,
                ..unit(0.0, 4.0)
            },
            UnitInPlay {
                fallen_out: true,
                ..unit(2000.0, 4.0)
            },
            UnitInPlay {
                fallen_out: true,
                ..unit(30_000.0, 4.0)
            },
        ];
        assert_eq!(stragglers(&scattered, &rule), vec![2]);
        // An escort on her station in a wide screen stays; one 6 km off it falls out.
        let station = |east: f64| Some(WorldPos::new(east, 0.0, 0.0));
        let screened = [
            unit(0.0, 4.0),
            unit(600.0, 4.0),
            UnitInPlay {
                station: station(8000.0),
                ..unit(8100.0, 5.0)
            },
            UnitInPlay {
                station: station(-7400.0),
                ..unit(-1400.0, 5.0)
            },
        ];
        assert_eq!(stragglers(&screened, &rule), vec![3]);
        let still = [unit(0.0, 0.0), unit(800.0, 0.0)];
        assert!(stragglers(&still, &rule).is_empty());
        // Two ships far apart: the group keeps the first of the two equally near.
        let apart = [unit(0.0, 4.0), unit(20_000.0, 4.0)];
        assert_eq!(stragglers(&apart, &rule), vec![1]);
        // Wrecks only, or a lone ship: nothing splits.
        let wrecks = [
            UnitInPlay {
                alive: false,
                ..unit(0.0, 0.0)
            },
            UnitInPlay {
                alive: false,
                ..unit(9000.0, 0.0)
            },
        ];
        assert!(stragglers(&wrecks, &rule).is_empty());
        assert!(stragglers(&[unit(0.0, 0.0)], &rule).is_empty());
    }

    /// A crippled ship stopped beside the boat stays in play while her convoy streams out.
    #[test]
    fn a_crippled_ship_beside_the_boat_stays_while_her_convoy_leaves() {
        let file = parse_layer(RND.as_bytes(), Layer::Random).unwrap();
        let c = Campaign::from_layers(vec![(Layer::Random, file)], Roster::default());
        let centre = GeoPos::new(300_000.0 / METRES_PER_DEGREE, 50.0, 0.0);
        let boat = WorldPos::from_geo(centre);
        let mut s = Streamer::new(50_000.0, 1);
        let (key, t) = first_entry(&mut s, &c, centre);
        // The convoy sailed on 80 km east; the crippled ship lies stopped 2 km off the boat.
        let away = |m: f64| WorldPos(boat.0 + glam::DVec3::new(m, 0.0, 0.0));
        let mut units: Vec<UnitInPlay> = (0..4).map(|_| unit(0.0, 4.0)).collect();
        for (k, u) in units.iter_mut().enumerate() {
            u.position = away(80_000.0 + 500.0 * k as f64);
        }
        units.push(UnitInPlay {
            position: away(2000.0),
            alive: true,
            fallen_out: true,
            speed: 0.0,
            station: None,
        });
        let split = stragglers(&units, &StraggleRule::default());
        assert_eq!(split, vec![4]);
        // The group's centre, without her, is beyond the leave radius: it leaves.
        let convoy = InPlay {
            position: away(80_750.0),
            alive: true,
            held: false,
        };
        let u = s.update_with(&c, t.plus_minutes(60.0), centre, |k| {
            (k == key).then_some(convoy)
        });
        assert!(u.left.contains(&key));
        // She streams by her own position: she stays, held or not.
        let her = InPlay {
            position: units[4].position,
            alive: true,
            held: false,
        };
        assert!(s.split_stays(centre, &her));
        let gone = InPlay {
            position: away(70_000.0),
            ..her
        };
        assert!(!s.split_stays(centre, &gone));
        assert!(s.split_stays(centre, &InPlay { held: true, ..gone }));
    }

    /// Removing a traffic group from play mid-route (sunk, its wrecks then streamed out)
    /// leaves the next group of its layer on the same route where it was: it enters at the
    /// same update, at the same place, with the same rest of the route, as when nothing was
    /// removed (a placement is a function of the template, the time and the seed alone).
    #[test]
    fn removing_a_group_mid_route_moves_the_next_on_its_route_not_a_step() {
        let campaign = || {
            let file = parse_layer(RND.as_bytes(), Layer::Random).unwrap();
            Campaign::from_layers(vec![(Layer::Random, file)], Roster::default())
        };
        let (c, c_ref) = (campaign(), campaign());
        let centre = GeoPos::new(300_000.0 / METRES_PER_DEGREE, 50.0, 0.0);
        let mut s = Streamer::new(50_000.0, 1);
        let mut reference = Streamer::new(50_000.0, 1);
        let mut t = CampaignTime::from_codes(19410101, 0).unwrap();
        let end = CampaignTime::from_codes(19410106, 0).unwrap();
        // The first group in play: its key and when it entered.
        let mut first: Option<(GroupKey, CampaignTime)> = None;
        let mut wreck: Option<WorldPos> = None;
        let mut first_left = false;
        let (mut entered, mut entered_ref) = (Vec::new(), Vec::new());
        while t < end {
            entered_ref.extend(
                reference
                    .update(&c_ref, t, centre)
                    .entered
                    .into_iter()
                    .map(|g| (t, g)),
            );
            // An hour after it entered it is sunk where it then is; two hours later its
            // wrecks are out of play.
            if let Some((key, at)) = first
                && wreck.is_none()
                && t >= at.plus_minutes(60.0)
            {
                let all = Area::around(centre, 1_000_000.0);
                let g = c.spawns_in(t, &all, 1).into_iter().find(|g| g.key == key);
                wreck = Some(g.expect("mid-route").position);
            }
            let sunk = |k: GroupKey| {
                let (key, at) = first?;
                let position = if t >= at.plus_minutes(180.0) {
                    WorldPos::from_geo(GeoPos::new(20.0, 50.0, 0.0))
                } else {
                    wreck?
                };
                (k == key).then_some(InPlay {
                    position,
                    alive: false,
                    held: false,
                })
            };
            let u = s.update_with(&c, t, centre, sunk);
            first_left |= first.is_some_and(|(k, _)| u.left.contains(&k));
            for g in u.entered {
                if first.is_none() {
                    first = Some((g.key, t));
                }
                entered.push((t, g));
            }
            t = t.plus_minutes(30.0);
        }
        let (key, _) = first.expect("a group entered");
        assert!(first_left && wreck.is_some(), "the first group was removed");
        let others = |v: Vec<(CampaignTime, SpawnGroup)>| -> Vec<(CampaignTime, SpawnGroup)> {
            v.into_iter().filter(|(_, g)| g.key != key).collect()
        };
        let (entered, entered_ref) = (others(entered), others(entered_ref));
        assert!(
            entered_ref.iter().any(|(_, g)| g.key.layer == key.layer
                && g.key.index == key.index
                && g.key.instance > key.instance),
            "the next group of the route enters"
        );
        assert_eq!(entered, entered_ref);
    }

    /// The test layer with a branched route: at its first waypoint (300 km east) the convoy
    /// sails on to a detour 300 km north-east or jumps straight to the third waypoint, at 50 %.
    fn branched_campaign() -> Campaign {
        let wp = |n: u32, long: f64, lat: f64, jump: &str| {
            format!(
                "[RndGroup 1.Waypoint {n}]\r\nSpeed=10.000000\r\nRadius=0.000000\r\n{jump}\r\n\
                 Long={long:.6}\r\nLat={lat:.6}\r\nHeight=0.000000\r\n\r\n"
            )
        };
        let start = RND.find("[RndGroup 1.Waypoint 1]").unwrap();
        let end = RND.find("[EditorParams]").unwrap();
        let text = format!(
            "{}{}{}{}{}{}",
            &RND[..start],
            wp(1, 300_000.0, 6_000_000.0, "Loop=2\r\nLoopProbability=50"),
            wp(2, 600_000.0, 6_300_000.0, "Loop=-1\r\nLoopProbability=100"),
            wp(3, 900_000.0, 6_000_000.0, "Loop=-1\r\nLoopProbability=100"),
            wp(
                4,
                1_200_000.0,
                6_000_000.0,
                "Loop=-1\r\nLoopProbability=100"
            ),
            &RND[end..],
        );
        let file = parse_layer(text.as_bytes(), Layer::Random).unwrap();
        Campaign::from_layers(vec![(Layer::Random, file)], Roster::default())
    }

    /// Every group of the campaign at `t` (one seed).
    fn all_groups(c: &Campaign, t: CampaignTime) -> Vec<SpawnGroup> {
        let everywhere = Area::around(GeoPos::new(5.0, 50.0, 0.0), 5_000_000.0);
        c.spawns_in(t, &everywhere, 1)
    }

    /// Where group `key` is at `t` (map metres north of the start line).
    fn north_of(c: &Campaign, key: GroupKey, t: CampaignTime) -> f64 {
        let g = all_groups(c, t).into_iter().find(|g| g.key == key);
        g.expect("still at sea").position.north() - 6_000_000.0
    }

    /// An attacked convoy takes the way of its branch that leads away from the attack;
    /// unattacked (and so without the extra) each takes its roll.
    #[test]
    fn an_attacked_convoy_takes_the_way_away_from_the_attack() {
        let day = |d: u32| CampaignTime::from_codes(19410100 + i64::from(d), 100).unwrap();
        let rolled = branched_campaign();
        assert_eq!(
            rolled.route_branches(),
            crate::RouteBranches {
                routes: 1,
                branched: 1,
                convoys: 1
            }
        );
        // A day and a half after each set out it is past the branch: on the detour north or
        // on the straight way.
        let keys: Vec<GroupKey> = (2..12)
            .filter_map(|d| all_groups(&rolled, day(d)).into_iter().map(|g| g.key).max())
            .collect();
        assert_eq!(keys.len(), 10);
        let later = |k: &GroupKey| day(k.instance + 1).plus_minutes(36.0 * 60.0);
        let ways: Vec<bool> = keys
            .iter()
            .map(|k| north_of(&rolled, *k, later(k)) > 1000.0)
            .collect();
        assert!(ways.contains(&true) && ways.contains(&false), "{ways:?}");
        // Attacked an hour after setting out from near the detour: each takes the straight
        // way; from 80 km south of it: the detour north.
        let near_detour = WorldPos::from_mission(500_000.0, 6_200_000.0, 0.0);
        for (side, detour) in [(None, false), (Some(-80_000.0), true)] {
            let c = branched_campaign();
            for k in &keys {
                let t = day(k.instance + 1);
                let g = all_groups(&c, t).into_iter().find(|g| g.key == *k).unwrap();
                // The placement before the attack is kept; the reroute makes it again.
                north_of(&c, *k, later(k));
                let from = side.map_or(near_detour, |d| {
                    WorldPos::from_mission(g.position.east(), g.position.north() + d, 0.0)
                });
                let r = c.reroute(*k, t, 1, Some(from)).expect("a branch ahead");
                assert_eq!((r.waypoint, r.take, r.route_len), (0, !detour, 4));
                // The route it sails in play keeps that way.
                let g = all_groups(&c, t).into_iter().find(|g| g.key == *k).unwrap();
                assert_eq!(g.route[0].loop_probability, if detour { 0 } else { 100 });
                assert_eq!(north_of(&c, *k, later(k)) > 1000.0, detour, "{k:?}");
            }
            // Saved and loaded into a new campaign, the same placements.
            let saved = opensh_save::to_value(&c.reroutes());
            let loaded = branched_campaign();
            loaded.set_reroutes(opensh_save::from_value(&saved).unwrap());
            for k in &keys {
                assert_eq!(north_of(&loaded, *k, later(k)), north_of(&c, *k, later(k)));
            }
            // The groups not rerouted keep their rolls.
            assert_eq!(
                all_groups(&c, day(20)).len(),
                all_groups(&rolled, day(20)).len()
            );
        }
        // Past its branch (the next waypoint beyond it) or on a route without one: no reroute.
        let c = branched_campaign();
        assert!(c.reroute(keys[0], later(&keys[0]), 1, None).is_none());
        assert!(c.reroutes().is_empty());
        let file = parse_layer(RND.as_bytes(), Layer::Random).unwrap();
        let straight = Campaign::from_layers(vec![(Layer::Random, file)], Roster::default());
        let k = all_groups(&straight, day(3)).first().unwrap().key;
        assert!(straight.reroute(k, day(3), 1, None).is_none());
        assert_eq!(straight.route_branches().branched, 0);
    }

    #[test]
    fn the_straggle_rule_is_the_tunables_defaults() {
        use opensh_sim::tunables::Tunable;
        assert_eq!(
            Tunable::StreamStraggleDistance.def().default,
            STRAGGLE_DISTANCE_M
        );
        assert_eq!(Tunable::StreamStoppedSpeed.def().default, STOPPED_SPEED_MS);
    }
}
