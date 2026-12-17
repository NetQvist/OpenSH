//! Interface sounds the menus and the HUD ask for: a button click, a check box, a TDC dial
//! turning. The game plays them (`opensh_gamesound::interface`); this crate only says
//! which and when. Which sound a dial makes is the dial's own `SndList`/`SndStep`
//! (`data/Menu/cfg/Dials.cfg`, [`crate::dials::DialDef`]).

/// One interface sound to play.
#[derive(Debug, Clone, PartialEq)]
pub enum UiSound {
    /// A button or clickable image was clicked.
    Click,
    /// A check box was switched on (`true`) or off.
    Check(bool),
    /// A dial turned past one of its steps: the sound-table name its `SndList` gives.
    Dial(String),
}
