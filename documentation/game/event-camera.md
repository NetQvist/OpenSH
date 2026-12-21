# Game: event and remote cameras

### Event camera (`opensh_hud::event_cam`)
The module and its files (`shake`, `shots`, `window`) are under `src/crates/opensh-hud/src/event_cam/`; the per-frame wiring stays in the game crate (`Scene3d::update_event_cam` in `opensh/src/window/scene/compose.rs` renders the secondary view and fills `EventCamHud`, which `opensh_hud::game_hud::GameHud` draws).
A picture-in-picture window at the bottom left following the player's torpedo, and one
torpedo icon per own torpedo in the water at the top left.
- **When.** A launch by the player opens it on the new torpedo (the newest is followed).
  When the followed torpedo ends it moves to the newest one still running or closes: a
  hit is watched for `HIT_LINGER_S` = 5 s first (*guess*), a dud, premature detonation,
  end of run or a torpedo vanishing from the snapshot closes at once. The layout's close
  button (or `/`) closes it until the next launch; the icons stay while torpedoes run.
  Switched by the `EventCamera` video option and the `NoEventCamera` realism setting
  (icons off too). Only with the station HUD; the text HUD shows nothing.
- **Fallback camera** (without the data file; *guesses*): first the launch shot, 0–2.25 s,
  fixed in the boat's frame ahead of and below the tube mouth along the torpedo's launch
  course (`LAUNCH_EYE`: 11 m ahead, 3 m to starboard, 3 m down) looking back at a point
  4 m behind the mouth (`LAUNCH_LOOK`), so the hull end, the puff and the torpedo coming
  towards the camera and passing it show (bow and stern tubes alike; the mouth is taken
  from the torpedo's first position relative to the boat, `Mouth`); then shots in the
  torpedo's frame — 2.25–7 s ahead and above looking back along it (6 m ahead, 2.5 m to
  port, 2 m up: warhead nearest, the bubbles and the boat behind it), then the side (11 m
  off) — kept 1 m under the local wave height while submerged; the hit from 28 m back,
  14 m off and 5 m above the sea, looking 6 m above the impact. Vertical field 55°.
- **Data shots** (`event_cam::script`, `event_cam::play`; the set's `data/Library/EventCamera.dat`, the same in all sets): each event has a camera path and a target path of waypoints in the subject's frame
  (the 10 m unit, converted at load), with the data's priority, same-priority cut and life time. A higher priority cuts the
  running shot, an equal one only when the new event's `IntrSamePrio` is set, the same event on the same subject does not restart;
  a shot ends at its life, a run shot also when its torpedo ends. The camera follows the segment speeds (m/s) on Hermite curves,
  holds at a speed-0 end, and looks at the target path's point (*Likely* readings, `open-values/weapons.md`).
  A shot whose `LifeTime` is 0 (or missing) has no time limit (`script::life_of`, *ours*; it ends by its own gate or the event range; no shot of any set has 0).
  A shot ends at once when the player's boat is farther than the event range from its subject or its look-at point
  (`out_of_range`), and a shot that would be out of it does not start (the running shot keeps the picture). The event range is the gameplay range less 2,000 m
  (`event_range`, `EVENT_RANGE_MARGIN_M`, *reference*); OpenSH has no gameplay range setting, so its 6,000 m default
  stands for it (`GAMEPLAY_RANGE_DEFAULT_M`, *reference*): `EVENT_RANGE_M` 4,000 m.
  The gates (pure functions of positions in `event_cam::play`, fed from the published snapshots and events):
  - *Torpedo launch*: the player's launch (`Torpedo_Launch_Left/Right` by the tube's side, on the boat in the launch
    course's frame); 2.25 s later the run shot (`Torpedo_Cruise` on the torpedo; the observed cut, `CRUISE_AFTER_S`).
  - *Launch shake*: during the launch shots, the torpedo passing strictly within 6 m of the camera
    (`LAUNCH_SHAKE_NEAR_M`) starts a small shake, 0.04 rad at 3 Hz for 3 s (`LAUNCH_SHAKE`, *reference*; the amplitude
    read as radians as the impact shake's), a triangle wave as below; the fallback launch shot takes it too (the
    check sees the camera over a calm sea).
  - *Target pass* (`target_pass`): the aimed ship is the ship the TDC was locked on at the launch tick (carried by
    the launch event, `SimEventKind::TorpedoFired::aimed`). When a player's torpedo first comes strictly within 200 m of her reference point (`TARGET_PASS_M`,
    *reference*), `Torpedo_Target_Left` starts on the torpedo (the shot's subject, *ours*), once per torpedo; on her starboard side (the sign of
    the torpedo's position across her length axis) the shot is mirrored across the torpedo's length axis (the data
    holds the left-hand shot only; *ours*). It ends with its life or when the torpedo ends.
  - *Impact view* (`impact_view`): a torpedo ending with a blast (a hit, or an early detonation, *ours*) strictly within
    200 m of its aimed ship (`IMPACT_VIEW_M`, *reference*) shows one of the four impact shots on her: front or back
    by the sign of the end point along her length axis, left or right by its sign across, with the
    `[TorpedoImpact]` shake and blur. A torpedo ending farther from her (a hit on another ship), or one fired without
    a lock, shows no impact view.
  - *Sinking* (`sink_shot_due`): a ship or boat lost within the event range starts `Ship_Sink` once her reference
    point is more than 7 m below the calm sea (`SINK_SHOT_DEPTH_M`, *reference*), however long that takes; raised
    once (a running shot of higher priority keeps the picture).
  - *Depth charge* (`near_charges`): a charge in the water coming strictly within 55 m of the player's boat
    (`CHARGE_NEAR_M`, *reference*) starts `Depth_Charge`, fixed where the charge is, in the boat's heading; once per
    charge (a charge is the same from one snapshot to the next within 3 m across, `CHARGE_SAME_M`, *ours*: the
    snapshot names no charges). An escort's launch starts the separate `Depth_Charges_Launch` on the escort.
  - *Aircraft*: an aircraft attacking the player's boat starts `Plane_Cruise`. An aircraft shot down while above
    the water starts `Plane_Damaged` (the plane's explosion: the data's nearest shot, *ours*; one already in the sea raises nothing), which ends 4 s
    after the plane reaches the sea (`PLANE_END_AFTER_SEA_S`, *reference*). `Plane_Fire_Bomb` starts once per attack
    when the attacked unit lies within the store's reach and within 15 degrees of the aircraft's heading
    (`plane_firing`, `PLANE_FIRING_CONE_DEG`, *reference*); the reach is where a store let go now comes down, level
    flight without drag (`store_reach`, *ours*: the snapshot carries no store ranges), and a store let go before the
    gate saw it (an aircraft torpedo's longer run) raises it too.
  - *End of mission*: a failed or lost mission (the end shots, by whether the boat is dived below 3 m).
  Without the file the torpedo-only shots described next run as before (and the hit lingers `HIT_LINGER_S`).
- **Window.** `Page event camera` drawn from the layout with OpenSH's HUD placement (group
  `Event cam`, its `Border` and `Close`, found by name once per followed torpedo:
  `EventCam::window`, `WindowNodes`) on the HUD page's canvas (`UiTree::set_canvas`;
  the layout's one canvas, `ui/pipeline.md`, "Canvas per layout": the mods laid the page out
  for their 1920x1080 HUD, and on 768 lines OAE's frame and button would run off the top). The picture fills the frame art's
  rectangle: stock stretches `EvCamB.tga` over the `Border` = the group (228x150); the
  mods draw a larger frame 1:1 from the crop (OAE 340x255 texels of a 363x258 item, GWX
  356x265, of which the frame's art covers 354x264: the picture ends with the art,
  `TextureStore::art_bounds`; both above the stock-sized group, which keeps 228x150; a `Cam Area` item of
  180x175 has no material and is not used). The frame's transparent opening is 8–9
  texels inside the crop in all three sets, so its edge covers the picture's rim. The
  picture is the renderer's secondary view (`documentation/rendering/secondary-view.md`) at that rectangle's pixel size (so its aspect), drawn under the border and over
  the HUD. Indoors, or with the own boat hidden in a first-person view,
  the view gets the outdoor world's draw list and lighting: the units, the mines, nets
  and survivors, the land sites and the land (`window/scene.rs`, `draw_unhidden`).
- **Icons.** On the optics pages (periscopes, UZO) the layout's own `Launched torp` icons
  show (`documentation/ui/hud/strip.md`; on stock where the layout showed the icon, OAE moves
  them to canvas 285,18); the event camera's icons are drawn only on other stations. They
  are a row of the weapons screen's torpedo sprite sheet (`Gui/Layout/tmstor00.tga`,
  rows as high as the layout's items on the sheet crop it: 0.0742 of its height in stock, `event_cam::icon_row`;
  crops reaching the sheet's foot, height 1, such as the optics' `Torp1..6`, are no row and
  are skipped, or each icon would be the whole sheet): the first row (silvery,
  blue-green warhead) for steam torpedoes and the yellowish third row
  for electric ones (*guess*), drawn 1:1 at 768 lines with the row's corner at 54,5, the
  next ones 12 px lower (*guess*). The HUD's black `torpsh.tga` is the
  sprites' shadow, not the icon.
- **Mods.** OAE and GWX rebuild the page: OAE puts the window at the left a fifth of the
  way down (canvas 2,197), GWX at the bottom left (9,748), each with the close button in
  the frame's top right (GWX also a `Full screen` button, not bound). Read from the
  layout's bytes; the mods' window is still to check in play.
- The external view's next-unit keys (`,` `.`) skip torpedoes.
- **Focus** (the data's `Focus_on_event_cam`, V in all sets): V puts the picture over the
  whole screen, without
  the frame and its button (`EventCam::toggle_focus`, `WindowLayout::full_screen`); V again
  gives the window back, `/` closes it; the focus ends with the window (the next launch
  opens the small window). Nothing while the window is closed; at the gun stations V stays
  the next ammunition. The enlarged view is *ours*: the
  whole screen.
- **Commands without a key** (in every set's key table, bindable on the controls page):
  `Activate_event_cam` opens the window on the newest torpedo still running, and while it
  follows one steps it to the next older one, wrapping (`EventCam::activate`; *ours*: the
  data has no command to cycle
  events); `Deactivate_event_cam` and `Try_deactivate_event_cam` close it as `/` does.
- **Impact shake and blur** (`EventCam::set_impact`, `ImpactShake`): the data's
  `data/Cfg/EventCamera.cfg` `[TorpedoImpact]` (the same in every set): for
  `ShakeDuration` (2 s) after the hit the look swings by `ShakeMagnitude` (0.02, read as
  radians) at `ShakeFrequency` (30 Hz): a triangle wave (`shake::triangle`) with a seeded
  weight per axis, 0.5 to 1 either way for yaw and pitch (`Shake::weights`, seeded by the
  shot's start time and torpedo; the sizes *ours*), fading linearly (*ours*). The blur is
  `BlurIntensity / BlurDuration × time left`, clamped to 0..1 (*reference*), of the main
  blur effect's strength: `data/Cfg/Effects.cfg` `[BlurEffect] MaxBlurMipMap` (4 in every
  set) read as a radius of 2^4 = 16 px (*ours*), so 0.16 px at the hit with the data's 0.01,
  fading to nothing over `BlurDuration` (1 s) (`ImpactShake::blur_strength`, `blur_px`;
  `SecondaryView::blur`, the tonemap's scene blur). A set without the files keeps the shot
  steady (no `EventCamera.cfg`) or sharp (no `[BlurEffect]`).
- Not done: the trail's look under water.

### Remote camera (`remote_cam.rs`)
The data's `Remote_camera` (every set: no key, the external cameras' page `0x34`; the
camera library has no camera for it) read as a full-screen camera riding one of the
player's weapons in flight (`ViewMode::Remote`, *ours*).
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
camera dummy in any set; what it shows is *ours*. In a
replay played back (`game/replays.md`, opt-in recording) it puts the ship camera on the next
ship or boat afloat: the player's boat first, then the others in id order, round again
(`replay::next_watched`); outside a playback it does nothing (`KeyOp::ReplayCamera`). A
playback is watched freely, so no realism switch bars it; any ordinary camera works too.
The controls page binds it.
- Tests: `replay.rs` (`the_replay_camera_goes_round_the_ships_from_the_player`).
- Tests: `opensh-hud/src/event_cam/tests.rs` (open on launch, close at the end, a hit lingers, newest and
  fallback, close button and option, the focus, others' launches ignored, the launch shot ahead of
  the mouth looking back, shots around the torpedo under water; each gate just inside and outside
  its threshold: target pass and its side, the impact views, the 7 m sink, the 55 m charge, the
  plane's 15 degree cone and reach, the event range; the target-pass shot mirrored, no impact view
  away from the aimed ship, the run shot ending beyond the range, a far shot not cutting a near one, the plane explosion's 4 s, the
  launch shake's start, size and length, the triangle wave, the blur over time, a 0 life); `real_eventcam::real_eventcam_layout` (`tests/it`): the picture's rectangle
  per set at its canvas size, on screen with the button in its top right and the frame's
  aspect at 4:3, 16:9 and an ultra-wide screen.
