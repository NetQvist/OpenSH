//! Streaming: which campaign groups come into and go out of a radius around the player
//! as time passes (`documentation/campaign/layers.md`, "Streaming").

use std::collections::BTreeSet;

use opensh_core::coords::GeoPos;

use crate::area::Area;
use crate::campaign::Campaign;
use crate::spawn::{GroupKey, SpawnGroup};
use crate::time::CampaignTime;

/// Hysteresis: a group leaves only beyond this multiple of the enter radius, so a group
/// on the edge does not flicker in and out.
pub const LEAVE_FACTOR: f64 = 1.2;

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

    /// Updates for time `t` and centre `centre`. Once a group has entered, the game owns
    /// its units (the sim moves, damages and sinks them); `left` is based on the
    /// campaign's own dead reckoning, so the game may prefer its own distance test for
    /// groups it simulates.
    pub fn update(&mut self, campaign: &Campaign, t: CampaignTime, centre: GeoPos) -> StreamUpdate {
        let near = campaign.spawns_in(
            t,
            &Area::around(centre, self.radius_m * LEAVE_FACTOR),
            self.seed,
        );
        let inner = Area::around(centre, self.radius_m);
        let mut update = StreamUpdate::default();
        let mut still = BTreeSet::new();
        for g in near {
            if self.active.contains(&g.key) {
                still.insert(g.key);
            } else if inner.contains(g.position.east(), g.position.north()) {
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
}
