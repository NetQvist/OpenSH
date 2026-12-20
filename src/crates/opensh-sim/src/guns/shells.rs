//! Shells in flight landing: hits on units, aircraft and crews; an AI ship's rounds at ships
//! and boats flown as real shells against the target's hull (part of [`super`]).

use super::*;

/// Applies the rounds that arrive this tick.
pub(super) fn land_shells(state: &mut SimState, events: &mut Vec<SimEvent>) {
    let tick = state.tick;
    // The rounds arriving, in firing order; the rest stay in flight in their order.
    let mut now = std::mem::take(&mut state.scratch.guns.landing);
    now.clear();
    now.extend(state.guns.shells.extract_if(.., |s| s.impact.0 <= tick.0));
    for (k, s) in now.drain(..).enumerate() {
        match (s.outcome, s.target) {
            (ShellOutcome::Hull { local }, Some(t)) if state.units[t.index()].alive => {
                let tb = state.bodies[t.index()];
                let fwd = tb.forward();
                let right = DVec3::new(tb.heading.cos(), 0.0, tb.heading.sin());
                let p = tb.position + fwd * local.x + right * local.z;
                let point = DVec3::new(p.x, local.y, p.z);
                events.push(SimEvent {
                    tick,
                    kind: SimEventKind::ShellHit {
                        shooter: s.shooter,
                        mount: s.mount,
                        target: t,
                        position: point,
                    },
                });
                let charge = state.damage.scale.charge(s.effect);
                // The round's own record: its armour piercing and its reach beyond the box
                // it strikes (blast fall-off, holes under the sea).
                let _ = crate::damage::shell_hit_record(state, t, point, charge, &s.damage, events);
                hit_mount(state, s.shooter, t, charge, k as u64);
            }
            // A round on a dived boat's raised mast: the periscope alone takes it.
            (ShellOutcome::Mast { scope }, Some(t)) if state.units[t.index()].alive => {
                events.push(SimEvent {
                    tick,
                    kind: SimEventKind::ShellHit {
                        shooter: s.shooter,
                        mount: s.mount,
                        target: t,
                        position: s.end,
                    },
                });
                let charge = state.damage.scale.charge(s.effect);
                crate::damage::mast_hit(state, t, u16::from(scope), charge, events);
            }
            // A round that met an aircraft in flight (`flak`): it bursts on it, its burst
            // reaching any other aircraft close by.
            (ShellOutcome::Aircraft, Some(t)) if state.units[t.index()].alive => {
                events.push(SimEvent {
                    tick,
                    kind: SimEventKind::ShellHit {
                        shooter: s.shooter,
                        mount: s.mount,
                        target: t,
                        position: s.end,
                    },
                });
                flak::burst_on_aircraft(state, &s, Some(t), events);
            }
            (ShellOutcome::Site { site, hit: true }, _) => crate::land::shell_on_site(
                state,
                site as usize,
                s.shooter,
                s.end,
                s.effect,
                &s.damage,
                events,
            ),
            // On the ground beside the site: a burst where it falls, which wears the
            // sites within the round's reach (`land::near_miss`).
            (ShellOutcome::Site { hit: false, .. }, _) => {
                events.push(SimEvent {
                    tick,
                    kind: SimEventKind::ShellBurst {
                        position: s.end,
                        air: false,
                    },
                });
                crate::land::near_miss(state, s.end, s.effect, &s.damage, events);
            }
            // An air burst (its fuse or the end of its range): the burst reaches the
            // aircraft within its radius.
            (ShellOutcome::Air | ShellOutcome::Flak, _) => {
                let mut s = s;
                if let Some(f) = s.flight.filter(|_| s.outcome == ShellOutcome::Flak) {
                    s.end = f.at;
                }
                events.push(SimEvent {
                    tick,
                    kind: SimEventKind::ShellBurst {
                        position: s.end,
                        air: true,
                    },
                });
                flak::burst_on_aircraft(state, &s, None, events);
            }
            _ => events.push(SimEvent {
                tick,
                kind: SimEventKind::ShellBurst {
                    position: DVec3::new(s.end.x, 0.0, s.end.z),
                    air: false,
                },
            }),
        }
    }
    state.scratch.guns.landing = now;
}

/// The guns' per-tick buffers (`scratch`): the rounds landing this tick; the player boats
/// and whether each one's deck and flak guns fired, and one unit's flak mounts' crew
/// factors (`firing::update`); a target's hull parts and the rounds at ships and boats set
/// aside while the rounds at aircraft fly ([`fly_surface`]).
#[derive(Default)]
pub(crate) struct ShellScratch {
    landing: Vec<Shell>,
    pub(super) players: Vec<UnitId>,
    pub(super) firing: Vec<[bool; 2]>,
    pub(super) flak: Vec<Option<f64>>,
    pub(super) parts: Vec<PartBox>,
    parked: Vec<(usize, Flight)>,
}

/// Integration steps of a round's flight per tick (0.01 s each; the same as a round at
/// aircraft, `flak`). *Ours.*
const SURFACE_SUBSTEPS: u32 = 5;
/// Longest flight of a round at a ship or boat (s): one still flying then is spent where it
/// is. *Ours*, a bound only: every round comes down well before (a round leaving at 900 m/s
/// straight up would fall back within about three minutes without drag), so the packs'
/// long open-fire distances (up to 31 km) are flown out in full.
pub(super) const SURFACE_MAX_FLIGHT: f64 = 180.0;

/// What part of a target a round at a ship or boat strikes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Part {
    /// The hull or its superstructure (a boat's tower and casing).
    Hull,
    /// A dived boat's raised mast (`sensors::periscope::Scope` index).
    Mast(u8),
}

/// One upright box of a target's hull in her own frame: `centre` along her (m forward of her
/// reference point), height above the sea (m) and across (m to starboard); `half` its half
/// extents on those axes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct PartBox {
    pub(super) centre: DVec3,
    pub(super) half: DVec3,
    pub(super) part: Part,
}

impl PartBox {
    /// A box from its lowest to its highest corner (her frame).
    fn span(lo: DVec3, hi: DVec3, part: Part) -> Self {
        Self {
            centre: (lo + hi) / 2.0,
            half: ((hi - lo) / 2.0).abs(),
            part,
        }
    }
}

/// The target of a round at a ship or boat at the end of the tick: her reference point, her
/// velocity and her heading's forward and starboard unit vectors (horizontal).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct HullMark {
    pub(super) position: DVec3,
    pub(super) velocity: DVec3,
    pub(super) forward: DVec3,
    pub(super) right: DVec3,
}

impl HullMark {
    /// The mark of a body.
    pub(super) fn of(body: &crate::state::Body) -> Self {
        let forward = body.forward();
        Self {
            position: body.position,
            velocity: forward * body.speed,
            forward,
            right: DVec3::new(body.heading.cos(), 0.0, body.heading.sin()),
        }
    }

    /// A world point in her frame with her reference point at `at`: along, height above the
    /// sea, across.
    fn local(&self, at: DVec3, p: DVec3) -> DVec3 {
        let r = p - at;
        DVec3::new(r.dot(self.forward), p.y, r.dot(self.right))
    }
}

/// The parts of `t`'s hull a round can strike, into `out` (cleared first), in her frame
/// ([`PartBox`]): a dived boat showing only her masts (`targeting::mast_boat`) the raised
/// masts, each its model box's section seen side on and end on from below the water to its
/// tip, standing at her reference point (*ours*: the masts carry no place along the hull);
/// any other ship or boat the boxes of her collision hull (*data*: the model's `.zon` damage
/// boxes, `collision::hull`; a boat's with her deck casing added, [`CASING_HALF_BEAM`] either
/// side and [`CASING_LENGTH_SHARE`] of their length, from the waterline to [`BOAT_DECK`]),
/// or without them her outline: a ship length × beam from the
/// keel to [`SHIP_TARGET_HEIGHT`] of her highest point, a boat her hull from the keel to the
/// casing ([`BOAT_DECK`]) and the tower ([`TOWER_HALF`], [`TOWER_BEAM_HALF`]) to the
/// model's tower top. Everything moves with her as she settles or comes up.
pub(super) fn target_parts(state: &SimState, t: UnitId, out: &mut Vec<PartBox>) {
    out.clear();
    each_part(state, t, |p| out.push(p));
}

/// The top of the parts of `t` a round can strike ([`target_parts`]), m above the sea;
/// `None` when she has none.
pub(super) fn target_top(state: &SimState, t: UnitId) -> Option<f64> {
    let mut top: Option<f64> = None;
    each_part(state, t, |p| {
        let y = p.centre.y + p.half.y;
        top = Some(top.map_or(y, |v| v.max(y)));
    });
    top
}

/// [`target_parts`], each part handed to `put`.
fn each_part(state: &SimState, t: UnitId, mut put: impl FnMut(PartBox)) {
    let u = &state.units[t.index()];
    if !u.alive || !matches!(u.kind, UnitKind::Ship | UnitKind::Submarine) {
        return;
    }
    let body = &state.bodies[t.index()];
    let y = body.position.y;
    if u.kind == UnitKind::Submarine && mast_boat(state, t) {
        let masts = crate::sensors::periscope::masts(state, t).unwrap_or([None; 2]);
        for (k, m) in masts.iter().enumerate() {
            let Some(m) = m else { continue };
            let (a, c) = (0.5 * m.along.max(0.05), 0.5 * m.across.max(0.05));
            put(PartBox::span(
                DVec3::new(-a, -1.0, -c),
                DVec3::new(a, m.tip, c),
                Part::Mast(k as u8),
            ));
        }
        return;
    }
    let shape = state
        .collisions
        .hulls
        .of_class(u.class)
        .and_then(|d| d.shape.as_ref());
    if let Some(shape) = shape {
        // Model space: x to starboard, y up from the reference point, z aft.
        for b in &shape.boxes {
            put(PartBox {
                centre: DVec3::new(-b.centre.z, y + b.centre.y, b.centre.x),
                half: DVec3::new(b.half.z, b.half.y, b.half.x),
                part: Part::Hull,
            });
        }
        // A boat's boxes are her pressure hull's rooms and her tower: her deck casing,
        // between the waterline and the deck, is added over their length (forward: −z in
        // the model's frame).
        if u.kind == UnitKind::Submarine
            && let Some((lo, hi)) = shape
                .boxes
                .iter()
                .map(|b| (-b.centre.z - b.half.z, -b.centre.z + b.half.z))
                .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
        {
            let (mid, half) = (0.5 * (lo + hi), 0.5 * CASING_LENGTH_SHARE * (hi - lo));
            let across = CASING_HALF_BEAM.min(0.5 * state.class_of(t).length_beam().1);
            put(PartBox::span(
                DVec3::new(mid - half, y, -across),
                DVec3::new(mid + half, y + BOAT_DECK, across),
                Part::Hull,
            ));
        }
        return;
    }
    let (l, b) = state.class_of(t).length_beam();
    let hull = state.damage.hull(t);
    let keel = y - hull.map_or(0.5 * b, |h| h.draft);
    let (half_l, half_b) = (0.5 * l, 0.5 * b);
    match &state.class_of(t).params {
        ClassParams::Submarine(p) => {
            put(PartBox::span(
                DVec3::new(-half_l, keel, -half_b),
                DVec3::new(half_l, y + BOAT_DECK, half_b),
                Part::Hull,
            ));
            put(PartBox::span(
                DVec3::new(-TOWER_HALF, keel, -TOWER_BEAM_HALF),
                DVec3::new(TOWER_HALF, y + p.tower_height(), TOWER_BEAM_HALF),
                Part::Hull,
            ));
        }
        _ => {
            let top = hull.map_or(5.0, |h| SHIP_TARGET_HEIGHT * h.height);
            put(PartBox::span(
                DVec3::new(-half_l, keel, -half_b),
                DVec3::new(half_l, y + top, half_b),
                Part::Hull,
            ));
        }
    }
}

/// The lowest a round of `ammo` strikes a hull (m above the sea): fused rounds (HE, AA)
/// burst on the water short of the hull (*guess*), solid shot (AP, star) runs on
/// [`UNDERWATER_HIT`] under it.
pub(super) fn lowest_strike(ammo: AmmoKind) -> f64 {
    if matches!(ammo, AmmoKind::HighExplosive | AmmoKind::AntiAircraft) {
        0.0
    } else {
        -UNDERWATER_HIT
    }
}

/// How a tick of a round's flight at a ship or boat ended.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Strike {
    /// Still flying.
    Flying,
    /// Struck this part at this point of her frame (along, height above the sea, across)
    /// and of the world.
    Struck(Part, DVec3, DVec3),
    /// Fell into the sea here (or was spent, [`SURFACE_MAX_FLIGHT`]).
    Water(DVec3),
}

/// One tick of flight of a round `f`, `flown` s after firing at the
/// tick's start, at the target `mark` (at the tick's end; taken back along her velocity for
/// the steps within the tick) with the hull `parts`: moves it as a round at aircraft moves
/// (drag and gravity, `flak`) and says how the tick ended. It strikes the first box its path
/// enters at or above `lowest` ([`lowest_strike`]); one meeting the sea first splashes there,
/// solid shot running on in a straight line down to `lowest` first.
pub(super) fn surface_advance(
    f: &mut Flight,
    flown: f64,
    lowest: f64,
    mark: &HullMark,
    parts: &[PartBox],
) -> Strike {
    let h = DT / f64::from(SURFACE_SUBSTEPS);
    for k in 0..SURFACE_SUBSTEPS {
        let a = f.at;
        let v = f.velocity;
        let speed = v.length();
        f.velocity += (-f.drag * speed * v - DVec3::Y * ballistics::G) * h;
        let mut b = a + f.velocity * h;
        f.at = b;
        let at0 = mark.position - mark.velocity * (DT - f64::from(k) * h);
        let at1 = mark.position - mark.velocity * (DT - f64::from(k + 1) * h);
        // Under the water the round is spent where it reaches `lowest` (solid shot) or the
        // surface; the segment so far is what can strike.
        let splash = (b.y <= 0.0).then(|| {
            let u = a.y / (a.y - b.y).max(1e-12);
            a + (b - a) * u
        });
        let mut end1 = at1;
        if splash.is_some() {
            // Straight on from `a` down to `lowest` (the splash itself for a fused round).
            let step = (b - a).length().max(1e-12);
            let dir = (b - a) / step;
            let run = if dir.y < -1e-9 {
                (a.y - lowest).max(0.0) / -dir.y
            } else {
                0.0
            };
            end1 = at0 + (at1 - at0) * (run / step);
            b = a + dir * run;
        }
        let (la, lb) = (mark.local(at0, a), mark.local(end1, b));
        let hit = parts
            .iter()
            .filter_map(|p| {
                let bottom = (p.centre.y - p.half.y).max(lowest);
                let top = p.centre.y + p.half.y;
                if top < bottom {
                    return None;
                }
                let centre = DVec3::new(p.centre.x, 0.5 * (bottom + top), p.centre.z);
                let half = DVec3::new(p.half.x, 0.5 * (top - bottom), p.half.z);
                ballistics::segment_box(la, lb, centre, half).map(|u| (u, p.part))
            })
            .min_by(|x, y| x.0.total_cmp(&y.0));
        if let Some((u, part)) = hit {
            return Strike::Struck(part, la + (lb - la) * u, a + (b - a) * u);
        }
        if let Some(p) = splash {
            return Strike::Water(DVec3::new(p.x, 0.0, p.z));
        }
        if flown + f64::from(k + 1) * h >= SURFACE_MAX_FLIGHT {
            return Strike::Water(DVec3::new(b.x, 0.0, b.z));
        }
    }
    Strike::Flying
}

/// Where and after how many ticks a round at a ship or boat leaving with `f` falls
/// if it strikes nothing (the flight [`fly_surface`] repeats tick by tick): its end point and
/// ticks of flight (at least 1).
pub(super) fn surface_plan(f: Flight) -> (DVec3, u64) {
    let mut f = f;
    let ticks = (SURFACE_MAX_FLIGHT / DT).ceil() as u64 + 1;
    let still = HullMark {
        position: DVec3::ZERO,
        velocity: DVec3::ZERO,
        forward: DVec3::NEG_Z,
        right: DVec3::X,
    };
    for n in 0..ticks {
        if let Strike::Water(p) = surface_advance(&mut f, n as f64 * DT, 0.0, &still, &[]) {
            return (p, n + 1);
        }
    }
    (DVec3::new(f.at.x, 0.0, f.at.z), ticks)
}

/// Whether `s` is a round at a ship or boat still in flight ([`fly_surface`]): flown, aimed at
/// a unit, and not a round at aircraft (those are [`ShellOutcome::Flak`] while they fly).
fn surface_flight(s: &Shell) -> bool {
    s.flight.is_some() && s.target.is_some() && s.outcome != ShellOutcome::Flak
}

/// Flies every round at a ship or boat one tick against its target's hull (before the
/// rounds at aircraft; a round first moves the tick after it is fired): striking a part
/// makes it land this tick on it ([`ShellOutcome::Hull`] at the point struck, or
/// [`ShellOutcome::Mast`]), the sea a splash. It meets only the unit aimed at (*ours*). The
/// rounds still flying are then set aside so that the rounds at aircraft fly alone
/// (`flak::fly`); [`unpark_surface`] puts them back.
pub(super) fn fly_surface(state: &mut SimState) {
    let mut parked = std::mem::take(&mut state.scratch.guns.parked);
    parked.clear();
    if !state.guns.shells.iter().any(surface_flight) {
        state.scratch.guns.parked = parked;
        return;
    }
    let tick = state.tick;
    let mut parts = std::mem::take(&mut state.scratch.guns.parts);
    // The parts of the last target looked up: a burst's rounds follow one another.
    let mut parts_of = None;
    for k in 0..state.guns.shells.len() {
        let s = &state.guns.shells[k];
        if !surface_flight(s) {
            continue;
        }
        let (Some(mut f), Some(t)) = (s.flight, s.target) else {
            continue;
        };
        if parts_of != Some(t) {
            target_parts(state, t, &mut parts);
            parts_of = Some(t);
        }
        let mark = HullMark::of(&state.bodies[t.index()]);
        let flown = tick.0.saturating_sub(s.fired.0).saturating_sub(1) as f64 * DT;
        let ending = surface_advance(&mut f, flown, lowest_strike(s.ammo), &mark, &parts);
        let s = &mut state.guns.shells[k];
        s.flight = None;
        let (outcome, end) = match ending {
            Strike::Flying => {
                parked.push((k, f));
                continue;
            }
            Strike::Struck(Part::Hull, local, p) => (ShellOutcome::Hull { local }, p),
            Strike::Struck(Part::Mast(scope), _, p) => (ShellOutcome::Mast { scope }, p),
            Strike::Water(p) => (ShellOutcome::Water, p),
        };
        s.outcome = outcome;
        s.end = end;
        s.impact = tick;
    }
    state.scratch.guns.parts = parts;
    state.scratch.guns.parked = parked;
}

/// Puts the rounds [`fly_surface`] set aside back in flight.
pub(super) fn unpark_surface(state: &mut SimState) {
    let mut parked = std::mem::take(&mut state.scratch.guns.parked);
    for (k, f) in parked.drain(..) {
        if let Some(s) = state.guns.shells.get_mut(k) {
            s.flight = Some(f);
        }
    }
    state.scratch.guns.parked = parked;
}
