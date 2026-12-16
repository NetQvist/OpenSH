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

/// Where the game has an active group's units (`Streamer::update_with`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InPlay {
    /// The mean position of its units in play (the living, else the wrecks).
    pub position: WorldPos,
    /// Some of its units are alive (a group of wrecks only is the game's alone).
    pub alive: bool,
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
    /// after it was sunk); it can enter again only under a new key.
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
    /// wrecks only leaves by its wrecks' position. A group the game has nothing of
    /// (`None`) is judged by the campaign's dead reckoning.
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
            })
        };
        let later = t.plus_minutes(2.0 * 24.0 * 60.0);
        let u = s.update_with(&c, later, centre, wrecks);
        assert!(!u.left.contains(&key) && s.active().any(|k| *k == key));
        // Without the game's units it goes by the reckoning.
        let u = s.update_with(&c, later, centre, |_| None);
        assert!(u.left.contains(&key));
    }
}
