//! Reroutes after attacks (OpenSH's own extra `convoy_reroute`;
//! `documentation/campaign/living-world.md`, "Reroutes after attacks"): an attacked convoy takes the way of
//! the next branch of its route that leads farther from the attack, and every placement
//! follows that choice from then on.

use opensh_sim::mission::mis::MisWaypoint;

use super::*;
use crate::route::Reroute;

/// The campaign's [`Reroutes`], shared by every placement (a copy starts with the same
/// reroutes).
#[derive(Default)]
pub(super) struct RerouteTable(Mutex<Reroutes>);

impl RerouteTable {
    /// A copy of the reroutes.
    pub(super) fn get(&self) -> Reroutes {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    fn with(&self, f: impl FnOnce(&mut Reroutes)) {
        f(&mut self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner));
    }
}

impl Clone for RerouteTable {
    fn clone(&self) -> Self {
        RerouteTable(Mutex::new(self.get()))
    }
}

impl std::fmt::Debug for RerouteTable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("RerouteTable").field(&self.get()).finish()
    }
}

/// How many sea routes of the campaign have a branch the extra `convoy_reroute` can take
/// ([`Campaign::route_branches`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RouteBranches {
    /// Sea routes: random group templates and scripted groups and units of the sea
    /// category with waypoints.
    pub routes: usize,
    /// Of these, the routes with a branch ([`route::branch_ahead`] from the start).
    pub branched: usize,
    /// Of the branched, those of two or more ships (a random template counting its units'
    /// `No`; a scripted group its units).
    pub convoys: usize,
}

/// `points` with each jump's chance as the template's waypoints give it (a placement
/// settles the rerouted ones, [`Reroutes::settle`]).
fn template_jumps(mut points: Vec<PathPoint>, waypoints: &[MisWaypoint]) -> Vec<PathPoint> {
    for (p, w) in points.iter_mut().zip(waypoints) {
        p.jump = p.jump.map(|(to, _)| (to, w.loop_probability.clamp(0, 100)));
    }
    points
}

/// The template's route without randomised waypoints (for counting branches).
fn template_points(waypoints: &[MisWaypoint]) -> Vec<PathPoint> {
    path_points(waypoints, |_| Roll::new(0, Purpose::Waypoint, &[]))
}

impl Campaign {
    /// The groups' reroutes ([`Self::reroute`]): saved with a patrol.
    pub fn reroutes(&self) -> Reroutes {
        self.reroutes.get()
    }

    /// Sets the groups' reroutes (a loaded patrol's); the placements kept are made again.
    pub fn set_reroutes(&self, reroutes: Reroutes) {
        self.edit_reroutes(|r| *r = reroutes);
    }

    /// Changes the reroutes and drops the placements kept, under the placements' lock (so no
    /// placement made with the old reroutes is kept after it).
    fn edit_reroutes(&self, f: impl FnOnce(&mut Reroutes)) {
        let mut slots = self
            .memo
            .slots
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        self.reroutes.with(f);
        slots.clear();
    }

    /// A convoy attacked at `from` (map position; `None`: where the campaign has it at `t`)
    /// takes the way of the next branch of its route ahead that leads farther from there
    /// ([`route::far_way`]): from then on every placement of it follows that way whatever the
    /// roll, and a route in play keeps it ([`Reroutes::settle`]). A convoy is a group of the
    /// sea category of two or more ships, under way on a route of the random or scripted
    /// layer; a route that loops back, one without a branch ahead, or a branch whose ways lead
    /// equally far keeps its course (`None`). A later attack before the branch decides it
    /// again. Never adds a waypoint: only the data's branches are taken.
    pub fn reroute(
        &self,
        key: GroupKey,
        t: CampaignTime,
        seed: u64,
        from: Option<WorldPos>,
    ) -> Option<Reroute> {
        let current = self.reroutes.get();
        let (placed, waypoints, group) = match key.layer {
            Layer::Random => {
                let e = self.random.get(key.index as usize)?;
                let g = &e.group;
                let k = i64::from(key.instance);
                let spawned = g
                    .window
                    .entry
                    .0
                    .checked_add(k.checked_mul(g.interval_min)?)?;
                if spawned > t.0 {
                    return None;
                }
                let placed = place_random(g, key.index, k, spawned, t, seed, &current)?;
                let group = self.compose_random(g, &placed, t, seed)?;
                (placed, g.waypoints.as_slice(), group)
            }
            Layer::Scripted => {
                let e = self.scripted.get(key.index as usize)?;
                let placed = scripted_placement(e, Layer::Scripted, key.index, t, seed, &current)?;
                let group = self.compose_scripted(&e.group, &placed, t)?;
                (placed, e.group.leader().unit.waypoints.as_slice(), group)
            }
            Layer::Land => return None,
        };
        if group.category != GroupCategory::Sea
            || group.units.len() < 2
            || placed.motion.state != MotionState::Moving
        {
            return None;
        }
        let points = template_jumps(placed.points, waypoints);
        let branch = route::branch_ahead(&points, placed.motion.next?)?;
        let from = from.map_or((placed.motion.east, placed.motion.north), |p| {
            (p.east(), p.north())
        });
        let take = route::far_way(&points, branch, from)?;
        let r = Reroute {
            key,
            waypoint: branch.at,
            take,
            route_len: points.len(),
            at: t,
        };
        self.edit_reroutes(|table| table.insert(r));
        tracing::info!(
            group = group.name,
            waypoint = branch.at,
            take,
            "convoy rerouted after an attack"
        );
        Some(r)
    }

    /// How many of the campaign's sea routes have a branch ([`RouteBranches`]).
    pub fn route_branches(&self) -> RouteBranches {
        let mut out = RouteBranches::default();
        let mut count = |points: &[PathPoint], ships: usize| {
            out.routes += 1;
            if route::branch_ahead(points, 0).is_some() {
                out.branched += 1;
                out.convoys += usize::from(ships >= 2);
            }
        };
        for e in &self.random {
            let g = &e.group;
            if g.category == GroupCategory::Sea && !g.waypoints.is_empty() {
                let ships: u32 = g.units.iter().map(|u| u.count).sum();
                count(&template_points(&g.waypoints), ships as usize);
            }
        }
        for e in &self.scripted {
            let g = &e.group;
            let route = &g.leader().unit.waypoints;
            if g.category == GroupCategory::Sea && !route.is_empty() {
                count(&template_points(route), g.units.len());
            }
        }
        out
    }
}
