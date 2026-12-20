//! The realism (difficulty) switches of `data/Cfg/GameplaySettings.cfg`
//! (`notes/content/rules/realism.md`): 17 boolean options, four presets and a weight per
//! option that sums to the realism percentage the menus show.
//!
//! [`Realism::default`] is the data's `[Normal]` preset (the menus' default, observed at
//! 29 %). [`SimState::set_realism`](crate::SimState::set_realism) stores the switches and
//! hands the ones the simulation uses to their systems; the game reads the rest (map,
//! cameras, noise meter) from the snapshot.

use opensh_formats::ini::{Comments, Ini};
use opensh_vfs::Vfs;

use crate::data::DataError;

/// The file with the presets and weights.
pub const GAMEPLAY_CFG: &str = "data/Cfg/GameplaySettings.cfg";

/// One preset section of the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Preset {
    /// `[Easy]`: no option set.
    Easy,
    /// `[Normal]`: the default.
    Normal,
    /// `[Hard]`.
    Hard,
    /// `[Realistic]`.
    Realistic,
}

impl Preset {
    /// The section name in the file.
    pub fn section(self) -> &'static str {
        match self {
            Preset::Easy => "Easy",
            Preset::Normal => "Normal",
            Preset::Hard => "Hard",
            Preset::Realistic => "Realistic",
        }
    }
}

/// The 17 realism switches (keys of the preset sections, in file order). `true` = the
/// realistic, harder behaviour. Effects are *Likely* (from the key names and the manual);
/// the simulation applies `manual_targeting` (TDC), `limited_batteries` (battery drain),
/// the three supplies (`supplies`: compressed air, O2, fuel), `realistic_sensors`
/// (`sensors`), `realistic_vulnerability`, `realistic_repair_time` and
/// `realistic_ship_sinking_time` (`damage`), the
/// game the view options, the noise meter and the weapons officer's assistance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Realism {
    /// `LimitedBatteries`: the battery drains submerged (off: it never runs flat).
    pub limited_batteries: bool,
    /// `LimitedCompressedAir`: blowing the tanks, torpedo launches and diesel starts use HP
    /// air (off: it never runs out; `supplies`).
    pub limited_compressed_air: bool,
    /// `LimitedO2`: the air fouls submerged (off: it never does; `supplies::atmosphere`).
    pub limited_o2: bool,
    /// `LimitedFuel`: the diesels burn fuel (off: the tanks never run dry; `supplies`).
    pub limited_fuel: bool,
    /// `RealisticVulnerability` (string 2344: "Damage taken by the submarine will be more
    /// severe"): counts toward the realism percentage; with the OpenSH extra
    /// `realistic_damage_factors` on, every hit on the player's boat also does
    /// [`REALISTIC_VULNERABILITY`](crate::damage::REALISTIC_VULNERABILITY) times the damage
    /// (`damage::vulnerability`).
    pub realistic_vulnerability: bool,
    /// `RealisticRepairTime`.
    pub realistic_repair_time: bool,
    /// `RealisticShipSinkingTime` (string 2346: "The time it takes for a ship to sink is
    /// increased"): counts toward the realism percentage; with the OpenSH extra
    /// `realistic_damage_factors` on, ships also flood
    /// [`REALISTIC_SINKING_FACTOR`](crate::damage::ship::REALISTIC_SINKING_FACTOR) times slower
    /// (`damage::ship::Flood::step_at`).
    pub realistic_ship_sinking_time: bool,
    /// `ManualTargetingSystem`: range, AOB and speed are entered by the player (the
    /// crew's estimate, `TdcCommand::Estimate`, is refused; manual: each step manual on
    /// the highest setting). A lock gives the bearing only either way.
    pub manual_targeting: bool,
    /// `NoMapUpdate`: the maps show no automatic contact updates.
    pub no_map_update: bool,
    /// `RealisticSensors`: the player's own sensors are limited by the weather and the sea
    /// (fog, rain, spray, waves, sea noise, the boat's own speed, the data set's sensor
    /// factors); off, the lookouts, periscope, hydrophone and sonar ignore them (*our
    /// reading* of the key and the menus' "detection with weather/noise effects";
    /// `documentation/simulation/sensor-factors.md`, "Realistic sensors"). The enemy's sensors are
    /// the same either way.
    pub realistic_sensors: bool,
    /// `DudTorpedoes`: torpedoes can fail (rate unknown: `weapons::WeaponsConfig`).
    pub dud_torpedoes: bool,
    /// `RealisticReload`: the data's reload times (off: shorter, amount unknown).
    pub realistic_reload: bool,
    /// `NoEventCamera`.
    pub no_event_camera: bool,
    /// `NoExternalView`.
    pub no_external_view: bool,
    /// `NoStabilizeView`.
    pub no_stabilize_view: bool,
    /// `NoNoiseMeter` (string 2355: the noise meter "provides a simple visual gauge of how
    /// detectable the uboat is"): the HUD's noise (stealth) meter is hidden (the game).
    pub no_noise_meter: bool,
    /// `NoWeaponOfficerAssist` (string 2356: "Disable target identification and torpedo
    /// solution made by weapon officer"): the weapons officer's menu orders that pick a
    /// target and send his solution are refused (the game).
    pub no_weapon_officer_assist: bool,
}

/// The option keys in file order (also the `<key>RealismPercentage` weights).
pub const KEYS: [&str; 17] = [
    "LimitedBatteries",
    "LimitedCompressedAir",
    "LimitedO2",
    "LimitedFuel",
    "RealisticVulnerability",
    "RealisticRepairTime",
    "RealisticShipSinkingTime",
    "ManualTargetingSystem",
    "NoMapUpdate",
    "RealisticSensors",
    "DudTorpedoes",
    "RealisticReload",
    "NoEventCamera",
    "NoExternalView",
    "NoStabilizeView",
    "NoNoiseMeter",
    "NoWeaponOfficerAssist",
];

/// Stock realism weights in percent, in [`KEYS`] order (*data*: stock
/// `[RealismPercentage]`; they sum to 100).
pub const STOCK_WEIGHTS: [u32; 17] = [5, 1, 6, 6, 5, 8, 2, 15, 12, 6, 4, 6, 3, 8, 5, 2, 6];

impl Default for Realism {
    /// The `[Normal]` preset of the stock, OAE and GWX data: limited batteries, limited O2,
    /// realistic repair time, realistic sensors, dud torpedoes (observed in the menus as the
    /// default, 29 %).
    fn default() -> Self {
        let mut r = Realism::from_flags([false; 17]);
        r.limited_batteries = true;
        r.limited_o2 = true;
        r.realistic_repair_time = true;
        r.realistic_sensors = true;
        r.dud_torpedoes = true;
        r
    }
}

impl Realism {
    /// Every switch off (the `[Easy]` preset).
    pub fn easy() -> Self {
        Realism::from_flags([false; 17])
    }

    /// Every switch on (the stock `[Realistic]` preset).
    pub fn realistic() -> Self {
        Realism::from_flags([true; 17])
    }

    /// The switches in [`KEYS`] order.
    pub fn flags(&self) -> [bool; 17] {
        [
            self.limited_batteries,
            self.limited_compressed_air,
            self.limited_o2,
            self.limited_fuel,
            self.realistic_vulnerability,
            self.realistic_repair_time,
            self.realistic_ship_sinking_time,
            self.manual_targeting,
            self.no_map_update,
            self.realistic_sensors,
            self.dud_torpedoes,
            self.realistic_reload,
            self.no_event_camera,
            self.no_external_view,
            self.no_stabilize_view,
            self.no_noise_meter,
            self.no_weapon_officer_assist,
        ]
    }

    /// Switches from flags in [`KEYS`] order.
    pub fn from_flags(f: [bool; 17]) -> Self {
        Self {
            limited_batteries: f[0],
            limited_compressed_air: f[1],
            limited_o2: f[2],
            limited_fuel: f[3],
            realistic_vulnerability: f[4],
            realistic_repair_time: f[5],
            realistic_ship_sinking_time: f[6],
            manual_targeting: f[7],
            no_map_update: f[8],
            realistic_sensors: f[9],
            dud_torpedoes: f[10],
            realistic_reload: f[11],
            no_event_camera: f[12],
            no_external_view: f[13],
            no_stabilize_view: f[14],
            no_noise_meter: f[15],
            no_weapon_officer_assist: f[16],
        }
    }

    /// The realism percentage: the sum of the weights of the switches that are on.
    pub fn percentage(&self, weights: &[u32; 17]) -> u32 {
        self.flags()
            .iter()
            .zip(weights)
            .filter(|(on, _)| **on)
            .map(|(_, w)| w)
            .sum()
    }
}

/// The presets and weights of a data set.
#[derive(Debug, Clone, PartialEq)]
pub struct RealismSettings {
    /// `[Easy]`, `[Normal]`, `[Hard]`, `[Realistic]`.
    pub presets: [Realism; 4],
    /// `[RealismPercentage]` weights in [`KEYS`] order.
    pub weights: [u32; 17],
}

impl Default for RealismSettings {
    /// The stock presets (`notes/content/rules/realism.md`) and weights.
    fn default() -> Self {
        let hard = {
            let mut r = Realism::realistic();
            r.realistic_ship_sinking_time = false;
            r.no_map_update = false;
            r.no_external_view = false;
            r.no_stabilize_view = false;
            r.no_noise_meter = false;
            r
        };
        Self {
            presets: [
                Realism::easy(),
                Realism::default(),
                hard,
                Realism::realistic(),
            ],
            weights: STOCK_WEIGHTS,
        }
    }
}

impl RealismSettings {
    /// Parses the file; missing keys keep the stock values.
    pub fn from_ini(ini: &Ini) -> Self {
        let mut s = Self::default();
        for (i, preset) in [
            Preset::Easy,
            Preset::Normal,
            Preset::Hard,
            Preset::Realistic,
        ]
        .into_iter()
        .enumerate()
        {
            let Some(section) = ini.section(preset.section()) else {
                continue;
            };
            let mut flags = s.presets[i].flags();
            for (k, key) in KEYS.iter().enumerate() {
                if let Some(v) = section.get_bool(key) {
                    flags[k] = v;
                }
            }
            s.presets[i] = Realism::from_flags(flags);
        }
        if let Some(section) = ini.section("RealismPercentage") {
            for (k, key) in KEYS.iter().enumerate() {
                if let Some(w) = section
                    .get_i64(&format!("{key}RealismPercentage"))
                    .and_then(|w| u32::try_from(w).ok())
                {
                    s.weights[k] = w;
                }
            }
        }
        s
    }

    /// Loads [`GAMEPLAY_CFG`].
    pub fn load(vfs: &Vfs) -> Result<Self, DataError> {
        let bytes = vfs
            .read(GAMEPLAY_CFG)
            .map_err(|e| DataError::NotFound(format!("{GAMEPLAY_CFG}: {e}")))?;
        Ok(Self::from_ini(&Ini::parse(&bytes, Comments::Inline)))
    }

    /// A preset's switches.
    pub fn preset(&self, preset: Preset) -> Realism {
        self.presets[preset as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stock_presets_match_the_observed_percentages() {
        let s = RealismSettings::default();
        let pct = |p| s.preset(p).percentage(&s.weights);
        assert_eq!(STOCK_WEIGHTS.iter().sum::<u32>(), 100);
        assert_eq!(pct(Preset::Easy), 0);
        assert_eq!(pct(Preset::Normal), 29);
        assert_eq!(pct(Preset::Hard), 71);
        assert_eq!(pct(Preset::Realistic), 100);
    }

    #[test]
    fn parses_presets_and_weights() {
        let ini = Ini::parse_str(
            "[Normal]\nManualTargetingSystem=true\nDudTorpedoes=false\n\
             [RealismPercentage]\nManualTargetingSystemRealismPercentage=10\n",
            Comments::Inline,
        );
        let s = RealismSettings::from_ini(&ini);
        let n = s.preset(Preset::Normal);
        assert!(n.manual_targeting && !n.dud_torpedoes && n.limited_batteries);
        assert_eq!(s.weights[7], 10);
        assert_eq!(Realism::from_flags(n.flags()), n);
    }
}
