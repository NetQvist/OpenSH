# Game: event and remote cameras

### Event camera (`opensh_hud::event_cam`)
The module and its files (`shake`, `shots`, `window`) are under `src/crates/opensh-hud/src/event_cam/`; the per-frame wiring stays in the game crate (`Scene3d::update_event_cam` in `opensh/src/window/scene/compose.rs` renders the secondary view and fills `EventCamHud`, which `opensh_hud::game_hud::GameHud` draws).
A picture-in-picture window at the bottom left following the player's torpedo, and one
torpedo icon per own torpedo in the water at the top left. Observed in the
original stock game (`notes/observed/combat/torpedo-camera.md`, `notes/observed/combat/sinking.md`).
- **When.** A launch by the player opens it on the new torpedo (the newest is followed).
  When the followed torpedo ends it moves to the newest one still running or closes: a
  hit is watched for `HIT_LINGER_S` = 5 s first (*guess*), a dud, premature detonation,
  end of run or a torpedo vanishing from the snapshot closes at once. The layout's close
  button (or `/`) closes it until the next launch; the icons stay while torpedoes run.
  Switched by the `EventCamera` video option and the `NoEventCamera` realism setting
  (icons off too). Only with the original HUD; the text HUD shows nothing.
- **Fallback camera** (without the data file; *guesses* fitted to the observed shots): first the launch shot, 0–2.25 s,
  fixed in the boat's frame ahead of and below the tube mouth along the torpedo's launch
  course (`LAUNCH_EYE`: 11 m ahead, 3 m to starboard, 3 m down) looking back at a point
  4 m behind the mouth (`LAUNCH_LOOK`), so the hull end, the puff and the torpedo coming
  towards the camera and passing it show (bow and stern tubes alike; the mouth is taken
  from the torpedo's first position relative to the boat, `Mouth`); then shots in the
  torpedo's frame — 2.25–7 s ahead and above looking back along it (6 m ahead, 2.5 m to
  port, 2 m up: warhead nearest, the bubbles and the boat behind it), then the side (11 m
  off) — kept 1 m under the local wave height while submerged; the hit from 28 m back,
  14 m off and 5 m above the sea, looking 6 m above the impact. Vertical field 55°.
- **Data shots** (`event_cam::script`, `event_cam::play`; the set's `data/Library/EventCamera.dat`, the same in all sets, layout in
  `notes/formats/dat/event-camera.md`): each event has a camera path and a target path of waypoints in the subject's frame
  (the 10 m unit, converted at load), with the data's priority, same-priority cut and life time. A higher priority cuts the
  running shot, an equal one only when the new event's `IntrSamePrio` is set, the same event on the same subject does not restart;
  a shot ends at its life, a run shot also when its torpedo ends. The camera follows the segment speeds (m/s) on Hermite curves,
  holds at a speed-0 end, and looks at the target path's point (*Likely* readings, `open-values/weapons.md`).
  Events raised by the engine: the player's torpedo launch (`Torpedo_Launch_Left/Right` by the tube's side, on the boat in the
  launch course's frame), 2.25 s later the run shot (`Torpedo_Cruise` on the torpedo), the player's torpedo hit (the four
  impact shots by front/back and side of the hit point in the ship's frame, with the `[TorpedoImpact]` shake and blur), a ship or
  boat sinking (the shot starts once the hull's reference point is a little under the sea, `SINK_SHOT_DEPTH_SHARE` 2 % of her length, at least 2 m, *guess*, or 240 s after the loss at the latest; twoteam/behaviour_spec_two_team.md 7.5 (A)), an escort's depth charge launch and a charge's detonation, an aircraft hit, dropping a store or attacking the
  player's boat, and a failed or lost mission (the end shots, by whether the boat is dived). Other units' events show only within
  `EVENT_RANGE_M` (4 km, *guess*) of the player. `Torpedo_Target_Left` is not raised. Without the file the torpedo-only shots
  described next run as before (and the hit lingers `HIT_LINGER_S`).
- **Window.** `Page event camera` drawn from the layout with OpenSH's HUD placement (group
  `Event cam`, its `Border` and `Close`, found by name once per followed torpedo:
  `EventCam::window`, `WindowNodes`) on the HUD page's canvas (`UiTree::set_canvas`:
  the mods rebuilt the page for their 1920x1080 HUD without a wide item; on 768 lines
  OAE's frame and button would run off the top). The picture fills the frame art's
  rectangle: stock stretches `EvCamB.tga` over the `Border` = the group (228x150); the
  mods draw a larger frame 1:1 from the crop (OAE 340x255 texels of a 363x258 item, GWX
  356x265, both above the stock-sized group, which keeps 228x150; a `Cam Area` item of
  180x175 has no material and is not used). The frame's transparent opening is 8–9
  texels inside the crop in all three sets, so its edge covers the picture's rim. The
  picture is the renderer's secondary view (`documentation/rendering/secondary-view.md`) at that rectangle's pixel size (so its aspect), drawn under the border and over
  the HUD. Indoors, or with the own boat hidden in a first-person view,
  the view gets the outdoor world's draw list and lighting: the units, the mines, nets
  and survivors, the land sites and the land (`window/scene.rs`, `draw_unhidden`).
- **Icons.** On the optics pages (periscopes, UZO) the layout's own `Launched torp` icons
  show (`documentation/ui/hud/strip.md`; on stock where the original showed the icon, OAE moves
  them to canvas 285,18); the event camera's icons are drawn only on other stations. They
  are a row of the weapons screen's torpedo sprite sheet (`Gui/Layout/tmstor00.tga`,
  rows as high as the layout's items on the sheet crop it: 0.0742 of its height in stock, `event_cam::icon_row`;
  crops reaching the sheet's foot, height 1, such as the optics' `Torp1..6`, are no row and
  are skipped, or each icon would be the whole sheet): the first row (silvery,
  blue-green warhead) for steam torpedoes — the observed icon — and the yellowish third row
  for electric ones (*guess*), drawn 1:1 at 768 lines with the row's corner at 54,5, the
  next ones 12 px lower (*guess*: one icon observed). The HUD's black `torpsh.tga` is the
  sprites' shadow, not the icon.
- **Mods.** OAE and GWX rebuild the page: OAE puts the window at the left a fifth of the
  way down (canvas 2,197), GWX at the bottom left (9,748), each with the close button in
  the frame's top right (GWX also a `Full screen` button, not bound). Read from the
  layout's bytes; the mods' window was not observed in the original.
- The external view's next-unit keys (`,` `.`) skip torpedoes (observed).
- **Focus** (the data's `Focus_on_event_cam`, V in all sets; the packs' documents:
  "Maximise/minimise event camera view"): V puts the picture over the whole screen, without
  the frame and its button (`EventCam::toggle_focus`, `WindowLayout::full_screen`); V again
  gives the window back, `/` closes it; the focus ends with the window (the next launch
  opens the small window). Nothing while the window is closed; at the gun stations V stays
  the next ammunition. How the original's enlarged view looks is not observed (*ours*: the
  whole screen).
- **Commands without a key** (in every set's key table, bindable on the controls page):
  `Activate_event_cam` opens the window on the newest torpedo still running, and while it
  follows one steps it to the next older one, wrapping (`EventCam::activate`; *ours*: how
  the original uses the command was not observed; the data has no command to cycle
  events); `Deactivate_event_cam` and `Try_deactivate_event_cam` close it as `/` does.
- **Impact shake and blur** (`EventCam::set_impact`, `ImpactShake`): the data's
  `data/Cfg/EventCamera.cfg` `[TorpedoImpact]` (the same in every set): for
  `ShakeDuration` (2 s) after the hit the look swings by `ShakeMagnitude` (0.02, read as
  radians) at `ShakeFrequency` (30 Hz), two out-of-step sines fading linearly (*our shape*);
  for `BlurDuration` (1 s) the picture is blurred by `BlurIntensity` (0.01, read as a share
  of the picture's width: 4 px in a 400 px window), fading linearly (`SecondaryView::blur`,
  the tonemap's scene blur). A set without the file keeps the shot steady and sharp.
- Not done: the trail's look under water.

### Remote camera (`remote_cam.rs`)
The data's `Remote_camera` (every set: no key, the external cameras' page `0x34`; the
camera library has no camera for it) read as a full-screen camera riding one of the
player's weapons in flight (`ViewMode::Remote`, *ours*: not observed in the original).
- **Start.** The command (bind it on the controls page) puts the camera on the newest
  weapon in flight: a running torpedo of the player's or a round of the boat's guns. With
  nothing in flight nothing happens. Barred by the realism setting "No external view" (a
  camera away from the boat): the command does nothing, and the setting turning on ends it.
- **Shots** (*ours*): behind a torpedo 9 m back and 1.2 m up, looking 14 m ahead of it,
  kept 1 m under the local surface while it runs submerged (as the event camera); behind
  a round 14 m back and 2 m up, looking 60 m ahead along its path (the drawn path: straight
  over the ground, gravity bending it through both ends, `remote_cam::round_at`). Field of
  view: the outside cameras' (the Graphics page).
- **Ends.** A torpedo hit shows the event camera's hit shot for its 5 s; a round's fall is
  shown for 2.5 s from 70 m behind its track and 18 m above the sea (*ours*); a dud, end of
  run or a torpedo vanishing moves on at once. Then the newest weapon still in flight, else
  the camera shown before the remote one.
- **Keys.** `,` / `.` step to the previous / next weapon in flight (launch order, wrapping).
  A station key leaves it as any camera; the HUD is the free camera's station's.
- A view only: it reads the published snapshot, the frame's poses and the combat view.
- Headless: `--view remote` rides the newest weapon through the run and renders its shot
  (the orbit when nothing is in flight).
- Tests: `remote_cam.rs` (behind a torpedo under the surface, nothing in flight, a hit
  shown then given up, a round followed to its fall and stepping between rounds, the round's
  path); `real_remote_cam` (`tests/it`): a fired torpedo followed to its hit on real data.

### Replay camera
The data's `Replay_camera` belongs to the `Replay` key context only and has no key, page or
camera dummy in any set (`notes/content/rules/commands.md`); what it shows is *ours*. In a
replay played back (`game/replays.md`, opt-in recording) it puts the ship camera on the next
ship or boat afloat: the player's boat first, then the others in id order, round again
(`replay::next_watched`); outside a playback it does nothing (`KeyOp::ReplayCamera`). A
playback is watched freely, so no realism switch bars it; any ordinary camera works too.
The controls page binds it.
- Tests: `replay.rs` (`the_replay_camera_goes_round_the_ships_from_the_player`).
- Tests: `opensh-hud/src/event_cam/tests.rs` (open on launch, close at the end, a hit lingers, newest and
  fallback, close button and option, the focus, others' launches ignored, the launch shot ahead of
  the mouth looking back, shots around the torpedo under water); `real_eventcam::real_eventcam_layout` (`tests/it`): the picture's rectangle
  per set at its canvas size, on screen with the button in its top right and the frame's
  aspect at 4:3, 16:9 and an ultra-wide screen.
