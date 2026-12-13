# Land sites

The land sites of a campaign patrol (coast batteries, flak sites, searchlights and the
structures: land units without guns; `simulation/land-defences.md`) drawn with their models
from the data.

- *Input*: `Snapshot.land` (`opensh_sim::land::LandSiteView`): each site in play with its
  class's model path (`data/Land/<F>/<F>.dat`, *data*), its position (mission frame, `y`
  the ground under it from the world relief, else the simulation's 15 m guess), its heading
  (the layer's `Heading`, *data*), whether it is destroyed and its health.
- *Models* (`opensh::land::SiteModels`, held by the game's `World`): a class's model loads
  on the render thread the first time a site of it is listed (`World::prepare_land_sites`;
  a few small classes per patrol, tagged `MODELS` for the memory report) and stays until
  the mission ends (`World::release`). A model that does not load is skipped (logged once).
- *Drawing* (`World::draw_land_sites`, after the hazards, in the window, the headless
  path and the event camera's second view): the model's origin at the site's position,
  turned to its compass heading as the units are (`land::sites::site_transform`: the
  model's nose along −Z at heading 0; test `a_site_turns_to_its_heading`). A destroyed
  site keeps its model: the data has no wreck for land units.
- *Not done*: damage or fire effects on a hit site (the sound plays: the shell's hit and,
  when destroyed, the splinter explosion, `game/sound.md`).
