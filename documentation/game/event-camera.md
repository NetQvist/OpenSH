# Game: event camera

### Event camera (`event_cam.rs`)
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
- **Camera** (*guesses* fitted to the observed shots): first the launch shot, 0–2.25 s,
  fixed in the boat's frame ahead of and below the tube mouth along the torpedo's launch
  course (`LAUNCH_EYE`: 11 m ahead, 3 m to starboard, 3 m down) looking back at a point
  4 m behind the mouth (`LAUNCH_LOOK`), so the hull end, the puff and the torpedo coming
  towards the camera and passing it show (bow and stern tubes alike; the mouth is taken
  from the torpedo's first position relative to the boat, `Mouth`); then shots in the
  torpedo's frame — 2.25–7 s ahead and above looking back along it (6 m ahead, 2.5 m to
  port, 2 m up: warhead nearest, the bubbles and the boat behind it), then the side (11 m
  off) — kept 1 m under the local wave height while submerged; the hit from 28 m back,
  14 m off and 5 m above the sea, looking 6 m above the impact. Vertical field 55°.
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
  picture is the renderer's secondary view (`documentation/rendering/frame.md`, "Secondary
  view") at that rectangle's pixel size (so its aspect), drawn under the border and over
  the HUD. Indoors, or with the own boat hidden in a first-person view,
  the view gets the outdoor world's draw list and lighting: the units, the mines, nets
  and survivors, the land sites and the land (`window/scene.rs`, `draw_unhidden`).
- **Icons.** On the optics pages (periscopes, UZO) the layout's own `Launched torp` icons
  show (`documentation/ui/hud.md`; on stock where the original showed the icon, OAE moves
  them to canvas 285,18); the event camera's icons are drawn only on other stations. They
  are a row of the weapons screen's torpedo sprite sheet (`Gui/Layout/tmstor00.tga`,
  rows of 0.0742 of its height as the layout's torpedo items crop it): the first row (silvery,
  blue-green warhead) for steam torpedoes — the observed icon — and the yellowish third row
  for electric ones (*guess*), drawn 1:1 at 768 lines with the row's corner at 54,5, the
  next ones 12 px lower (*guess*: one icon observed). The HUD's black `torpsh.tga` is the
  sprites' shadow, not the icon.
- **Mods.** OAE and GWX rebuild the page: OAE puts the window at the left a fifth of the
  way down (canvas 2,197), GWX at the bottom left (9,748), each with the close button in
  the frame's top right (GWX also a `Full screen` button, not bound). Read from the
  layout's bytes; the mods' window was not observed in the original.
- The external view's next-unit keys (`,` `.`) skip torpedoes (observed).
- Not done: the manual's V key (enlarge the window; the gun station uses V), the
  `EventCamera.cfg` impact shake and blur, the trail's look under water.
- Tests: `event_cam.rs` (open on launch, close at the end, a hit lingers, newest and
  fallback, close button and option, others' launches ignored, the launch shot ahead of
  the mouth looking back, shots around the torpedo under water); `real_eventcam::real_eventcam_layout` (`tests/it`): the picture's rectangle
  per set at its canvas size, on screen with the button in its top right and the frame's
  aspect at 4:3, 16:9 and an ultra-wide screen.
