use crate::screens::career_desk::ManView;

/// A torpedo tube's lamp.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TubeLamp {
    /// Loaded and ready (green).
    #[default]
    Ready,
    /// Reloading (red).
    Loading,
    /// Empty, nothing to load (dark).
    Empty,
}

/// One torpedo tube.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TubeModel {
    /// Stern tube.
    pub stern: bool,
    /// Lamp state.
    pub lamp: TubeLamp,
    /// Torpedo loaded: its class (the attack map's tube list shows it when the type has no
    /// card name).
    pub torpedo: Option<String>,
    /// The loaded torpedo's type (the weapons card's index): the tube list shows the card's
    /// title, e.g. `T I (G7a)`.
    pub torpedo_type: Option<u8>,
}

/// Which of the radio messages page's two lists a line goes to (the message log ignores it).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RadioCategory {
    /// Received: headquarters, other boats, mission messages (the upper list).
    #[default]
    Received,
    /// Sent by the player: status, contact and weather reports (the lower list).
    Sent,
}

/// One line of the message log or of the radio messages page.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LogLine {
    /// Game clock (hours, minutes).
    pub time: (u8, u8),
    /// Role code (`CE`, `WE`, `SO`, `WO`, ...); on the radio page the sender's heading.
    pub role: String,
    /// The report.
    pub text: String,
    /// The radio page's list of the line (received unless the player sent it).
    pub category: RadioCategory,
}

/// The torpedo data computer's dials (attack map station; also the periscope notepad).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TdcModel {
    /// Target bearing (degrees, relative to the bow, 0..360).
    pub bearing: f32,
    /// Target range (metres).
    pub range: f32,
    /// Angle on bow (degrees, -180..180, positive = starboard).
    pub angle_on_bow: f32,
    /// Target speed (knots).
    pub target_speed: f32,
    /// Gyro angle of the solution (degrees 0..360).
    pub gyro_angle: f32,
    /// No solution (the selected tube is empty): `gyro_angle` means nothing.
    pub unsolved: bool,
    /// Torpedo running depth (metres).
    pub torpedo_depth: f32,
    /// Torpedo speed setting (0 slow, 1 medium, 2 fast).
    pub torpedo_speed_setting: u8,
    /// Torpedo speed at that setting (knots), for the inner speed scale.
    pub torpedo_speed: f32,
    /// Magnetic pistol (false = impact).
    pub magnetic: bool,
    /// Salvo (false = single shot).
    pub salvo: bool,
    /// The salvo's tubes (bit n = tube n), lit on the lamp board in salvo mode.
    pub salvo_tubes: u16,
    /// The salvo knob's position (1-based boat preset) of the salvo tubes, if a preset.
    pub salvo_preset: Option<u8>,
    /// The salvo knob's face, one label per position ("I, III, II, IV"; empty: none).
    pub salvo_labels: Vec<String>,
    /// Spread angle of a salvo (degrees, 0..20).
    pub spread: f32,
    /// Dead-reckon the target data (`Autoupdate` switch).
    pub auto_update: bool,
    /// Locked on a target.
    pub locked: bool,
    /// The target's name for the notepad, if identified.
    pub target_name: Option<String>,
    /// Estimated torpedo run time to the target (seconds), for the chronometer.
    pub run_time: Option<f32>,
}

/// The optics' target card (the notepad sheet `SolParams`: SHIP, RANGE, ANGLE ON BOW,
/// SPEED). With assisted targeting it is the crew's estimate of the ship under the
/// crosshair, or of the locked one, filled before any lock (observed by an agent playing the
/// original stock game, 2026-12-12); its tick sends it to the TDC. Under manual targeting
/// it shows the player's own notepad figures.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TargetCard {
    /// Class name (the recognition manual's display name), if known.
    pub ship: Option<String>,
    /// Range (metres).
    pub range: Option<f32>,
    /// Angle on bow (degrees, -180..180, positive = starboard).
    pub angle_on_bow: Option<f32>,
    /// Target speed (knots).
    pub speed: Option<f32>,
}

/// One tube on the weapons screen.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct WeaponsTube {
    /// `[TORPEDO_TYPEn]` index of the loaded torpedo (the picture cell and the card).
    pub torpedo: Option<u8>,
    /// The lamp beside it (grey, red, green as on the optics' panels).
    pub lamp: TubeLamp,
    /// Loading or unloading under way.
    pub work: Option<SlotWork>,
}

/// What the crew is doing on a place of the weapons screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlotWorkKind {
    /// A torpedo goes into the tube.
    Loading,
    /// The tube's torpedo goes back into the room's store.
    Unloading,
    /// The place's torpedo is carried away: from a deck container down into the room, or
    /// to another place of the room's store (the place ends up empty).
    Moving,
    /// A torpedo from another place of the room's store is carried to this place (a swap:
    /// on both places).
    Arriving,
}

/// Work under way on a place of the weapons screen: the place shows a stand-in picture
/// and its pointer tooltip says how long the work still takes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SlotWork {
    /// Which work.
    pub kind: SlotWorkKind,
    /// `[TORPEDO_TYPEn]` index of the torpedo worked on.
    pub torpedo: Option<u8>,
    /// Not begun yet: waiting in the room's queue.
    pub queued: bool,
    /// Seconds left; `None`: the room has too few men to work.
    pub seconds_left: Option<f32>,
    /// The stern torpedo room does it (else the bow room).
    pub stern: bool,
    /// Share of the work done, 0..=1: the place's picture changes over from the left as
    /// the work goes on ([`super::super::weapons::WeaponGroup::fill`]).
    pub done: f32,
}

/// The weapons screen (`Page torpedo`, key `I` in the command room; observed by an agent
/// playing the original stock game, 2026-12-12): the boat's side view, the tubes with
/// their lamps, the internal and external reserves drawn as the torpedo type's picture,
/// a torpedo's card on a click, the "Auto Loading" tick.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct WeaponsModel {
    /// The side view's boat (cell of `Submarine`: 0 type II, 1 VII, 2 IX, 3 XXI).
    pub boat_type: usize,
    /// Tubes reload by themselves (the tick).
    pub auto_loading: bool,
    /// Bow tubes in order.
    pub fore_tubes: Vec<WeaponsTube>,
    /// Stern tubes in order.
    pub aft_tubes: Vec<WeaponsTube>,
    /// Bow room store, place by place (types; `None` = empty place): the reserve places,
    /// then the extra places (the last [`WeaponsModel::fore_extra`]).
    pub fore_reserve: Vec<Option<u8>>,
    /// Stern room store.
    pub aft_reserve: Vec<Option<u8>>,
    /// External containers, bow group.
    pub fore_external: Vec<Option<u8>>,
    /// External containers, stern group.
    pub aft_external: Vec<Option<u8>>,
    /// Transfers from the bow group's containers, container by container (`None`: none;
    /// the torpedo stays in [`WeaponsModel::fore_external`] until it is down).
    pub fore_external_work: Vec<Option<SlotWork>>,
    /// Transfers from the stern group's containers.
    pub aft_external_work: Vec<Option<SlotWork>>,
    /// Restowing in the bow room's store, place by place (`None`: none; both places of a
    /// restow show it, the torpedoes stay in [`WeaponsModel::fore_reserve`] until it is
    /// done).
    pub fore_reserve_work: Vec<Option<SlotWork>>,
    /// Restowing in the stern room's store.
    pub aft_reserve_work: Vec<Option<SlotWork>>,
    /// Structure damage 0..1 of the bow and stern torpedo rooms: the tubes of a badly
    /// damaged room show stand-ins ([`super::super::weapons::WeaponGroup::wrecked`]).
    pub room_damage: [f32; 2],
    /// The boat is dived: the deck containers show stand-in pictures instead of their
    /// torpedoes' and nothing is brought down.
    pub submerged: bool,
    /// The bow room's extra places (`ForeResExtra`, the red "Extra Reserves" plates), the
    /// last of `fore_reserve`.
    pub fore_extra: usize,
    /// The torpedo type whose card is open.
    pub card: Option<u8>,
}

/// Mission orders texts (orders station).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct OrdersModel {
    /// Briefing.
    pub briefing: String,
    /// Objectives, one per line.
    pub objectives: Vec<String>,
    /// Their states (`Incomplete`, `Complete`), one per objective.
    pub states: Vec<String>,
}

/// One class of the recognition manual (a page of the book): the unit's data from its
/// `.cfg` and its `_sil.tga` side view ([`crate::recognition`]).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RecognitionEntry {
    /// Display name (the type's `EnglishNames.cfg` etc.).
    pub name: String,
    /// Virtual path of the silhouette picture, if the unit has one.
    pub silhouette: Option<String>,
    /// Length (metres).
    pub length: Option<f32>,
    /// Beam (metres).
    pub beam: Option<f32>,
    /// Displacement (tonnes).
    pub tonnage: Option<f32>,
    /// Maximum speed (knots).
    pub speed: Option<f32>,
    /// Draft (metres).
    pub draft: Option<f32>,
    /// Mast height (metres).
    pub mast: Option<f32>,
}

/// The recognition manual as the game shows it: the page open and whether it is ticked
/// as the target's class.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RecognitionModel {
    /// The class on the open page.
    pub entry: RecognitionEntry,
    /// The page is ticked (identified as the target, the `Selected` check box).
    pub selected: bool,
}

/// A gun station's page (deck gun F10, flak F11; `Page deckgun`, `Page 37mm gun`,
/// `Page 20mm gun`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GunPanel {
    /// The shells AP, HE, AA, SS: the cell of the shell sheet, 0 none aboard for this gun
    /// (dark; also a kind it has with no rounds left), 1 aboard, 2 chosen (bright)
    /// (observed by an agent playing the original stock game (2026-12-12): the chosen
    /// shell bright, a kind with none aboard dark).
    pub shells: [u8; 4],
    /// Rounds ready at the gun (the white number left under the shells).
    pub ready: u32,
    /// Rounds of the chosen kind aboard (the grey number at the right).
    pub stock: u32,
    /// Loading of the next round, 0..1 (the bar above the numbers; 1 = full).
    pub loaded: f32,
    /// Looking through the deck gun's sight: the page's frame shows.
    pub sight: bool,
    /// The aim mark at the screen centre (the deck gun's small red cross).
    pub aim_mark: bool,
    /// A 3.7 cm flak gun (`Page 37mm gun`); else the 2 cm page.
    pub heavy: bool,
    /// The range the crew lays the gun at (metres to its target; `None` without one): the
    /// deck gun page's `Range` item (tooltip string 2216).
    pub range: Option<f32>,
}

/// The notepad's range sheet (stadimeter): the target's mast height, the measured angle
/// and the range worked out from them.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct StadimeterModel {
    /// Mast height of the identified class (metres).
    pub mast: Option<f32>,
    /// Angle between waterline and masthead, in reticle marks.
    pub angle: Option<f32>,
    /// The resulting range (metres).
    pub range: Option<f32>,
    /// A measurement is in progress (the `Get angle` button lit).
    pub measuring: bool,
}

/// One compartment of the crew and damage screen.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CompartmentModel {
    /// Compartment name as the menu strings spell it (`diesel engines`, `command room`,
    /// `bow torpedo`, ...; case-insensitive). Compartments of the layout that are not
    /// listed are hidden.
    pub name: String,
    /// Efficiency 0..1 (the green bar).
    pub efficiency: f32,
    /// The crew in it, one figure each: the figure's picture index (0..12 in the stock
    /// sheet; the game's choice of look, e.g. by rank and health, [`crew_look`]).
    pub crew: Vec<usize>,
    /// Per figure: a commissioned officer (the portrait seats take only them; petty
    /// officers and sailors are figures, observed). Empty: the officer looks take the
    /// seats.
    pub officers: Vec<bool>,
    /// Per figure the man (the game's index, sent back in
    /// `PageCommand::MoveCrewman`); empty: the figures cannot be dragged.
    pub members: Vec<u16>,
    /// Per figure: the man is dead (a click on him asks to bury the dead,
    /// `PageCommand::BuryDead`).
    pub dead: Vec<bool>,
    /// Per figure: the qualification badge at his feet (the `QSmall` cell: 0 watchman ..
    /// 8 repair, the menu strings 365.. order); empty or `None`: no badge. Portrait seats
    /// show none (observed).
    pub badges: Vec<Option<usize>>,
    /// Places in the box: the ones beyond the crew show the empty silhouette
    /// ([`LOOK_EMPTY`]); 0 shows none.
    pub capacity: usize,
    /// Per figure: his fatigue, 0..1 of his rank's ceiling (his file's endurance is the
    /// rest); empty: not known.
    pub fatigue: Vec<f32>,
    /// Per figure: wounded (the figure's and the seat's red frame, [`crew_look`]).
    pub wounded: Vec<bool>,
    /// Per figure: he needs rest (the page's red mark at his figure's top right; the
    /// simulation's `needs_rest` rule).
    pub needs_rest: Vec<bool>,
    /// Per figure: his file, the barracks' view model (shown in the panel below the row
    /// while he is pointed at or chosen, [`crew_file_text`]); empty: no files.
    pub files: Vec<ManView>,
}

/// The text of man `m`'s file in the crew page's panel below the row (*ours*: the
/// barracks file's values as lines, its labels the data's strings): his name, his rank
/// (string `rank_string`), "Qualifications" (230) with their names, "Wounded" (361) while
/// he is, then Morale (1980), Endurance (1981) and Resilience (1982) in per cent of his
/// file's bars. `text` gives a menu string. Lines are joined by `|`.
pub fn crew_file_text(m: &ManView, text: &dyn Fn(u32) -> String) -> String {
    let mut lines = vec![m.name.clone(), text(m.rank_string)];
    if !m.qualifications.is_empty() {
        let names: Vec<String> = m.qualifications.iter().map(|&q| text(q)).collect();
        lines.push(format!(
            "{}: {}",
            text(FILE_QUALIFICATIONS),
            names.join(", ")
        ));
    }
    if m.wounded {
        lines.push(text(FILE_WOUNDED));
    }
    lines.push(String::new());
    for (k, label) in FILE_BAR_LABELS.into_iter().enumerate() {
        let pct = (m.bars[k].clamp(0.0, 1.0) * 100.0).round();
        lines.push(format!("{}: {pct:.0} %", text(label)));
    }
    lines.join("|")
}

/// The file's labels: "Qualifications" (230), "Wounded" (361) and the bars' Morale,
/// Endurance, Resilience (1980..1982).
const FILE_QUALIFICATIONS: u32 = 230;
const FILE_WOUNDED: u32 = 361;
const FILE_BAR_LABELS: [u32; 3] = [1980, 1981, 1982];

/// The crew figure sheet (`PetSea01`, 16 × 40 px cells; our reading of the picture, Likely):
/// cell 0 the officer's figure, 2 the sailor's; +1 the same with a light outline (the man
/// under the pointer or being dragged), +4 wounded (red outline), +8 dead (all red); cell
/// 12 the empty place's dark silhouette.
pub const LOOK_OFFICER: usize = 0;
/// The sailor's figure (see [`LOOK_OFFICER`]).
pub const LOOK_SAILOR: usize = 2;
/// Added for the light outline of the man under the pointer.
pub const LOOK_HIGHLIGHT: usize = 1;
/// Added for a wounded man.
pub const LOOK_WOUNDED: usize = 4;
/// Added for a dead man.
pub const LOOK_DEAD: usize = 8;
/// The empty place.
pub const LOOK_EMPTY: usize = 12;

/// A man's figure on the crew page: officer or sailor, wounded or dead.
pub fn crew_look(officer: bool, wounded: bool, dead: bool) -> usize {
    let base = if officer { LOOK_OFFICER } else { LOOK_SAILOR };
    base + if dead {
        LOOK_DEAD
    } else if wounded {
        LOOK_WOUNDED
    } else {
        0
    }
}

/// The crew and damage screen.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CrewModel {
    /// The mission date as shown (`September 1, 1939`).
    pub date: String,
    /// The boat line (`U-2 TypeIIA`).
    pub boat: String,
    /// Hull integrity 0..1.
    pub hull_integrity: f32,
    /// Cutaway picture index of the boat type (0 Type II, 1 VII, 2 IX, 3 XXI in stock).
    pub boat_type: usize,
    /// The fitted conning tower (`[CONING_TYPE<i>]`; its picture over the cutaway from
    /// `conning_barracks_<i>.cfg`), `None`: none drawn.
    pub tower: Option<u32>,
    /// The fitted guns: (mount position key `M01`.., `[AMMO_TYPE]` index), drawn over the
    /// cutaway from the tower's file.
    pub guns: Vec<(String, u32)>,
    /// Compartments shown by their title alone (names as [`CompartmentModel::name`]: the
    /// boat lists them without places, e.g. the Type II's flak without a gun).
    pub labels: Vec<String>,
    /// Compartments.
    pub compartments: Vec<CompartmentModel>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mans_file_lists_rank_qualifications_wound_and_bars() {
        let text = |n: u32| match n {
            164 => "Chief Petty Officer".to_string(),
            230 => "Qualifications".to_string(),
            361 => "Wounded".to_string(),
            370 => "Machinist".to_string(),
            373 => "Repair".to_string(),
            1980 => "Morale".to_string(),
            1981 => "Endurance".to_string(),
            1982 => "Resilience".to_string(),
            _ => format!("#{n}"),
        };
        let mut m = ManView {
            name: "A. Name".into(),
            rank_string: 164,
            qualifications: vec![370, 373],
            wounded: true,
            bars: [0.42, 0.054, 1.3, 0.0],
            ..ManView::default()
        };
        assert_eq!(
            crew_file_text(&m, &text),
            "A. Name|Chief Petty Officer|Qualifications: Machinist, Repair|Wounded||\
             Morale: 42 %|Endurance: 5 %|Resilience: 100 %"
        );
        m.qualifications.clear();
        m.wounded = false;
        assert_eq!(
            crew_file_text(&m, &text),
            "A. Name|Chief Petty Officer||Morale: 42 %|Endurance: 5 %|Resilience: 100 %"
        );
    }
}
