//! The viewer's weather and night sky: what `--weather`, `--visibility`, `--clock`,
//! `--date`, `--lat` and `--lon` ask for, turned into the renderer's [`Weather`] and
//! [`NightSky`] (sun and moon from `opensh-core::astro`), and the data's cloud textures.

use anyhow::{Context, Result, bail};
use glam::Vec3;
use opensh_core::astro::{
    Observer, Refraction, UtcDateTime, greenwich_mean_sidereal_time_deg, sky_state,
};
use opensh_render::{NightSky, Renderer, Weather, WeatherPreset};

use crate::Args;

/// Default date of `--clock` when `--date` is not given (YYYYMMDD).
const DEFAULT_DATE: u32 = 19410601;
/// Sun position (compass azimuth, elevation in degrees) and the night sky at the time and
/// place of `--clock`/`--date`/`--lat`/`--lon`; `None` without `--clock`.
pub fn sky_at_clock(args: &Args) -> Result<Option<((f32, f32), NightSky)>> {
    let Some(clock) = &args.clock else {
        return Ok(None);
    };
    let (hour, minute) = parse_clock(clock)?;
    let date = args.date.unwrap_or(DEFAULT_DATE);
    let (year, month, day) = (
        (date / 10_000) as i32,
        (date / 100 % 100) as u8,
        (date % 100) as u8,
    );
    let utc = UtcDateTime::new(year, month, day, hour, minute, 0.0)
        .with_context(|| format!("--date {date} / --clock {clock}: not a valid UTC time"))?;
    let t = utc.julian_day();
    let observer = Observer::sea_level(args.lat, args.lon);
    let state = sky_state(t, &observer, Refraction::Standard);
    let lst = greenwich_mean_sidereal_time_deg(t) + args.lon;
    let night = NightSky {
        moon_cycle: state.moon_phase.cycle as f32,
        ..NightSky::at_epoch(state.moon.direction(), args.lat, lst, t)
    };
    println!(
        "sky at {year}-{month:02}-{day:02} {hour:02}:{minute:02} UTC, {:.1} N {:.1} E: sun az {:.1} el {:.1}, moon az {:.1} el {:.1}, lit {:.2}, {:?}",
        args.lat,
        args.lon,
        state.sun.azimuth_deg,
        state.sun.elevation_deg,
        state.moon.azimuth_deg,
        state.moon.elevation_deg,
        state.moon_phase.illuminated_fraction,
        state.day_phase,
    );
    Ok(Some((
        (state.sun.azimuth_deg as f32, state.sun.elevation_deg as f32),
        night,
    )))
}

/// `HH:MM` → (hour, minute).
fn parse_clock(s: &str) -> Result<(u8, u8)> {
    let Some((h, m)) = s.split_once(':') else {
        bail!("--clock {s:?}: expected HH:MM");
    };
    let (h, m): (u8, u8) = (
        h.trim().parse().context("--clock hour")?,
        m.trim().parse().context("--clock minute")?,
    );
    if h > 23 || m > 59 {
        bail!("--clock {s:?}: out of range");
    }
    Ok((h, m))
}

/// The night sky without `--clock`: the stars (at `--lat`, sidereal time 0) and no moon.
pub fn default_night(args: &Args) -> NightSky {
    NightSky::new(Vec3::NEG_Y, args.lat, 0.0)
}

/// The weather `--weather` and `--visibility` ask for, with the sea's wind (towards
/// `--wind-heading`) and the sea clock; `None` without `--weather`.
pub fn weather(args: &Args) -> Option<Weather> {
    let preset = args.weather?;
    let mut w = Weather::preset(preset);
    if let Some(v) = args.visibility {
        w.visibility_m = v.max(10.0);
    }
    let heading = args.wind_heading.to_radians() as f32;
    w.wind = Vec3::new(heading.sin(), 0.0, -heading.cos()) * args.wind_speed() as f32;
    w.time_s = args.time;
    Some(w)
}

/// Wind speed (m/s) of a weather preset when `--wind` is not given.
pub fn preset_wind(preset: Option<WeatherPreset>) -> f64 {
    match preset {
        Some(p) => f64::from(Weather::preset(p).wind.length()),
        None => 5.0,
    }
}

/// Sets the weather and night sky on `renderer` and, with data roots, the data's cloud
/// textures (procedural ones stay when a file is missing) and the Atlantic's water colours
/// at the sun's elevation (`clock_sky`: the sun and night sky of `--clock`, else the
/// `--sun-*` flags).
pub fn apply(
    args: &Args,
    renderer: &mut Renderer,
    clock_sky: Option<((f32, f32), NightSky)>,
) -> Result<()> {
    let night = clock_sky.map(|c| c.1);
    let sun_elevation = clock_sky.map_or(args.sun_elevation, |c| c.0.1);
    let vfs = opensh_app::data::try_open_vfs(&args.data)?;
    let mut weather = weather(args);
    // With the data, the rain's drop count is the data's (as in the game).
    if let (Some(w), Some(vfs)) = (weather.as_mut(), vfs.as_ref()) {
        w.rain_drops = opensh_world::storm::RainData::load(vfs)
            .inspect_err(|e| tracing::warn!("rain from the data: {e:#}"))
            .ok()
            .and_then(|r| r.drops);
    }
    renderer.set_weather(weather.as_ref());
    if let Some(clouds) = args.clouds {
        renderer.set_weather_settings(opensh_render::WeatherSettings {
            clouds,
            ..renderer.weather_settings()
        });
    }
    // Animated textures step with the sea clock (`--time`).
    renderer.set_material_clock(args.time);
    renderer.set_night_sky(Some(&night.unwrap_or_else(|| default_night(args))));
    if let Some(w) = &weather {
        println!(
            "weather: {:?}, cloud cover {:.2} ({:?}, base {:.0} m), visibility {:.0} m (effective {:.0} m), {:?} {:.1}, wind {:.1} m/s",
            args.weather.expect("weather set"),
            w.cloud_cover,
            w.cloud_kind,
            w.cloud_base_m,
            w.visibility_m,
            w.effective_visibility_m(),
            w.precipitation,
            w.precipitation_intensity,
            w.wind.length(),
        );
    }
    if let Some(vfs) = vfs {
        opensh_app::clouds::apply(&vfs, renderer)?;
        opensh_app::sky_banks::apply(&vfs, renderer);
        if let Some(picture) = opensh_app::caustics::load(&vfs) {
            opensh_app::caustics::apply(renderer, &picture);
        }
        match opensh_app::sea::WaterTables::load(&vfs, opensh_world::SeaRegion::Atlantic) {
            Ok(tables) => {
                let look = tables.look(
                    opensh_app::sea::weather_type(weather.as_ref()),
                    sun_elevation,
                    args.wind_speed() as f32,
                );
                renderer.set_water_look(look);
            }
            Err(e) => tracing::warn!("water colours: {e:#}"),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_parses() {
        assert_eq!(parse_clock("21:05").unwrap(), (21, 5));
        assert!(parse_clock("24:00").is_err());
        assert!(parse_clock("2105").is_err());
    }
}
