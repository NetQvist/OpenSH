# Rendering: the mark over a dived boat

An outside view cannot see a boat deep under the sea. The data gives each boat a picture that
lies on the water above her: stock's is an orange ring with an arrow towards the bow, so the
player sees where the boat is and which way she points. The packs ship the same picture clear
from edge to edge: with them nothing shows, as their authors want it.

**Data** (*data*): the `UnitMark` controller in the boat's `.cam`:

| Property | Meaning | Every set |
|---|---|---|
| `Tga_file` | the picture | `Data\Misc\UMark.tga` |
| `XDim`, `YDim` | width across the boat, length along her (m) | 4, 4 |
| `Depth` | the height of her lowest point from which the mark shows in full (m) | −10 |

A mod that swaps the picture changes or removes the mark.

**When it shows** (`opensh_render::effects::surface_mark`):

- by depth: gone while the boat's lowest point is less than a metre short of `Depth`
  (9 m), fading in over that metre (*reference*). The depth counts from the calm sea, so waves do
  not make it flicker;
- by the eye: none within 15 m of the boat, and none from less than 1 m above the water at
  the mark; it shows in full from 2 m up (*reference*; the even fade between 1 and 2 m is
  *ours*). A periscope or an eye under water therefore never sees it;
- every boat with a mark in her data has one, not only the player's; a lost boat has none
  (*ours*);
- **Ctrl+NumPad Del** switches the mark of the player's boat off and on (*reference*;
  `game/controls-stations.md`). It is on at the start of a mission.

**How it is drawn**: one flat sheet of the effects pass, turned with the boat's heading, the
picture's top towards the bow. It lies half a metre over the highest water at its centre and
corners and follows the waves of the moment. The picture keeps its colours (its own sprite
layer, `sprites::MARK_LAYER`) and is not lit: the exposure still to come is taken out again
(`effects.wgsl`, `MARK_WHITE`, *ours*), so it is as bright by night as by day. Fog and haze lie
over it as over everything at its distance. It is an aid, not an effect: it stays with the
particles switched off (high time compression).

**Code**: `opensh_fxdata::surface_mark` reads the data, `opensh_present::effects` places the
marks (`EffectsBuffers::marks`), `Renderer::set_surface_marks` and
`Renderer::set_surface_mark_picture` take them.

**Tests**: `opensh-render` `effects::surface_mark::tests`,
`it::gpu_surface_mark::gpu_the_mark_shows_its_picture_over_the_boat` (day, dusk, a moonless
night, particles on and off), `it::gpu_world_anchor` (it stays put when the render origin
moves); `opensh-present` `a_boat_carries_the_mark_of_her_class_until_it_is_switched_off`;
`opensh-fxdata` `it::real_surface_mark` (*real data*).
