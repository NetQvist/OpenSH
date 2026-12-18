//! The maps' colours (sRGB).

use super::draw::Rgba;

/// The chart paper's mean colour, used without the paper art (`StrTactMap.tga`, stock).
pub(super) const PAPER_MEAN: Rgba = [204, 214, 199, 255];
/// Sea and land as factors on the paper, per channel: measured on the observed chart at
/// Wilhelmshaven (sea 140/186/196, land 228/231/206 over a paper of 195/205/190).
pub(super) const SEA_TINT: [f64; 3] = [0.72, 0.905, 1.03];
pub(super) const LAND_TINT: [f64; 3] = [1.12, 1.08, 1.035];
/// The deep sea's tint (observed: the open Atlantic 97/144/157 against the North Sea's
/// 145/190/200 over the same paper).
pub(super) const DEEP_TINT: [f64; 3] = [0.50, 0.70, 0.83];
/// The hills' tint (observed: 189/186/148 on high ground against 216..232 on lowland).
pub(super) const HILL_TINT: [f64; 3] = [0.97, 0.91, 0.78];
/// Relief bytes above sea level for the full hill tint (*ours*).
pub(super) const HILL_RELIEF: f64 = 140.0;
/// Place names (blue, as observed: 57/60/252 at the letters' cores).
pub(super) const PLACE: Rgba = [52, 55, 240, 255];
/// Enemy ports' names (red, as observed for the British ports).
pub(super) const PLACE_ENEMY: Rgba = [160, 30, 30, 255];
/// The scale bar (black, as observed).
pub(super) const SCALE_INK: Rgba = [8, 8, 8, 255];
/// A radio contact's symbol (*ours*).
pub(super) const RADIO: Rgba = [90, 60, 150, 255];
/// Contact symbols by side (*ours*): enemy, own side, neutral.
pub(super) const SIDE_ENEMY: Rgba = [190, 25, 25, 255];
pub(super) const SIDE_OWN: Rgba = [30, 60, 190, 255];
pub(super) const SIDE_NEUTRAL: Rgba = [40, 120, 50, 255];
/// The faint grey circles round a clicked ship (twoteam/behaviour_spec_two_team.md 8.9 (A);
/// the shade and the dashes are *ours*).
pub(super) const SENSOR_RING: Rgba = [85, 85, 85, 175];
/// A contact whose side the crew does not know (grey; twoteam/behaviour_spec_two_team.md
/// 8.8 (D): "unknown" colour; the shade is *ours*).
pub(super) const SIDE_UNKNOWN: Rgba = [120, 120, 120, 255];
/// Sound bearings (*ours*).
pub(super) const SOUND_LINE: Rgba = [120, 40, 140, 170];
/// The radar beam and blips on the map (*ours*).
pub(super) const RADAR_BEAM: Rgba = [30, 120, 40, 150];
pub(super) const RADAR_BLIP: Rgba = [20, 140, 40, 230];
/// The attack map's paper without the paper art: the paper's mean under the deep sea's
/// tint (observed: 97..103/144..149/157..163 over the attack map's open paper); the
/// attack chart makes it as the mean paper under [`DEEP_TINT`] (tests check it).
#[cfg(test)]
pub(super) const PAPER: Rgba = [102, 150, 165, 255];
/// The attack map: the boat's dark grey hull (observed 39/47/50), its own track (thin
/// green, observed 47/114/65 at the line's core) and a torpedo's olive dash (observed
/// 79/83/13).
pub(super) const ATTACK_OWN: Rgba = [39, 47, 50, 255];
pub(super) const ATTACK_TRACK: Rgba = [47, 114, 65, 235];
pub(super) const ATTACK_TORPEDO: Rgba = [79, 83, 13, 255];
pub(super) const RING: Rgba = [90, 120, 150, 110];
pub(super) const OWN: Rgba = [15, 25, 55, 255];
/// The own boat's blue ring on the navigation map (observed 60/60/250).
pub(super) const OWN_MARK: Rgba = [60, 64, 245, 220];
pub(super) const SHIP: Rgba = [170, 30, 30, 255];
pub(super) const SUB: Rgba = [110, 40, 140, 255];
pub(super) const DEAD: Rgba = [110, 110, 110, 255];
/// Aircraft contacts (*our colour*).
pub(super) const AIRCRAFT: Rgba = [200, 110, 20, 255];
/// The plotted course: thin black legs, flags and text (observed 53/54/54 for the text).
pub(super) const COURSE: Rgba = [30, 31, 31, 255];
pub(super) const COURSE_DONE: Rgba = [30, 31, 31, 110];
/// The compass card around the newest waypoint (a translucent grey disc, observed).
pub(super) const CARD: Rgba = [150, 150, 150, 70];
/// Below this speed (m/s) the course's times read "N/A" (observed at a standstill; a
/// boat barely moving got times of 90 hours and more).
pub(super) const MOVING: f64 = 0.05;
/// How long the title shows after opening (observed: "for a moment"; *ours*).
pub(super) const TITLE_SECONDS: f64 = 3.0;
/// Finished drawings: black lines (observed 17/17/17) and grey text (97/107/109).
pub(super) const DRAW: Rgba = [17, 17, 17, 255];
pub(super) const DRAW_TEXT: Rgba = [90, 98, 100, 255];
/// A drawing being made, a mark's label, the waypoint being laid: red (observed 136/18/18).
pub(super) const PENDING: Rgba = [136, 18, 18, 255];
pub(super) const SOLUTION: Rgba = [215, 20, 20, 255];
/// A shot without a valid solution (out of range or past the gyro limit; our colour).
pub(super) const SOLUTION_INVALID: Rgba = [215, 120, 20, 220];
pub(super) const TDC_TARGET: Rgba = [20, 120, 50, 255];
pub(super) const TORPEDO: Rgba = [10, 130, 60, 255];
pub(super) const TORPEDO_OLD: Rgba = [10, 130, 60, 120];
pub(super) const TEXT: Rgba = [20, 25, 35, 255];
pub(super) const LABEL_BACK: Rgba = [245, 245, 240, 190];
pub(super) const PANEL: Rgba = [8, 12, 18, 190];
pub(super) const PANEL_TEXT: Rgba = [235, 235, 235, 255];
pub(super) const PANEL_SELECTED: Rgba = [130, 190, 255, 255];
