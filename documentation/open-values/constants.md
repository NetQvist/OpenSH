# Open values: data values still held as constants

Values an asset file carries that the code still holds as a constant (the rule: read them
at load, `instructions/code-conventions.md`, "Layering and boundaries"). Values already
read at load keep their constant only as the fallback for a set without the key (named
where the constant is documented): the torpedo effect scale (`Torpedo.zon`,
`damage::EffectScale`), the visual range of an aircraft without a record of its own
(`AI_Sensors.dat` `AI_Visual` `MaxRange`, `VisualConfig::aircraft_range`), the star-shell range (`Sim.cfg [AI Cannons]`),
the time-compression caps (`Main.cfg`), the patrol weather interval (the campaign layers'
`WeatherRndInterval`), the land sites' sight, the tube door's hold after a shot
(`weapons::EJECT_SECONDS`: each boat's `wpn_SubTorpedoSys` `eject_time`, OAE 1.271 s on
some boats), the bow bursts' life (`wake::BURST_LIFE`: each class's bow spray generators' `Life`,
`opensh_fxdata::ship_spray`), the burning oil's life (`fire::OIL_LIFE`: the particle library's
`#Burnning_oil` `LifeTime`, read by the executable, `session::hand_over_data`), the depth
dial's start (`tdc::DEFAULT_DEPTH`: the carried torpedo class's `depth`), the speech folders
(`Localization.cfg` `[Speech]`), the lifeboat sound and its gains (`LifeBoat&Debris.dsd`),
the rooms' free cameras (by dummy name in the camera library), the crew page's highlighted
seat (`CmdStatesColors`), the torpedo pictures' cells (the items' materials), the event
camera's icon rows (the layout's crops on the sheet), the torpedo column's flash life and
spray hue (`SplashLook`: the particle library's `$Splash_water` bitmap `Life` and
`$torp_great_explosion` colour, `opensh_app::splash`; OAE's spray is white). Read at load with no constant left:
the interior air dial's full scale (its own `RealVal`: GWX 205), the career desk's torpedo
names (the weapons cards, menu strings 622 + type), the menu music's stop fade (`music.cfg`
`FadeTime`).

| Pri | Constant: data key | Why still a constant | To do |
|-----|--------------------|----------------------|-------|
| C | `damage::REFERENCE_CHARGE` 2000: the stock torpedo's `Detonating.impulse` | The damage model's unit, not a value the game reads: every charge constant is on this scale; each torpedo's own impulse is read (OAE 3000) | None (a scale anchor). |
| C | HQ tonnage categories `CATEGORIES_T`, `SINKING_LINES` (`career::hq`); the air strike `DETECTION_RADIUS` 10 km and `LOGIC_STEP_SECONDS` 91 s, *reference* (`campaign::air`) | The data has them only in comments (the menu file's comments, `AirStrike.cfg`'s header), no key the game could read | None unless a set adds keys. |
| C | Crew page `BADGE_OFFSET`, `BADGE_SIZE`, `BOX_GAP`, `BAR_HEIGHT`, `FIGURE` (`hud::pages::crew`) | Sizes of boxes, bars and figures OpenSH adds itself, measured from the layout's items (no key names them) | Take them per item from the tree when the page is reworked. |
| C | `MAX_PENNANTS` 12 (`opensh-assets` `pennants`) | A cap only: the points come from the tower model | Derive from the `.eqp` if a set has more. |
| C | Scope reticle `fit::CX`, `CY`, `RADIUS`; list box `LIST_ARROW`; map `TORPEDO_DASH` | Fitted or picture sizes that sit on data shapes (the lens opening, the arrow bitmaps, `Torp.tga`), not keys | None. |
| C | Crew arrangement squares: the rooms each of the six arrangements mans, draws from and empties (`crew::arrange::Arrangement::plan`; rooms skipped when destroyed or flooded to `SKIPPED_FLOODING` 0.99 ("about 99 %"; separate from the repair limit `INACCESSIBLE_FLOODING` 0.9)) (*our choices*) | `simulation/crew.md` Arrangements, `ui/hud/crew-and-damage.md` | The portraits after each square on a stock boat, surfaced and dived: who goes where, the surface cruise watch size, whether the anti-air square keeps a bridge watch. |
