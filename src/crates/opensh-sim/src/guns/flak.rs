//! Rounds at aircraft fly as real shells (part of [`super`]; twoteam/behaviour_spec_two_team.md
//! 11.4 (A)): drag and gravity (the gun's range-table drag, [`ballistics`]), integrated tick
//! by tick; a round bursts on a contact with an aircraft, on its time fuse, at the end of its
//! range (the shell's `Detonation.range`) or on the water. Numbers and sources:
//! `documentation/simulation/guns.md`, "Air fire".

use super::*;

/// Integration steps of a shell's flight per tick (0.01 s each). *Ours.*
const SUBSTEPS: u32 = 5;
/// Longest flight of a round at aircraft (s): a round still flying then is spent and drops
/// out unseen. *Ours* (every round meets the water or its range well before).
pub const MAX_FLIGHT: f64 = 60.0;
/// The fuse of a round without a time fuse (s of flight: never).
pub const NO_FUSE: f64 = 1.0e9;
/// Error of the crew's fuse setting on a time-fused round (σ as a share of the time of
/// flight set). *Guess* (a fuse set by the range estimate bursts a few per cent early or
/// late).
pub const FUSE_ERROR: f64 = 0.05;
/// An AI gun's fuse is set to the predicted distance, at least this (m;
/// twoteam/ai_escorts_spec_two_team.md 5.1 (A)).
pub const AI_FUSE_MIN: f64 = 200.0;
/// ... spread evenly by up to ± this share × (1 − skill) (5.1 (A): ±30 %; green ±24 %,
/// veteran ±6 %, elite none).
pub const AI_FUSE_SPREAD: f64 = 0.3;

/// A round in flight at aircraft.
#[derive(Debug, Clone, Copy, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Flight {
    /// Where it is now (mission frame).
    pub at: DVec3,
    /// Its velocity (m/s).
    pub velocity: DVec3,
    /// Drag constant `k` of `a = −k|v|v − g` (1/m; the gun's range table).
    pub drag: f64,
    /// Time of flight at which the time fuse bursts it (s; [`NO_FUSE`]: none).
    pub fuse: f64,
    /// Distance from the muzzle at which it bursts at the end of its range (m; the shell's
    /// `Detonation.range`).
    pub reach: f64,
}

/// An aircraft a round may meet: id, position at the end of the tick, velocity and its
/// presented radius (m).
#[derive(Debug, Clone, Copy)]
pub(super) struct Mark {
    pub(super) id: UnitId,
    pub(super) position: DVec3,
    pub(super) velocity: DVec3,
    pub(super) radius: f64,
}

/// How a tick of flight ended.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Ending {
    /// Still flying.
    Flying,
    /// Met an aircraft at this point.
    Contact(UnitId, DVec3),
    /// Burst in the air here (its fuse, or the end of its range).
    Burst(DVec3),
    /// Fell into the sea here (or was spent, [`MAX_FLIGHT`]).
    Water(DVec3),
}

/// The presented radius of an aircraft (m): its class's presented area as a disc
/// ([`crate::air::AircraftParams::presented_area`]).
pub(super) fn presented_radius(state: &SimState, id: UnitId) -> f64 {
    let area = match &state.class_of(id).params {
        ClassParams::Aircraft(p) => p.presented_area(),
        _ => 100.0,
    };
    (area / std::f64::consts::PI).sqrt()
}

/// The aircraft in the air now, in id order (rounds can meet any of them but the shooter).
pub(super) fn marks(state: &SimState) -> Vec<Mark> {
    state
        .live_ids()
        .filter(|&t| {
            let u = &state.units[t.index()];
            u.alive && u.kind == UnitKind::Aircraft
        })
        .map(|t| {
            let b = state.bodies[t.index()];
            Mark {
                id: t,
                position: b.position,
                velocity: b.forward() * b.speed + DVec3::Y * b.vertical_speed,
                radius: presented_radius(state, t),
            }
        })
        .collect()
}

/// One tick of flight of `f` fired from `origin` by `shooter`, `flown` s after firing at
/// the tick's start: moves it and says how the tick ended. `marks` are the aircraft at
/// the tick's end; each is taken back along its velocity for the steps within the tick.
pub(super) fn advance(
    f: &mut Flight,
    origin: DVec3,
    flown: f64,
    shooter: UnitId,
    marks: &[Mark],
) -> Ending {
    let h = DT / f64::from(SUBSTEPS);
    for k in 0..SUBSTEPS {
        let a = f.at;
        let v = f.velocity;
        let speed = v.length();
        f.velocity += (-f.drag * speed * v - DVec3::Y * ballistics::G) * h;
        let b = a + f.velocity * h;
        f.at = b;
        // The aircraft where they were at this step's start and end.
        let back0 = DT - f64::from(k) * h;
        let back1 = DT - f64::from(k + 1) * h;
        let mut best: Option<(f64, UnitId)> = None;
        for m in marks.iter().filter(|m| m.id != shooter) {
            let r0 = a - (m.position - m.velocity * back0);
            let r1 = b - (m.position - m.velocity * back1);
            let dr = r1 - r0;
            let u = (-r0.dot(dr) / dr.length_squared().max(1e-12)).clamp(0.0, 1.0);
            if (r0 + dr * u).length() <= m.radius && best.is_none_or(|(bu, _)| u < bu) {
                best = Some((u, m.id));
            }
        }
        if let Some((u, id)) = best {
            return Ending::Contact(id, a + (b - a) * u);
        }
        if b.y <= 0.0 {
            let u = a.y / (a.y - b.y).max(1e-12);
            let p = a + (b - a) * u;
            return Ending::Water(DVec3::new(p.x, 0.0, p.z));
        }
        let t = flown + f64::from(k + 1) * h;
        if t >= f.fuse || (b - origin).length() >= f.reach {
            return Ending::Burst(b);
        }
        if t >= MAX_FLIGHT {
            return Ending::Water(DVec3::new(b.x, 0.0, b.z));
        }
    }
    Ending::Flying
}

/// Where and after how many ticks a round leaving `origin` with `f` bursts or falls if it
/// meets nothing (the flight [`fly`] repeats tick by tick): its outcome, end point and
/// ticks of flight (at least 1).
pub(super) fn plan(origin: DVec3, f: Flight) -> (ShellOutcome, DVec3, u64) {
    let mut f = f;
    let ticks = (MAX_FLIGHT / DT).ceil() as u64 + 1;
    for n in 0..ticks {
        match advance(&mut f, origin, n as f64 * DT, UnitId(u32::MAX), &[]) {
            Ending::Flying | Ending::Contact(..) => {}
            Ending::Burst(p) => return (ShellOutcome::Air, p, n + 1),
            Ending::Water(p) => return (ShellOutcome::Water, p, n + 1),
        }
    }
    (ShellOutcome::Water, DVec3::new(f.at.x, 0.0, f.at.z), ticks)
}

/// Flies every round at aircraft one tick (before the guns fire, so a round first moves
/// the tick after it is fired): a contact makes it strike that aircraft this tick, its fuse
/// or range an air burst, the sea a splash (`end`, `impact` and the outcome set; the round
/// lands in `land_shells`).
pub(super) fn fly(state: &mut SimState) {
    if state.guns.shells.iter().all(|s| s.flight.is_none()) {
        return;
    }
    let tick = state.tick;
    let marks = marks(state);
    for s in &mut state.guns.shells {
        let Some(mut f) = s.flight else { continue };
        let flown = tick.0.saturating_sub(s.fired.0).saturating_sub(1) as f64 * DT;
        let ending = advance(&mut f, s.origin, flown, s.shooter, &marks);
        s.flight = Some(f);
        let (outcome, end) = match ending {
            Ending::Flying => continue,
            Ending::Contact(t, p) => {
                s.target = Some(t);
                (ShellOutcome::Aircraft, p)
            }
            Ending::Burst(p) => (ShellOutcome::Air, p),
            Ending::Water(p) => (ShellOutcome::Water, p),
        };
        s.outcome = outcome;
        s.end = end;
        s.impact = tick;
        s.flight = None;
    }
}

/// A round's launch velocity at an aircraft: along `dir` (unit) at the gun's muzzle speed
/// plus an even draw of up to [`MUZZLE_SPEED_SPREAD`] either way (`speed_draw` in 0..1;
/// twoteam/behaviour_spec_two_team.md 6.10 (A), round 5), plus the shooter's own velocity,
/// and the round's flight from `origin`; with a time fuse (`fuse` s, else [`NO_FUSE`]) and
/// the shell's range (`reach` m).
pub(super) fn launch(
    gun: &GunParams,
    origin: DVec3,
    dir: DVec3,
    carried: DVec3,
    speed_draw: f64,
    (fuse, reach): (f64, f64),
) -> Flight {
    let speed = gun.table.muzzle_speed + MUZZLE_SPEED_SPREAD * (2.0 * speed_draw - 1.0);
    Flight {
        at: origin,
        velocity: dir * speed + carried,
        drag: gun.table.drag,
        fuse,
        reach: reach.max(1.0),
    }
}

/// The damage of a round bursting at `s.end` (a contact on `struck`, or an air burst) to
/// every aircraft within reach of its burst (`AmmoDamageInfo` `MaxRadius` plus the
/// aircraft's own size): `air::shell_burst` gives each its share.
pub(super) fn burst_on_aircraft(
    state: &mut SimState,
    s: &Shell,
    struck: Option<UnitId>,
    events: &mut Vec<SimEvent>,
) {
    let near: Vec<UnitId> = state
        .live_ids()
        .filter(|&t| {
            let u = &state.units[t.index()];
            if t == s.shooter || !u.alive || u.kind != UnitKind::Aircraft {
                return false;
            }
            if Some(t) == struck {
                return true;
            }
            let (l, w) = state.class_of(t).length_beam();
            let size = 0.5 * (l * l + w * w).sqrt();
            (state.bodies[t.index()].position - s.end).length() <= s.damage.max_radius + size
        })
        .collect();
    for t in near {
        crate::air::shell_burst(
            state,
            t,
            crate::air::Burst {
                point: s.end,
                effect: s.effect,
                damage: s.damage,
                contact: Some(t) == struck,
                by: Some(s.shooter),
            },
            events,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gun() -> GunParams {
        GunParams::stand_in_deck_gun()
    }

    #[test]
    fn a_round_flies_to_its_fuse_and_a_contact_cuts_it_short() {
        let g = gun();
        let origin = DVec3::new(0.0, 3.0, 0.0);
        let dir = DVec3::new(0.0, 1.0, -1.0).normalize();
        // A 4 s fuse: the planned burst is in the air after 80 ticks.
        let f = launch(&g, origin, dir, DVec3::ZERO, 0.5, (4.0, 50_000.0));
        let (outcome, end, ticks) = plan(origin, f);
        assert_eq!(outcome, ShellOutcome::Air);
        assert_eq!(ticks, 80);
        assert!(end.y > 100.0 && end.z < -1000.0, "{end}");
        // An aircraft sitting on the path is met first, before the fuse.
        let mark = Mark {
            id: UnitId(7),
            position: origin + dir * 600.0,
            velocity: DVec3::ZERO,
            radius: 5.0,
        };
        let mut f = f;
        let mut met = None;
        for n in 0..80 {
            if let Ending::Contact(id, p) =
                advance(&mut f, origin, n as f64 * DT, UnitId(0), &[mark])
            {
                met = Some((n, id, p));
                break;
            }
        }
        let (n, id, p) = met.expect("contact");
        assert_eq!(id, UnitId(7));
        assert!(n < 80 && (p - mark.position).length() <= 5.0, "{n} {p}");
        // Without a fuse a level round falls into the sea.
        let level = launch(
            &g,
            origin,
            DVec3::NEG_Z,
            DVec3::ZERO,
            0.5,
            (NO_FUSE, 50_000.0),
        );
        assert_eq!(plan(origin, level).0, ShellOutcome::Water);
    }
}
