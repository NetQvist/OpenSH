//! The packs' measuring tools on the map pages: the protractor disc that turns and the
//! nomograph whose index line slides along its scales. Which picture is which comes from
//! its material (`Kompass*.tga` or a name with "protractor"; `*nomograph*.tga`); the
//! nomograph's scales come from the marks of its picture (the same in OAE and GWX).

use opensh_formats::menu::Item;

/// A layout picture that measures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Instrument {
    /// A protractor disc (degree rings round a cross).
    Protractor,
    /// The speed-time-distance nomograph.
    Nomograph,
}

impl Instrument {
    /// The instrument a layout picture is, from its material's file name or its name.
    pub fn of(item: &Item) -> Option<Instrument> {
        let file = item
            .materials
            .iter()
            .flatten()
            .next()?
            .path
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        let name = item
            .name
            .as_deref()
            .unwrap_or_default()
            .to_ascii_lowercase();
        if file.contains("nomograph") {
            Some(Instrument::Nomograph)
        } else if file.starts_with("kompass") || name.contains("protractor") {
            Some(Instrument::Protractor)
        } else {
            None
        }
    }
}

/// The part of a protractor disc's radius from which a press turns it: the outer degree
/// ring (its scale starts at about 0.82 of the radius in `Kompass2/3.tga` and
/// `Kompass.tga`). A press further in passes to the map (draw over it); outside the
/// radius is the picture's transparent corner.
pub const PROTRACTOR_RING: f32 = 0.8;

/// Where a press on a protractor disc lands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiscPart {
    /// The degree ring: turns the disc.
    Ring,
    /// Inside the ring.
    Inside,
    /// Outside the disc.
    Outside,
}

/// The part of a disc of `radius` around `centre` under the point `p`.
pub fn disc_part(centre: (f32, f32), radius: f32, p: (f32, f32)) -> DiscPart {
    let d = (p.0 - centre.0).hypot(p.1 - centre.1);
    if d > radius {
        DiscPart::Outside
    } else if d >= radius * PROTRACTOR_RING {
        DiscPart::Ring
    } else {
        DiscPart::Inside
    }
}

/// The screen bearing of `p` from `centre`: degrees clockwise from up (y grows down).
pub fn bearing(centre: (f32, f32), p: (f32, f32)) -> f32 {
    (p.0 - centre.0)
        .atan2(centre.1 - p.1)
        .to_degrees()
        .rem_euclid(360.0)
}

/// The disc's turn after its ring was taken at `start` with the disc at `base` degrees and
/// pulled to `now`: the ring follows the pointer round the centre.
pub fn protractor_turn(centre: (f32, f32), base: f32, start: (f32, f32), now: (f32, f32)) -> f32 {
    (base + bearing(centre, now) - bearing(centre, start)).rem_euclid(360.0)
}

/// What the disc reads at the top (the index above the centre) when turned `turn` degrees
/// clockwise: the outer ring's 0 is at the top unturned, so the mark that comes under the
/// index is 360 − turn.
pub fn protractor_reading(turn: f32) -> f32 {
    (360.0 - turn).rem_euclid(360.0) % 360.0
}

/// A scale of the nomograph.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NomoScale {
    /// Speed in knots (left).
    Knots,
    /// Distance in kilometres (middle).
    Km,
    /// Time in minutes (right).
    Minutes,
}

/// The nomograph picture's geometry in its own pixels (128 wide; OAE 737 and GWX 738 high,
/// the scales identical). Measured from its marks: the knots and minutes lines at x 15 and
/// 86 carry the same logarithmic division, 1 at y 103 and 261 px per decade (0.5 at 25,
/// 10 at 364, 30 at 488, 200 at 702); the km line at x 50 has half that, 1 km at y 300
/// and 130.5 px per decade (0.05 at 130, 10 at 430, 200 at 599), which is the line
/// through speed and time crossing at speed × time × 1.852 / 60.
pub mod nomo {
    /// The picture's width (its pixels are the scale's unit).
    pub const WIDTH: f32 = 128.0;
    /// x of the knots, km and minutes lines.
    pub const X_KNOTS: f32 = 15.0;
    pub const X_KM: f32 = 50.0;
    pub const X_MINUTES: f32 = 86.0;
    /// y of 1 on the outer scales and pixels per decade.
    pub const Y_ONE: f32 = 103.0;
    pub const DECADE: f32 = 261.0;
    /// y of 1 km and pixels per decade of the middle scale.
    pub const Y_KM_ONE: f32 = 300.0;
    pub const KM_DECADE: f32 = 130.5;
    /// The printed ranges.
    pub const KNOTS: (f32, f32) = (0.5, 30.0);
    pub const MINUTES: (f32, f32) = (0.5, 200.0);
    pub const KM: (f32, f32) = (0.05, 200.0);
    /// How far from a line (picture pixels) a press takes the index there.
    pub const GRAB: f32 = 10.0;
}

/// Kilometres run in `minutes` at `knots`.
pub fn distance_km(knots: f32, minutes: f32) -> f32 {
    knots * 1.852 * minutes / 60.0
}

/// The nomograph's index line (the straightedge laid across it): through a speed on the
/// knots scale and a time on the minutes scale; it crosses the km scale at the distance.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Nomograph {
    /// Speed (kn).
    pub knots: f32,
    /// Time (min).
    pub minutes: f32,
}

impl Default for Nomograph {
    fn default() -> Self {
        Nomograph {
            knots: 10.0,
            minutes: 10.0,
        }
    }
}

impl Nomograph {
    /// The distance (km) the line crosses.
    pub fn km(&self) -> f32 {
        distance_km(self.knots, self.minutes)
    }

    /// y (picture pixels) of a value on a scale.
    pub fn y_of(scale: NomoScale, value: f32) -> f32 {
        let l = value.max(1e-6).log10();
        match scale {
            NomoScale::Knots | NomoScale::Minutes => nomo::Y_ONE + nomo::DECADE * l,
            NomoScale::Km => nomo::Y_KM_ONE + nomo::KM_DECADE * l,
        }
    }

    /// The value at y (picture pixels) on a scale, held to its printed range.
    pub fn value_at(scale: NomoScale, y: f32) -> f32 {
        let (v, (lo, hi)) = match scale {
            NomoScale::Knots => (10f32.powf((y - nomo::Y_ONE) / nomo::DECADE), nomo::KNOTS),
            NomoScale::Minutes => (10f32.powf((y - nomo::Y_ONE) / nomo::DECADE), nomo::MINUTES),
            NomoScale::Km => (10f32.powf((y - nomo::Y_KM_ONE) / nomo::KM_DECADE), nomo::KM),
        };
        v.clamp(lo, hi)
    }

    /// The scale whose line lies within [`nomo::GRAB`] of x (picture pixels).
    pub fn scale_near(x: f32) -> Option<NomoScale> {
        [
            (nomo::X_KNOTS, NomoScale::Knots),
            (nomo::X_KM, NomoScale::Km),
            (nomo::X_MINUTES, NomoScale::Minutes),
        ]
        .into_iter()
        .filter(|(lx, _)| (x - lx).abs() <= nomo::GRAB)
        .min_by(|a, b| (x - a.0).abs().total_cmp(&(x - b.0).abs()))
        .map(|(_, s)| s)
    }

    /// Slides the line's point on `scale` to y (picture pixels). On the km scale the line
    /// turns about its speed end: the time follows (as when a known speed and distance
    /// give the time on paper).
    pub fn slide(&mut self, scale: NomoScale, y: f32) {
        let v = Self::value_at(scale, y);
        match scale {
            NomoScale::Knots => self.knots = v,
            NomoScale::Minutes => self.minutes = v,
            NomoScale::Km => {
                let (lo, hi) = nomo::MINUTES;
                self.minutes = (v * 60.0 / (1.852 * self.knots)).clamp(lo, hi);
            }
        }
    }

    /// The line's ends (picture pixels): on the knots and on the minutes line.
    pub fn ends(&self) -> ((f32, f32), (f32, f32)) {
        (
            (nomo::X_KNOTS, Self::y_of(NomoScale::Knots, self.knots)),
            (
                nomo::X_MINUTES,
                Self::y_of(NomoScale::Minutes, self.minutes),
            ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protractor_angle_follows_the_ring() {
        let c = (100.0, 100.0);
        // Taken at the top, pulled to the right: a quarter turn clockwise.
        let t = protractor_turn(c, 0.0, (100.0, 20.0), (180.0, 100.0));
        assert!((t - 90.0).abs() < 1e-3, "{t}");
        assert!((protractor_reading(t) - 270.0).abs() < 1e-3);
        // Taken at the bottom and pulled back a quarter: 90 - 90.
        let t2 = protractor_turn(c, t, (100.0, 180.0), (180.0, 100.0));
        assert!(t2.abs() < 1e-3 || (t2 - 360.0).abs() < 1e-3, "{t2}");
        assert_eq!(protractor_reading(0.0), 0.0);
        assert_eq!(disc_part(c, 80.0, (100.0, 25.0)), DiscPart::Ring);
        assert_eq!(disc_part(c, 80.0, (100.0, 90.0)), DiscPart::Inside);
        assert_eq!(disc_part(c, 80.0, (185.0, 185.0)), DiscPart::Outside);
    }

    #[test]
    fn nomograph_solves_speed_time_distance() {
        // The picture's own marks: 30 kn at y 488, 200 min at 702, 10 km at 430.
        assert!((Nomograph::y_of(NomoScale::Knots, 30.0) - 488.0).abs() < 1.5);
        assert!((Nomograph::y_of(NomoScale::Minutes, 200.0) - 702.0).abs() < 2.0);
        assert!((Nomograph::y_of(NomoScale::Km, 10.0) - 430.0).abs() < 1.0);
        // 10 kn for 30 min: 9.26 km, and the straight line crosses the km scale there.
        let mut n = Nomograph::default();
        n.slide(NomoScale::Knots, Nomograph::y_of(NomoScale::Knots, 10.0));
        n.slide(
            NomoScale::Minutes,
            Nomograph::y_of(NomoScale::Minutes, 30.0),
        );
        assert!((n.km() - 9.26).abs() < 0.01, "{}", n.km());
        let ((x0, y0), (x1, y1)) = n.ends();
        let y_mid = y0 + (y1 - y0) * (nomo::X_KM - x0) / (x1 - x0);
        let read = Nomograph::value_at(NomoScale::Km, y_mid);
        assert!((read - 9.26).abs() / 9.26 < 0.03, "{read}");
        // Known speed and distance: 6 kn over 5 km takes 27 min.
        n.slide(NomoScale::Knots, Nomograph::y_of(NomoScale::Knots, 6.0));
        n.slide(NomoScale::Km, Nomograph::y_of(NomoScale::Km, 5.0));
        assert!((n.minutes - 27.0).abs() < 0.1, "{}", n.minutes);
        assert_eq!(Nomograph::scale_near(52.0), Some(NomoScale::Km));
        assert_eq!(Nomograph::scale_near(30.0), None);
    }
}
