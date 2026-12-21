# Rendering: follow-on effects

Part of [effects](README.md) (input types, determinism); the effects it starts are drawn as
`particles.md` describes.

An effect of the particle or the material library may carry `EffectLauncher` records (on its root or any
node below it): after a delay the effect starts a linked effect under the same owner. OAE
has 12 such records, GWX 9, stock none: the fires launch a secondary explosion
(`@ref_secondary_bomb_explosion`; the big fire at 20, 150 and 450 s, the small one at 60,
300 and 600 s), OAE's white smoke an engine explosion at once and its sinking foam steam,
GWX's burning oil a smoke trail after 10 s, the crewmen's debris (material library) a blood
spot after 0.5 s. OAE's fires also link `#Fire_small2`, an empty node: nothing is
launched (logged at load).

- **Reading** (`opensh_fxdata::data_effects`, `read_launcher`, `launchers_of`): `Delay` in
  seconds (*reference*: 15 s without one, held to 0–600 s), the linked node (`Object`, found
  in the particle or the material library and registered after every other effect of the
  set, so the links never take an earlier effect's sprite slot), and
  the place and aim. The layout is told by the size of `Direction`: a 12-byte vector is an
  aim of its own, with `Position` beside it (the data's frame turned to the engine's,
  metres); anything else (every pack record: `Direction` holds the `Position` as a nested
  record) launches at the owner's origin along its forward axis (towards the bow, −Z). A
  zero or not finite aim falls back to the forward axis, logged once. The carrying node's
  offset from the effect's root is added to the place. `DataEffectSet::launchers` lists the
  launchers by registered effect (the ships' recoloured fire effects keep those of the
  library's fires); GWX's burning oil (`#Burnning_oil`) is registered for its launcher
  (`DataEffectSet::burning_oil`).
- **Owners** (`opensh_present::effects`, `launchers`): a data effect the effects tracker
  starts (a burst, a damage zone effect, a follow-on), a fire starting on a unit (the
  `FireStarted` kind's fire effect, its place the snapshot's fire spot) and a patch of
  burning oil appearing on the sea (from its spill time) start their effect's launchers (for
  a data effect the one that plays after its choice where it starts,
  `data-effect-choices.md`): a plain list of pending launchers, each with its owner and its due time (start + delay).
  The sinking foam's and the crewmen's debris launchers are read but never start: OpenSH
  plays neither as a data effect of the tracker.
- **Timing** (simulation time): from its due time on, every effect update (each snapshot,
  `EffectsTracker::observe`) checks each pending launcher. If its launch point is no more
  than `LAUNCH_DROP` 2 m (*reference*) below its height when the launcher started (taken at
  the first update that finds the owner), the linked effect starts there and the launcher
  is removed; if the owner is lower (a sinking hull), it waits and checks again. A launcher
  is removed only when it fires or when its owner is gone (the burst or zone effect over, the
  fire out, the patch burnt out, the unit removed). A fire starting again in the same zone
  replaces the earlier fire's launchers (*ours*).
- **Follow-ons**: drawn as point effects at the launch point, carried with the unit when the
  owner rides one, for the effect's duration (at most 60 s); the linked effect's root
  choice is made once at the launch point's height (`PointEffectKind::DataChosen`;
  `data-effect-choices.md`), and what plays starts its launchers;
  like every point effect they are drawn in the effect's own axes, so the aim
  (`EffectLauncher::direction`) is kept but does not turn the picture;
  a follow-on ends with its owner and its unit (*ours*); its launchers are checked from the
  next update on. At most `MAX_FOLLOW_ONS` 256 play at once (*ours*,
  a guard against a ring of links; more are dropped, logged once).
