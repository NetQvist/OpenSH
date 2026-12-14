//! The packs' patch settings file that the OAE and GWX packs ship at the data root: the
//! values `Val1`..`Val24` (`notes/formats/patch-settings.md`). Read through the VFS; the profile
//! keys of OpenSH stand in only when a data set has no such file
//! (`opensh::profile::load_tuning`).

use opensh_formats::ini::{self, Comments, Ini};
use opensh_vfs::Vfs;

/// Virtual path of the file.
pub const PATCH_SETTINGS_FILE: &str = "hsie.ini";

/// Impact and magnetic pistol failure rates (0..1) of one period.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FailureRates {
    /// Impact pistol.
    pub impact: f64,
    /// Magnetic pistol.
    pub magnetic: f64,
}

/// Diesel damage: the chance per second is `p0 * factor * telegraph^exponent`, by the number
/// of diesels already damaged (0, 1 or 2); chances below `threshold` never damage.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DieselDamage {
    /// `Val9`: basic chance per second.
    pub p0: f64,
    /// `Val10`: chances below this never cause damage.
    pub threshold: f64,
    /// `Val11..Val13`: factor for 0, 1, 2 damaged diesels.
    pub factors: [f64; 3],
    /// `Val14..Val16`: speed exponent for 0, 1, 2 damaged diesels.
    pub exponents: [f64; 3],
}

/// The values of a data set's patch settings file (a field is `None` when the file lacks its key).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PatchSettings {
    /// `Val1`: factor on the repair times.
    pub repair_factor: Option<f64>,
    /// `Val2`: factor on the visibility at night (0.75 = 25 % less).
    pub night_visibility: Option<f64>,
    /// `Val3`, `Val4`, `Val5` / `Val6`, `Val7`, `Val8`: failure rates until June 1940,
    /// from June 1940 to June 1942 and after June 1942 (for a torpedo set to a depth of
    /// 0.4 x the wind speed or deeper).
    pub failure_rates: Option<[FailureRates; 3]>,
    /// `Val9..Val16`: diesel damage.
    pub diesel_damage: Option<DieselDamage>,
    /// `Val17`: factor on the pressure-hull damage of a collision with a ship.
    pub collision_hull_factor: Option<f64>,
    /// `Val18`: speed (kn) above which the periscope view blurs.
    pub periscope_blur_speed_kn: Option<f64>,
    /// `Val19`: speed (kn) above which the periscopes are lowered automatically.
    pub periscope_lower_speed_kn: Option<f64>,
    /// `Val20`: wind speed above which snorkelling is limited to slow speed.
    pub snorkel_slow_wind: Option<f64>,
    /// `Val21`: wind speed above which snorkelling is impossible.
    pub snorkel_max_wind: Option<f64>,
    /// `Val22`: most weather intervals with fog.
    pub max_fog_intervals: Option<f64>,
    /// `Val23`: most weather intervals with a storm.
    pub max_storm_intervals: Option<f64>,
    /// `Val24`: least boat depth (m) at which the internal torpedoes reload in a storm.
    pub storm_reload_depth: Option<f64>,
}

impl PatchSettings {
    /// Reads the patch settings file from the data; `None` when there is none.
    pub fn find(vfs: &Vfs) -> Option<PatchSettings> {
        let bytes = vfs.read(PATCH_SETTINGS_FILE).ok()?;
        Some(PatchSettings::parse(&bytes))
    }

    /// Parses the file's bytes.
    pub fn parse(bytes: &[u8]) -> PatchSettings {
        let ini = Ini::parse(bytes, Comments::Inline);
        let val = |n: u32| -> Option<f64> {
            let key = format!("Val{n}");
            ini.sections
                .iter()
                .find_map(|s| s.get(&key))
                .and_then(ini::parse_f64)
        };
        let rates = || -> Option<[FailureRates; 3]> {
            let mut out = [FailureRates {
                impact: 0.0,
                magnetic: 0.0,
            }; 3];
            for (i, r) in out.iter_mut().enumerate() {
                r.impact = val(3 + i as u32)?.clamp(0.0, 0.99);
                r.magnetic = val(6 + i as u32)?.clamp(0.0, 0.99);
            }
            Some(out)
        };
        let diesel = || -> Option<DieselDamage> {
            Some(DieselDamage {
                p0: val(9)?,
                threshold: val(10)?,
                factors: [val(11)?, val(12)?, val(13)?],
                exponents: [val(14)?, val(15)?, val(16)?],
            })
        };
        PatchSettings {
            repair_factor: val(1),
            night_visibility: val(2),
            failure_rates: rates(),
            diesel_damage: diesel(),
            collision_hull_factor: val(17),
            periscope_blur_speed_kn: val(18),
            periscope_lower_speed_kn: val(19),
            snorkel_slow_wind: val(20),
            snorkel_max_wind: val(21),
            max_fog_intervals: val(22),
            max_storm_intervals: val(23),
            storm_reload_depth: val(24),
        }
    }

    /// The failure rates as `FailurePeriods` entries: (first date `YYYYMMDD`, impact,
    /// magnetic). "Until June" is read as "from the next July on".
    pub fn failure_periods(&self) -> Option<[(u32, f64, f64); 3]> {
        let r = self.failure_rates?;
        Some([
            (0, r[0].impact, r[0].magnetic),
            (19400701, r[1].impact, r[1].magnetic),
            (19420701, r[2].impact, r[2].magnetic),
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_values_and_ignores_missing_ones() {
        let h = PatchSettings::parse(
            b"[x]\r\n; c\r\nVal1=60.0\r\nVal3=0.20\r\nVal4=0.10\r\nVal5=0.05\r\n\
              Val6=0.35\r\nVal7=0.20\r\nVal8=0.10\r\nVal24=16.0\r\nVal13=8.0\t\r\n",
        );
        assert_eq!(h.repair_factor, Some(60.0));
        assert_eq!(h.storm_reload_depth, Some(16.0));
        assert_eq!(h.night_visibility, None);
        assert_eq!(h.diesel_damage, None);
        let p = h.failure_periods().unwrap();
        assert_eq!(p[0], (0, 0.20, 0.35));
        assert_eq!(p[2], (19420701, 0.05, 0.10));
    }

    #[test]
    fn incomplete_failure_table_is_none() {
        assert!(
            PatchSettings::parse(b"[x]\nVal3=0.1\n")
                .failure_periods()
                .is_none()
        );
    }
}
