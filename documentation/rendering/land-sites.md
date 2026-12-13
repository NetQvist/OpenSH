# Land sites

The land defences of a campaign patrol (coast batteries, flak sites, searchlights;
`simulation/land-defences.md`) drawn with their models from the data.

- *Input*: `Snapshot.land` (`opensh_sim::land::LandSiteView`): each site in play with its
  class's model path (`data/Land/<F>/<F>.dat`, *data*), its position (mission frame, `y`
  the ground under it from the world relief, else the simulation's 15 m guess), whether it
  is destroyed and its health.
- *Models* (`opensh::land::SiteModels`, held by the game's `World`): a class's model loads
  on the render thread the first time a site of it is listed (`World::prepare_land_sites`;
  a few small classes per patrol, tagged `MODELS` for the memory report) and stays until
  the mission ends (`World::release`). A model that does not load is skipped (logged once).
- *Drawing* (`World::draw_land_sites`, after the hazards, in the window and the headless
  path): the model's origin at the site's position, no rotation (the land layer gives the
  game no heading for a site yet). A destroyed site keeps its model: the data has no wreck
  for land units.
- *Not done*: a heading; damage or fire effects on a hit site (the sound plays: the shell's
  hit and, when destroyed, the splinter explosion, `game/sound.md`); the event camera's
  second view.
