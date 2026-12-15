//! What the player does at the attack stations ([`AttackAction`]): the notepad, the lock,
//! the TDC, the recognition manual and the weapons screen, from window buttons, keys and
//! `tdc …` script orders. The game's attack station (`opensh::tdc_panel::AttackUi::apply`)
//! turns one into TDC commands for the simulation.

/// What the player does at the attack stations.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AttackAction {
    /// Lock the TDC on the target under the crosshair (in the external view: the nearest).
    Lock,
    /// Unlock.
    Unlock,
    /// Lock, or unlock if locked.
    ToggleLock,
    /// Notepad range (metres).
    SetRange(f64),
    /// Change the notepad range (metres).
    StepRange(f64),
    /// Notepad AOB (radians, positive = starboard).
    SetAob(f64),
    /// Change the AOB's size (radians, keeps the side).
    StepAob(f64),
    /// Swap the AOB between port and starboard.
    FlipAobSide,
    /// Notepad target speed (m/s).
    SetSpeed(f64),
    /// Change the notepad speed (m/s).
    StepSpeed(f64),
    /// Notepad mast height (metres), as if read from the manual.
    SetMast(f64),
    /// Start the stadimeter (window: the line follows the mouse).
    StadimeterStart,
    /// Stop the stadimeter without a measurement.
    StadimeterCancel,
    /// Stadimeter measurement: the masthead angle (radians) above the waterline at the
    /// crosshair; `None` = a perfect measurement of the target (scripts).
    Stadimeter(Option<f64>),
    /// Speed clock: first press takes a sighting, the second gives speed and AOB.
    Clock,
    /// The card's tick: with assisted targeting the crew's estimate of the card's ship
    /// (locked, else under the crosshair) goes to the TDC (`TdcCommand::Estimate`); under
    /// manual targeting, or with no ship on the card, the notepad's range, AOB and speed
    /// (and the optic bearing).
    Send,
    /// Clear the notepad's data and reset the TDC (manual: the X).
    Reset,
    /// Fire along the TDC's solution.
    Fire,
    /// Select a tube (0-based).
    Tube(u8),
    /// Single shot (false) or salvo (true): the salvo switch. Salvo on with no salvo tubes
    /// set takes the boat's first salvo preset (the simulation's `TdcCommand::Salvo`).
    Salvo(bool),
    /// The salvo knob: the boat's salvo preset at this position (1-based, the unit `.cfg`
    /// `[Salvo]` rows) becomes the salvo tubes; salvo mode on.
    SalvoPreset(u8),
    /// Add a tube to the salvo or take it out.
    ToggleSalvoTube(u8),
    /// Salvo on if off, else off (the data's `Set_salvo_mode`, no key in any set).
    ToggleSalvo,
    /// The boat's next salvo preset (after the last: the first; the data's
    /// `Select_salvo_tube_index`).
    NextSalvoPreset,
    /// One value of the notepad to the TDC (the data's `Set_TDC_target_range`,
    /// `Set_TDC_angle_on_bow`, `Set_TDC_target_speed`), or the view's bearing
    /// (`Set_TDC_bearing`).
    SendNote(NoteField),
    /// Salvo tubes as a mask (bit n = tube n); salvo mode on (off for an empty mask).
    SalvoTubes(u16),
    /// Salvo spread (radians).
    SetSpread(f64),
    /// Change the spread (radians).
    StepSpread(f64),
    /// Torpedo running depth (metres).
    SetDepth(f64),
    /// Change the running depth (metres).
    StepDepth(f64),
    /// Next torpedo speed setting.
    NextSpeedSetting,
    /// Swap the pistol between impact and magnetic.
    TogglePistol,
    /// Pattern torpedoes: change the straight run (metres; from automatic: from 1000 m).
    StepStraightRun(f64),
    /// Pattern torpedoes: automatic straight run (the solution's run distance).
    StraightRunAuto,
    /// Pattern torpedoes: change the leg (metres; FaT legs snap to the class's legs).
    StepLeg(f64),
    /// Pattern torpedoes: the class's leg.
    LegAuto,
    /// Pattern torpedoes: first turn / leg to port or starboard.
    TogglePatternSide,
    /// LuT: change the second gyro angle (radians, ±180°).
    StepSecondGyro(f64),
    /// LuT: change the pattern angle (radians, 0–180°).
    StepPatternAngle(f64),
    /// Open or close the recognition manual.
    BookOpen(bool),
    /// Open the manual if closed, else close it.
    BookToggle,
    /// Turn pages.
    BookTurn(i32),
    /// Open a page (0-based).
    BookPage(usize),
    /// Identify the target as the open page's class (mast height to the notepad).
    Identify,
    /// The weapons officer identifies the card's ship (the lock, else the one under the
    /// crosshair): the manual opens on its class's page and it is identified as there
    /// (the data's `WP_Identify_target`).
    IdentifyTarget,
    /// Open (true) or close the selected tube's door (`Q` / `W`): the weapons officer's
    /// report (observed; string 4528). Only a loaded tube opens (the observer,
    /// 2026-12-13): an empty or reloading tube gets the weapons officer's tube state line
    /// instead (the data's strings 648 and 649, `opensh::tdc_panel::AttackUi::messages`).
    /// A shot from a shut tube opens it first by itself (the data's `auto_open`).
    TubeDoor(bool),
    /// Show (`Some(true)`), hide or toggle (`None`) the weapons screen (`I`).
    WeaponsScreen(Option<bool>),
    /// The weapons screen's torpedo card: a `[TORPEDO_TYPEn]` index, `None` closes it.
    TorpedoCard(Option<u8>),
}

/// One value of the notepad ([`AttackAction::SendNote`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteField {
    /// The view's bearing (not the notepad's).
    Bearing,
    /// The range.
    Range,
    /// The angle on the bow.
    AngleOnBow,
    /// The target's speed.
    Speed,
}

impl AttackAction {
    /// The coarse version of a step (Shift + click).
    pub fn coarse(self) -> Self {
        match self {
            Self::StepRange(d) => Self::StepRange(d * 10.0),
            Self::StepAob(d) => Self::StepAob(d * 3.0),
            Self::StepSpeed(d) => Self::StepSpeed(d * 4.0),
            Self::StepSpread(d) => Self::StepSpread(d * 5.0),
            Self::StepDepth(d) => Self::StepDepth(d * 5.0),
            Self::StepStraightRun(d) => Self::StepStraightRun(d * 10.0),
            Self::StepLeg(d) => Self::StepLeg(d * 10.0),
            Self::StepSecondGyro(d) => Self::StepSecondGyro(d * 6.0),
            Self::StepPatternAngle(d) => Self::StepPatternAngle(d * 6.0),
            other => other,
        }
    }
}
