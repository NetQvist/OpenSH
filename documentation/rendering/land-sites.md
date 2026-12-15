# Land sites

The land sites of a campaign patrol (coast batteries, flak sites, searchlights and the
structures: land units without guns; `simulation/land-defences.md`) drawn with their models
from the data.

- *Input*: `Snapshot.land` (`opensh_sim::land::LandSiteView`): each site in play with its
  class's model path (`data/Land/<F>/<F>.dat`, *data*), its `Loadout` label, its position
  (mission frame, `y` the ground under it from the world relief, else the simulation's 15 m
  guess), its heading (the layer's `Heading`, *data*), whether it is destroyed and its
  health. The combat view adds every site's guns and target (`CombatView::site_mounts`).
- *Models* (`opensh::land::SiteModels`, held by the game's `World`): a class's model is
  assembled as a unit's (`land::site_model`: its `.eqp` equipment for the mission's date and
  the site's loadout, so an AA platform carries the gun of its loadout and a bunker its
  dated guns, the guns the simulation fires), keyed by model and loadout. It loads on the
  render thread the first time a site of it is listed (`World::prepare_land_sites`; a few
  small classes per patrol, tagged `MODELS` for the memory report) and stays until the
  mission ends (`World::release`). A model that does not load is skipped (logged once).
- *Guns*: the model's gun rigs (`rendering/moving-parts.md`, "Land sites") train and
  elevate onto the boat the site fires at; each `LandGunFired` flashes at the muzzle of
  the gun that fired and its round starts there (`rendering/gunfire.md`, "Game hook").
- *Drawing* (`World::draw_land_sites`, after the hazards, in the window, the headless
  path and the event camera's second view): the model's origin at the site's position,
  turned to its compass heading as the units are (`land::sites::site_transform`: the
  model's nose along −Z at heading 0; test `a_site_turns_to_its_heading`), the guns at
  their lays. A destroyed site keeps its model: the data has no wreck for land units.
- *Damage and fire* (`opensh_present::effects`, `site_fires`): a damaged site smoulders
  (a fire emitter 2 m above its ground, `SITE_FIRE_HEIGHT`, as thick as it is damaged, up
  to `SITE_SMOKE_SIZE` 3 m); a destroyed one bursts (a bomb's explosion) and burns
  (`SITE_FIRE_SIZE` 6 m) for `SITE_BURN` 600 s, then its column drifts off. A round
  striking a site bursts as a hit (`LandSiteHit`, as a shell on a hull); one bursting on
  land beside it (above the sea level, `GROUND_BURST_HEIGHT` 1 m) throws up a hit's burst,
  not a water splash. All *our choice*: the data gives land units no fire, damage look or
  wreck. The sound plays as before: the shell's hit and, when destroyed, the splinter
  explosion (`game/sound.md`). Test `land_sites_under_fire_smoulder_then_burn`.
