# Rendering: periscope masts and eyepiece

## Periscope masts

The boats' attack and observation periscopes rise and lower on the model with the
simulation's periscopes (game side, `opensh/src/world/masts.rs`; data: `notes/formats/dat/unit-assembly.md`,
"Periscope masts", and `notes/formats/sim/objects.md`, `obj_Extensible`). The masts come from the conning tower's
`obj_Extensible` controllers (`opensh_assets::masts::periscope_masts`: `type` 0 attack, 1
observation, the travel `max_height` and the time `ext_time`), shared with the simulation so
the drawn head, the periscope view and the sensors' exposure use the same figures.
`MastRig::of` takes each mast's node subtree with its scene instances (the tube; on OAE/GWX
towers also the rotating sleeve and the pennant line).

- **Source**: `UnitView::periscopes` (every unit; the raised share 0..1 of each mast,
  `sensors::periscope::Mast::extension`), the same share the periscope view and the sensors
  use, moved by the simulation over the mast's `ext_time` sped up to the observed rate
  (`MastSpec::full_time`: stock 7.7 s; GWX attack 12.8 s, observation 6.4 s on the VIIC/II;
  `simulation/sensors.md` Periscopes). A periscope can stop part way (`periscope stop`). AI
  boats' masts move too.
- **Pose**: the model's rest pose is the housed mast (in all three data sets the head sits at
  the top of the tower's standard, at most 0.6 m above the rest of the tower; `real_masts`,
  120 masts at two dates); `World::draw_list` lifts the instances by `share × max_height`
  along the mast node's up axis (the per-node path of the propellers and guns). The one mast
  modelled raised, the OAE/GWX VIIF's (4.6 m above its tower), is housed by lowering it to
  the tower's top (`MastGeometry::drop`; a head over 1.5 m above the rest of its tower counts
  as raised, *our threshold*). A ship broken in two keeps them at rest. Boats whose models
  have no periscope controllers (XIV, XXIII) and the GWX VIIC/41 tower's missing attack mast
  show nothing.
- **Head**: `World::mast_head` gives the drawn head (model space) at the present share: the
  housed head plus `share × max_height`, the same height above the reference point as the
  simulation's `PeriscopeView::head_above_reference`. The periscope stations' camera stands
  there (`View::periscope_eye`, turned with the hull's pose), so the scope looked through
  never stands in its own view: on the VIIC the attack tube is 1.4 m forward of the
  reference point and filled the view ahead while the camera stood above the reference
  point. At the head the tube is below the eye and outside the narrow optic fields (the
  VIIC in all three sets, fore and aft, attack and observation; no subtree is hidden).
- **Train**: the player's masts turn about their own axes (through the head) to where each
  periscope points (`masts::ScopeTurns`, from `View::scope_aim`: each scope its own aim,
  the live one while looked through, else where it was left), 90° to starboard turning the
  head's forward side to starboard; the same in every camera (the scopes' state, not the
  camera's). The pennant line on the attack mast turns with it. AI boats' masts stay at
  their rest train.
- **Waterline**: a model stands on its waterline (`opensh_assets::unit::waterline_lift`,
  `notes/formats/dat/unit-assembly.md` "The waterline"): the type II models came 8.1 m up (keel 4.3 m
  above the water) and the XXI's 1.7–2.4 m; lowered to their hull's wake node, their keels
  reach 3.8 m (II) and 5.7–6.2 m (XXI, `.cfg` `Draft` 6.3 m), and their periscope heads
  4.2–4.8 m above the reference point like the VII/IX's.
- Not moved: the snorkel (only the XXI's model carries one, `obj_Snorkel` with 5 m in 10 s;
  the VII/IX snorkels mount as `SNK` equipment, which OpenSH does not draw, and the
  simulation has no snorkel mast height) and the radar and aerial masts (`obj_Extensible`
  `type` 3 with `max_height` 0: they do not rise).

## Periscope eyepiece

What the periscope stations show besides the 3D view while the scope rises and goes down
(observed in the original stock game,
`notes/observed/handling/periscope-raise.md`; game side `opensh/src/eyepiece.rs`, the page's parts in
`opensh-ui` `hud::scope`, `ui/hud/optics.md`):

- **Under water**: the camera at the drawn head ("Periscope masts") shows the water volume
  ("Under water"): the surface as a band above, the own bow standing up into the view below
  the centre (the casing seen from the head). On top, under the page, about ten small
  bubbles rise through the lens (0.06–0.14 of the lens a second, a little wobble, radius
  0.3–0.9 % of the lens, a pale rim with a highlight) while the head is less than 4 m under
  (`BUBBLE_DEPTH`, *ours*; observed only near the surface).
- **Breaking the surface**: the camera passes the waterline (the split view of "Under
  water"); then, for `WET_SECONDS` (1 s, observed: the waterline over the lens settled and
  cleared over about a second), the lens is milky (a pale veil fading out), runnels of water
  slide down it and a wavy white front runs from the upper third to the bottom, all fading
  out. The time since the head came out is tracked per frame (`Eyepiece::observe`); a still
  of a rising scope (headless) takes it from the head's height over its climb rate.
- **Black and back**: the page's cover slides over the view (`ui/hud/optics.md`, the cover): black
  below 0.3 m of raised travel, open from 0.8 m (`COVER_SHUT`, `COVER_CLEAR`, fitted), so the
  view glows in from the top when raised and darkens from the bottom up when lowered.
- **Reticle**: the stock pages' engine-drawn cross-hair and rulers are drawn over all of it,
  the cover included (`ui/hud/optics.md`).
- The effects are UI commands of `GameHud::present` inside the optic's opening (under the
  circle mask and the page), three procedural textures made once (bubble, runnels, front).
- **Still sequence** (`tools/local/game/scope/raise/`, a local helper renders the attack
  periscope headless every 0.2 s while raising 4 s and lowering 5 s as observed, stock VIIC
  settled 150 s at periscope depth, calm): black to 0.6 s (observed 0.4 s), the glow from the
  top at 0.8 s, under water with the bow and bubbles from 1.0 s, the surface broken at 3.4 s
  (observed 2.4 s: our boat settles at about 12 m on the gauge against the observed 11.3, so
  the head has about 0.65 m more to rise), the lens clearing to 4.4 s; lowered from 2.6 m,
  under water from 0.8 s (observed 1.4 s, the same depth difference), darkening from the
  bottom at 3.2 s, black from 3.4 s (observed 2.8–3.2 s and 3.4 s). Differences left: our
  water is darker and bluer than the original's green-blue, the own bow is lit pale grey
  where the original's is a dark shape, the sky at the crossing is overexposed white, and
  the reticle's `10` labels and bearing strip keep the layout's green where the original's
  are dark.
