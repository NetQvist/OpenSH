# Game: weapons screen

## Weapons screen

`I` (or the weapons officer's "Weapons" order, `Page torpedo` in the layout) opens the
weapons screen over the station (`opensh_ui::hud::weapons`, `HudModel.weapons` filled by
`game_hud::weapons_model`): the boat's side view (`Submarine`, cell by boat type), the bow
and stern tubes with their lamps (grey empty, red loading, green ready), the bow and stern
room stores and the external containers place by place (`StoresView`), each torpedo drawn as
its type's picture (`tmstor00.tga`, cell = `[TORPEDO_TYPEn]` index; the bow-facing slots
mirror it), the "Auto Loading" tick (string 29; a click sends `PageCommand::ToggleAutoLoading`,
the game orders `WeaponsCommand::AutoLoading`; on at the start), and a click on a torpedo opens
its card (menu string 622 + type: name, propulsion, speeds, ranges, guidance, note; a second
click closes it). Observed by an agent playing the original stock game (2026-12-12).
**Dragging**: a press on a torpedo and a move of 4 px or more drags it (its picture follows the
pointer, `Hud::weapon_drag`); dropping it on another place's picture or plate (an empty place keeps its picture, drawn
clear, as the target: the OAE layout has no plates) sends
`PageCommand::MoveTorpedo { from, to }` (group and store place), the game orders
`WeaponsCommand::Move` (`game_hud::move_command`) and the simulation decides (rules:
`simulation/weapons.md`, "Stores and moves"); the picture springs back and the next snapshot shows the
result; a refusal logs "Transfer not possible!" (string 721), a drop on a loaded tube springs
back silently. **Extra reserves**: the bow room's `ForeResExtra` places are drawn on red plates
in the row beside the layout's "Extra Reserves" label (string 621: slots `Torpedo6_6`,
`Torpedo6_12`), the normal places in the other slots in order. *Deliberate deviation*: the
original draws the extra torpedoes among the normal reserves, so they can look like normal
ones (observed by an agent playing the original stock game, 2026-12-12); OpenSH follows the
layout's group. The plate colour is ours; the OAE layout has no plates, so there the extra places show only by their row. Script: `torpedo auto on|off`, `torpedo move <from>
<to>`. Tests: `opensh-ui/tests/it/real_ui_weapons.rs` (drags on the real layouts, a screenshot of
a drag in progress in `tools/local/ui-hud/<set>-weapons-drag.jpg`). Open: the deck gun
ammunition markers; a port state for the in-port rules.
