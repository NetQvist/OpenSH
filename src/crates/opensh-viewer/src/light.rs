//! The viewer's sun and sky: what the `--sun-*` / `--no-sky` flags set and the light keys
//! change. The lighting is derived from the atmosphere model (`Lighting::daylight`) and
//! cached, since that integrates the sky dome.

use opensh_render::sky::{SkyDesc, sun_direction};
use opensh_render::{Background, ExposureSettings, Lighting};

/// Sun position and background choice.
#[derive(Debug, Clone)]
pub struct Sun {
    /// Compass azimuth in degrees (0 = −Z, 90 = +X).
    azimuth: f32,
    /// Elevation in degrees above the horizon.
    elevation: f32,
    /// Atmosphere background (else a flat colour).
    sky: bool,
    /// Exposure multiplier.
    exposure: f32,
    /// Apparent sun radius in degrees.
    sun_radius: f32,
    lighting: Lighting,
}

/// Lowest and highest sun elevation the keys reach (degrees).
const ELEVATION_RANGE: (f32, f32) = (-20.0, 90.0);

impl Sun {
    pub fn new(azimuth: f32, elevation: f32, sky: bool, exposure: f32, sun_radius: f32) -> Self {
        let mut sun = Self {
            azimuth,
            elevation: elevation.clamp(ELEVATION_RANGE.0, ELEVATION_RANGE.1),
            sky,
            exposure,
            sun_radius,
            lighting: Lighting::default(),
        };
        sun.update();
        sun
    }

    /// The lighting for frames.
    pub fn lighting(&self) -> Lighting {
        self.lighting
    }

    /// Turns the sun around the vertical axis by `degrees`.
    pub fn turn(&mut self, degrees: f32) {
        self.azimuth = (self.azimuth + degrees).rem_euclid(360.0);
        self.update();
    }

    /// Raises (positive) or lowers the sun by `degrees`.
    pub fn raise(&mut self, degrees: f32) {
        self.elevation = (self.elevation + degrees).clamp(ELEVATION_RANGE.0, ELEVATION_RANGE.1);
        self.update();
    }

    /// Switches between the atmosphere and a flat background.
    pub fn toggle_sky(&mut self) {
        self.sky = !self.sky;
        self.update();
    }

    /// Short status text, e.g. "sun azimuth 220°, elevation 40°, sky".
    pub fn describe(&self) -> String {
        format!(
            "sun azimuth {:.0} deg, elevation {:.0} deg, {}",
            self.azimuth,
            self.elevation,
            if self.sky { "sky" } else { "flat background" }
        )
    }

    fn update(&mut self) {
        let sky = SkyDesc {
            sun_angular_radius: self.sun_radius.to_radians(),
            ..SkyDesc::default()
        };
        let mut lighting = Lighting::daylight(sun_direction(self.azimuth, self.elevation), sky);
        if !self.sky {
            lighting.background = Lighting::default().background;
        }
        lighting.exposure = self.exposure;
        self.lighting = lighting;
        debug_assert!(matches!(
            (self.sky, lighting.background),
            (true, Background::Sky(_)) | (false, Background::Color(_))
        ));
    }
}

/// Overlay text for the exposure control, e.g. "exposure auto -1.0 EV" or "exposure manual".
pub fn describe_exposure(settings: &ExposureSettings) -> String {
    if settings.is_auto() {
        format!("exposure auto {:+.1} EV", settings.compensation_ev)
    } else {
        "exposure manual".to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_wrap_and_clamp() {
        let mut sun = Sun::new(350.0, 85.0, true, 1.0, 0.5);
        sun.turn(20.0);
        sun.raise(30.0);
        assert!(
            sun.describe()
                .starts_with("sun azimuth 10 deg, elevation 90 deg")
        );
        sun.toggle_sky();
        assert!(matches!(sun.lighting().background, Background::Color(_)));
    }

    #[test]
    fn exposure_text() {
        let mut s = ExposureSettings::AUTO;
        s.compensation_ev = -0.5;
        assert_eq!(describe_exposure(&s), "exposure auto -0.5 EV");
        assert_eq!(
            describe_exposure(&ExposureSettings::MANUAL),
            "exposure manual"
        );
    }
}
