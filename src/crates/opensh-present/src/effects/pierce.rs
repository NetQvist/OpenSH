//! The part of a boat's hull that pierces the sea, its smoothed exposure and the waterline wash.

use super::*;

/// The sea's height above `p` (its `x, z`): the grids' reference point whose displaced
/// surface point lies there (in a steep sea the drawn surface over a point is several
/// metres of horizontal displacement away from the grid sample at the point itself).
pub(super) fn surface(sea: Option<&SeaGrids>, p: DVec3) -> f64 {
    sea.map_or(0.0, |s| {
        let at = DVec2::new(p.x, p.z);
        let mut reference = at;
        for _ in 0..3 {
            reference = at - s.displacement_reference(reference).0.as_dvec2();
        }
        f64::from(s.displacement_reference(reference).1)
    })
}

/// How much the waves wash along a hull's waterline (0 … 0.8, the hull water's `wash`):
/// the spread of the sea's height at six points beside the hull (bow, middle and stern,
/// each side), from none below 0.3 m to the most at 2 m (*our fit*: two boats stopped in a 10 m/s wind show a faint rim of disturbed
/// water at the waterline, in a storm some white water round the hull). A function of the sea at the game's time.
pub(super) fn waterline_wash(
    sea: Option<&SeaGrids>,
    centre: DVec3,
    heading: f64,
    length: f32,
    beam: f32,
) -> f32 {
    if sea.is_none() {
        return 0.0;
    }
    let fwd = heading_vector(heading);
    let side = DVec3::new(-fwd.z, 0.0, fwd.x);
    let (half, out) = (0.45 * f64::from(length), 0.5 * f64::from(beam) + 1.0);
    let (mut lo, mut hi) = (f64::MAX, f64::MIN);
    for along in [-half, 0.0, half] {
        for across in [-out, out] {
            let h = surface(sea, centre + fwd * along + side * across);
            lo = lo.min(h);
            hi = hi.max(h);
        }
    }
    let t = ((hi - lo - 0.3) / (2.0 - 0.3)).clamp(0.0, 1.0);
    (0.8 * t * t * (3.0 - 2.0 * t)) as f32
}

/// The piercing part of a boat (`None`: wholly under). Its casing is `FREEBOARD_PER_BEAM`
/// beams above the model's waterline from stem to stern; the tower (round the bridge
/// watch, 14 % of the length) stands to its bridge rail. The whole hull when everything is
/// out.
pub(super) fn piercing_span(
    pose: &UnitPose,
    shape: &HullShape,
    length: f32,
    beam: f32,
    surface: &dyn Fn(DVec3) -> f64,
) -> Option<Pierce> {
    let deck = (FREEBOARD_PER_BEAM * f64::from(beam)) as f32;
    let stem = shape.centre.z - 0.5 * length;
    // The tower's top: the bridge rail, just under the watch's mount (not the model's top,
    // which counts the masts and periscopes: they leave no wake of the tower's breadth).
    let tower = shape.watch.map(|w| {
        let rail = (w.y + TOWER_RAIL).min(shape.top).max(deck);
        (w.z + 0.03 * length, 0.07 * length, rail)
    });
    let mut span: Option<(f32, f32)> = None;
    // How far the casing and the tower stand out at most (m).
    let (mut casing, mut tower_out) = (0.0f32, 0.0f32);
    for i in 0..=PIERCE_SAMPLES {
        let z = stem + length * i as f32 / PIERCE_SAMPLES as f32;
        let in_tower = tower.is_some_and(|(tz, half, _)| (z - tz).abs() <= half);
        let deck_out = {
            let p = pose_point(pose, Vec3::new(shape.centre.x, deck, z));
            (p.y - surface(p)) as f32
        };
        let out = match tower {
            Some((_, _, height)) if in_tower => {
                let p = pose_point(pose, Vec3::new(shape.centre.x, height, z));
                let out = (p.y - surface(p)) as f32;
                tower_out = tower_out.max(out);
                out
            }
            _ => deck_out,
        };
        casing = casing.max(deck_out);
        if out > 0.0 {
            span = Some(span.map_or((z, z), |(a, b)| (a.min(z), b.max(z))));
        }
    }
    let (front, back) = span?;
    let width = if casing > 0.0 {
        beam * (casing / EXPOSURE_FULL).min(1.0)
    } else {
        TOWER_BEAM * beam * (tower_out / EXPOSURE_FULL).min(1.0)
    };
    let step = length / PIERCE_SAMPLES as f32;
    if back - front >= length - 1.5 * step {
        return Some(Pierce {
            centre: pose_point(pose, shape.centre),
            length,
            local_z: shape.centre.z,
            ends: (stem, stem + length),
            width,
        });
    }
    // Half a sample beyond the outermost piercing points.
    Some(span_of(
        pose,
        shape,
        front - 0.5 * step,
        back + 0.5 * step,
        width,
    ))
}

/// The heads (mission frame) and breadths (m) of a boat's masts: every mast of its model
/// ([`HullShape::masts`]), a periscope raised by its own share (`UnitView::periscopes`, as
/// the world draws it), the snorkel by its own (`UnitView::snorkel`; none once destroyed,
/// as it is not drawn), the others as drawn. A model without masts (a placeholder): the
/// player's periscope head `periscope` metres above the reference point, over the bridge
/// watch.
pub(super) fn mast_heads(
    u: &UnitView,
    pose: &UnitPose,
    shape: &HullShape,
    periscope: Option<(UnitId, f64)>,
) -> Vec<(DVec3, f32)> {
    use opensh_assets::masts::MastRaise;
    if shape.masts.is_empty() {
        return periscope
            .filter(|(id, _)| *id == u.id)
            .map(|(_, height)| {
                let at = shape.watch.map_or(pose.position, |w| {
                    pose_point(pose, Vec3::new(w.x, 0.0, w.z))
                });
                (DVec3::new(at.x, pose.position.y + height, at.z), 0.0)
            })
            .into_iter()
            .collect();
    }
    shape
        .masts
        .iter()
        .filter(|m| !(m.raise == MastRaise::Snorkel && u.snorkel_destroyed))
        .map(|m| {
            let share = match m.raise {
                MastRaise::Periscope(i) => u.periscopes.get(i).copied().unwrap_or(0.0),
                MastRaise::Snorkel => u.snorkel,
                MastRaise::Fixed => 0.0,
            };
            (pose_point(pose, m.head_at(share)), m.width)
        })
        .collect()
}

/// The [`Pierce`] of model-space `z` from `front` to `back` (at least the feather's
/// length).
fn span_of(pose: &UnitPose, shape: &HullShape, front: f32, back: f32, width: f32) -> Pierce {
    let len = (back - front).max(FEATHER_LENGTH);
    let mid = 0.5 * (front + back);
    Pierce {
        centre: pose_point(pose, Vec3::new(shape.centre.x, 0.0, mid)),
        length: len,
        local_z: mid,
        ends: (front, back),
        width,
    }
}

/// Smooths a boat's exposure in time: the wake width follows [`Pierce::width`] with
/// [`EXPOSURE_RISE`] / [`EXPOSURE_FALL`], the span is the newest exposed one (kept while
/// the wash fades). First seen (or after a jump back in time): as it stands, its trail
/// from long ago if the casing is out (`casing_out`), else from now. The new memory and the exposed part to draw
/// (`None` once the width is gone).
fn smooth_exposure(
    memory: Option<Exposure>,
    now: f64,
    pierce: Option<Pierce>,
    pose: &UnitPose,
    shape: &HullShape,
    casing_out: bool,
    [rise, fall]: [f64; 2],
) -> (Exposure, Option<Pierce>) {
    let target = pierce.map_or(0.0, |p| p.width);
    let next = match memory.filter(|m| now >= m.t && now - m.t < 10.0) {
        None => Exposure {
            t: now,
            width: target,
            since: if casing_out { f64::NEG_INFINITY } else { now },
            span: pierce.map_or((0.0, 0.0), |p| p.ends),
        },
        Some(m) => {
            let dt = now - m.t;
            let tau = if target > m.width { rise } else { fall };
            let width = m.width + (target - m.width) * (1.0 - (-dt / tau).exp()) as f32;
            Exposure {
                t: now,
                width,
                since: if m.width < EXPOSURE_GONE {
                    now
                } else {
                    m.since
                },
                span: pierce.map_or(m.span, |p| p.ends),
            }
        }
    };
    let shown = (next.width >= EXPOSURE_GONE).then(|| {
        let ends = pierce.map_or(next.span, |p| p.ends);
        Pierce {
            width: next.width,
            ..pierce.unwrap_or_else(|| span_of(pose, shape, ends.0, ends.1, next.width))
        }
    });
    (next, shown)
}

impl EffectsTracker {
    /// A frame that shows no outside view (a room, a full-screen page): nothing is built,
    /// only the boats' exposures follow the sea as [`Self::build`] would, so their wakes
    /// and trails go on from the right state when the world shows again.
    pub fn record_hidden(&self, input: &EffectsInput<'_>) {
        let mut memory = self.exposure.lock();
        if !memory.is_empty() {
            let posed: HashSet<UnitId> = input.poses.iter().map(|p| p.id).collect();
            memory.retain(|id, _| posed.contains(id));
        }
        for pose in input.poses {
            let Some(u) = opensh_sim::snapshot::unit_in(input.units, pose.id)
                .filter(|u| u.kind == UnitKind::Submarine && u.alive)
            else {
                continue;
            };
            let shape = (input.shape)(u);
            let length = if u.length > 0.0 {
                u.length as f32
            } else {
                shape.length
            };
            let beam = if u.beam > 0.0 {
                u.beam as f32
            } else {
                shape.beam
            };
            let pierce = piercing_span(pose, shape, length, beam, &|p| surface(input.sea, p));
            self.step_exposure(&mut memory, input.time, u, pose, shape, pierce, beam);
        }
    }

    /// Smooths a live boat's exposure to `pierce` at `time` in `memory`: the part shown and
    /// when the exposure began.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn step_exposure(
        &self,
        memory: &mut HashMap<UnitId, Exposure>,
        time: f64,
        u: &UnitView,
        pose: &UnitPose,
        shape: &HullShape,
        pierce: Option<Pierce>,
        beam: f32,
    ) -> (Option<Pierce>, f64) {
        let class_strips = self.hull_strips.strips(&u.class);
        let casing_out = pierce.is_some_and(|p| p.width > TOWER_BEAM * beam);
        // The data's fade times of the strip laid (the hull's, else the tower's): three
        // time constants of the smoothing.
        let fade = class_strips
            .hull
            .or(class_strips.awash)
            .and_then(|r| r.fade)
            .map(|[up, down]| {
                [
                    f64::from(up / 3.0).clamp(0.05, 30.0),
                    f64::from(down / 3.0).clamp(0.05, 30.0),
                ]
            })
            .unwrap_or([EXPOSURE_RISE, EXPOSURE_FALL]);
        let (next, shown) = smooth_exposure(
            memory.get(&u.id).copied(),
            time,
            pierce,
            pose,
            shape,
            casing_out,
            fade,
        );
        memory.insert(u.id, next);
        (shown, next.since)
    }
}
