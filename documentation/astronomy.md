# Astronomy

Sun and moon positions, moon phase and twilight from date, time and place:
`opensh-core::astro` (`src/crates/opensh-core/src/astro.rs`). Feeds the physically based sky
(driven by real sun and moon positions) and gameplay light levels (night,
moonlight). It does not depend on `coords`; it takes plain `f64` degrees and UTC.

## Sources
Public astronomy literature only, with the equations re-derived and paraphrased: J. Meeus,
*Astronomical Algorithms* (2nd ed., 1998): ch. 7 (Julian Day), 12 (sidereal time), 13
(transforms), 16 (refraction), 22 (nutation, low accuracy), 25 (sun, low accuracy), 28
(equation of time), 40 (topocentric parallax), 47 (moon), 48 (illuminated fraction). ΔT:
Espenak & Meeus 2006 polynomials. The NOAA solar calculator uses the same solar equations.

## Conventions

| Topic | Convention |
|-------|------------|
| Time | UTC (= UT/GMT before 1972; UT1−UTC of under 1 s ignored). No time zones: callers convert period zone and "summer" times to UTC. Proleptic Gregorian calendar. |
| Internal time | `JulianDay` (UT, `f64`, resolves about 40 µs). Positions use TT = UT + ΔT. |
| Simulation time | Integer ticks → seconds → `JulianDay::add_seconds(i64)` from a campaign epoch. No wall clock anywhere. |
| Place | `Observer { latitude_deg (N+), longitude_deg (E+), height_m }`, geodetic. |
| Azimuth | Degrees from north through east, 0..360. Elevation: degrees above the horizon. |
| Engine direction | `Horizontal::direction()` → unit `Vec3` in the local tangent frame: **north = −Z, east = +X, up = +Y** (right-handed: east × north = up). Same mapping as `opensh-render`'s `sky::sun_direction(azimuth, elevation)` (azimuth 0 = −Z, 90 = +X), so its output can be passed to the renderer directly. |
| Refraction | `Refraction::Standard` (default): Sæmundsson's formula for 1010 hPa and 10 °C, about 0.48° at the horizon, faded to zero between −1° and −2°. `Refraction::None`: geometric. |
| Determinism | Pure `f64` functions with a fixed evaluation order, no state. Identical across runs on one platform; cross-platform bit identity needs the deferred portable transcendentals. |

## API

| Item | Purpose |
|------|---------|
| `UtcDateTime::new(y, mo, d, h, mi, s) -> Option`, `::midnight`, `.julian_day()` | Validated UTC date-time → Julian Day. |
| `JulianDay(f64)`: `add_seconds`, `add_days`, `days_since_j2000`, `to_utc` | Instant in UT; calendar round trip (millisecond rounding). |
| `delta_t_seconds(year)` | ΔT = TT − UT (about 24 s in 1940, 29 s in 1950). |
| `sun_position(t) -> SunPosition` | Geocentric apparent ecliptic longitude, RA, declination, distance (AU), equation of time (min), apparent sidereal time. |
| `moon_position(t) -> MoonPosition` | Geocentric apparent longitude, latitude, RA, declination, distance (km), horizontal parallax. |
| `sun_horizontal` / `moon_horizontal(t, &observer, refraction) -> Horizontal` | Topocentric azimuth/elevation (parallax included; up to about 1° for the moon). |
| `moon_phase(t) -> MoonPhase` | Illuminated fraction, phase angle, `cycle` (0 new, 0.25 first quarter, 0.5 full, 0.75 last quarter), `waxing()`. |
| `sky_state(t, &observer, refraction) -> SkyState` | Sun, moon, phase and `DayPhase` in one call (renderer/gameplay entry point). |
| `DayPhase::from_sun_elevation` | Day (centre above −0.833°), civil (−6°), nautical (−12°), astronomical (−18°) twilight, night. Uses the geometric elevation. |
| `sun_events(date, &observer, Horizon) -> SunEvents` | Rise/set or dawn/dusk crossings of `Horizon::{Sunrise, Civil, Nautical, Astronomical}` in the local mean-solar day; `AlwaysAbove`/`AlwaysBelow` for polar day/night. Samples every 10 min and bisects to under 1 s. |
| `greenwich_mean_sidereal_time_deg(t)`, `refraction_deg(h)` | Building blocks, exposed for tests and tools. |

## Achieved accuracy
Validated against published worked examples (`astro::tests`):

| Quantity | Reference | Error |
|----------|-----------|-------|
| Sun RA / dec / longitude | Meeus 25.b (VSOP87), 1992-10-13 | 0.0023° / 0.0011° / 0.0013° |
| Sun at the 2000 equinox / solstices (published minute times) | declination, longitude | ≤ 0.0045° (includes the time rounding) |
| Equation of time | Meeus 28.b | under 0.1 s |
| Mean sidereal time | Meeus 12.b | under 1e-6° |
| Moon longitude / latitude / RA / dec | Meeus 47.a | ≤ 0.00004° (series as tabled; the series itself is good to about 10″ / 4″) |
| Moon distance / parallax | Meeus 47.a | 0.02 km / under 1e-5° |
| Illuminated fraction / phase angle | Meeus 48.a | under 0.001 / 0.05° |
| Sunrise/sunset, Greenwich, 21 June 2000 | published 03:43 / 20:21 UTC | 03:42.8 / 20:20.9 |

The targets (sun ≲ 0.01°, moon ≲ 0.3°) are met by a wide margin for 1900–2100; ΔT is an
extrapolation after 2005, which matters for the moon only at the 0.01° level. Away from the
horizon, local positions keep the geocentric accuracy. Near the horizon, real refraction
varies by tenths of a degree with the weather. Sun events ignore the observer's height (dip of
the horizon).

## Comparing twilight
Dusk and dawn detection (how dark it is, and so how far the eyes see) follows the sun's
altitude, not the clock (`simulation/sensors-light-weather.md`, "Daylight"). When OpenSH's
twilight detection is compared with any reference (another program, a recording, a
published table), compare at the **same sun altitude**, not the same clock time. OpenSH's
sun path is accurate (solstice error ≤ 0.0045°, above), so a reference whose sun runs a
fraction of a degree high or low reaches a given altitude minutes earlier or later: at 50 N
around the solstices, where the sun sets at a shallow angle, a 0.5° error in the sun's
height moves sunset and the twilight limits by several minutes. A loaded game's sky
follows the saved time (the sky clock is saved, `saves.md`), so a comparison after a load
holds too.

## Sample values (period dates)
Computed by this module: sea level, standard refraction, UTC. The North Atlantic row uses the
point 50 N 20 W.

| Place | UTC | Sun az / el | Moon az / el | Moon lit | Day phase | Sunrise / sunset (UTC) |
|-------|-----|-------------|--------------|----------|-----------|------------------------|
| 50 N 20 W | 1941-05-24 06:00 | 62.4° / 4.4° | 83.5° / 9.5° | 0.036 (waning) | Day | 05:23 / 21:10 |
| 50 N 20 W | 1941-05-24 22:00 | 314.6° / −6.9° | 323.4° / −19.9° | 0.017 | Nautical twilight | (civil dusk 21:52, nautical 22:49) |
| 50 N 20 W | 1941-05-27 09:00 | 95.3° / 32.6° | 86.8° / 20.3° | 0.014 (waxing) | Day | 05:20 / 21:14 |
| 47 N 3 W (Biscay) | 1942-12-21 12:00 | 177.6° / 19.6° | 10.8° / −25.1° | 0.987 | Day | 07:54 / 16:25 |
| 72 N 25 E (North Cape) | 1943-12-26 12:00 | 202.9° / −6.9° | 212.3° / −5.8° | 0.007 | Nautical twilight | polar night; civil twilight 09:17–11:23 |
| 72 N 25 E | 1943-06-21 00:00 | 22.7° / 7.1° | 164.2° / −0.8° | 0.889 | Day | midnight sun |
| 15 N 70 W (Caribbean) | 1942-03-01 04:00 | 297.6° / −75.3° | 261.0° / 80.8° | 0.962 | Night | 10:57 / 22:47 |
| 36 N 15 E (Mediterranean) | 1941-11-13 18:00 | 265.6° / −25.5° | 355.0° / −47.5° | 0.341 | Night | 05:34 / 15:54 |
| 45 N 10 W | 1944-06-06 00:00 | 350.5° / −21.8° | 180.2° / 27.1° | 0.991 | Night | 04:54 / 20:23 |

## Open points
- Moon rise/set helpers (not yet needed); sun events use 10-minute sampling, so a grazing
  pass shorter than that near the polar-day limits can be missed.
- Refraction for actual weather (pressure, temperature) once the weather model exists.
- Star field orientation: the renderer can use the apparent sidereal time
  (`SunPosition::sidereal_time_deg`) with the observer longitude for the local sidereal time.
