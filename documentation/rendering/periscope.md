# Rendering: periscope and snorkel masts, eyepiece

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
- Not moved: the radar and aerial masts (`obj_Extensible` `type` 3 with `max_height` 0:
  they do not rise).

## Snorkel mast

The snorkel moves on the model with the simulation's snorkel level (game side,
`opensh/src/world/masts.rs`; the level and its rules: `simulation/depth/snorkel-mast.md`).

- **Mount**: the `SNK` point is mounted like any other equipment by its dates
  (`opensh_assets::unit`): the VII and IX carry the casing's cover there until the
  snorkel's date, then the snorkel lying along the casing (stock from 1943-07, OAE from
  1944-03, GWX from 1944-01 on the VIIC). A career boat's point follows her fit instead
  (the snorkel bought or the cover, `moving-parts.md`, "Fitted conning tower"). The XXI's
  snorkel is part of her own model.
- **Mast**: the model's `obj_Snorkel` (`opensh_assets::masts::snorkel_mast`, shared with
  the simulation): its node subtree, its kind (*reference*: upright when its node's up axis
  has an upward component above 0.9, else hinged), its foot (the node's origin) and its
  reach along its axis. `MastRig::of` gives it a rig beside the periscopes
  (`RigMast::Snorkel`).
- **Pose** (`SnorkelGeometry::transform`): at level 0 the rest pose; a vertical mast (the
  XXI's) lifted `level × max_height` along its axis (5 m); a hinged one (the VII's and IX's)
  turned `level × (90° − stowed angle)` about the horizontal axis through its foot that
  swings its axis up, so it stands upright over its foot fully raised (its head at the
  raised height the simulation's snorkel line uses: stock VIIC 7.79 m, IXC 9.87 m above the
  model's waterline). It does not turn with the scopes.
- **Source**: `UnitView::snorkel` (the level, every unit; moved by the simulation over
  `ext_time` ÷ (1 − damage), 10 s whole) and `UnitView::snorkel_destroyed`: a destroyed
  snorkel is shrunk to a point with its subtree like a destroyed periscope.
- **Per boat and set** (1944-06-01; `opensh/tests/it/real_masts.rs`): the XXI vertical in
  all three sets; hinged: stock VIIB, VIIC, IXB, IXC, IXD2; OAE VIIC, VIIC/41, VIIF, IXB,
  IXC, IXD2; GWX VIIC/41 and VIIF. GWX's VIIC and IX mount snorkel equipment with no
  `obj_Snorkel`: it is drawn lying along the casing and does not move.
- The snorkel's wake feather (`effects/wake-wash-and-cost.md`, "Mast feathers") stands at
  its head as drawn: lifted or swung up by the level (`WaterlineMast::head_at`,
  `MastRaise::Snorkel`), none once destroyed.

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
- **Lens drops and dip blur**: in the 3D view under the page, each periscope's library
  camera's `CameraEffects` (`rendering/storm.md`, "Lens droplets"): breaking the surface
  leaves drops on the lens at full strength, running off over its `DropsDuration` (stock 4 s;
  a head just clearing the sea, within its `Radius` of 0.3 m, gets some as well); going under
  blurs the view for its `BlurDuration` (stock 3 s, OAE 1 s, GWX attack 3 s and observation
  4 s), the blur at least `(1 + depth / Radius)` of full while the head stays just under.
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
  at about 12 m on the gauge; the sequence's timings at this rate are still to be rendered
  against the targets in the open values' cover row. Differences left against
  the intended look: our water is darker and bluer than the intended green-blue, the own bow
  is lit pale grey where it should be a dark shape, the sky at the crossing is overexposed
  white, and the reticle's `10` labels and bearing strip keep the layout's green where they
  should be dark.
