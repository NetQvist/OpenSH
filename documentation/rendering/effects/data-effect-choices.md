# Rendering: data effects' choices, strength and density

Part of [effects](README.md): how the data's particle effects (`particles.md`, "Effects
from the data") choose by their height, grow with a source value and follow the
particle-density setting.

- **Choices** (`EffectChoices`, *data*: stock 9, OAE 14, GWX 13, all in the particle
  library): `Water.Under`, `Water.Height` and the `Water.Alternative` link. With `Under` an
  effect below `Height` is replaced by the alternative at the same point; without it, one
  above. An empty link plays nothing. `Height` is in the data's 10 m unit (0 or 5, so the
  sea or 50 m; *our reading*, as the node offsets). On the effect's root the choice swaps
  the whole effect (`DataEffect::root_choice`); on a node below it, that node's generators
  drop out and its alternative plays at the node (OAE's and GWX's crewmen parts of the
  splinter and oil effects and OAE's `#distress_Flare`: none above 50 m). In all three
  sets the zone effects' splinter blasts (`#Splinter_explosion`,
  `#Small_splinter_explosion`, the crewmen ones, OAE's and GWX's
  `@ref_secondary_bomb_explosion`) play `@Depthcharge_explosion` under the sea, and the
  fires (`#Fire_small`, `#Fire_big`) play nothing under it; the data's `#Dust_underwater`
  links `#Ship_Collision` above it (OpenSH plays neither). The loader registers the
  alternatives after the other effects (with the launchers' links), so the effects before
  them keep their places and sprite slots; an alternative that draws nothing plays
  nothing. Heights are measured from the frame's mean sea level (`DataEmit::sea`: the
  ocean's level in the render frame, which sits at the eye's height below the frame's
  zero; the frame's zero only where no sea is set), in every path: the point effects, the
  combat's bursts, gun fire and aircraft effects (`combat::View::sea_level`) and the
  sinking ships' oil spots. The renderer chooses where a point effect stands
  (`data_effect::emit`), at most `MAX_CHOICE_HOPS` 3 swaps in a row (*ours*); a burst
  stands where it started, so its choice is the one at its start, and the effects tracker
  starts the launchers of the effect that plays there. An effect carried by its
  unit (a ship's zone effect, a follow-on effect riding its owner) has its root chosen
  once where it starts, by the effects tracker in `opensh-present` (its mission-frame
  height against the sea at 0, `RootChoices::choose` over the table `use_data_effects`
  hands over), and is drawn as `PointEffectKind::DataChosen` without choosing its root
  again (*ours*: a zone's blast at the waterline does not switch as the ship heaves); its
  launchers are those of the effect that plays. The nodes below the root still choose at
  each frame. The ships' fires do not choose: the simulation puts a fire out under water.
- **Strength** (`ScalableParticleEffect`, *data*: stock 6, OAE 7, GWX 13: the fires and
  their smoke, the funnel smokes, `@helix_bubbles`, OAE's `#White_smoke`; no explosion
  carries one): `EmissionArea`, `GlobalScale` (life, density, velocity, weight, size, spin),
  `Scale` and the `MoveTo` link, read onto each generator at or below its node (the nearest
  record above a generator wins; `DataEmitter::scaling`). For a source value `v` the
  scale is `k = clamp(v × Scale, 0, 1)` (*reference*: the record holds no offset);
  each value becomes `own × (1 − k) + own × factor × k`, the emission disc and cone blend
  towards the record's, and the generator moves `k ×` the `MoveTo` node's own offset from
  its parent (*our reading*: stock's smokes link a node 2.8 m above the small smoke;
  the packs link none). No source, or a source that is gone, leaves the data's values
  (`DataEmitter::scaled`). OpenSH's effects hand no source value yet: the fires keep their
  generators' own values (*ours*: at full scale the packs' big smoke would be four times as
  wide and its flames eight times as fast, far from the observed fires), and the
  procedural explosions keep their own cube-root sizing.
- **Density**: the graphics particle-density setting thins only the generators the data
  flags (`IsDensityModifierActive`; *data*: false on stock's 19 halos, flashes and flat
  deep-water patches and on OAE's `$Splash_water` and `#distress_Flare`), in the point
  effects, the fires and the trails alike (`DataBitmap::full_density`,
  `DataBitmap::density`), and in the hulls' sprays, streams and bubbles, whose loaders take
  their generator's flag and whose sprite budgets follow `DataBitmap::density` (the sky
  banks carry their flag too, 0 on every bank, and are never thinned). A generator without
  the flag is thinned (*guess*). OpenSH's own procedural effects are all thinned.
- **Near view**: nothing is hidden near the camera. The data carries no distance for it:
  the data set's notes name a `[VIDEO]` switch `HideParticlesNearView` (the own boat's
  spray near the view) without one, and no configuration file of the three sets has it.
- **Lives** (the fxdata real-data test `real_data_effects_torpedo_lives_against_procedural`
  prints them): the torpedo's water explosion (`@ref_torp_great_explosion`) runs its
  generators once (`RunMode` 0, lives 5–15 s); its standing column's last particles are gone
  8.5 s after the hit (stock, GWX) or 12.5 s (OAE), its flat deep-water patch after 30 s;
  the above-water blast (`@ref_bomb_explosion`) is a 2.8 s halo. OpenSH's procedural
  curtain (gone by 3.2–4 s) and fireball (4–5.5 s) keep their lives, fitted to the
  observed hit.
