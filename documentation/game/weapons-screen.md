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
click closes it).
**Dragging**: a press on a torpedo and a move of more than 4 layout pixels across or 3 down
or up drags it (`ui/pipeline.md`, "Drags") (its picture follows the
pointer, `Hud::weapon_drag`); dropping it on another place's picture or plate (an empty place keeps its picture
as the target, the outline cell or, in a layout without one, drawn clear: the OAE layout has no plates) sends
`PageCommand::MoveTorpedo { from, to }` (group and store place), the game orders
`WeaponsCommand::Move` (`game_hud::move_command`) and the simulation decides (rules:
`simulation/weapons/torpedo-room.md`, "Stores and moves"); the picture springs back and the next snapshot shows the
result; a refusal logs "Transfer not possible!" (string 721), a drop on a loaded tube springs
back silently. **Extra reserves**: the bow room's `ForeResExtra` places are drawn on red plates
in the row beside the layout's "Extra Reserves" label (string 621: slots `Torpedo6_6`,
`Torpedo6_12`), the normal places in the other slots in order. *Deliberate choice*: OpenSH follows the
layout's group, so the extra torpedoes are not drawn among the normal reserves. The plate colour is ours; the OAE layout has no plates, so there the extra places show only by their row.

**Work in progress** (`HudModel.weapons`: `SlotWork` per tube, per deck container and per
store place, filled by `game_hud::weapons_model` from `StoresView`; the rules and times are
`simulation/weapons/torpedo-room.md`, "Stores and moves"). Nothing moves at once at sea, so a drag shows
the crew's work on the places it touches (`opensh_ui::hud::weapons`):
- **Stand-in pictures.** A place at work shows a stand-in picture (cells 11 and 12 of the
  torpedo pictures, 11 for the first three types and 12 for the later ones, `stand_in`):
  a tube being loaded, a deck container whose torpedo is being brought down, and both places
  of a torpedo being restowed in its room's store. A tube being unloaded keeps its torpedo's
  picture. While the boat is dived every deck container shows the stand-in (nothing is
  brought down then). A layout without the stand-in cells shows the torpedo itself.
- **Progress fill.** As the work goes on the place's picture changes over from the left, by
  the share done (`WeaponGroup::fill`; the second cell is revealed): a loaded tube fills with
  its torpedo, an unloaded one with the stand-in, a deck container empties to the empty
  outline, a restowed place fills with the torpedo coming to it or empties. Work still
  waiting in its room's queue shows no fill.
- **Empty places** show the layout's empty-place outline, the cell after the pictures where
  the layout has one (before, an empty place was drawn clear; without the cell it still is).
- **Slot tooltips.** A place at work has a pointer tooltip (`slot_text`; an idle place has
  none): "Loading in mm:ss", "Unloading in mm:ss" or "Moving in mm:ss" (menu strings 27, 28
  and 26; the time is the work left at the room's crew pace), the queued text (string 9, the
  work has not begun) and, when the room has too few men to work, "N/A." with the crew
  shortage line (strings 548 and 148 with the room's name, strings 641 and 644).
- **The card closes** once its place is empty (`WeaponsPage::card_open`: a torpedo loaded,
  fired or moved away from the place the card was opened from); only a torpedo shown as
  itself opens a card, not a stand-in or an empty place.
- **A badly damaged room**: above 0.6 structure damage (`WRECKED_ROOM_DAMAGE`,
  `StoresView::room_damage`) every tube of the bow or stern torpedo room, loaded or empty,
  shows a stand-in picture (`WeaponGroup::wrecked`; an empty tube shows cell 12), without a
  progress fill and without a card. *(The threshold is our choice.)*

Script: `torpedo auto on|off`, `torpedo move <from>
<to>`. Tests: `opensh-ui/tests/it/real_ui_weapons.rs` (drags on the real layouts, a screenshot of
a drag in progress in `tools/local/ui-hud/<set>-weapons-drag.jpg`;
`real_ui_weapons_slot_tooltips`, `real_ui_weapons_outline_and_progress`), unit tests in
`opensh-ui/src/hud/weapons.rs` (`places_at_work_show_stand_ins`,
`work_under_way_fills_the_place_from_the_left`, `the_card_closes_when_its_place_empties`,
`slot_texts_tell_the_work_and_its_time`) and `opensh-hud/src/game_hud/model/weapons_tests.rs`.
Open: the deck gun ammunition markers; a port state for the in-port rules.
