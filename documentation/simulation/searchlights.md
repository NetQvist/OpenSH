# Searchlights

## Searchlights

Module `searchlight` (`src/crates/opensh-sim/src/searchlight.rs`; state `state.searchlights`,
saved as `searchlights`). The rule, with the sweep a ship's contact gets, is the same in all three sets:

| Item | Rule |
|------|------|
| Lights | A ship's: one per `L` mount of her `.eqp` on the date and loadout (an entry whose name several nodes of her model share lights them all) (*data*: `REF_small`, `REF_big`, `GE_SL_75cm` links; stock 33 sea classes, escorts, cruisers, battleships, carriers, PT boats), registered by `guns::equip_units`. A shore light: one per searchlight site (`land::add_sites`). A ship's lights leave the list when she is released (removed for good, or a wreck at rest), a site's when its group is taken out (`land::remove_group`): neither burns again (`simulation/performance.md`, "Long patrols"). |
| On | Only in the dark (daylight below 0.7, as the visual model), when a contact its owner knows of lies within 2 km (`REACH_M`): a fixed pointing limit in every set, not the lamp's, for ships and shore alike. A ship knows a contact her eyes, radar, hydrophone or sonar hold, or one her escort hunt remembers; a site one in its sight (`land`). With several, the highest preference (aircraft; then submarines, escorts and heavy warships alike; merchants last; `ai::kinds`), then the nearest (not modelled: those it bears on first, the lamp trains through 360°). It goes dark when none is left within the limit or by day. Spotting comes first: a lamp only turns on a contact already held. Once burning, its beam lights what it falls on for every enemy eye, not only its own ship's (`sensors::beamlight`; the rule in `sensors-light-weather.md`, "Light on a target"), so another escort's lookouts and gunners find a lit boat sooner. The data's `restr_dist = 200` under the turret blocks' `Debug` is not the reach. |
| Aim and sweep | The beam aims at the contact's last known position: the ship's fix by eyes, else radar, sonar or hydrophone, else her hunt's remembered datum (a site's light has no track and takes the true place). A ship's light: an aircraft, or any contact her own lookouts hold (ships and boats alike), gets a steady beam at once, at the next re-aim; a sea contact held only by radar, hydrophone or sonar is swept ± 22.5° at half rate; one only remembered ± 45°. On a surfaced boat at night the sweep runs about ± 45° and then about ± 22°: the eyes' chance is cut by the light on the boat, so the boat is first only remembered and then held by hydrophone or radar alone while the eyes never hold it. Whether the ship's own beam on the boat raises her eyes' chance is not settled. A site's light: ± 45° while the contact is new, ± 22.5° once held 20 s (`IDENTIFY_S`, *guess*). The rate is drawn afresh at each re-aim (each end of the sweep, and a new contact): 1.5-4.5°/s, half of that for the ± 22.5° sweep. |
| Training | The lamp trains through 360° and elevates from -10° to 89°, both at 30°/s: the beam slews toward the wanted direction, so it does not jump when the contact changes. |
| Lamp record | `searchlight::data` (`LampLibrary`): the `SearchLightEffect` controllers of the library `.dat` files (found by the library scan, through the mod layers), keyed by the library root the `.eqp` `L` link names (`REF_small`, `GE_SL_75cm`, ...). A root with several effect nodes takes the longest `Range`. Per light: `reach` (`Range` x 10 m), `cone_deg` (`Angle`, the half-angle: about 10 degrees off the axis), `color` (`Color`); stored in the saved light (`[if_saved]`). `Atenuation` and `HaloSize` are carried by `Lamp` but the picture does not use them. |
| Picture | `searchlight::beams(state)`: each burning light's origin (a ship's 10 m above her waterline, a site's 5 m above its ground, *guesses*), trained direction and the lamp's own range as the beam's length (its record's `Range` x 10 m: stock 2 km, OAE 1.25-4 km, GWX 1-3.5 km; 2 km without a record). The game passes them through `CombatView::searchlights` to the renderer (`opensh_render::SearchBeam`): a glare at the lamp, a pale cone (the lamp's half-angle; 0.3° and a cold white, *guess*, without a record) in the lamp's colour, fading with distance (a wider cone gets the same light spread thinner), ending on the sea or at the reach, and a light where it falls. |

Numbers (`opensh-sim` `tests/it/real_gunfire.rs`, `real_gunfire_escort_searchlights`): stock 32
of 56 ship classes carry lights (the `BB*` up to 6, destroyers 1–3), OAE 79 of 200, GWX 111
of 186. A destroyer 400 m from a stopped surfaced boat on a clear moonless night (light 0.14)
lights her once her lookouts hold her (stock C class 35 s, OAE 27 s, GWX A&B 168 s), never
by day. By the enemy's detection rule the
same destroyer at 1000 m does not see her within 10 minutes (was: lit at 1500 m after
27–46 s with the earlier fitted night rule). The campaign's land test
(`real_world_land_defences`) checks one light per searchlight site.

The packs' longer lamp ranges (OAE up to 4 km, GWX up to 3.5 km) only draw a longer beam; whether it shows beyond its target is to check in play.
