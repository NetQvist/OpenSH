# Rendering: periscope masts and eyepiece

## Periscope masts

The boats' attack and observation periscopes rise and lower on the model with the
simulation's periscopes (game side, `opensh/src/world/masts.rs`). The masts come from the conning tower's
`obj_Extensible` controllers (`opensh_assets::masts::periscope_masts`: `type` 0 attack, 1
observation, the travel `max_height` and the time `ext_time`), shared with the simulation so
the drawn head, the periscope view and the sensors' exposure use the same figures.
`MastRig::of` takes each mast's node subtree with its scene instances (the tube; on OAE/GWX
towers also the rotating sleeve and the pennant line).

- **Source**: `UnitView::periscopes` (every unit; the raised share 0..1 of each mast,
  `sensors::periscope::Mast::extension`), the same share the periscope view and the sensors
  use, moved by the simulation over the mast's `ext_time` ÷ (1 − its damage)
  (`MastSpec::full_time_at`: undamaged stock 10 s; GWX attack 16.7 s, observation 8.3 s on
  the VIIC/II; `simulation/sensors-periscopes-acoustic.md` Periscopes). A periscope can stop
  part way (`periscope stop`). AI boats' masts move too.
- **Destroyed masts**: a mast with no hit points left drops to housed in the same tick
  (`UnitView::masts_destroyed`, from `sensors::periscope::Mast::destroyed`) and is not drawn:
  `masts::MastStates` carries the shares and the flags, and the mast's whole subtree (tube,
  head, sleeve, the pennant line riding on it) is shrunk to a point, so the instance indices
  stay valid for the later per-node passes. Repaired back to some hit points, it is drawn
  again. Every unit's masts, the player's and the AI boats'.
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
- **Waterline**: a model stands on its waterline (`opensh_assets::unit::waterline_lift`):
  the type II models came 8.1 m up (keel 4.3 m
  above the water) and the XXI's 1.7–2.4 m; lowered to their hull's wake node, their keels
  reach 3.8 m (II) and 5.7–6.2 m (XXI, `.cfg` `Draft` 6.3 m), and their periscope heads
  4.2–4.8 m above the reference point like the VII/IX's.
- Not moved: the snorkel (only the XXI's model carries one, `obj_Snorkel` with 5 m in 10 s;
  the VII/IX snorkels mount as `SNK` equipment, which OpenSH does not draw, and the
  simulation has no snorkel mast height) and the radar and aerial masts (`obj_Extensible`
  `type` 3 with `max_height` 0: they do not rise).

## Periscope eyepiece

What the periscope stations show besides the 3D view while the scope rises and goes down
(game side `src/crates/opensh-hud/src/eyepiece.rs`, the page's parts in
`opensh-ui` `hud::scope`, `ui/hud/optics.md`):

- **Under water**: the camera at the drawn head ("Periscope masts") shows the water volume
  ("Under water"): the surface as a band above, the own bow standing up into the view below
  the centre (the casing seen from the head). The bubbles in the view are the hull's own,
  rising in the water off the casing and the tower (the data's generators,
  `propeller-wash.md`, "Hull bubbles"); nothing is drawn on the lens (flat rings over the
  optic read as marks on the glass).
- **Breaking the surface**: the camera passes the waterline (the split view of "Under
  water"); then, for `WET_SECONDS` (1 s, *tuning*: the waterline over the lens settles and
  clears over about a second), the lens is milky (a pale veil fading out), runnels of water
  slide down it and a wavy white front runs from the upper third to the bottom, all fading
  out. The time since the head came out is tracked per frame (`Eyepiece::observe`); a still
  of a rising scope (headless) takes it from the head's height over its climb rate.
- **Black and back**: the page's cover slides over the view (`ui/hud/optics.md`, the cover): black
  below 0.3 m of raised travel, open from 0.8 m (`COVER_SHUT`, `COVER_CLEAR`, fitted), so the
  view glows in from the top when raised and darkens from the bottom up when lowered.
- **Reticle**: the stock pages' engine-drawn cross-hair and rulers are drawn over all of it,
  the cover included (`ui/hud/optics.md`).
- The effects are UI commands of `GameHud::present` inside the optic's opening (under the
  circle mask and the page), two procedural textures made once (runnels, front).
- **Still sequence** (`tools/local/game/scope/raise/`, a local helper renders the attack
  periscope headless every 0.2 s while raising and lowering, stock VIIC settled 150 s at
  periscope depth, calm): black, the glow from the top, under water with the bow and
  bubbles, the surface broken, the lens clearing; lowered, under water, darkening from the
  bottom, black. The head rises at the data's 0.5 m/s (5 m in 10 s), and our boat settles
  at about 12 m on the gauge, so the surface breaks later than the observed look's 2.4 s
  (black 0.4 s; lowered: under water 1.4 s, darkening 2.8–3.2 s, black 3.4 s); the
  sequence's own timings at this rate are still to be rendered. Differences left against
  the intended look: our water is darker and bluer than the intended green-blue, the own bow
  is lit pale grey where it should be a dark shape, the sky at the crossing is overexposed
  white, and the reticle's `10` labels and bearing strip keep the layout's green where they
  should be dark.
