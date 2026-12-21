//! The hazards' tick: hulls near fields, the field cache, the pairs of hulls and fields; the
//! blasts' pass (mines, then explosive objects).

use super::*;

/// The hull box of a live submarine or surface ship (`None` for other units and hulls
/// without dimensions).
pub(super) fn unit_hull(state: &SimState, id: UnitId) -> Option<Hull> {
    let info = &state.units[id.index()];
    if !info.alive || info.removed {
        return None;
    }
    let body = &state.bodies[id.index()];
    // Keel below and top above the body's reference point, mass.
    let (hull, bottom, top, mass, surfaced, ship) = match &state.class_of(id).params {
        ClassParams::Submarine(p) if info.kind == UnitKind::Submarine => (
            p.ship.hull,
            p.depths.datum(),
            p.tower_height(),
            p.submerged_mass.max(p.ship.mass),
            crate::physics::SubmarineParams::surfaced(body),
            false,
        ),
        ClassParams::Ship(p) if info.kind == UnitKind::Ship => {
            let top = crate::damage::HullProfile::for_class(state.class_of(id))
                .map_or(p.hull.draught, |d| d.height);
            (p.hull, p.hull.draught, top, p.mass, false, true)
        }
        _ => return None,
    };
    if hull.length <= 0.0 || hull.beam <= 0.0 {
        return None;
    }
    let f = body.forward();
    let forward = DVec2::new(f.x, f.z).normalize_or_zero();
    Some(Hull {
        centre: DVec2::new(body.position.x, body.position.z),
        forward,
        right: forward.perp(),
        half: DVec2::new(hull.length / 2.0, hull.beam / 2.0),
        bottom: body.position.y - bottom,
        top: body.position.y + top,
        mass,
        surfaced,
        ship,
    })
}

impl Hull {
    /// True if a field of `owner` acts on this hull of `side`.
    pub(super) fn threatened(&self, owner: FieldOwner, side: Side) -> bool {
        if self.ship {
            owner.threatens_ship(side)
        } else {
            owner.threatens(side)
        }
    }

    /// True if a mine at `p` with a body `radius` across touches the hull: its depth within
    /// the hull's height (keel to top) and its body within `radius` of the hull's outline
    /// across (the observer's reading, 2026-12-14: the swept width is the beam and the
    /// mine, and a mine counts only if its depth lies within the hull).
    pub(super) fn touches(&self, p: DVec3, radius: f64) -> bool {
        if p.y < self.bottom || p.y > self.top {
            return false;
        }
        let rel = DVec2::new(p.x, p.z) - self.centre;
        let (a, c) = (rel.dot(self.forward), rel.dot(self.right));
        let da = (a.abs() - self.half.x).max(0.0);
        let dc = (c.abs() - self.half.y).max(0.0);
        da.hypot(dc) <= radius
    }
}

/// Mines and nets of this tick (after collisions, before damage), then the survivors.
///
/// Each field's bounds and the circle round them are kept with the fields (they never
/// change once added, `FieldCache`), and each hull looks up the fields whose circle it
/// may reach in an index of the circles' centres, so a hull is tested against the fields
/// near it rather than every field of the campaign (hundreds in the mod packs) and no
/// tick walks every field; the exact tests are those of a test of every field.
pub fn update(state: &mut SimState, events: &mut Vec<SimEvent>) {
    state.hazards.blasts.clear();
    state.hazards.explosive_blasts.clear();
    state.hazards.refresh_cache();
    // Without a field in place no hull is paired: the same as no fields.
    if !state.hazards.fields.is_empty() {
        let mut s = std::mem::take(&mut state.scratch.hazards);
        pair_fields(state, &mut s);
        let mut contacts = Vec::new();
        let mut at = 0;
        for (k, &(id, hull)) in s.hulls.iter().enumerate() {
            let end = at + s.near[at..].partition_point(|p| p.0 == k as u32);
            let near = &s.near[at..end];
            mines(state, id, &hull, near, &s.bounds, &mut s.mines, events);
            nets(state, id, hull, near, &mut contacts, events);
            at = end;
        }
        state.hazards.net_contacts = contacts;
        state.scratch.hazards = s;
    } else {
        state.hazards.net_contacts.clear();
    }
    survivors::update(state, events);
}

/// The blasts' pass of the tick (after the escorts' tick, before damage): this tick's
/// weapons (`events[first..]`) set off the mines in their reach (`contact::blast_triggers`),
/// then strike the explosive objects, which go off once and leave the scene
/// (`explosives::update`). The mines go first, so no object's blast sets off a mine, and
/// neither a mine's nor an object's blast strikes an object: an explosion never sets off
/// another explosive.
pub fn blast_triggers(state: &mut SimState, first: usize, events: &mut Vec<SimEvent>) {
    super::contact::blast_triggers(state, first, events);
    super::explosives::update(state, first, events);
}

/// A unit comes into play (`detail`): inside a minefield that threatens it (it sailed in
/// out of play, where no field is looked at) it passes the field's mines until it is clear
/// of every such field (`HazardState::passing`).
pub(crate) fn enter_play(state: &mut SimState, id: UnitId) {
    if state.hazards.fields.is_empty() {
        return;
    }
    let Some(hull) = unit_hull(state, id) else {
        return;
    };
    let reach = hull.half.length() + state.hazards.config.mine_radius;
    let now = state.tick.seconds();
    let inside = state
        .hazards
        .fields
        .iter()
        .any(|f| f.kind == FieldKind::Mines && f.active_at(now) && f.near(hull.centre, reach));
    if let (true, Err(at)) = (inside, state.hazards.passing.binary_search(&id.0)) {
        state.hazards.passing.insert(at, id.0);
    }
}

impl HazardState {
    /// The fields whose bounds come within `reach` of `c` (exactly [`Field::near`]), in
    /// field order, into `out`; from the cache (`refresh_cache` first).
    pub(crate) fn near_fields(&self, c: DVec2, reach: f64, out: &mut Vec<usize>) {
        out.clear();
        let cache = &self.cache;
        // A bounds box within `reach` of `c` has its centre within its circle's radius plus
        // `reach` × √2 of `c`.
        let radius = cache.widest + reach * std::f64::consts::SQRT_2 + 1.0;
        cache.index.query(c.x, c.y, radius, |fi| {
            let f = fi as usize;
            if bounds_near(cache.bounds[f], c, reach) {
                out.push(f);
            }
        });
        out.sort_unstable();
        out.dedup();
    }

    /// Brings [`FieldCache`] up to the fields.
    pub(crate) fn refresh_cache(&mut self) {
        if self.cache.fields == self.fields.len() {
            return;
        }
        let bounds: Vec<Option<(DVec2, DVec2)>> = self
            .fields
            .iter()
            .map(|f| (!f.points.is_empty()).then(|| f.bounds()))
            .collect();
        let circles: Vec<(DVec2, f64)> = bounds
            .iter()
            .map(|b| {
                b.map_or((DVec2::ZERO, 0.0), |(lo, hi)| {
                    ((lo + hi) / 2.0, (hi - lo).length() / 2.0)
                })
            })
            .collect();
        let c = &mut self.cache;
        c.index.rebuild(
            bounds
                .iter()
                .zip(&circles)
                .enumerate()
                .filter(|(_, (b, _))| b.is_some())
                .map(|(fi, (_, (centre, _)))| (fi as u32, centre.x, centre.y)),
        );
        c.widest = bounds
            .iter()
            .zip(&circles)
            .filter(|(b, _)| b.is_some())
            .map(|(_, (_, r))| *r)
            .fold(0.0, f64::max);
        c.bounds = bounds;
        c.circles = circles;
        c.fields = self.fields.len();
    }
}

/// Fills `s` with the tick's hulls, the fields' bounds and the (hull, field) pairs within
/// reach: a hull's centre within the largest reach of any hull (half its length plus the
/// mine radius) of the circle round a field's bounds (which holds every point within the
/// reach of the bounds), for every field in place; every hull with every field in place
/// with `SimState::set_brute_force_pairs`. Only the bounds of the paired fields are set
/// (the only ones read).
pub(super) fn pair_fields(state: &SimState, s: &mut HazardScratch) {
    s.hulls.clear();
    s.hulls.extend(
        state
            .live_ids()
            // Out of play (`detail`) a ship is stopped or clear of every field.
            .filter(|&id| state.detail.full(id))
            .filter_map(|id| unit_hull(state, id).map(|h| (id, h))),
    );
    let reach = s
        .hulls
        .iter()
        .map(|(_, h)| h.half.length())
        .fold(0.0, f64::max)
        + state.hazards.config.mine_radius.max(0.0);
    let now = state.tick.seconds();
    let fields = &state.hazards.fields;
    let cache = &state.hazards.cache;
    s.bounds.clear();
    s.bounds.resize(fields.len(), None);
    s.near.clear();
    if state.scratch.brute_force {
        for (fi, f) in fields.iter().enumerate() {
            let bounds = cache.bounds[fi].filter(|_| f.active_at(now));
            s.bounds[fi] = bounds;
            if bounds.is_some() {
                s.near
                    .extend((0..s.hulls.len() as u32).map(|k| (k, fi as u32)));
            }
        }
    } else {
        let HazardScratch {
            hulls,
            bounds,
            near,
            ..
        } = s;
        for (k, (_, h)) in hulls.iter().enumerate() {
            let p = h.centre;
            cache.index.query(p.x, p.y, cache.widest + reach, |fi| {
                let f = fi as usize;
                let (centre, r) = cache.circles[f];
                // Not "within": a centre or a circle that is not finite pairs.
                let d = (p - centre).length();
                let within = d.partial_cmp(&(r + reach)) != Some(std::cmp::Ordering::Greater);
                if fields[f].active_at(now) && within {
                    near.push((k as u32, fi));
                    bounds[f] = cache.bounds[f];
                }
            });
        }
    }
    s.near.sort_unstable();
}

/// [`Field::near`] from the field's bounds of the tick (`None`: never near).
pub(super) fn bounds_near(bounds: Option<(DVec2, DVec2)>, c: DVec2, reach: f64) -> bool {
    bounds.is_some_and(|(lo, hi)| {
        c.x >= lo.x - reach && c.x <= hi.x + reach && c.y >= lo.y - reach && c.y <= hi.y + reach
    })
}
