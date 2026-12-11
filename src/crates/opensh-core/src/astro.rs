//! Sun and moon positions from date, time and place (ADR 0009: sky driven by real sun and moon
//! positions; ADR 0013: deterministic, no wall clock). Documented in
//! `documentation/astronomy.md`.
//!
//! Sources (public astronomy literature, equations re-derived and paraphrased): J. Meeus,
//! *Astronomical Algorithms* (2nd ed., 1998): calendar/Julian Day (ch. 7), sidereal time
//! (ch. 12), coordinate transforms (ch. 13), refraction (ch. 16), nutation (ch. 22, low
//! accuracy), sun (ch. 25, low accuracy), equation of time (ch. 28), topocentric parallax
//! (ch. 40), moon (ch. 47 periodic terms), illuminated fraction (ch. 48);
//! ΔT polynomials from Espenak & Meeus (NASA eclipse web site, 2006). The NOAA solar
//! calculator uses the same solar equations.
//!
//! Time is UT (for this purpose UTC, see [`UtcDateTime`]); longitudes are east-positive
//! degrees, latitudes north-positive degrees. Azimuth is measured from north through east.
//! All functions are pure `f64` code with a fixed evaluation order.

use glam::{DVec3, Vec3};

/// Julian Day of the J2000.0 epoch (2000-01-01 12:00 TT; used here as the series origin).
const J2000: f64 = 2_451_545.0;
/// Julian Day of 1970-01-01 00:00 UT (day 0 of the integer civil-day count).
const JD_1970: f64 = 2_440_587.5;
/// Seconds per day.
const SECONDS_PER_DAY: f64 = 86_400.0;
/// Astronomical unit in kilometres (IAU 2012).
const AU_KM: f64 = 149_597_870.7;
/// Earth equatorial radius in kilometres (Meeus ch. 11 / 40).
const EARTH_RADIUS_KM: f64 = 6378.14;
/// Earth polar/equatorial axis ratio b/a (Meeus ch. 11).
const EARTH_AXIS_RATIO: f64 = 0.996_647_19;

/// A UTC calendar date and time (proleptic Gregorian calendar).
///
/// No time zones: callers convert local or wartime zone times (ships and forces of the period
/// kept various zone and "summer" times) to UTC themselves. Before 1972 "UTC" here means
/// Greenwich Mean Time / UT; the sub-second difference between UTC and UT1 is ignored.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UtcDateTime {
    /// Year, e.g. 1941.
    pub year: i32,
    /// Month 1..=12.
    pub month: u8,
    /// Day of month 1..=31.
    pub day: u8,
    /// Hour 0..=23.
    pub hour: u8,
    /// Minute 0..=59.
    pub minute: u8,
    /// Seconds with fraction, 0 ≤ s < 60.
    pub second: f64,
}

impl UtcDateTime {
    /// A validated date-time; `None` if any field is out of range (including 31 April or
    /// 29 February in a common year).
    pub fn new(year: i32, month: u8, day: u8, hour: u8, minute: u8, second: f64) -> Option<Self> {
        let valid = (1..=12).contains(&month)
            && day >= 1
            && day <= days_in_month(year, month)
            && hour < 24
            && minute < 60
            && (0.0..60.0).contains(&second);
        valid.then_some(Self {
            year,
            month,
            day,
            hour,
            minute,
            second,
        })
    }

    /// Midnight (00:00:00 UTC) of a date; `None` if the date is invalid.
    pub fn midnight(year: i32, month: u8, day: u8) -> Option<Self> {
        Self::new(year, month, day, 0, 0, 0.0)
    }

    /// The Julian Day (UT) of this instant.
    pub fn julian_day(&self) -> JulianDay {
        let days = days_from_civil(self.year, self.month, self.day) as f64;
        let secs = f64::from(self.hour) * 3600.0 + f64::from(self.minute) * 60.0 + self.second;
        JulianDay(JD_1970 + days + secs / SECONDS_PER_DAY)
    }
}

/// An instant as a Julian Day in Universal Time (days since 4713 BC January 1, 12:00).
///
/// An `f64` Julian Day resolves about 40 µs, ample for sky positions. Simulation time
/// (integer ticks, ADR 0013) maps to it with [`JulianDay::add_seconds`] from a campaign epoch.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct JulianDay(pub f64);

impl JulianDay {
    /// This instant moved by whole seconds (exact split into days and seconds of day).
    pub fn add_seconds(self, seconds: i64) -> Self {
        let days = seconds.div_euclid(86_400) as f64;
        let rest = seconds.rem_euclid(86_400) as f64;
        Self(self.0 + days + rest / SECONDS_PER_DAY)
    }

    /// This instant moved by a (fractional) number of days.
    pub fn add_days(self, days: f64) -> Self {
        Self(self.0 + days)
    }

    /// Days since J2000.0 (2000-01-01 12:00), in UT.
    pub fn days_since_j2000(self) -> f64 {
        self.0 - J2000
    }

    /// The UTC calendar date and time of this instant (seconds rounded to the millisecond, the
    /// resolution of an `f64` Julian Day being about 40 µs).
    pub fn to_utc(self) -> UtcDateTime {
        let shifted = self.0 - JD_1970;
        let mut day = shifted.floor() as i64;
        let mut millis = ((shifted - shifted.floor()) * SECONDS_PER_DAY * 1e3).round() as i64;
        if millis >= 86_400_000 {
            day += 1;
            millis -= 86_400_000;
        }
        let (year, month, d) = civil_from_days(day);
        let secs = millis / 1000;
        UtcDateTime {
            year,
            month,
            day: d,
            hour: (secs / 3600) as u8,
            minute: (secs / 60 % 60) as u8,
            second: (secs % 60) as f64 + (millis % 1000) as f64 * 1e-3,
        }
    }

    /// Terrestrial (dynamical) time for this UT instant: JDE = JD + ΔT.
    fn ephemeris(self) -> f64 {
        let year = 2000.0 + (self.0 - J2000) / 365.25;
        self.0 + delta_t_seconds(year) / SECONDS_PER_DAY
    }
}

/// ΔT = TT − UT in seconds for a decimal year (Espenak & Meeus 2006 polynomials).
///
/// Measured values are matched to about a second for 1860–2005; later years are an
/// extrapolation (around 69 s in the 2020s, slightly more than observed). At worst a minute
/// of error moves the moon by about 0.01°, so this is far inside the accuracy targets.
pub fn delta_t_seconds(year: f64) -> f64 {
    let y = year;
    if (1860.0..1900.0).contains(&y) {
        let t = y - 1860.0;
        7.62 + 0.5737 * t - 0.251_754 * t.powi(2) + 0.016_806_68 * t.powi(3)
            - 0.000_447_362_4 * t.powi(4)
            + t.powi(5) / 233_174.0
    } else if (1900.0..1920.0).contains(&y) {
        let t = y - 1900.0;
        -2.79 + 1.494_119 * t - 0.059_893_9 * t.powi(2) + 0.006_196_6 * t.powi(3)
            - 0.000_197 * t.powi(4)
    } else if (1920.0..1941.0).contains(&y) {
        let t = y - 1920.0;
        21.20 + 0.844_93 * t - 0.076_100 * t.powi(2) + 0.002_093_6 * t.powi(3)
    } else if (1941.0..1961.0).contains(&y) {
        let t = y - 1950.0;
        29.07 + 0.407 * t - t.powi(2) / 233.0 + t.powi(3) / 2547.0
    } else if (1961.0..1986.0).contains(&y) {
        let t = y - 1975.0;
        45.45 + 1.067 * t - t.powi(2) / 260.0 - t.powi(3) / 718.0
    } else if (1986.0..2005.0).contains(&y) {
        let t = y - 2000.0;
        63.86 + 0.3345 * t - 0.060_374 * t.powi(2)
            + 0.001_727_5 * t.powi(3)
            + 0.000_651_814 * t.powi(4)
            + 0.000_023_735_99 * t.powi(5)
    } else if (2005.0..2050.0).contains(&y) {
        let t = y - 2000.0;
        62.92 + 0.322_17 * t + 0.005_589 * t.powi(2)
    } else {
        let u = (y - 1820.0) / 100.0;
        let base = -20.0 + 32.0 * u * u;
        if (2050.0..2150.0).contains(&y) {
            base - 0.5628 * (2150.0 - y)
        } else {
            base
        }
    }
}

/// A place on the Earth's surface.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Observer {
    /// Geodetic latitude in degrees, north positive.
    pub latitude_deg: f64,
    /// Longitude in degrees, east positive (west of Greenwich is negative).
    pub longitude_deg: f64,
    /// Height above sea level in metres (only affects the parallax, negligibly).
    pub height_m: f64,
}

impl Observer {
    /// An observer at sea level.
    pub fn sea_level(latitude_deg: f64, longitude_deg: f64) -> Self {
        Self {
            latitude_deg,
            longitude_deg,
            height_m: 0.0,
        }
    }

    /// Geocentric position terms (ρ sin φ′, ρ cos φ′) in Earth radii (Meeus ch. 11).
    fn geocentric_terms(&self) -> (f64, f64) {
        let phi = self.latitude_deg.to_radians();
        let u = (EARTH_AXIS_RATIO * phi.tan()).atan();
        let h = self.height_m / (EARTH_RADIUS_KM * 1000.0);
        (
            EARTH_AXIS_RATIO * u.sin() + h * phi.sin(),
            u.cos() + h * phi.cos(),
        )
    }
}

/// Atmospheric refraction applied to local elevations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Refraction {
    /// Geometric (airless) elevation.
    None,
    /// Standard atmosphere (1010 hPa, 10 °C), Sæmundsson's formula (Meeus 16.4); about 0.48°
    /// at the horizon, faded out between −1° and −2° true elevation.
    #[default]
    Standard,
}

/// A local horizontal direction.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Horizontal {
    /// Azimuth in degrees from north through east, 0..360.
    pub azimuth_deg: f64,
    /// Elevation above the horizon in degrees (negative below).
    pub elevation_deg: f64,
}

impl Horizontal {
    /// Unit direction in the engine frame (ADR 0011: right-handed, +Y up) for the local
    /// tangent frame: north = −Z, east = +X, up = +Y. Matches `opensh-render`'s
    /// `sky::sun_direction(azimuth, elevation)` (azimuth 0 = −Z, 90 = +X).
    pub fn direction(&self) -> Vec3 {
        self.direction_f64().as_vec3()
    }

    /// [`Horizontal::direction`] in `f64`.
    pub fn direction_f64(&self) -> DVec3 {
        let (az, el) = (
            self.azimuth_deg.to_radians(),
            self.elevation_deg.to_radians(),
        );
        DVec3::new(el.cos() * az.sin(), el.sin(), -el.cos() * az.cos())
    }
}

/// Geocentric apparent position of the sun.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SunPosition {
    /// Apparent ecliptic longitude in degrees, 0..360 (of date; nutation and aberration).
    pub ecliptic_longitude_deg: f64,
    /// Apparent right ascension in degrees, 0..360.
    pub right_ascension_deg: f64,
    /// Apparent declination in degrees.
    pub declination_deg: f64,
    /// Earth–sun distance in astronomical units.
    pub distance_au: f64,
    /// Equation of time (apparent minus mean solar time) in minutes.
    pub equation_of_time_min: f64,
    /// Apparent Greenwich sidereal time at this instant, degrees 0..360.
    pub sidereal_time_deg: f64,
}

/// Geocentric apparent position of the moon.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MoonPosition {
    /// Apparent ecliptic longitude in degrees, 0..360 (of date, with nutation).
    pub ecliptic_longitude_deg: f64,
    /// Ecliptic latitude in degrees.
    pub ecliptic_latitude_deg: f64,
    /// Apparent right ascension in degrees, 0..360.
    pub right_ascension_deg: f64,
    /// Apparent declination in degrees.
    pub declination_deg: f64,
    /// Earth–moon centre distance in kilometres.
    pub distance_km: f64,
    /// Equatorial horizontal parallax in degrees (about 0.9–1.0°).
    pub parallax_deg: f64,
    /// Apparent Greenwich sidereal time at this instant, degrees 0..360.
    pub sidereal_time_deg: f64,
}

/// Illumination of the moon as seen from the Earth's centre.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MoonPhase {
    /// Illuminated fraction of the disc, 0 (new) ..= 1 (full).
    pub illuminated_fraction: f64,
    /// Phase angle sun–moon–earth in degrees, 0 (full) ..= 180 (new).
    pub phase_angle_deg: f64,
    /// Position in the synodic cycle from the elongation in longitude: 0 new, 0.25 first
    /// quarter, 0.5 full, 0.75 last quarter, towards 1 at the next new moon.
    pub cycle: f64,
}

impl MoonPhase {
    /// True from new to full moon.
    pub fn waxing(&self) -> bool {
        self.cycle < 0.5
    }
}

/// Classification of the light from the sun's geometric centre elevation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DayPhase {
    /// Sun below −18°.
    Night,
    /// Sun between −18° and −12°.
    AstronomicalTwilight,
    /// Sun between −12° and −6°: horizon still visible at sea.
    NauticalTwilight,
    /// Sun between −6° and the sunrise/sunset altitude.
    CivilTwilight,
    /// Upper limb above the (refracted) horizon: sun centre above −0.833°.
    Day,
}

impl DayPhase {
    /// The phase for a geometric (unrefracted) sun centre elevation in degrees.
    pub fn from_sun_elevation(elevation_deg: f64) -> Self {
        if elevation_deg >= Horizon::Sunrise.elevation_deg() {
            Self::Day
        } else if elevation_deg >= Horizon::Civil.elevation_deg() {
            Self::CivilTwilight
        } else if elevation_deg >= Horizon::Nautical.elevation_deg() {
            Self::NauticalTwilight
        } else if elevation_deg >= Horizon::Astronomical.elevation_deg() {
            Self::AstronomicalTwilight
        } else {
            Self::Night
        }
    }
}

/// Sun-centre elevation thresholds for rise/set and twilight events.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Horizon {
    /// Sunrise/sunset: upper limb on the horizon with standard refraction, centre at −0.833°
    /// (34′ refraction + 16′ semi-diameter). Observer height (dip) ignored.
    Sunrise,
    /// Civil twilight limit, −6°.
    Civil,
    /// Nautical twilight limit, −12°.
    Nautical,
    /// Astronomical twilight limit, −18°.
    Astronomical,
}

impl Horizon {
    /// Geometric sun-centre elevation of this threshold in degrees.
    pub fn elevation_deg(self) -> f64 {
        match self {
            Self::Sunrise => -0.833,
            Self::Civil => -6.0,
            Self::Nautical => -12.0,
            Self::Astronomical => -18.0,
        }
    }
}

/// Crossings of a [`Horizon`] by the sun during one local day.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SunEvents {
    /// The sun crosses the threshold: the first rising and the first setting in the day
    /// (either may be missing near polar day or night).
    Crossings {
        /// Upward crossing (sunrise, dawn).
        rise: Option<JulianDay>,
        /// Downward crossing (sunset, dusk).
        set: Option<JulianDay>,
    },
    /// Above the threshold all day (polar day; for twilight thresholds, no darkness).
    AlwaysAbove,
    /// Below the threshold all day (polar night).
    AlwaysBelow,
}

/// Sun and moon as seen by one observer at one instant: what the sky renderer and the
/// gameplay light level need.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SkyState {
    /// Sun direction (topocentric, refraction as requested).
    pub sun: Horizontal,
    /// Moon direction (topocentric, refraction as requested).
    pub moon: Horizontal,
    /// Moon illumination.
    pub moon_phase: MoonPhase,
    /// Light classification from the geometric sun elevation.
    pub day_phase: DayPhase,
}

/// The sun, moon and day phase for `observer` at `time`.
pub fn sky_state(time: JulianDay, observer: &Observer, refraction: Refraction) -> SkyState {
    let sun = sun_position(time);
    let moon = moon_position(time);
    let sun_geometric = sun_horizontal_from(&sun, observer, Refraction::None);
    SkyState {
        sun: sun_horizontal_from(&sun, observer, refraction),
        moon: moon_horizontal_from(&moon, observer, refraction),
        moon_phase: phase_from(&sun, &moon),
        day_phase: DayPhase::from_sun_elevation(sun_geometric.elevation_deg),
    }
}

/// Low-accuracy nutation (Meeus ch. 22): (Δψ, Δε) in degrees, for Julian centuries `t` (TT).
fn nutation(t: f64) -> (f64, f64) {
    let omega = (125.044_52 - 1_934.136_261 * t).to_radians();
    let l_sun = (280.4665 + 36_000.769_8 * t).to_radians();
    let l_moon = (218.3165 + 481_267.881_3 * t).to_radians();
    let dpsi = -17.20 * omega.sin() - 1.32 * (2.0 * l_sun).sin() - 0.23 * (2.0 * l_moon).sin()
        + 0.21 * (2.0 * omega).sin();
    let deps = 9.20 * omega.cos() + 0.57 * (2.0 * l_sun).cos() + 0.10 * (2.0 * l_moon).cos()
        - 0.09 * (2.0 * omega).cos();
    (dpsi / 3600.0, deps / 3600.0)
}

/// Mean obliquity of the ecliptic in degrees (Meeus 22.2), `t` in Julian centuries (TT).
fn mean_obliquity(t: f64) -> f64 {
    let seconds = 21.448 - 46.8150 * t - 0.000_59 * t * t + 0.001_813 * t * t * t;
    23.0 + 26.0 / 60.0 + seconds / 3600.0
}

/// Mean Greenwich sidereal time in degrees, 0..360 (Meeus 12.4), from a UT Julian Day.
pub fn greenwich_mean_sidereal_time_deg(time: JulianDay) -> f64 {
    let d = time.days_since_j2000();
    let t = d / 36_525.0;
    (280.460_618_37 + 360.985_647_366_29 * d + 0.000_387_933 * t * t - t * t * t / 38_710_000.0)
        .rem_euclid(360.0)
}

/// Ecliptic (λ, β) of date to equatorial (α, δ), all degrees; α in 0..360.
fn ecliptic_to_equatorial(lambda: f64, beta: f64, epsilon: f64) -> (f64, f64) {
    let (l, b, e) = (lambda.to_radians(), beta.to_radians(), epsilon.to_radians());
    let ra = (l.sin() * e.cos() - b.tan() * e.sin()).atan2(l.cos());
    let dec = (b.sin() * e.cos() + b.cos() * e.sin() * l.sin()).asin();
    (ra.to_degrees().rem_euclid(360.0), dec.to_degrees())
}

/// Geocentric apparent sun (Meeus ch. 25, low accuracy, with ch. 22 nutation): within about
/// 0.003° of an accurate theory (0.01° bound for 1900–2100).
pub fn sun_position(time: JulianDay) -> SunPosition {
    let jde = time.ephemeris();
    let t = (jde - J2000) / 36_525.0;
    let l0 = (280.466_46 + 36_000.769_83 * t + 0.000_303_2 * t * t).rem_euclid(360.0);
    let m = 357.529_11 + 35_999.050_29 * t - 0.000_153_7 * t * t;
    let e = 0.016_708_634 - 0.000_042_037 * t - 0.000_000_126_7 * t * t;
    let mr = m.to_radians();
    let c = (1.914_602 - 0.004_817 * t - 0.000_014 * t * t) * mr.sin()
        + (0.019_993 - 0.000_101 * t) * (2.0 * mr).sin()
        + 0.000_289 * (3.0 * mr).sin();
    let true_longitude = l0 + c;
    let anomaly = (m + c).to_radians();
    let distance_au = 1.000_001_018 * (1.0 - e * e) / (1.0 + e * anomaly.cos());
    let (dpsi, deps) = nutation(t);
    let aberration = 20.4898 / 3600.0 / distance_au;
    let lambda = (true_longitude + dpsi - aberration).rem_euclid(360.0);
    let epsilon = mean_obliquity(t) + deps;
    let (ra, dec) = ecliptic_to_equatorial(lambda, 0.0, epsilon);

    // Equation of time, Meeus 28.3 (W. M. Smart), in radians then minutes (1° = 4 min).
    let y = (epsilon.to_radians() / 2.0).tan().powi(2);
    let l0r = l0.to_radians();
    let eot = y * (2.0 * l0r).sin() - 2.0 * e * mr.sin()
        + 4.0 * e * y * mr.sin() * (2.0 * l0r).cos()
        - 0.5 * y * y * (4.0 * l0r).sin()
        - 1.25 * e * e * (2.0 * mr).sin();

    SunPosition {
        ecliptic_longitude_deg: lambda,
        right_ascension_deg: ra,
        declination_deg: dec,
        distance_au,
        equation_of_time_min: eot.to_degrees() * 4.0,
        sidereal_time_deg: apparent_sidereal_time(time, dpsi, epsilon),
    }
}

fn apparent_sidereal_time(time: JulianDay, dpsi: f64, epsilon: f64) -> f64 {
    (greenwich_mean_sidereal_time_deg(time) + dpsi * epsilon.to_radians().cos()).rem_euclid(360.0)
}

/// Local sun direction (topocentric: includes the 8.8″ solar parallax).
pub fn sun_horizontal(time: JulianDay, observer: &Observer, refraction: Refraction) -> Horizontal {
    sun_horizontal_from(&sun_position(time), observer, refraction)
}

fn sun_horizontal_from(
    sun: &SunPosition,
    observer: &Observer,
    refraction: Refraction,
) -> Horizontal {
    let sin_parallax = (8.794_f64 / 3600.0).to_radians().sin() / sun.distance_au;
    topocentric_horizontal(
        sun.right_ascension_deg,
        sun.declination_deg,
        sin_parallax,
        sun.sidereal_time_deg,
        observer,
        refraction,
    )
}

/// Periodic term of the lunar series: multiples of D, M, M′, F and the coefficient.
type LunarTerm = (i8, i8, i8, i8, i32);

/// Periodic terms of the moon's longitude (unit 1e-6°, sine), Meeus table 47.A.
const MOON_LONGITUDE: [LunarTerm; 59] = [
    (0, 0, 1, 0, 6_288_774),
    (2, 0, -1, 0, 1_274_027),
    (2, 0, 0, 0, 658_314),
    (0, 0, 2, 0, 213_618),
    (0, 1, 0, 0, -185_116),
    (0, 0, 0, 2, -114_332),
    (2, 0, -2, 0, 58_793),
    (2, -1, -1, 0, 57_066),
    (2, 0, 1, 0, 53_322),
    (2, -1, 0, 0, 45_758),
    (0, 1, -1, 0, -40_923),
    (1, 0, 0, 0, -34_720),
    (0, 1, 1, 0, -30_383),
    (2, 0, 0, -2, 15_327),
    (0, 0, 1, 2, -12_528),
    (0, 0, 1, -2, 10_980),
    (4, 0, -1, 0, 10_675),
    (0, 0, 3, 0, 10_034),
    (4, 0, -2, 0, 8_548),
    (2, 1, -1, 0, -7_888),
    (2, 1, 0, 0, -6_766),
    (1, 0, -1, 0, -5_163),
    (1, 1, 0, 0, 4_987),
    (2, -1, 1, 0, 4_036),
    (2, 0, 2, 0, 3_994),
    (4, 0, 0, 0, 3_861),
    (2, 0, -3, 0, 3_665),
    (0, 1, -2, 0, -2_689),
    (2, 0, -1, 2, -2_602),
    (2, -1, -2, 0, 2_390),
    (1, 0, 1, 0, -2_348),
    (2, -2, 0, 0, 2_236),
    (0, 1, 2, 0, -2_120),
    (0, 2, 0, 0, -2_069),
    (2, -2, -1, 0, 2_048),
    (2, 0, 1, -2, -1_773),
    (2, 0, 0, 2, -1_595),
    (4, -1, -1, 0, 1_215),
    (0, 0, 2, 2, -1_110),
    (3, 0, -1, 0, -892),
    (2, 1, 1, 0, -810),
    (4, -1, -2, 0, 759),
    (0, 2, -1, 0, -713),
    (2, 2, -1, 0, -700),
    (2, 1, -2, 0, 691),
    (2, -1, 0, -2, 596),
    (4, 0, 1, 0, 549),
    (0, 0, 4, 0, 537),
    (4, -1, 0, 0, 520),
    (1, 0, -2, 0, -487),
    (2, 1, 0, -2, -399),
    (0, 0, 2, -2, -381),
    (1, 1, 1, 0, 351),
    (3, 0, -2, 0, -340),
    (4, 0, -3, 0, 330),
    (2, -1, 2, 0, 327),
    (0, 2, 1, 0, -323),
    (1, 1, -1, 0, 299),
    (2, 0, 3, 0, 294),
];

/// Periodic terms of the moon's distance (unit 1e-3 km, cosine), Meeus table 47.A.
const MOON_DISTANCE: [LunarTerm; 46] = [
    (0, 0, 1, 0, -20_905_355),
    (2, 0, -1, 0, -3_699_111),
    (2, 0, 0, 0, -2_955_968),
    (0, 0, 2, 0, -569_925),
    (0, 1, 0, 0, 48_888),
    (0, 0, 0, 2, -3_149),
    (2, 0, -2, 0, 246_158),
    (2, -1, -1, 0, -152_138),
    (2, 0, 1, 0, -170_733),
    (2, -1, 0, 0, -204_586),
    (0, 1, -1, 0, -129_620),
    (1, 0, 0, 0, 108_743),
    (0, 1, 1, 0, 104_755),
    (2, 0, 0, -2, 10_321),
    (0, 0, 1, -2, 79_661),
    (4, 0, -1, 0, -34_782),
    (0, 0, 3, 0, -23_210),
    (4, 0, -2, 0, -21_636),
    (2, 1, -1, 0, 24_208),
    (2, 1, 0, 0, 30_824),
    (1, 0, -1, 0, -8_379),
    (1, 1, 0, 0, -16_675),
    (2, -1, 1, 0, -12_831),
    (2, 0, 2, 0, -10_445),
    (4, 0, 0, 0, -11_650),
    (2, 0, -3, 0, 14_403),
    (0, 1, -2, 0, -7_003),
    (2, -1, -2, 0, 10_056),
    (1, 0, 1, 0, 6_322),
    (2, -2, 0, 0, -9_884),
    (0, 1, 2, 0, 5_751),
    (2, -2, -1, 0, -4_950),
    (2, 0, 1, -2, 4_130),
    (4, -1, -1, 0, -3_958),
    (3, 0, -1, 0, 3_258),
    (2, 1, 1, 0, 2_616),
    (4, -1, -2, 0, -1_897),
    (0, 2, -1, 0, -2_117),
    (2, 2, -1, 0, 2_354),
    (4, 0, 1, 0, -1_423),
    (0, 0, 4, 0, -1_117),
    (4, -1, 0, 0, -1_571),
    (1, 0, -2, 0, -1_739),
    (0, 0, 2, -2, -4_421),
    (0, 2, 1, 0, 1_165),
    (2, 0, -1, -2, 8_752),
];

/// Periodic terms of the moon's latitude (unit 1e-6°, sine), Meeus table 47.B.
const MOON_LATITUDE: [LunarTerm; 60] = [
    (0, 0, 0, 1, 5_128_122),
    (0, 0, 1, 1, 280_602),
    (0, 0, 1, -1, 277_693),
    (2, 0, 0, -1, 173_237),
    (2, 0, -1, 1, 55_413),
    (2, 0, -1, -1, 46_271),
    (2, 0, 0, 1, 32_573),
    (0, 0, 2, 1, 17_198),
    (2, 0, 1, -1, 9_266),
    (0, 0, 2, -1, 8_822),
    (2, -1, 0, -1, 8_216),
    (2, 0, -2, -1, 4_324),
    (2, 0, 1, 1, 4_200),
    (2, 1, 0, -1, -3_359),
    (2, -1, -1, 1, 2_463),
    (2, -1, 0, 1, 2_211),
    (2, -1, -1, -1, 2_065),
    (0, 1, -1, -1, -1_870),
    (4, 0, -1, -1, 1_828),
    (0, 1, 0, 1, -1_794),
    (0, 0, 0, 3, -1_749),
    (0, 1, -1, 1, -1_565),
    (1, 0, 0, 1, -1_491),
    (0, 1, 1, 1, -1_475),
    (0, 1, 1, -1, -1_410),
    (0, 1, 0, -1, -1_344),
    (1, 0, 0, -1, -1_335),
    (0, 0, 3, 1, 1_107),
    (4, 0, 0, -1, 1_021),
    (4, 0, -1, 1, 833),
    (0, 0, 1, -3, 777),
    (4, 0, -2, 1, 671),
    (2, 0, 0, -3, 607),
    (2, 0, 2, -1, 596),
    (2, -1, 1, -1, 491),
    (2, 0, -2, 1, -451),
    (0, 0, 3, -1, 439),
    (2, 0, 2, 1, 422),
    (2, 0, -3, -1, 421),
    (2, 1, -1, 1, -366),
    (2, 1, 0, 1, -351),
    (4, 0, 0, 1, 331),
    (2, -1, 1, 1, 315),
    (2, -2, 0, -1, 302),
    (0, 0, 1, 3, -283),
    (2, 1, 1, -1, -229),
    (1, 1, 0, -1, 223),
    (1, 1, 0, 1, 223),
    (0, 1, -2, -1, -220),
    (2, 1, -1, -1, -220),
    (1, 0, 1, 1, -185),
    (2, -1, -2, -1, 181),
    (0, 1, 2, 1, -177),
    (4, 0, -2, -1, 176),
    (4, -1, -1, -1, 166),
    (1, 0, 1, -1, -164),
    (4, 0, 1, -1, 132),
    (1, 0, -1, -1, -119),
    (4, -1, 0, -1, 115),
    (2, -2, 0, 1, 107),
];

/// Sum of a lunar series; `f` is `sin` or `cos`. Terms with M are scaled by the
/// eccentricity factor E (E² for 2M).
fn lunar_sum(terms: &[LunarTerm], args: [f64; 4], e: f64, f: fn(f64) -> f64) -> f64 {
    let [d, m, mp, ff] = args;
    terms.iter().fold(0.0, |acc, &(cd, cm, cmp, cf, coef)| {
        let arg = f64::from(cd) * d + f64::from(cm) * m + f64::from(cmp) * mp + f64::from(cf) * ff;
        let scale = match cm.abs() {
            1 => e,
            2 => e * e,
            _ => 1.0,
        };
        acc + f64::from(coef) * scale * f(arg)
    })
}

/// Geocentric apparent moon from the periodic series of Meeus ch. 47 (the "main terms":
/// about 10″ in longitude, 4″ in latitude, a few km in distance against a full lunar
/// theory) with the low-accuracy nutation.
pub fn moon_position(time: JulianDay) -> MoonPosition {
    let jde = time.ephemeris();
    let t = (jde - J2000) / 36_525.0;
    let (t2, t3, t4) = (t * t, t * t * t, t * t * t * t);
    let lp = 218.316_447_7 + 481_267.881_234_21 * t - 0.001_578_6 * t2 + t3 / 538_841.0
        - t4 / 65_194_000.0;
    let d = 297.850_192_1 + 445_267.111_403_4 * t - 0.001_881_9 * t2 + t3 / 545_868.0
        - t4 / 113_065_000.0;
    let m = 357.529_109_2 + 35_999.050_290_9 * t - 0.000_153_6 * t2 + t3 / 24_490_000.0;
    let mp = 134.963_396_4 + 477_198.867_505_5 * t + 0.008_741_4 * t2 + t3 / 69_699.0
        - t4 / 14_712_000.0;
    let f = 93.272_095_0 + 483_202.017_523_3 * t - 0.003_653_9 * t2 - t3 / 3_526_000.0
        + t4 / 863_310_000.0;
    let a1 = (119.75 + 131.849 * t).to_radians();
    let a2 = (53.09 + 479_264.290 * t).to_radians();
    let a3 = (313.45 + 481_266.484 * t).to_radians();
    let e = 1.0 - 0.002_516 * t - 0.000_007_4 * t2;
    let (lpr, mpr, fr) = (lp.to_radians(), mp.to_radians(), f.to_radians());
    let args = [d.to_radians(), m.to_radians(), mpr, fr];

    let sum_l = lunar_sum(&MOON_LONGITUDE, args, e, f64::sin)
        + 3958.0 * a1.sin()
        + 1962.0 * (lpr - fr).sin()
        + 318.0 * a2.sin();
    let sum_r = lunar_sum(&MOON_DISTANCE, args, e, f64::cos);
    let sum_b = lunar_sum(&MOON_LATITUDE, args, e, f64::sin) - 2235.0 * lpr.sin()
        + 382.0 * a3.sin()
        + 175.0 * (a1 - fr).sin()
        + 175.0 * (a1 + fr).sin()
        + 127.0 * (lpr - mpr).sin()
        - 115.0 * (lpr + mpr).sin();

    let (dpsi, deps) = nutation(t);
    let lambda = (lp + sum_l / 1e6 + dpsi).rem_euclid(360.0);
    let beta = sum_b / 1e6;
    let distance_km = 385_000.56 + sum_r / 1000.0;
    let epsilon = mean_obliquity(t) + deps;
    let (ra, dec) = ecliptic_to_equatorial(lambda, beta, epsilon);
    MoonPosition {
        ecliptic_longitude_deg: lambda,
        ecliptic_latitude_deg: beta,
        right_ascension_deg: ra,
        declination_deg: dec,
        distance_km,
        parallax_deg: (EARTH_RADIUS_KM / distance_km).asin().to_degrees(),
        sidereal_time_deg: apparent_sidereal_time(time, dpsi, epsilon),
    }
}

/// Local moon direction, corrected for the topocentric parallax (up to about 1°).
pub fn moon_horizontal(time: JulianDay, observer: &Observer, refraction: Refraction) -> Horizontal {
    moon_horizontal_from(&moon_position(time), observer, refraction)
}

fn moon_horizontal_from(
    moon: &MoonPosition,
    observer: &Observer,
    refraction: Refraction,
) -> Horizontal {
    topocentric_horizontal(
        moon.right_ascension_deg,
        moon.declination_deg,
        EARTH_RADIUS_KM / moon.distance_km,
        moon.sidereal_time_deg,
        observer,
        refraction,
    )
}

/// Moon illumination (Meeus ch. 48, geocentric).
pub fn moon_phase(time: JulianDay) -> MoonPhase {
    phase_from(&sun_position(time), &moon_position(time))
}

fn phase_from(sun: &SunPosition, moon: &MoonPosition) -> MoonPhase {
    let (a0, d0) = (
        sun.right_ascension_deg.to_radians(),
        sun.declination_deg.to_radians(),
    );
    let (a, d) = (
        moon.right_ascension_deg.to_radians(),
        moon.declination_deg.to_radians(),
    );
    let cos_psi = (d0.sin() * d.sin() + d0.cos() * d.cos() * (a0 - a).cos()).clamp(-1.0, 1.0);
    let psi = cos_psi.acos();
    let sun_km = sun.distance_au * AU_KM;
    let phase_angle = (sun_km * psi.sin()).atan2(moon.distance_km - sun_km * psi.cos());
    let elongation = (moon.ecliptic_longitude_deg - sun.ecliptic_longitude_deg).rem_euclid(360.0);
    MoonPhase {
        illuminated_fraction: (1.0 + phase_angle.cos()) / 2.0,
        phase_angle_deg: phase_angle.to_degrees(),
        cycle: elongation / 360.0,
    }
}

/// Equatorial (α, δ, parallax) to local azimuth/elevation with the topocentric correction
/// (Meeus 40.6/40.7) and optional refraction.
fn topocentric_horizontal(
    ra_deg: f64,
    dec_deg: f64,
    sin_parallax: f64,
    sidereal_deg: f64,
    observer: &Observer,
    refraction: Refraction,
) -> Horizontal {
    let (rho_sin, rho_cos) = observer.geocentric_terms();
    let hour_angle = (sidereal_deg + observer.longitude_deg - ra_deg).to_radians();
    let dec = dec_deg.to_radians();
    let denom = dec.cos() - rho_cos * sin_parallax * hour_angle.cos();
    let d_alpha = (-rho_cos * sin_parallax * hour_angle.sin()).atan2(denom);
    let dec_topo = ((dec.sin() - rho_sin * sin_parallax) * d_alpha.cos()).atan2(denom);
    let h = hour_angle - d_alpha;
    let phi = observer.latitude_deg.to_radians();
    let elevation = (phi.sin() * dec_topo.sin() + phi.cos() * dec_topo.cos() * h.cos())
        .clamp(-1.0, 1.0)
        .asin()
        .to_degrees();
    let azimuth = (-dec_topo.cos() * h.sin())
        .atan2(dec_topo.sin() * phi.cos() - dec_topo.cos() * h.cos() * phi.sin())
        .to_degrees()
        .rem_euclid(360.0);
    let elevation = match refraction {
        Refraction::None => elevation,
        Refraction::Standard => elevation + refraction_deg(elevation),
    };
    Horizontal {
        azimuth_deg: azimuth,
        elevation_deg: elevation,
    }
}

/// Standard refraction in degrees for a true elevation in degrees (Sæmundsson, Meeus 16.4),
/// faded linearly to zero between −1° and −2° where the formula no longer applies.
pub fn refraction_deg(true_elevation_deg: f64) -> f64 {
    let at = |h: f64| 1.02 / (h + 10.3 / (h + 5.11)).to_radians().tan() / 60.0;
    if true_elevation_deg >= -1.0 {
        at(true_elevation_deg.min(90.0))
    } else if true_elevation_deg > -2.0 {
        at(-1.0) * (true_elevation_deg + 2.0)
    } else {
        0.0
    }
}

/// Sun crossings of `horizon` during the local mean-solar day of `date` at the observer's
/// longitude (local mean midnight to midnight, i.e. 00:00 UTC shifted by −longitude/15 h).
///
/// The geometric sun elevation is sampled every 10 minutes and each sign change bisected to
/// under a second; a grazing pass shorter than the sampling step can be missed.
pub fn sun_events(date: UtcDateTime, observer: &Observer, horizon: Horizon) -> SunEvents {
    const STEPS: u32 = 144;
    let midnight = UtcDateTime::midnight(date.year, date.month, date.day)
        .unwrap_or(date)
        .julian_day();
    let start = midnight.add_days(-observer.longitude_deg / 360.0);
    let threshold = horizon.elevation_deg();
    let f = |jd: f64| {
        sun_horizontal(JulianDay(jd), observer, Refraction::None).elevation_deg - threshold
    };
    let (mut rise, mut set) = (None, None);
    let mut t0 = start.0;
    let mut f0 = f(t0);
    let first_above = f0 >= 0.0;
    for i in 1..=STEPS {
        let t1 = start.0 + f64::from(i) / f64::from(STEPS);
        let f1 = f(t1);
        if (f0 < 0.0) != (f1 < 0.0) {
            let (mut lo, mut hi) = (t0, t1);
            for _ in 0..20 {
                let mid = 0.5 * (lo + hi);
                if (f(mid) < 0.0) == (f0 < 0.0) {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            let when = JulianDay(0.5 * (lo + hi));
            if f0 < 0.0 {
                rise.get_or_insert(when);
            } else {
                set.get_or_insert(when);
            }
        }
        (t0, f0) = (t1, f1);
    }
    match (rise, set) {
        (None, None) if first_above => SunEvents::AlwaysAbove,
        (None, None) => SunEvents::AlwaysBelow,
        (rise, set) => SunEvents::Crossings { rise, set },
    }
}

fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn days_in_month(year: i32, month: u8) -> u8 {
    match month {
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 31,
    }
}

/// Days since 1970-01-01 of a proleptic Gregorian date (exact integer arithmetic; the
/// well-known era/day-of-era method).
fn days_from_civil(year: i32, month: u8, day: u8) -> i64 {
    let (m, d) = (i64::from(month), i64::from(day));
    let y = i64::from(year) - i64::from(m <= 2);
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Inverse of [`days_from_civil`].
fn civil_from_days(days: i64) -> (i32, u8, u8) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year as i32, month as u8, day as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utc(y: i32, mo: u8, d: u8, h: u8, mi: u8, s: f64) -> JulianDay {
        UtcDateTime::new(y, mo, d, h, mi, s).unwrap().julian_day()
    }

    /// A Julian Day given in dynamical time (TT), as Meeus' examples are, converted to UT.
    fn from_tt(jde: f64) -> JulianDay {
        let year = 2000.0 + (jde - J2000) / 365.25;
        JulianDay(jde - delta_t_seconds(year) / SECONDS_PER_DAY)
    }

    fn angle_diff(a: f64, b: f64) -> f64 {
        ((a - b + 180.0).rem_euclid(360.0) - 180.0).abs()
    }

    #[test]
    fn julian_day_meeus_examples() {
        // Meeus example 7.a: 1957 October 4.81 = JD 2436116.31.
        let jd = utc(1957, 10, 4, 19, 26, 24.0);
        assert!((jd.0 - 2_436_116.31).abs() < 1e-6, "{jd:?}");
        // J2000.0 epoch and Meeus' table 7.a entries.
        assert_eq!(utc(2000, 1, 1, 12, 0, 0.0).0, 2_451_545.0);
        assert_eq!(utc(1987, 6, 19, 12, 0, 0.0).0, 2_446_966.0);
        assert_eq!(utc(1900, 1, 1, 0, 0, 0.0).0, 2_415_020.5);
        assert_eq!(utc(1600, 12, 31, 0, 0, 0.0).0, 2_305_812.5);
    }

    #[test]
    fn calendar_round_trip_and_validation() {
        for jd in [
            2_415_020.5,
            2_429_772.123_456,
            2_451_545.0,
            2_488_069.999_999_9,
        ] {
            let back = JulianDay(jd).to_utc().julian_day().0;
            assert!((back - jd).abs() < 1e-8, "{jd} -> {back}");
        }
        let t = utc(1941, 5, 24, 5, 55, 30.5).to_utc();
        assert_eq!(
            (t.year, t.month, t.day, t.hour, t.minute),
            (1941, 5, 24, 5, 55)
        );
        assert!((t.second - 30.5).abs() < 1e-5);
        assert!(UtcDateTime::new(1941, 2, 29, 0, 0, 0.0).is_none());
        assert!(UtcDateTime::new(1940, 2, 29, 0, 0, 0.0).is_some());
        assert!(UtcDateTime::new(1900, 2, 29, 0, 0, 0.0).is_none());
        assert!(UtcDateTime::new(1941, 4, 31, 0, 0, 0.0).is_none());
        assert!(UtcDateTime::new(1941, 13, 1, 0, 0, 0.0).is_none());
        assert!(UtcDateTime::new(1941, 1, 1, 24, 0, 0.0).is_none());
        assert!(UtcDateTime::new(1941, 1, 1, 0, 0, 60.0).is_none());
        // Integer seconds from an epoch, as simulation ticks map to time.
        let epoch = utc(1939, 9, 1, 0, 0, 0.0);
        let later = epoch.add_seconds(86_400 * 365 + 3600).to_utc();
        assert_eq!(
            (later.year, later.month, later.day, later.hour),
            (1940, 8, 31, 1)
        );
        assert_eq!(epoch.add_seconds(-1).to_utc().day, 31);
    }

    #[test]
    fn delta_t_is_continuous_and_plausible() {
        // Published values: about 24 s in 1940, 29 s in 1950, 64 s in 2000.
        assert!((delta_t_seconds(1940.0) - 24.3).abs() < 0.5);
        assert!((delta_t_seconds(1950.0) - 29.1).abs() < 0.5);
        assert!((delta_t_seconds(2000.0) - 63.9).abs() < 0.5);
        for edge in [1900.0, 1920.0, 1941.0, 1961.0, 1986.0, 2005.0, 2050.0] {
            let jump = delta_t_seconds(edge) - delta_t_seconds(edge - 1e-9);
            assert!(jump.abs() < 1.0, "ΔT jump {jump} s at {edge}");
        }
    }

    #[test]
    fn sidereal_time_meeus_example_12b() {
        // Meeus example 12.b: 1987 April 10, 19:21:00 UT, mean GST = 128.7378734°.
        let gmst = greenwich_mean_sidereal_time_deg(utc(1987, 4, 10, 19, 21, 0.0));
        assert!((gmst - 128.737_873_4).abs() < 1e-6, "{gmst}");
    }

    #[test]
    fn sun_meeus_example_25() {
        // Meeus example 25.a/25.b: 1992 October 13.0 TD. Accurate (VSOP87) apparent position
        // α = 198.37818°, δ = −7.78387°; distance 0.99766 AU.
        let sun = sun_position(from_tt(2_448_908.5));
        assert!(
            angle_diff(sun.right_ascension_deg, 198.378_18) < 0.003,
            "{sun:?}"
        );
        assert!((sun.declination_deg - -7.783_87).abs() < 0.003, "{sun:?}");
        assert!(
            angle_diff(sun.ecliptic_longitude_deg, 199.907_3) < 0.003,
            "{sun:?}"
        );
        assert!((sun.distance_au - 0.997_66).abs() < 1e-4, "{sun:?}");
        // Meeus example 28.b, same instant: equation of time +13 min 42.6 s.
        assert!((sun.equation_of_time_min - 13.71).abs() < 0.02, "{sun:?}");
    }

    #[test]
    fn sun_at_equinox_and_solstice() {
        // Year-2000 seasons (published UT times): March equinox 03-20 07:35, June solstice
        // 06-21 01:48, December solstice 12-21 13:37.
        let eq = sun_position(utc(2000, 3, 20, 7, 35, 0.0));
        assert!(eq.declination_deg.abs() < 0.005, "{eq:?}");
        assert!(angle_diff(eq.ecliptic_longitude_deg, 0.0) < 0.01, "{eq:?}");
        let june = sun_position(utc(2000, 6, 21, 1, 48, 0.0));
        assert!((june.declination_deg - 23.4377).abs() < 0.003, "{june:?}");
        assert!(
            angle_diff(june.ecliptic_longitude_deg, 90.0) < 0.01,
            "{june:?}"
        );
        let dec = sun_position(utc(2000, 12, 21, 13, 37, 0.0));
        assert!((dec.declination_deg + 23.4377).abs() < 0.003, "{dec:?}");
        // Equinox of the period: sun crosses the equator on 1941-03-21 around 00:20 UT,
        // i.e. the declination changes sign within that day.
        let before = sun_position(utc(1941, 3, 20, 12, 0, 0.0)).declination_deg;
        let after = sun_position(utc(1941, 3, 21, 12, 0, 0.0)).declination_deg;
        assert!(before < 0.0 && after > 0.0, "{before} {after}");
    }

    #[test]
    fn local_sun_geometry() {
        // At local apparent noon the sun is due south (north of the tropics) at 90° − φ + δ.
        let place = Observer::sea_level(50.0, -20.0);
        let day = utc(1941, 6, 21, 0, 0, 0.0);
        let sun = sun_position(day.add_days(0.5));
        let noon = day.add_days(0.5 + 20.0 / 360.0 - sun.equation_of_time_min / 1440.0);
        let h = sun_horizontal(noon, &place, Refraction::None);
        let sun = sun_position(noon);
        assert!(angle_diff(h.azimuth_deg, 180.0) < 0.05, "{h:?}");
        assert!(
            (h.elevation_deg - (40.0 + sun.declination_deg)).abs() < 0.01,
            "{h:?}"
        );
        // Refraction lifts the sun near the horizon by about half a degree, not at the zenith.
        assert!((refraction_deg(0.0) - 0.483).abs() < 0.01);
        assert!(refraction_deg(89.9).abs() < 1e-4);
        assert_eq!(refraction_deg(-3.0), 0.0);
    }

    #[test]
    fn direction_matches_render_convention() {
        let dir = |az, el| {
            Horizontal {
                azimuth_deg: az,
                elevation_deg: el,
            }
            .direction()
        };
        assert!(dir(0.0, 0.0).abs_diff_eq(Vec3::NEG_Z, 1e-6));
        assert!(dir(90.0, 0.0).abs_diff_eq(Vec3::X, 1e-6));
        assert!(dir(180.0, 0.0).abs_diff_eq(Vec3::Z, 1e-6));
        assert!(dir(123.0, 90.0).abs_diff_eq(Vec3::Y, 1e-6));
        assert!((dir(200.0, 33.0).length() - 1.0).abs() < 1e-6);
    }

    #[test]
    fn sunrise_and_sunset() {
        // Greenwich (51.4779 N, 0.0015 W), 2000-06-21: published sunrise 04:43 BST = 03:43 UTC
        // and sunset 21:21 BST = 20:21 UTC.
        let greenwich = Observer::sea_level(51.4779, -0.0015);
        let date = UtcDateTime::midnight(2000, 6, 21).unwrap();
        let SunEvents::Crossings {
            rise: Some(rise),
            set: Some(set),
        } = sun_events(date, &greenwich, Horizon::Sunrise)
        else {
            panic!("expected sunrise and sunset");
        };
        let minutes = |jd: JulianDay, date: UtcDateTime| (jd.0 - date.julian_day().0) * 1440.0;
        assert!(
            (minutes(rise, date) - (3.0 * 60.0 + 43.0)).abs() < 1.5,
            "{:?}",
            rise.to_utc()
        );
        assert!(
            (minutes(set, date) - (20.0 * 60.0 + 21.0)).abs() < 1.5,
            "{:?}",
            set.to_utc()
        );
        // Equator, March equinox at longitude 0: half-day arc 90.833° = 6 h 03.3 min around
        // noon at 12:00 minus the equation of time (−7.5 min).
        let equator = Observer::sea_level(0.0, 0.0);
        let date = UtcDateTime::midnight(2000, 3, 20).unwrap();
        let SunEvents::Crossings {
            rise: Some(rise), ..
        } = sun_events(date, &equator, Horizon::Sunrise)
        else {
            panic!("expected sunrise");
        };
        let expected = 12.0 * 60.0 + 7.5 - (6.0 * 60.0 + 3.3);
        assert!(
            (minutes(rise, date) - expected).abs() < 1.0,
            "{:?}",
            rise.to_utc()
        );
    }

    #[test]
    fn polar_day_and_night() {
        // Tromsø, 69.65 N 18.96 E.
        let place = Observer::sea_level(69.65, 18.96);
        let midsummer = UtcDateTime::midnight(1941, 6, 21).unwrap();
        let midwinter = UtcDateTime::midnight(1941, 12, 21).unwrap();
        assert_eq!(
            sun_events(midsummer, &place, Horizon::Sunrise),
            SunEvents::AlwaysAbove
        );
        assert_eq!(
            sun_events(midwinter, &place, Horizon::Sunrise),
            SunEvents::AlwaysBelow
        );
        // Polar night still has civil twilight around noon.
        let civil = sun_events(midwinter, &place, Horizon::Civil);
        assert!(
            matches!(
                civil,
                SunEvents::Crossings {
                    rise: Some(_),
                    set: Some(_)
                }
            ),
            "{civil:?}"
        );
        // And in the antarctic summer the sun never sets (75 S).
        let south = Observer::sea_level(-75.0, 0.0);
        let dec = UtcDateTime::midnight(1941, 12, 21).unwrap();
        assert_eq!(
            sun_events(dec, &south, Horizon::Sunrise),
            SunEvents::AlwaysAbove
        );
        let state = sky_state(dec.julian_day(), &south, Refraction::Standard);
        assert_eq!(state.day_phase, DayPhase::Day);
    }

    #[test]
    fn day_phase_thresholds() {
        assert_eq!(DayPhase::from_sun_elevation(10.0), DayPhase::Day);
        assert_eq!(DayPhase::from_sun_elevation(-0.5), DayPhase::Day);
        assert_eq!(DayPhase::from_sun_elevation(-3.0), DayPhase::CivilTwilight);
        assert_eq!(
            DayPhase::from_sun_elevation(-8.0),
            DayPhase::NauticalTwilight
        );
        assert_eq!(
            DayPhase::from_sun_elevation(-15.0),
            DayPhase::AstronomicalTwilight
        );
        assert_eq!(DayPhase::from_sun_elevation(-30.0), DayPhase::Night);
    }

    #[test]
    fn moon_meeus_example_47a() {
        // Meeus example 47.a: 1992 April 12, 0h TD. λ = 133.167265° (apparent),
        // β = −3.229126°, Δ = 368409.7 km, π = 0.991990°, α = 134.688470°, δ = 13.768368°.
        let moon = moon_position(from_tt(2_448_724.5));
        assert!(
            angle_diff(moon.ecliptic_longitude_deg, 133.167_265) < 0.0005,
            "{moon:?}"
        );
        assert!(
            (moon.ecliptic_latitude_deg + 3.229_126).abs() < 0.0001,
            "{moon:?}"
        );
        assert!((moon.distance_km - 368_409.7).abs() < 0.5, "{moon:?}");
        assert!((moon.parallax_deg - 0.991_990).abs() < 0.0001, "{moon:?}");
        assert!(
            angle_diff(moon.right_ascension_deg, 134.688_470) < 0.0005,
            "{moon:?}"
        );
        assert!(
            (moon.declination_deg - 13.768_368).abs() < 0.0005,
            "{moon:?}"
        );
    }

    #[test]
    fn moon_phase_meeus_example_48a() {
        // Meeus example 48.a, same instant: k = 0.6786, i = 69.0756°, waxing.
        let phase = moon_phase(from_tt(2_448_724.5));
        assert!(
            (phase.illuminated_fraction - 0.6786).abs() < 0.001,
            "{phase:?}"
        );
        assert!((phase.phase_angle_deg - 69.0756).abs() < 0.05, "{phase:?}");
        assert!(phase.waxing());
    }

    #[test]
    fn moon_phase_cycle() {
        // Published new moon 2000-01-06 18:14 UT and full moon (total lunar eclipse)
        // 2000-01-21 04:40 UT.
        let new = moon_phase(utc(2000, 1, 6, 18, 14, 0.0));
        assert!(new.illuminated_fraction < 0.002, "{new:?}");
        assert!(new.cycle < 0.001 || new.cycle > 0.999, "{new:?}");
        let full = moon_phase(utc(2000, 1, 21, 4, 40, 0.0));
        assert!(full.illuminated_fraction > 0.999, "{full:?}");
        assert!((full.cycle - 0.5).abs() < 0.001, "{full:?}");
        // Successive new moons from 1939 on: mean synodic month 29.5306 days.
        let start = utc(1939, 9, 1, 0, 0, 0.0);
        let mut new_moons = Vec::new();
        let mut prev = moon_phase(start).cycle;
        for hour in 1..(24 * 30 * 25) {
            let c = moon_phase(start.add_seconds(hour * 3600)).cycle;
            if c < prev {
                new_moons.push(hour as f64 / 24.0);
            }
            prev = c;
        }
        assert_eq!(new_moons.len(), 25);
        let mean = (new_moons[24] - new_moons[0]) / 24.0;
        assert!((mean - 29.5306).abs() < 0.05, "{mean}");
    }

    #[test]
    fn moon_topocentric_parallax() {
        // Near the horizon the moon appears lower than from the Earth's centre by about its
        // horizontal parallax; at the observer's zenith the shift vanishes.
        let time = utc(1941, 5, 24, 0, 0, 0.0);
        let moon = moon_position(time);
        // Place the observer so the moon is near its horizon: hour angle 90°.
        let lon = (moon.right_ascension_deg + 90.0 - moon.sidereal_time_deg).rem_euclid(360.0);
        let lon = if lon > 180.0 { lon - 360.0 } else { lon };
        let observer = Observer::sea_level(0.0, lon);
        let topo = moon_horizontal(time, &observer, Refraction::None);
        let geo = topocentric_horizontal(
            moon.right_ascension_deg,
            moon.declination_deg,
            0.0,
            moon.sidereal_time_deg,
            &observer,
            Refraction::None,
        );
        let shift = geo.elevation_deg - topo.elevation_deg;
        assert!(
            (shift - moon.parallax_deg * geo.elevation_deg.to_radians().cos()).abs() < 0.02,
            "{shift} vs parallax {}",
            moon.parallax_deg
        );
    }

    #[test]
    fn deterministic() {
        let place = Observer::sea_level(50.0, -20.0);
        let t = utc(1941, 5, 24, 5, 0, 0.0);
        let a = sky_state(t, &place, Refraction::Standard);
        let b = sky_state(t, &place, Refraction::Standard);
        assert_eq!(a.sun.azimuth_deg.to_bits(), b.sun.azimuth_deg.to_bits());
        assert_eq!(
            a.moon.elevation_deg.to_bits(),
            b.moon.elevation_deg.to_bits()
        );
        assert_eq!(a, b);
        assert_eq!(a.sun, sun_horizontal(t, &place, Refraction::Standard));
        assert_eq!(a.moon, moon_horizontal(t, &place, Refraction::Standard));
    }
}
