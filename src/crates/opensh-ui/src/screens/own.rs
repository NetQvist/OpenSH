//! Ids of OpenSH's own menu lines (`src/crates/opensh-formats/strings/en_opensh.txt`, ids
//! 90300–90499, 90520–90599, 91500–91599, 91600–91619 and 91660–91679): the text of the
//! pages only OpenSH has (graphics, controls, mod options, career import, advanced realism,
//! game rules) and of what no set's string table words. [`crate::Ui::menu_string`] resolves
//! them after the set's own strings (`documentation/game/event-log.md`, "Where a line's text
//! comes from").

/// The graphics page's row labels, by [`super::graphics::Row`] (+0 … +19).
pub const GRAPHICS_ROWS: u32 = 90300;
/// The graphics page's row notes, by row (+0 … +19; rows without one use
/// [`GRAPHICS_STEP`]).
pub const GRAPHICS_NOTES: u32 = 90320;
/// "Previous / Next change the value".
pub const GRAPHICS_STEP: u32 = 90340;
/// A setting off.
pub const OFF: u32 = 90341;
/// A setting on.
pub const ON: u32 = 90342;
/// Adaptive vertical sync.
pub const ADAPTIVE: u32 = 90343;
/// In a window.
pub const WINDOWED: u32 = 90344;
/// Borderless full screen.
pub const BORDERLESS: u32 = 90345;
/// Exclusive full screen.
pub const EXCLUSIVE: u32 = 90346;
/// The resolution follows the window.
pub const WINDOW_SIZE: u32 = 90347;
/// A frame cap (the number).
pub const FPS: u32 = 90348;
/// A frame cap from the settings file between the steps (the number).
pub const FPS_CUSTOM: u32 = 90349;
/// Anisotropic filtering off.
pub const TRILINEAR: u32 = 90350;
/// Anisotropic filtering (the factor).
pub const ANISOTROPIC: u32 = 90351;
/// A field of view (the degrees).
pub const DEGREES: u32 = 90352;
/// The interface filter: smooth.
pub const SMOOTH: u32 = 90353;
/// The interface filter: edges.
pub const EDGES: u32 = 90354;
/// The interface filter: pixels.
pub const PIXELS: u32 = 90355;
/// The HDR paper white (the nits).
pub const NITS: u32 = 90356;
/// A quality level: low.
pub const LOW: u32 = 90357;
/// A quality level: medium.
pub const MEDIUM: u32 = 90358;
/// A quality level: high.
pub const HIGH: u32 = 90359;
/// Upscaling: quality.
pub const QUALITY: u32 = 90360;
/// Upscaling: balanced.
pub const BALANCED: u32 = 90361;
/// Upscaling: performance.
pub const PERFORMANCE: u32 = 90362;
/// Clouds: the flat deck.
pub const FLAT: u32 = 90363;
/// Clouds: the volumetric layer.
pub const VOLUMETRIC: u32 = 90364;
/// Status: no row selected.
pub const SELECT_SETTING_FIRST: u32 = 90370;
/// Status: how to change a setting.
pub const SELECT_SETTING: u32 = 90371;
/// Status: OpenSH's defaults restored.
pub const GRAPHICS_DEFAULTS: u32 = 90372;
/// Status: applied, but the display has no HDR.
pub const APPLIED_NO_HDR: u32 = 90373;
/// Status: applied.
pub const APPLIED: u32 = 90374;
/// The settings pages' defaults button.
pub const DEFAULTS: u32 = 90375;
/// The graphics page's title.
pub const GRAPHICS_TITLE: u32 = 90376;
/// The options page's button to the graphics page.
pub const GRAPHICS_BUTTON: u32 = 90377;
/// The controls page's title.
pub const CONTROLS_TITLE: u32 = 90380;
/// The controls page's button: change the key.
pub const CHANGE_KEY: u32 = 90381;
/// The controls page's button: clear the keys.
pub const CLEAR: u32 = 90382;
/// Status: how to change a key.
pub const SELECT_COMMAND: u32 = 90383;
/// Status: waiting for a key (the command).
pub const PRESS_KEY: u32 = 90384;
/// Status: a key taken from another command (the command).
pub const TAKEN_FROM: u32 = 90385;
/// Status: the data set's keys restored.
pub const DATA_KEYS: u32 = 90386;
/// Status: the keys saved.
pub const KEYS_SAVED: u32 = 90387;
/// Status: capturing a key cancelled.
pub const CANCELLED: u32 = 90388;
/// The options page's button to the controls page.
pub const CONTROLS_BUTTON: u32 = 90389;
/// The options page's button and the mod options page's name.
pub const MOD_OPTIONS: u32 = 90400;
/// The mod options page's title.
pub const MOD_OPTIONS_TITLE: u32 = 90401;
/// The mod options page's button: turn the selected mod on or off.
pub const ON_OFF: u32 = 90402;
/// The mod options page's button: no optional mod.
pub const NO_MOD: u32 = 90403;
/// A mod folder that is not installed (its name).
pub const NOT_INSTALLED_ROW: u32 = 90404;
/// A mod folder without a description.
pub const MOD_FOLDER: u32 = 90405;
/// A description of a mod folder that is not installed (the description).
pub const NOT_INSTALLED: u32 = 90406;
/// Status: how to choose mods.
pub const SELECT_MOD: u32 = 90407;
/// Status: no optional mod folders.
pub const NO_MOD_FOLDERS: u32 = 90408;
/// Status: no mod selected.
pub const SELECT_MOD_FIRST: u32 = 90409;
/// Status: another mod of the same group turned off (its name).
pub const TURNED_OFF: u32 = 90410;
/// Status: no optional mods chosen.
pub const NO_MODS_CHOSEN: u32 = 90411;
/// Status: saved, in effect.
pub const SAVED_IN_EFFECT: u32 = 90412;
/// Status: saved, in effect at the next start.
pub const SAVED_NEXT_START: u32 = 90413;
/// The mod options page's button to the conflicts view (its title in capitals).
pub const MOD_CONFLICTS: u32 = 91720;
/// The mod options page's button to the mod sets view (its title in capitals).
pub const MOD_SETS: u32 = 91721;
/// The mod options page's button back to the options.
pub const MOD_LIST: u32 = 91722;
/// The mod sets view's button: save the choice under the typed name.
pub const MOD_SET_SAVE: u32 = 91723;
/// The mod sets view's button: load the selected set.
pub const MOD_SET_LOAD: u32 = 91724;
/// The mod sets view's button: delete the selected set.
pub const MOD_SET_DELETE: u32 = 91725;
/// A chosen mod's row with the files it replaces (name, count).
pub const MOD_REPLACED_ROW: u32 = 91726;
/// Status: a layer moved (name, place, count).
pub const MOD_MOVED: u32 = 91727;
/// Status: a move refused, one mod must stay above another (the two names).
pub const MOD_MUST_FOLLOW: u32 = 91728;
/// Status: the layer is already first or last.
pub const MOD_CANNOT_MOVE: u32 = 91729;
/// Status: the layers are being worked out.
pub const MOD_WORKING: u32 = 91730;
/// Status: no file in more than one chosen mod.
pub const MOD_NO_CONFLICTS: u32 = 91731;
/// Status: files in more than one chosen mod (count).
pub const MOD_CONFLICTS_FOUND: u32 = 91732;
/// A conflict row (path, the winning mod, the mods it hides).
pub const MOD_CONFLICT_ROW: u32 = 91733;
/// Status: no mod sets saved.
pub const MOD_NO_SETS: u32 = 91734;
/// A mod set's row (name, mod count, fingerprint).
pub const MOD_SET_ROW: u32 = 91735;
/// A fingerprint not worked out yet.
pub const MOD_WORKING_OUT: u32 = 91736;
/// Status: a set saved (its name).
pub const MOD_SET_SAVED: u32 = 91737;
/// Status: a set loaded (its name).
pub const MOD_SET_LOADED: u32 = 91738;
/// Status: a set loaded without mods not installed here (name, count).
pub const MOD_SET_LOADED_MISSING: u32 = 91739;
/// Status: a set deleted (its name).
pub const MOD_SET_DELETED: u32 = 91740;
/// Status: no set selected.
pub const MOD_SELECT_SET: u32 = 91741;
/// A new set's name (the number).
pub const MOD_SET_NAME: u32 = 91742;
/// Status: the name belongs to another data profile's set (the name).
pub const MOD_SET_TAKEN: u32 = 91743;
/// The question before a set is deleted (its name).
pub const MOD_DELETE_ASK: u32 = 91744;
/// Status: the layers could not be read (why).
pub const MOD_LAYERS_FAILED: u32 = 91745;
/// Status: a selected set's mods.
pub const MOD_SET_DETAIL: u32 = 91746;
/// Status: how to use the mod sets view.
pub const MOD_SETS_HELP: u32 = 91747;
/// The conflicts view's first row: the data fingerprint with the chosen mods.
pub const MOD_FINGERPRINT_ROW: u32 = 91748;
/// The departure point (longitude, latitude).
pub const DEPARTURE: u32 = 90420;
/// A patrol summary's grid objective (the grid).
pub const PATROL_GRID: u32 = 90421;
/// A saved career's patrol line (number, grid, month, year, ships, tons, renown).
pub const CAREER_PATROL: u32 = 90422;
/// A saved career's next patrol (grid, base).
pub const NEXT_PATROL: u32 = 90423;
/// The word before a boat's version in the boat header ("Type").
pub const BOAT_TYPE: u32 = 90424;
/// SAVED CAREER's button to import a career of the original game.
pub const IMPORT: u32 = 90440;
/// The import question's title.
pub const IMPORT_TITLE: u32 = 90441;
/// The import question (folder name, number, count).
pub const IMPORT_ASK: u32 = 90442;
/// The import question's button to the next career found.
pub const IMPORT_NEXT: u32 = 90443;
/// The import question's cancel button.
pub const IMPORT_CANCEL: u32 = 90444;
/// No career of the original found.
pub const IMPORT_NONE: u32 = 90445;
/// Imported (the captain).
pub const IMPORTED: u32 = 90446;
/// The heading of the import report's lines.
pub const NOT_CARRIED_OVER: u32 = 90447;
/// The import failed (why).
pub const IMPORT_FAILED: u32 = 90448;
/// The import messages' button.
pub const IMPORT_OK: u32 = 90449;
/// The option rows past the graphics block, by [`super::graphics::Row`] (+0 … +9 after
/// the 20 graphics rows: replays, clouds, lingering foam, flood water, hull maps,
/// underwater visibility, the crew looking at the view).
pub const OPTION_ROWS: u32 = 90460;
/// Their notes, same order (+0 … +9).
pub const OPTION_NOTES: u32 = 90470;
/// The graphics page's interface rows (HUD scale, menu scale, message text size; +0 … +2).
pub const INTERFACE_ROWS: u32 = 91600;
/// Their notes, same order (+0 … +2).
pub const INTERFACE_NOTES: u32 = 91603;
/// A text size: small.
pub const TEXT_SMALL: u32 = 91606;
/// A text size: normal (the data's).
pub const TEXT_NORMAL: u32 = 91607;
/// A text size: large.
pub const TEXT_LARGE: u32 = 91608;
/// The graphics page's save rows (autosave, the hours between two, the autosaves kept;
/// +0 … +2).
pub const SAVE_ROWS: u32 = 91660;
/// Their notes, same order (+0 … +2).
pub const SAVE_NOTES: u32 = 91663;
/// Game hours (the number; the autosave hours row).
pub const HOURS: u32 = 91666;
/// The new-career page's save choice: free saving (row 0) and ironman (row 1).
pub const CAREER_SAVES: u32 = 91667;
/// The new-career page's label over the save choice.
pub const CAREER_SAVES_LABEL: u32 = 91669;
/// The message log's line after an autosave (the save's name).
pub const AUTOSAVED: u32 = 91670;
/// The message log's line after a save of an ironman career (its one save's name).
pub const IRONMAN_SAVED: u32 = 91671;
/// A refused load: the ironman career has gone on past this save, or a newer save of it
/// exists.
pub const IRONMAN_OLDER: u32 = 91672;
/// The quick-load key with no quick save in the saves folder.
pub const NO_QUICK_SAVE: u32 = 91673;
/// The quick-save key while the running game cannot be saved (after "Save failed!").
pub const CANNOT_SAVE_NOW: u32 = 91674;
/// The game rules page's title ([`super::fidelity`]).
pub const RULES_TITLE: u32 = 90520;
/// The options page's button to the game rules page.
pub const RULES_BUTTON: u32 = 90521;
/// The game rules page's profile row (also the lobby's rules panel).
pub const RULES_PROFILE: u32 = 90522;
/// The game rules page's escorts row.
pub const RULES_ESCORTS: u32 = 90523;
/// The Faithful profile, and the faithful escort doctrine.
pub const FAITHFUL: u32 = 90524;
/// The OpenSH+ profile.
pub const OPENSH_PLUS: u32 = 90525;
/// The hard escort doctrine.
pub const HARD: u32 = 90526;
/// The profile row's note.
pub const RULES_PROFILE_NOTE: u32 = 90527;
/// The escorts row's note.
pub const RULES_ESCORTS_NOTE: u32 = 90528;
/// A switch value the player set apart from the profile (the value).
pub const RULE_SET: u32 = 90529;
/// Status: how to change a rule.
pub const SELECT_RULE: u32 = 90530;
/// Status: the rules saved for new games.
pub const RULES_APPLIED: u32 = 90531;
/// Status: the default rules restored.
pub const RULES_DEFAULTS: u32 = 90532;
/// The note of one of OpenSH's own extras (the switch's note).
pub const EXTRA_NOTE: u32 = 90533;
/// The note of a data set's pack option (the switch's note).
pub const PACK_OPTION_NOTE: u32 = 90534;
/// The lobby's rules panel: the tunable overrides' heading.
pub const RULES_TUNABLES: u32 = 90535;
/// The fidelity switches' labels, by their place in the simulation's switch registry
/// (+0 … +29).
pub const SWITCH_LABELS: u32 = 90540;
/// The fidelity switches' notes, same order (+0 … +29).
pub const SWITCH_NOTES: u32 = 90570;
/// The Advanced realism page's title.
pub const ADVANCED_TITLE: u32 = 91500;
/// The options page's button to the Advanced realism page.
pub const ADVANCED_BUTTON: u32 = 91501;
/// The Advanced realism page's group row of the data set's pack options.
pub const PACK_GROUP: u32 = 91502;
/// The Advanced realism page's group row of OpenSH's own extras.
pub const EXTRA_GROUP: u32 = 91503;
/// The Advanced realism page's reset button: every override cleared.
pub const PACK_DEFAULTS: u32 = 91504;
/// A pack option's value with its shipped state (the value, the default).
pub const PACK_DEFAULT_VALUE: u32 = 91505;
/// An extra's value with the profile's default (the value, the default).
pub const EXTRA_DEFAULT_VALUE: u32 = 91506;
/// Status: how to change a row.
pub const ADVANCED_SELECT: u32 = 91507;
/// Status: every override cleared.
pub const ADVANCED_DEFAULTS: u32 = 91508;
/// Status: the choice saved for new games with this data set.
pub const ADVANCED_APPLIED: u32 = 91509;
/// The pack group's row when the data set carries no option.
pub const NO_PACK_OPTIONS: u32 = 91510;
/// The pack group row's note.
pub const PACK_GROUP_NOTE: u32 = 91511;
/// The extras group row's note.
pub const EXTRA_GROUP_NOTE: u32 = 91512;
/// The labels of the pack options with lines in this block, in their order there
/// (`opensh::config::switch_lines`; +0 … +29).
pub const PACK_OPTION_LABELS: u32 = 91530;
/// Their notes, same order (+0 … +29).
pub const PACK_OPTION_NOTES: u32 = 91560;
/// The credits page's scroll: OpenSH's own credits (`|` breaks lines; [`super::frontend::Credits`]).
pub const CREDITS: u32 = 90480;
/// The academy course page's check box: OpenSH's teaching overlays (the overlays' own
/// lines are 91750-91899, `opensh_hud::teach::lessons`).
pub const TEACHING: u32 = 91756;
/// The pause menu's "Save Replay" while the game is not recorded (`[Replays] Record` off;
/// in the game lines' replay block beside `opensh_player::text_ids::REPLAY_PLAYING`).
pub const REPLAYS_OFF: u32 = 90846;
/// The replay list's seek bar line: where the playback begins, of the replay's length
/// (`%s` each `H:MM:SS`; [`super::replays`]).
pub const REPLAY_FROM: u32 = 91900;
