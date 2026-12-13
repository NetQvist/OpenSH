//! Men walking between stations (`documentation/rendering/animation.md`, "Crew figures"):
//! when the crew page moves men or a station is manned or left, figures walk on a straight
//! line between seats (*our choice*: the rooms and conning towers have no walk paths in
//! the data, only the `DMY_Soclu…` seats). A man leaving one seat of a set while another
//! seat of it is taken walks over to that seat and becomes its man; otherwise men come
//! from and go to the set's entry point (the middle of its seats, or a point the host
//! gives).

use glam::Vec3;

/// Walking speed (m/s; *guess*: an unhurried walk in a narrow boat).
pub const WALK_SPEED: f32 = 1.2;

/// Where a figure is.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Walk {
    /// Not decided yet (the first update places every figure without walking).
    #[default]
    Unset,
    /// Not there (hidden).
    Away,
    /// At its seat.
    Here,
    /// Its man is on the way in another figure (hidden until that one arrives).
    Waiting,
    /// On the way (host space).
    Moving {
        /// Start point.
        from: Vec3,
        /// End point.
        to: Vec3,
        /// Metres walked.
        done: f32,
        /// Takes its own seat at the end (else goes away).
        arrive: bool,
        /// Hands over to this figure at the end (a man moved to another seat).
        hand_to: Option<usize>,
    },
}

impl Walk {
    /// Drawn now.
    pub fn shown(&self) -> bool {
        matches!(self, Walk::Here | Walk::Moving { .. })
    }

    /// Where the figure stands (host space), given its seat.
    pub fn position(&self, seat: Vec3) -> Vec3 {
        match *self {
            Walk::Moving { from, to, done, .. } => {
                let len = from.distance(to);
                if len > 1e-4 {
                    from.lerp(to, (done / len).clamp(0.0, 1.0))
                } else {
                    to
                }
            }
            _ => seat,
        }
    }

    fn wants_seat(&self) -> bool {
        matches!(
            self,
            Walk::Here | Walk::Waiting | Walk::Moving { arrive: true, .. }
        )
    }
}

/// One step of the figures of a set: `wanted` says who should be at his seat, `seats`
/// where the seats are (host space; `None`: the figure cannot walk and appears or goes at
/// once, e.g. a gun crew turning with its gun), `entry` where men come from and go to.
pub fn step(walks: &mut [Walk], wanted: &[bool], seats: &[Option<Vec3>], entry: Vec3, dt: f32) {
    let n = walks.len().min(wanted.len()).min(seats.len());
    // First update, and figures that cannot walk: placed at once.
    for i in 0..n {
        if walks[i] == Walk::Unset || seats[i].is_none() {
            walks[i] = if wanted[i] { Walk::Here } else { Walk::Away };
        }
    }
    // A figure waiting for a man nobody brings any more takes the normal way.
    let handed: Vec<usize> = walks
        .iter()
        .filter_map(|w| match w {
            Walk::Moving { hand_to, .. } => *hand_to,
            _ => None,
        })
        .collect();
    for (i, w) in walks.iter_mut().enumerate().take(n) {
        if *w == Walk::Waiting && !handed.contains(&i) {
            *w = Walk::Away;
        }
    }
    let leaving: Vec<usize> = (0..n)
        .filter(|&i| !wanted[i] && walks[i].wants_seat())
        .collect();
    let mut coming: Vec<usize> = (0..n)
        .filter(|&i| wanted[i] && !walks[i].wants_seat())
        .collect();
    for i in leaving {
        let (Some(seat), was_here) = (seats[i], walks[i] == Walk::Here) else {
            continue;
        };
        let from = walks[i].position(seat);
        // A man at his seat moves to a seat being taken (one walk, not two).
        let to_seat = was_here
            .then(|| coming.iter().position(|&j| walks[j] == Walk::Away))
            .flatten()
            .map(|k| coming.remove(k));
        walks[i] = match to_seat.and_then(|j| Some((j, seats[j]?))) {
            Some((j, to)) => {
                walks[j] = Walk::Waiting;
                Walk::Moving {
                    from,
                    to,
                    done: 0.0,
                    arrive: false,
                    hand_to: Some(j),
                }
            }
            None => Walk::Moving {
                from,
                to: entry,
                done: 0.0,
                arrive: false,
                hand_to: None,
            },
        };
    }
    for j in coming {
        let Some(seat) = seats[j] else { continue };
        let from = match walks[j] {
            Walk::Moving { .. } => walks[j].position(seat),
            _ => entry,
        };
        walks[j] = Walk::Moving {
            from,
            to: seat,
            done: 0.0,
            arrive: true,
            hand_to: None,
        };
    }
    // Walk on.
    let step = if dt.is_finite() { dt.max(0.0) } else { 0.0 } * WALK_SPEED;
    for i in 0..n {
        let Walk::Moving {
            from,
            to,
            done,
            arrive,
            hand_to,
        } = walks[i]
        else {
            continue;
        };
        let done = done + step;
        if done < from.distance(to) {
            walks[i] = Walk::Moving {
                from,
                to,
                done,
                arrive,
                hand_to,
            };
            continue;
        }
        walks[i] = if arrive { Walk::Here } else { Walk::Away };
        if let Some(j) = hand_to
            && walks.get(j) == Some(&Walk::Waiting)
        {
            walks[j] = Walk::Here;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_moved_man_walks_from_seat_to_seat() {
        let seats = [Some(Vec3::ZERO), Some(Vec3::new(2.4, 0.0, 0.0))];
        let mut w = [Walk::Unset; 2];
        step(&mut w, &[true, false], &seats, Vec3::Z, 0.1);
        assert_eq!(w, [Walk::Here, Walk::Away]);
        // The crew page moves him: the first figure walks over, the second waits.
        step(&mut w, &[false, true], &seats, Vec3::Z, 1.0);
        assert!(w[0].shown() && !w[1].shown());
        let at = w[0].position(Vec3::ZERO);
        assert!((at.x - WALK_SPEED).abs() < 1e-4, "{at}");
        step(&mut w, &[false, true], &seats, Vec3::Z, 1.5);
        assert_eq!(w, [Walk::Away, Walk::Here]);
        // He leaves the set: walks to the entry and goes.
        step(
            &mut w,
            &[false, false],
            &seats,
            Vec3::new(2.4, 0.0, 1.2),
            0.5,
        );
        assert!(w[1].shown());
        step(
            &mut w,
            &[false, false],
            &seats,
            Vec3::new(2.4, 0.0, 1.2),
            0.7,
        );
        assert_eq!(w[1], Walk::Away);
    }
}
