# Searchlights

## Searchlights

Module `searchlight` (`src/crates/opensh-sim/src/searchlight.rs`; state `state.searchlights`,
saved as `searchlights`). The rule is the observed one (`notes/observed/career/campaign-world.md`), the same in all three sets and for ships and the shore:

| Item | Rule |
|------|------|
| Lights | A ship's: one per `L` mount of her `.eqp` on the date and loadout (*data*: `REF_small`, `REF_big`, `GE_SL_75cm` links; stock 33 sea classes, escorts, cruisers, battleships, carriers, PT boats), registered by `guns::equip_units`. A shore light: one per searchlight site (`land::add_sites`). A ship's lights leave the list when she is released (removed for good, or a wreck at rest), a site's when its group is taken out (`land::remove_group`): neither burns again (`simulation/performance.md`, "Long patrols"). |
| On | Only in the dark (daylight below 0.7, as the visual model), when a contact its owner has **spotted** is within the lamp's reach (its record's `Range` x 10 m: stock 2 km, OAE 1.25-4 km, GWX 1-3.5 km; a lamp or a shore light without a record: 2 km, `REACH_M`, observed): a ship's held sensor contact, a site's sight (`land`). It takes the nearest such contact (hostile ships, surfaced submarines, aircraft) and goes dark when none is left within reach or by day. Spotting comes first; the light helps nobody see (night spotting stays the lookouts' `Sim.cfg` `[Visual]` and the sites' sight). The data's `restr_dist = 200` under the turret blocks' `Debug` is not the reach. |
| Aim and sweep | The beam aims at the contact's last known position (the owner's held fix; a site's light has no track and takes the true place). An aircraft held by the owner's sensors gets a steady beam (twoteam/ai_escorts_spec_two_team.md 11.1 (A)). Every sea contact, a surfaced boat too, sweeps back and forth round the aim (the observation; twoteam/ai_escorts_spec_two_team.md 11.1 (A) agrees, so twoteam/behaviour_spec_two_team.md 11.1 (A)'s steady beam on a submarine is not followed): ± 45° while only vaguely sighted, ± 22.5° once identified in part (held 20 s, `IDENTIFY_S`, *guess*: the simulation keeps no identification level; the observer's "about ± 22° once firmly identified" stands, so a ship never gets a steady beam). The rate is drawn afresh at each re-aim (each end of the sweep, and a new contact): 1.5-4.5°/s, half of that for the narrow sweep (11.1 (A)). |
| Training | The lamp trains through 360° and elevates from -10° to 89°, both at 30°/s (11.1 (A)): the beam slews toward the wanted direction, so it does not jump when the contact changes. |
| Lamp record | `searchlight::data` (`LampLibrary`): the `SearchLightEffect` controllers of the library `.dat` files (found by the library scan, through the mod layers), keyed by the library root the `.eqp` `L` link names (`REF_small`, `GE_SL_75cm`, ...). A root with several effect nodes takes the longest `Range`. Per light: `reach` (`Range` x 10 m), `cone_deg` (`Angle`, the half-angle: about 10 degrees off the axis, twoteam/behaviour_spec_two_team.md 11.1 (A)), `color` (`Color`); stored in the saved light (`[if_saved]`). `Atenuation` and `HaloSize` are carried by `Lamp` but the picture does not use them. |
| Picture | `searchlight::beams(state)`: each burning light's origin (a ship's 10 m above her waterline, a site's 5 m above its ground, *guesses*), trained direction, reach. The game passes them through `CombatView::searchlights` to the renderer (`opensh_render::SearchBeam`): a glare at the lamp, a pale cone (the lamp's half-angle; 0.3° and a cold white, *guess*, without a record) in the lamp's colour, fading with distance (a wider cone gets the same light spread thinner), ending on the sea or at the reach, and a light where it falls. |

Numbers (`opensh-sim` `tests/it/real_gunfire.rs`, `real_gunfire_escort_searchlights`): stock 32
of 56 ship classes carry lights (the `BB*` up to 6, destroyers 1–3), OAE 79 of 200, GWX 111
of 186. A destroyer 1500 m from a surfaced boat at night lights her once her lookouts hold
her (stock C class 33 s, OAE 27 s, GWX A&B 46 s), never by day. The campaign's land test
(`real_world_land_defences`) checks one light per searchlight site.

The reach of the packs' lamps (OAE up to 4 km, GWX up to 3.5 km) comes from the data's `Range`; the specification marks it as unsure, so it awaits observation.
