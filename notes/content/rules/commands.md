# Command table and default key bindings: Commands_en/de/fr.cfg

| | |
|-|-|
| **Status** | Confirmed for the grammar, the full command list and bindings; Likely for the key-code system (Windows virtual-key codes: letters and digits equal their upper-case ASCII value, F1 = 0x70) and for what some commands do (names only) |
| **Provenance** | `data/Cfg/Commands_en.cfg`, `Commands_de.cfg` (stock), `Commands_en.cfg` (OAE), `Commands_en/de/fr.cfg` (GWX), parsed and diffed; string ids resolved in `data/Menu/en_menu.txt`; compared with `notes/manual/controls.md`, `notes/manual/officer-orders.md` and the keyboard help overlay recorded in `notes/observed/ui/stations.md`. |
| **Files** | stock 2 (en, de), OAE 1 (en), GWX 3 (en, de, fr); about 21 KB each. |

## Grammar

- `[Contexts]`: `ContextsNb=11` (comment: maximum 16); `Context0..10` = None (default, "should not
  be changed"), Game, Pause, Spectator, Console, Museum, Effects, Final, Edit, Replay, ModalMsg.
- `[Commands]`: `CommandsNb=500` (command id space), `MaxKeyCommandsNb=170` (comment: number of
  commands with keys must stay below this "to accelerate the loading").
- Header comment, per key (exact semantics from the file): `Name` = command name (translated to an index by
  the engine), `Ctxt` = list of context indices, `MnID` = menu item id (32-bit hex), `Str` = string id of
  the text shown (en_menu.txt), `Key<n>` = `<key_code>,<flag chars>,<help text>`, `Page` =
  `<page_id>[,<title_id>]` (user commands), `GoBack` = the command that "back" returns to.
- Flag chars: `C` executed by the crew (an order to the officers, not an immediate player action),
  `R` repeat while held, `c` with Ctrl, `s` with Shift, `m` only when the mouse is captured, `n` only
  when it is not.
- Stock: 286 `[Cmd<id>]` sections, ids 1..488 (gaps by design), 105 of them with keys (up to 6
  `Key<n>` each; flags seen: none 43, `R` 24, `C` 21, `Rc` 19, `Rs` 18, `Rcs` 12, `c` 6, `Rn` 4,
  `Rsn` 4, `s` 3, `Rm` 2, `Rsm` 2); contexts: `1` (Game) only for 241 commands; a few lists such
  as `1,2,3,5,9` for camera movement, `1,2,6,9` for pause/time compression, and `1..10` for Help.
- Key codes are **virtual-key codes** (layout-dependent): `0x08` Backspace, `0x09` Tab, `0x0D` Enter,
  `0x20` Space, `0x21/0x22` PgUp/PgDn, `0x23/0x24` End/Home, `0x25-0x28` arrows, `0x2D/0x2E`
  Insert/Delete, `0x30-0x39` digits, `0x41-0x5A` letters, `0x60-0x69` keypad digits, `0x6B/0x6D`
  keypad +/-, `0x70-0x7B` F1-F12, `0x91` Scroll Lock, `0xBA-0xC0` and `0xDB-0xDE` the OEM punctuation keys
  (`0xBA` ;, `0xBB` +, `0xBC` ',', `0xBD` -, `0xBE` '.', `0xBF` /, `0xC0` `, `0xDB` [, `0xDC` \, `0xDD` ],
  `0xDE` '), `0x05` = a mouse button used for "M.wheel". The text after the second comma is the help
  label for that layout (`"Left bracket"`, `"Ctl+PgUp"`); an empty label means no help line.
- Command groups by id: 1-74 user commands (help, console, pause, time compression, cameras, stations,
  views), 80-107 free-camera movement, 120-158 periscopes, targeting, hydrophone/radar, silent running,
  snorkel; 160-203 **chief engineer / maneuvers** (speed, rudder, depth, knuckles, decoys);
  250-261 navigator; 300-349 weapons officer (guns, torpedo tubes, TDC, `WP_` helpers); 400-435 watch
  officer (`WA_`, `DGuns_`, `AAGuns_`, crew on deck); 450-469 radio operator (incl. gramophone);
  480-488 sonar operator. Officer root commands: `Maneuver_officer` 150, `Navigation_officer` 250,
  `Weapons_officer` 300, `Watch_officer` 400, `Radio_operator` 450, `Sonar_operator` 480 (their `GoBack`
  returns to the matching station view).
- `Page=<id>,<title>`: the id's top byte is the UI page (0x31 navigation map, 0x32 attack map (TDC), 0x33
  command-room/interior views, 0x34 external cameras, 0x26 attack periscope, 0x27 binoculars, 0x28 UZO,
  0x2B observation periscope, 0x35 captain's log, 0x36 mission orders, 0x37 radio messages, 0x38 deck
  gun, 0x39 flak gun, 0x3A secondary flak guns, 0x67 crew/damage management, 0x20 final page, 0x24 event
  camera, 0x54 / 0x55 network final/spectator pages); the title is an `en_menu.txt` id 3700-3745
  (station titles, e.g. 3740 NAVIGATION MAP, 3742 CREW/DAMAGE MANAGEMENT).
- `Str` ids resolve to the order text: 1010 All stop, 1011-1015 ahead slow/one third/standard/full/flank,
  1016-1019 back slow/standard/full/emergency, 1026/1027 hard to port/starboard, 1030-1035 dive,
  surface, periscope depth, snorkel depth, blow ballast (emergency surface), crash dive, 1042 deploy
  decoys, 1050-1052 target nearest merchant/warship/ship, 1054-1072 gun orders, 2944-2947
  man the deck gun / flak gun / both / watch crew.

## Default bindings (stock English file; `C` = crew order flag)

| Group | Key(s) | Command |
|-------|--------|---------|
| Game | F1 | Help |
| | Scroll Lock | Console |
| | Backspace | Pause_game |
| | Keypad -, + | Time_compr_reduce, Time_compr_increase (normal: unbound) |
| Stations | F2 | Interior_fore_camera (command room); Shift+F2 `Command_room_free_camera` |
| | F3 | Periscope_camera (attack periscope) |
| | F4 | Conning_deck_camera (bridge) |
| | F5 | Navigation_2D_map |
| | F6 | Attack_2D_map (TDC) |
| | F7 | Crew_control |
| | F8 | Mission_order |
| | F9 | Interior_radio_camera (radio room) |
| | F10 | Deckgun_camera |
| | F11 | Cycle_flak_cam |
| | F12 (+Ctrl, +Shift variants) | User_free_camera |
| Tools | U, B, O | UZO_camera, Binocular_camera, Obs_periscope_camera |
| | F, T, G | Flakgun_camera, A01gun_camera, A02gun_camera |
| | H, R, M, K | Toggle_hydrophone_view, Toggle_radar_view, Toggle_radio_messages, Toggle_captain_log |
| | N | Recognition_manual |
| | I | Weapons_mng |
| | `,` / `.` | Camera_on_prev_unit / next_unit |
| | V, `/` | Focus_on_event_cam, Close_event_cam |
| | Tab, mouse wheel | Cam_zoom_cycle, Cam_wheel_zoom |
| | `-`, `+` (main block) | View_to_heading, Heading_to_view |
| Periscopes | PgUp / PgDn (+Ctrl: whole) | Rise_periscope / Lower_periscope |
| | Insert / Delete (+Ctrl) | Rise_obs_periscope / Lower_obs_periscope |
| Targeting | L | Toggle_lock_target |
| | Space | Lock_guns_target (and `Fire_gun`, repeat) |
| Weapons | Enter | Fire_torpedo |
| | Q, W | Open_sel_torpedo_tube, Close_sel_torpedo_tube |
| | Y, Shift+Y, Ctrl+Y | Cycle_torp_tube, Cycle_fore_torp_tube, Cycle_aft_torp_tube |
| Orders (`C`) | ` ~ ` | All_stop |
| | 1 2 3 4 5 | Ahead_slow, one_third, standard, full, flank |
| | 6 7 8 9 | Back_slow, Back_standard, Back_full, Back_emergency |
| | `[` `]` `'` | Rudder hard to port, hard to starboard, amidships |
| | D S P `;` | Dive, Surface, Periscope_depth, Snorkel_depth (key 0xBA; its label says "Comma") |
| | A | Order_maintain_depth |
| | C, E | Crash_dive, Emergency_surface |
| | J | Deploy_decoys |
| | Z, X | Toggle_silent_running, Toggle_snorkel |
| Free camera | arrows, with Shift (fast) / Ctrl (slow look, strafe) | To_left/right/up/down (look), Move_forward/backward, Strafe, Rot_ |
| | keypad 8/2, 4/6, 7/1, 9/3 | move forward/back, rotate left/right, strafe up/down, rotate up/down |
| | Home, End | Strafe_up, Strafe_down |

Unbound (menu-only) stock commands include all officer reports and orders (navigator, weapons,
watch, radio, sonar), tube selection (`Select_tube_1..6`), TDC value setters, torpedo setters,
gramophone control, patrol/contact reports, search patterns, knuckles (`Knuckle_port` ... ids 196-199), silent
running rig/secure, hydrophone volume, sonar ping, radar controls.

## Comparison with the manual and the help overlay (observed in the observer's screenshots of the original (2026-12-11, `notes/observed/ui/stations.md`)
- **Agrees** with `notes/manual/controls.md` for nearly every row: stations F2-F12 (command room, attack periscope,
  bridge, navigation map, TDC, crew/damage, mission orders, radio room, deck gun, flak, free camera),
  tools (U UZO, B binoculars, O observation periscope, F/T/G flak guns, H hydrophone, M messages, K log, N recognition
  manual, I weapons management, J decoys, `,` `.`), attack (Enter fire torpedo, Space deck gun, Q/W tube
  door, Y cycle tubes, L lock, Tab zoom, PgUp/PgDn attack periscope, Insert/Delete observation periscope), time compression
  with keypad -/+, pause on **Backspace**, V and `/` for the event camera, the free-camera movement keys
  and the Shift/Ctrl speed modifiers.
- **Resolves** notes/manual/controls.md inconsistencies: (1) the astern keys are 6 Back slow, 7 Back standard, 8
  Back full, 9 Back emergency (data = the in-game overlay in `notes/observed/ui/stations.md`; there is no "Back one third"
  command, and `[EngineProperties]` has exactly those four back orders); (2) pause is Backspace; Delete
  lowers the observation periscope (the card's diagram reading "Delete = pause" was wrong); (3) the
  snorkel-depth key is the key right of `L` (`0xBA`, `;` on a US layout), matching the overlay.
- **Adds** (not in the manual): Shift+F2 command-room free camera; Ctrl/Shift F12 variants; `-` / `+`
  = view to heading / heading to view; Shift+Y / Ctrl+Y cycle only fore / aft tubes; Home/End strafing;
  `Order_maintain_depth` is a crew order (`C` flag) like the other navigation orders; R is the radar view,
  titled RADIO in the UI (`en_menu.txt` 3723), while the radio room is F9.
- Esc (options) has no entry in this table (handled outside).

## Stock vs OAE vs GWX
- German stock file: same 286 commands, only 8 key lines differ, all for the German keyboard layout: `Heading_to_view` /
  `View_to_heading` move from `0xBB`/`0xBD` to `0xDD`/`0xDB`, `All_stop` from `0xC0` to `0xDC`, rudder hard to
  port/starboard from `0xDB`/`0xDD` to `0xBA`/`0xBB`, `Snorkel_depth` from `0xBA` to `0xC0`, amidships keeps `0xDE`
  with another label; the F1 label reads "F1(GE)". Confirms the key codes are physical OEM keys that
  change with the layout.
- OAE: 296 sections (9 new, `[Cmd309]` removed), 83 differing keys, 39 of them key bindings. New commands:
  `Rise_UZO`, `Lower_whole_UZO` (marked moved to the watch officer), `Maneuver_officer_end`,
  `Navigation_officer_end`, `Weapons_officer_end`, `Watch_officer_end`, `Radio_operator_end`,
  `Sonar_operator_end` (Ctrl+letter, close the officer menu), `Send_weather_report`. Other changes: Ctrl+T
  `Toggle_TDC_autoupdate`, mouse-wheel `Sonar_rotate`/`Radar_rotate`, Shift+O / Ctrl+O whole observation
  periscope, `GoBack` of the interior cameras points to `Command_room_free_camera`, more `MnID`s.
- GWX: 297 sections (9 new: the officer `_end` commands, `Rise_UZO`/`Lower_whole_UZO`, `Request_New_grid`),
  22 key differences, plus `Commands_fr.cfg` and a German file; Ctrl+C `Get_depth_under_sub_keel`.
- **The packs' officer keys** (Confirmed for the bindings, read from the files): both packs put
  Shift (`Cs`) and Ctrl (`Cc`) with one letter on each officer's root command and its `_end`.
  OAE comments them after the key: `Maneuver_officer` Shift+H "open hatches" / `_end` Ctrl+H
  "close hatches", `Navigation_officer` Shift+D "crew on deck" / Ctrl+D "crew off deck",
  `Weapons_officer` Shift+F "raise flags" / Ctrl+F "lower flags", `Watch_officer` Shift+U
  "UZO to bridge" / Ctrl+U "UZO from bridge"; `Radio_operator` Shift+V / Ctrl+V and
  `Sonar_operator` Shift+O / Ctrl+O have no comment. GWX, without comments: `Maneuver_officer`
  D, `Navigation_officer` U, `Weapons_officer` H, `Watch_officer` F, `Radio_operator` V,
  `Sonar_operator` O: the same six letters on the same six commands in another order
  (Likely the same functions by letter; GWX's file gives no meaning). In both packs Shift+O /
  Ctrl+O also sit on `Rise_whole_obs_periscope` / `Lower_whole_obs_periscope`, GWX's Shift+U /
  Ctrl+U on `Rise_UZO` / `Lower_whole_UZO`. OAE's layout has stations-column buttons "DF
  Antenna Up / Down", "Flag Up / Down", "UZO Up / Down", "Radar Up / Down" whose item ids are
  the `MnID`s of those officer commands and of the radar commands. The OAE documentation
  (register, ADR 0020) names Shift/Ctrl+V the D/F aerial up / down.
- **Hydrophone operator** (ids 480–486): OAE binds `Hydrophone_normal_sweep` Shift+S,
  `Follow_nearest_sound_contact` Shift+C, `Follow_nearest_warship_sound_contact` Shift+W;
  stock and GWX bind none (menu only). Their answers are menu strings 4900 "Sweeping!",
  4912 / 4922 the nearest (warship) contact, 4913 / 4923 none, 4919 "Following contact …",
  4920 "… now on Bearing …", 4921 "… lost on Bearing …" (each set; the packs word 4912 and
  4922 a little differently). `Toggle_TDC_autoupdate`: OAE Ctrl+T; GWX's key is commented out;
  stock none.

## Which file and the mouse flags
- The file's language: the settings file the original writes for the player (a `main.cfg`
  in the player's own folder, one captured in the stock set's assets outside `data/`) has
  `[SETTINGS] KeybLanguage=0` beside `TextsLanguage` and `VoicesLanguage`; the packs'
  `data/Cfg/Main.cfg` has only the latter two (all 0). Read as an index in the
  `Localization.cfg` order (0 English, 1 German, 2 French), as the other two (Likely). Files
  per set: stock en, de; OAE en; GWX en, de, fr.
- The free-camera arrow keys are split by the mouse flags: plain Left/Right are `Rot_left` /
  `Rot_right` with `n` (mouse not captured) and `Strafe_left` / `Strafe_right` with `m`
  (captured); Ctrl+Left/Right strafe too. Up/Down are `Move_forward` / `Move_backward` with
  and without Ctrl; the `_fast` commands take Shift. Only free-camera commands carry `m`/`n`
  in all three sets. Key codes `0xB0` / `0xB1` on some movement commands are not keyboard
  keys of the table above (meaning Unknown).
- The periscope station's keys (stock file, Ctxt 1): `Rise_periscope` / `Lower_periscope`
  PgUp / PgDn with `R` (repeat while held), `Rise_whole_periscope` /
  `Lower_whole_periscope` Ctrl+PgUp / Ctrl+PgDn without `R`; `Stop_periscope`,
  `Lock_target`, `Unlock_target` and `Toggle_TDC_autoupdate` have no key;
  `Toggle_lock_target` L. The view's turns are `To_left` / `To_right` / `To_up` /
  `To_down` on the arrows with `R`, their `_fast` on Shift and `_slow` on Ctrl; the file
  gives no rates. Our reading (Likely): a held PgUp / PgDn moves the scope only while held.
- **Observer decision** (the observer, 2026-12-14; changed 2026-12-17: Insert / Delete follow the
  file, `Rise_obs_periscope` / `Lower_obs_periscope`; OpenSH's torpedo speed and periscope stop
  keep them only where a set leaves them unbound): keep PgUp / PgDn as the raise / lower keys; align
  the rest of the periscope station with the stock file: the scope moves while PgUp / PgDn
  is held, the arrows turn and tilt the view at normal, Shift fast and Ctrl slow speed at
  both scopes, `Unlock_target` and `Toggle_TDC_autoupdate` bindable.

## Event, remote and replay cameras
Read 2026-12-14 from the bytes of every set's `Commands_en.cfg`, `data/Library/Cameras.dat`
(its `_Dummy_Cam_*` node names), `data/Menu/menu_1024_768.ini` and `en_menu.txt` (Confirmed
for the facts, the meanings Unknown):
- Event camera: `Activate_event_cam` (id 27, contexts 1 and 10, `Page=0x24000000`, the event
  camera page), `Deactivate_event_cam` (28, contexts 1, 4, 6–10), `Close_event_cam` (29, `/`),
  `Focus_on_event_cam` (30, V), `Try_deactivate_event_cam` (63, contexts 1, 8, 10); no key on
  27, 28 or 63 in any set. No command cycles between events.
- `Remote_camera` (52, context 1, `Page=0x34000000`: the external cameras' page, no title; the
  packs add `GoBack=Command_room_free_camera`); no key in any set. `Camera_on_unit` (49) likewise
  has no key.
- `Replay_camera` (64) is in context 9 (`Replay`) only; `Free_camera` and `User_free_camera`
  are in contexts 1, 2 and 9.
- `Cameras.dat` has no node for an event, remote or replay camera in any set (its cameras:
  the stations, rooms, free cameras, `ObjectView`, `WatchView`, `Museum`).
- The menus have a replay list page (`Page Replay`: a list box, two buttons with strings 1971
  and 4010, the title 1452 "REPLAY", the art `data/menu/data/replay.tga`), an empty
  `Page gui replay`, the entry 1921 "Save Replay" and the messages 1972 "Delete replay?", 2047
  "Overwrite replay?", 3024 / 3025 (saved / failed). Nothing says what a replay records.
- Read 2026-12-15 from the bytes of every set's `menu_1024_768.ini` (Confirmed): no item of
  any page shows 1921 "Save Replay", and no page holds a button leading to `Page Replay`
  (its title 1452 is the only item with that string). OAE keeps stock's page; GWX keeps the
  page's items but without positions or pictures (`Pos`, `Mat` gone), so nothing of it can
  show. All three sets have the strings (GWX writes 4010 "START").

## Commands the dials and pages carry
Read 2026-12-14 (Confirmed for the facts): the value commands without a key in any set are
the `Cmd` of `data/Menu/cfg/Dials.cfg` dials (all sets): `Set_course,Crew` (the gyrocompass
dial), `Set_depth,Crew` (both depth dials), `Set_rudder,Crew`, `Set_speed,Crew`,
`Set_telegraph_by_off,Crew` (the telegraph), `Set_tgt_sel_value` (the notepads' angle on
bow); `Set_telegraph`, `Set_throttle` and `Depth_changing` are on no dial. `Console` has
the layout's `Page Console` (`notes/content/presentation/menu-assets.md`); `Final_page`
names `Page final` (`Page=0x20000000`); `Radio_room_free_camera` and
`Conning_tower_free_camera` have the camera library's `_Dummy_Cam_FreeRadioRoom` /
`_Dummy_Cam_FreeConningTower`; `Watch_view` the page title 3725 "WATCH" and
`_Dummy_Cam_WatchView`; `Camera_on_unit`, `Cam_tight_toggle` and `Choose_destination_point`
nothing beyond their names.

## Open questions
- Which commands are shown in the in-game help pages beyond the navigation page (only that page was
  observed, in the observer's screenshots of 2026-12-11); the use of `Key1..5` secondary bindings; precedence between the arrow-key look and move
  commands (`m`/`n` mouse-capture flags).
- Meaning of the `MnID` hex values (menu item ids 0x3F...).
