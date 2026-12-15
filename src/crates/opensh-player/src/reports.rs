//! What the captain asks his officers for: the chief engineer's supply reports
//! ([`SupplyReport`]), the officers' status reports ([`StatusReport`]) and the sound man's
//! orders ([`SonarOrder`]). The game answers them (`opensh_gamesound::events`,
//! `opensh::sonar_watch`); the key table asks for them (`opensh_present::keymap`).

/// A supply the captain asks the chief engineer about (`EventLog::engineer_report`; the
/// data's chief menu "Fuel Level", "CO2 Level" (OAE "Use of breathing cartridges"),
/// "Compressed Air Level", strings 2819, 2821, 2822).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SupplyReport {
    /// Fuel left and the range at the current speed.
    Fuel,
    /// The breathing air left.
    Oxygen,
    /// The HP air left.
    CompressedAir,
}

/// A status report the captain asks an officer for (`EventLog::status_report`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusReport {
    /// The weapons officer, each tube: ready, loading or empty (`WP_Report_tubes_status`).
    Tubes,
    /// The weapons officer, his damaged equipment: periscopes, tubes, guns
    /// (`WP_Report_damage`).
    WeaponsDamage,
    /// The watch officer, the whole boat: the hull, the compartments' damage and
    /// flooding, every damaged piece of equipment (`WA_Report_damage`).
    Damage,
}

/// An order to the sound man.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SonarOrder {
    /// "Normal sweep" (`Hydrophone_normal_sweep`): stop following, sweep all round.
    Sweep,
    /// "Follow nearest (warship) sound contact" (`Follow_nearest_sound_contact`,
    /// `Follow_nearest_warship_sound_contact`).
    Follow {
        /// Warships only.
        warship: bool,
    },
    /// "Report on nearest (warship) contact" (`Report_nearest_sound_contact`,
    /// `Report_nearest_warship_sound_contact`).
    Report {
        /// Warships only.
        warship: bool,
    },
    /// "Repeat last report" (`Repeat_last_report`).
    Repeat,
}
