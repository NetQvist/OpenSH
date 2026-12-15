//! Ids of the lines the maps show: the data's (`data/Menu/<lang>_menu.txt`) where a set
//! words it, else OpenSH's own (`src/crates/opensh-formats/strings/en_opensh.txt`, ids
//! 90600-91099), resolved by `opensh_gamesound::messages::Messages`
//! (`documentation/game/event-log.md`, "Where a line's text comes from"). The game's
//! `opensh::text_ids` re-exports them.

/// The navigation map's title (in every set).
pub const NAVIGATION_MAP: u32 = 3740;
/// The attack map's title (in every set).
pub const ATTACK_MAP: u32 = 3741;
/// The map's mark tool.
pub const MARKER: u32 = 2251;
/// The map's line tool.
pub const RULER: u32 = 2249;
/// The map's circle tool.
pub const COMPASS: u32 = 2250;
/// The map's course tool.
pub const PLOT_COURSE: u32 = 2248;
/// The map's angle-on-bow tool.
pub const PROTRACTOR: u32 = 2255;
/// The map's eraser.
pub const ERASER: u32 = 2252;
/// The gyro past its limit.
pub const GYRO_LIMIT: u32 = 90728;
/// The target out of range.
pub const OUT_OF_RANGE: u32 = 90729;
/// The map's centre-on-the-boat button.
pub const BOAT: u32 = 90760;
/// The map's send-to-TDC button.
pub const TO_TDC: u32 = 90761;
/// The map's pan tool.
pub const PAN: u32 = 90762;
/// The map's timed speed tool.
pub const SPEED_TOOL: u32 = 90763;
/// The tools' hints (+0 ... +12: pan, mark, line start, line end, circle centre, circle edge, course, AOB target, AOB ahead, AOB own boat, speed start, speed end, erase).
pub const HINTS: u32 = 90764;
/// Send without a measurement.
pub const NOTHING_MEASURED: u32 = 90777;
/// Range and bearing sent.
pub const TDC_RANGE_BEARING: u32 = 90778;
/// Angle on bow sent.
pub const TDC_AOB_SENT: u32 = 90779;
/// Speed and course sent.
pub const TDC_SPEED_SENT: u32 = 90780;
/// A measurement the TDC cannot take.
pub const CANNOT_SEND: u32 = 90781;
/// A submarine contact.
pub const SUB: u32 = 90782;
/// An aircraft contact.
pub const AIRCRAFT: u32 = 90783;
/// A ship contact.
pub const SHIP: u32 = 90784;
/// The solution on the map.
pub const MAP_SOLUTION: u32 = 90785;
/// The cursor's bearing and range from the boat.
pub const CURSOR_RANGE: u32 = 90786;
/// The plotted course.
pub const COURSE_LINE: u32 = 90787;
/// The navigator follows the course.
pub const FOLLOWING: u32 = 90788;
/// The navigator does not.
pub const NOT_FOLLOWING: u32 = 90789;
/// The TDC on the attack map.
pub const MAP_TDC: u32 = 90790;
/// The last measurement.
pub const MEASURED: u32 = 90791;
/// A search pattern the set lacks.
pub const NO_PATTERN: u32 = 90792;
/// A land target for the deck gun.
pub const LAND_TARGET: u32 = 90793;
/// A range at a bearing.
pub const AT_BEARING: u32 = 90794;
/// A circle's radius.
pub const RADIUS: u32 = 90795;
/// An angle on bow.
pub const AOB_MEASURED: u32 = 90796;
/// A speed on a course.
pub const SPEED_ON: u32 = 90797;
