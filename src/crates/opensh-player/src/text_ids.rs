//! Ids of the lines the game and the maps show: the data's (`data/Menu/<lang>_menu.txt`)
//! where a set words it, else OpenSH's own (`src/crates/opensh-formats/strings/en_opensh.txt`,
//! ids 90600-91099), resolved by [`crate::messages::Messages`]
//! (`documentation/game/event-log.md`, "Where a line's text comes from").

// The maps' lines (the data's where a set words them, else OpenSH's own)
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

// The data's lines (every set's `en_menu.txt`)
/// The external camera's name.
pub const EXTERNAL_VIEW: u32 = 3701;
/// The attack periscope's name.
pub const ATTACK_PERISCOPE_VIEW: u32 = 3702;
/// The bridge's name.
pub const BRIDGE_VIEW: u32 = 3705;
/// The deck gun's name.
pub const DECK_GUN_VIEW: u32 = 3707;
/// The flak gun's name.
pub const FLAK_VIEW: u32 = 3709;
/// The ship camera's name.
pub const SHIP_CAMERA_VIEW: u32 = 3714;
/// The UZO's name.
pub const UZO_VIEW: u32 = 3718;
/// The observation periscope's name (GWX: the night periscope).
pub const OBS_PERISCOPE_VIEW: u32 = 3727;
/// The notepad ("Data notepad").
pub const NOTEPAD: u32 = 2203;
/// The recognition manual.
pub const MANUAL: u32 = 2201;
/// "SHIP:".
pub const SHIP_LABEL: u32 = 2001;
/// "RANGE:".
pub const RANGE_LABEL: u32 = 2002;
/// "ANGLE ON BOW:".
pub const AOB_LABEL: u32 = 2003;
/// "SPEED:".
pub const SPEED_LABEL: u32 = 2004;
/// "MAST:".
pub const MAST_LABEL: u32 = 2005;
/// "GYROANGLE".
pub const GYRO: u32 = 2010;
/// "FIRE".
pub const FIRE: u32 = 2013;
/// "LOCK".
pub const LOCK: u32 = 2014;
/// "SALVO".
pub const SALVO: u32 = 1812;
/// "SPREAD ANGLE".
pub const SPREAD: u32 = 1803;
/// "PISTOL".
pub const PISTOL: u32 = 2762;
/// The impact pistol's letter.
pub const PISTOL_IMPACT: u32 = 2755;
/// The magnetic pistol's letter.
pub const PISTOL_MAGNETIC: u32 = 2756;
/// "OK" (a system without damage).
pub const OK: u32 = 12;
/// "Length:" (the recognition manual).
pub const LENGTH: u32 = 2016;
/// "Beam:".
pub const BEAM: u32 = 2017;
/// "Tonnage:".
pub const TONNAGE: u32 = 2018;
/// "Speed:".
pub const SPEED: u32 = 2019;
/// "Draft:".
pub const DRAFT: u32 = 2021;
/// "Mast:".
pub const MAST: u32 = 2022;
/// The nearest ship is taken as the target (+1 the nearest warship, +2 the nearest
/// merchant; all sets).
pub const MARKING_NEAREST_SHIP: u32 = 4506;
/// A target is recommended (all sets).
pub const TARGET_RECOMMENDED: u32 = 1053;
/// No target can be recommended (all sets).
pub const CANNOT_RECOMMEND: u32 = 4530;
/// "No target selected!".
pub const NO_TARGET_SELECTED: u32 = 4914;
/// "No more ammunition!".
pub const NO_MORE_AMMUNITION: u32 = 654;
/// "Deck gun".
pub const DECK_GUN: u32 = 2714;
/// "Flak Gun".
pub const FLAK_GUN: u32 = 646;
/// "Fire at will".
pub const FIRE_AT_WILL: u32 = 2948;
/// "Hold fire".
pub const HOLD_FIRE: u32 = 2949;
/// The realism switch: no weapons officer assistance.
pub const NO_OFFICER_ASSIST: u32 = 2326;
/// "Gramophone".
pub const GRAMOPHONE: u32 = 2904;
/// "Time compression".
pub const TIME_COMPRESSION: u32 = 2209;
/// The packs' grid request (stock has none: [`OWN_REQUEST_GRID`]).
pub const REQUEST_GRID: u32 = 2919;

// OpenSH's own: Text HUD (90600-90649)
/// The clock line: paused.
pub const PAUSED: u32 = 90600;
/// The clock line: the compression asked and achieved.
pub const RUNNING: u32 = 90601;
/// No snapshot yet.
pub const WAITING: u32 = 90602;
/// The rudder amidships.
pub const AMIDSHIPS: u32 = 90603;
/// The rudder to starboard (degrees).
pub const STARBOARD: u32 = 90604;
/// The rudder to port (degrees).
pub const PORT: u32 = 90605;
/// Speed, heading, course, rudder.
pub const HELM_LINE: u32 = 90606;
/// Depth, ordered depth, telegraph.
pub const DEPTH_LINE: u32 = 90607;
/// The boat sinking.
pub const SINKING: u32 = 90608;
/// No tubes.
pub const NONE: u32 = 90609;
/// A tube reloading (seconds).
pub const RELOAD: u32 = 90610;
/// A tube loaded.
pub const READY: u32 = 90611;
/// A tube empty.
pub const EMPTY: u32 = 90612;
/// The tubes line.
pub const TUBES: u32 = 90613;
/// The torpedo settings.
pub const TORPEDO_LINE: u32 = 90614;
/// No player boat.
pub const NO_PLAYER: u32 = 90615;
/// No contacts.
pub const NO_CONTACTS: u32 = 90616;
/// The contacts.
pub const CONTACTS: u32 = 90617;
/// The sound contacts.
pub const SOUND_CONTACTS: u32 = 90618;
/// The noise meter and share.
pub const NOISE: u32 = 90619;
/// Silent running.
pub const SILENT: u32 = 90620;
/// The battery share.
pub const BATTERY: u32 = 90621;
/// The crush depth.
pub const CRUSH: u32 = 90622;
/// The view, its zoom and bearing.
pub const VIEW_LINE: u32 = 90623;
/// The TDC not locked.
pub const NO_LOCK: u32 = 90624;
/// The TDC locked (the target).
pub const LOCKED_ON: u32 = 90625;
/// A solution: gyro, its limit, run time, range.
pub const SOLUTION_LINE: u32 = 90626;
/// The gyro past its limit.
pub const GYRO_LIMIT_NOTE: u32 = 90627;
/// The target out of the torpedo's range.
pub const OUT_OF_RANGE_NOTE: u32 = 90628;
/// No torpedo ready.
pub const TUBE_NOT_READY: u32 = 90629;
/// No firing solution.
pub const NO_SOLUTION: u32 = 90630;
/// The TDC line.
pub const TDC_LINE: u32 = 90631;
/// A set off.
pub const OFF: u32 = 90632;
/// A set on with its aerial under water.
pub const AERIAL_UNDER: u32 = 90633;
/// A radar's contacts.
pub const N_CONTACTS: u32 = 90634;
/// The radar (name, state).
pub const RADAR: u32 = 90635;
/// The warning receiver hears nothing.
pub const QUIET: u32 = 90636;
/// The warning receiver hears radar.
pub const RADAR_SIGNALS: u32 = 90637;
/// The signal getting stronger.
pub const STRONGER: u32 = 90638;
/// The signal getting weaker.
pub const WEAKER: u32 = 90639;
/// Decoys left.
pub const DECOYS: u32 = 90640;
/// Decoys working in the water.
pub const IN_THE_WATER: u32 = 90641;
/// Not ready.
pub const NOT_READY: u32 = 90642;
/// The F1 list's title.
pub const CONTROLS_TITLE: u32 = 90643;
/// The remote camera's name.
pub const REMOTE_CAMERA: u32 = 90645;

// OpenSH's own: Crew, guns, radar and recognition pages (90650-90699)
/// The crew screen without crew data.
pub const NO_CREW: u32 = 90650;
/// The crew screen's keys.
pub const CREW_HELP: u32 = 90651;
/// The crew count.
pub const MEN_ABOARD: u32 = 90652;
/// Men ashore.
pub const ASHORE: u32 = 90653;
/// A gun manned.
pub const MANNED: u32 = 90654;
/// A gun not manned.
pub const NOT_MANNED: u32 = 90655;
/// The radar page without a radar.
pub const NO_RADAR: u32 = 90656;
/// The radar off.
pub const RADAR_OFF: u32 = 90657;
/// The radar not working.
pub const NOT_WORKING: u32 = 90658;
/// The radar sweeping.
pub const SWEEP: u32 = 90659;
/// The radar focused.
pub const FOCUS: u32 = 90660;
/// The radar page's title (name, state, range).
pub const RADAR_TITLE: u32 = 90661;
/// The recognition manual without pages.
pub const NO_SHIP_DATA: u32 = 90662;
/// The page of the identified ship.
pub const IDENTIFIED: u32 = 90663;
/// A page without a silhouette.
pub const NO_SILHOUETTE: u32 = 90664;
/// The manual's identify button.
pub const IDENTIFY: u32 = 90665;
/// A mast height estimated (no data).
pub const ESTIMATED: u32 = 90666;
/// The crew screen's column titles (+0 ... +5: compartment, men, efficiency, fatigue,
/// damage, flooding).
pub const CREW_COLUMNS: u32 = 90667;
/// The crew screen's rest button.
pub const REST: u32 = 90673;
/// The crew screen's man button.
pub const MAN: u32 = 90674;
/// The crew screen's systems title.
pub const SYSTEMS: u32 = 90675;

// OpenSH's own: Optics and the TDC panel (90700-90759)
/// The UZO dived.
pub const UZO_SUBMERGED: u32 = 90700;
/// The periscope broken.
pub const PERISCOPE_BROKEN: u32 = 90701;
/// The periscope down.
pub const PERISCOPE_LOWERED: u32 = 90702;
/// The periscope head under water.
pub const PERISCOPE_AWASH: u32 = 90703;
/// The periscope shaking.
pub const VIEW_BLURRED: u32 = 90704;
/// The stadimeter without a mast height.
pub const IDENTIFY_FIRST: u32 = 90705;
/// The stadimeter's range.
pub const STADIMETER_RANGE: u32 = 90706;
/// The stadimeter line.
pub const STADIMETER: u32 = 90707;
/// The optic's bearing, relative bearing and zoom.
pub const BEARING_LINE: u32 = 90708;
/// The stadimeter needs the mast.
pub const IDENTIFY_IN_MANUAL: u32 = 90711;
/// The stadimeter without a target.
pub const NO_STADIMETER_TARGET: u32 = 90712;
/// The stadimeter's range taken.
pub const STADIMETER_DONE: u32 = 90713;
/// The stadimeter line too low.
pub const STADIMETER_BELOW: u32 = 90714;
/// A boat without a TDC.
pub const NO_TDC: u32 = 90715;
/// The notepad sent.
pub const SENT_TO_TDC: u32 = 90716;
/// An empty notepad.
pub const NOTHING_TO_SEND: u32 = 90717;
/// Identify without a target.
pub const NO_TARGET_TO_IDENTIFY: u32 = 90718;
/// A class not in the manual.
pub const NOT_IN_MANUAL: u32 = 90719;
/// A ship identified.
pub const IDENTIFIED_AS: u32 = 90720;
/// An empty manual.
pub const MANUAL_EMPTY: u32 = 90721;
/// No player boat.
pub const NO_BOAT: u32 = 90722;
/// The speed clock without a range.
pub const CLOCK_NEEDS_RANGE: u32 = 90723;
/// The speed clock started.
pub const CLOCK_STARTED: u32 = 90724;
/// The speed clock stopped too soon.
pub const CLOCK_TOO_SOON: u32 = 90725;
/// The speed clock's result.
pub const CLOCK_RESULT: u32 = 90726;
/// A valid solution.
pub const VALID: u32 = 90727;
/// A tube's reload stopped.
pub const TUBE_RELOAD_STOPPED: u32 = 90730;
/// A tube reloading.
pub const TUBE_RELOAD: u32 = 90731;
/// A tube empty.
pub const TUBE_EMPTY: u32 = 90732;
/// A tube without a solution.
pub const TUBE_NO_SOLUTION: u32 = 90733;
/// A tube not solved.
pub const TUBE_SELECT: u32 = 90734;
/// The speed clock's stop button.
pub const CLOCK_STOP: u32 = 90735;
/// The speed clock's button.
pub const CLOCK: u32 = 90736;
/// The stadimeter button.
pub const STADI: u32 = 90737;
/// The send button.
pub const SEND: u32 = 90738;
/// The TDC's bearing and range.
pub const TDC_BEARING: u32 = 90739;
/// The TDC's angle on bow and speed.
pub const TDC_AOB: u32 = 90740;
/// The torpedo's speed, setting and depth.
pub const TDC_TORPEDO: u32 = 90741;
/// The speed setting button.
pub const SPD: u32 = 90742;
/// The depth button, shallower.
pub const DEPTH_UP: u32 = 90743;
/// The depth button, deeper.
pub const DEPTH_DOWN: u32 = 90744;
/// One tube fires.
pub const SINGLE: u32 = 90745;
/// Single or salvo, the spread.
pub const SPREAD_LINE: u32 = 90746;
/// The pattern's run, leg and side.
pub const PATTERN_LINE: u32 = 90747;
/// A pattern value set by the TDC.
pub const AUTO: u32 = 90748;
/// The LuT's second gyro and angle.
pub const LUT_LINE: u32 = 90749;
/// The tube rows' header.
pub const TUBE_HEADER: u32 = 90750;
/// The solution's gyro, time and flag.
pub const GYRO_SUMMARY: u32 = 90751;
/// No torpedo ready.
pub const GYRO_NOT_READY: u32 = 90752;
/// No solution.
pub const GYRO_NO_SOLUTION: u32 = 90753;
/// A salvo firing.
pub const SALVO_GOING: u32 = 90754;
/// The lock button, locked.
pub const UNLOCK: u32 = 90755;

// OpenSH's own: Maps (90760-90799)

// OpenSH's own: Game messages (90800-90849)
/// A status report sent.
pub const STATUS_SENT: u32 = 90800;
/// A contact report sent.
pub const CONTACT_SENT: u32 = 90801;
/// A weather report sent.
pub const WEATHER_SENT: u32 = 90802;
/// The gramophone's orders (+0 ... +3: play, stop, next record, previous record).
pub const GRAMOPHONE_ORDERS: u32 = 90803;
/// An order OpenSH does not carry out yet.
pub const NOT_AVAILABLE: u32 = 90808;
/// Sound muted.
pub const SOUND_OFF: u32 = 90809;
/// Sound back.
pub const SOUND_ON: u32 = 90810;
/// No gun of that kind.
pub const NO_SUCH_GUN: u32 = 90811;
/// Nothing to engage.
pub const NO_TARGET_IN_VIEW: u32 = 90812;
/// An order the boat cannot carry out.
pub const CANNOT_DO: u32 = 90813;
/// No player boat.
pub const NO_BOAT_TO_COMMAND: u32 = 90815;
/// Compression limited off the map.
pub const COMPRESSION_MAP_ONLY: u32 = 90816;
/// The minimum compression (value, on/off).
pub const COMPRESSION_MINIMUM: u32 = 90817;
/// Pennants down.
pub const PENNANTS_LOWERED: u32 = 90818;
/// Pennants up.
pub const PENNANTS_RAISED: u32 = 90819;
/// Pennants at sea.
pub const PENNANTS_IN_BASE: u32 = 90820;
/// A room the boat lacks.
pub const NO_INTERIOR: u32 = 90821;
/// The command room.
pub const COMMAND_ROOM: u32 = 90822;
/// The radio room.
pub const RADIO_ROOM: u32 = 90823;
/// A switch on.
pub const ON: u32 = 90824;
/// The grid request (stock has no line).
pub const OWN_REQUEST_GRID: u32 = 90826;
/// The master volume.
pub const VOLUME: u32 = 90827;
/// A radio message in the log (the message).
pub const RADIO_LINE: u32 = 90828;
/// The console's help line (the data has a console page, no commands).
pub const CONSOLE_HELP: u32 = 90829;
/// The console: an unknown command (the line).
pub const CONSOLE_UNKNOWN: u32 = 90830;
/// The console: time compression set (the value).
pub const CONSOLE_COMPRESSION: u32 = 90831;

// Replays (`documentation/game/replays.md`)
/// A replay plays: the recorded orders only.
pub const REPLAY_PLAYING: u32 = 90840;
/// A replay plays on data other than the recording's.
pub const REPLAY_OTHER_DATA: u32 = 90841;
/// A replay went out of step (the time).
pub const REPLAY_OUT_OF_STEP: u32 = 90842;
/// A replay ended in step.
pub const REPLAY_IN_STEP: u32 = 90843;
/// A replay ended out of step (the time it went out).
pub const REPLAY_ENDED_OUT_OF_STEP: u32 = 90844;
/// A replay ended with another final state.
pub const REPLAY_END_DIFFERS: u32 = 90845;
// 90846: the pause menu's "Save Replay" with recording off (`opensh_ui::screens::own::REPLAYS_OFF`).
/// The F1 list (from 91000, [`CONTROLS_LINES`] lines): `key<TAB>action`; no key: a
/// section title.
pub const CONTROLS: u32 = 91000;
/// The number of lines of the F1 list.
pub const CONTROLS_LINES: u32 = 71;
