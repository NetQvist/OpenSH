# Weapons: torpedo data, tubes and stores

**Data.** Torpedo classes are the `amun_Torpedo` controllers (and the wrappers
`amun_FaTorpedo`, `amun_LuTorpedo`, `amun_AcousticTorpedo`) of `data/Library/Torpedo.sim`,
named after their target node in `Torpedo.dat` minus the library prefix (`G7a_TI`,
`G7e_TII`, ...); `type` is the `[TORPEDO_TYPEn]` / loadout index. `Speeds[]` = (knots,
metres) per speed setting, `max_turn_angle` = largest gyro angle, `max_dive_angle` = depth
change slope, `depth` = default depth, `Detonating.impulse` = warhead strength. Every set
has 11 classes, types 0..10 (stock: impulse 2000, gyro 135°; OAE: 3000, 135°; GWX: 2000,
90°, single speed for the FaT I and LuT I). Submarine fits (`load_submarine_fit(vfs, unit
or ClassName, year)`): tube count, `Rooms.*.load_time` and `External.*.xfer_time` from
`wpn_SubTorpedoSys` in the unit `.sim`; bow/stern tubes and the default load of the year
from `Basic.cfg` `[SUBMARINE_AMMOn]` (version found as the `[SUBMARINEt]` `Name<k>` the
`ClassName` ends with); `ForeResExtra` counts as bow-room reserve; the salvo presets
(`SubmarineFit::salvos`, `SalvoPreset`: the tubes in the data's order and `mask()`) are
the unit `.cfg` `[Salvo]` rows (`1=1,3,2,4`: 1-based tube numbers) in key order
(`WeaponsState::salvos`; position n of the TDC's salvo knob). A salvo fires in tube order. Launch depth
(`TorpLaunchMaxDepth`) and hull dimensions come from `physics` params. Stock VIIC 1940:
4 bow + 1 stern tube loaded (G7a/G7e), reserve 6 + 1, external 1 + 1. Mod-only AI boats
without `wpn_SubTorpedoSys` get no fit. A boat no `[SUBMARINE_AMMOn]` lists (the OAE and GWX
VIIF) has the `.sim`'s tubes and no load; when the class is added its stern tubes are those
whose door lies aft of midships in the model (`SubmarineFit::split_by_model`: the VIIF 4 + 1,
*data*; the VIIF is not playable, `HumanPlayable=NO`, so the split is *ours*, kept).
The model's doors are numbered by side to match: the bow doors
first, then the stern doors, each in the `.sim` order (`opensh_assets::tube_doors`).

**Tubes.** A fit is registered per submarine class name (`WeaponsState::register_fit`)
before spawning; `on_spawn` copies it. Tube indices: bow tubes first, then stern tubes.
With the weapons page's "Auto Loading" switch on (the start: a tube reloads by
itself at the default settings) a fired tube reloads from its own room's store,
taking the torpedo in the **last filled place** whatever its type (so the bow room's extra
places empty first; see
"Stores and moves"; every tick at sea it fills any empty tube, not only one just fired, so a
torpedo that reaches a store later, down from the deck or out of another tube, is loaded too:
`Launcher::auto_reload`); with it off the tube stays empty until the player drags a torpedo in. With
`WeaponsState::unlimited_torpedoes` set (multiplayer's "unlimited torpedoes"; saved as
`unlimited_torpedoes` in the weapons section only when set) a player boat's fired
torpedo is put back into its room's store, so reloads never run out and keep their times
(tests: `tests/it/weapons.rs` `unlimited_torpedoes_*`, `weapons/save.rs`). A
reload takes
`load_time` *(data)* × 60 s *(fitted: stock 1.32 → 79 s with a fresh crew, the large late boat's 0.35
→ 21 s)* at the torpedo room's crew level, and 6 times as long with `RealisticReload` on
(`weapons::REALISTIC_RELOAD_FACTOR`). The room's speed by efficiency level is
`EfficiencyLevel::reload_speed`: High 1, Normal 2/3, Minimal 1/3; a room below its row's
`Interval1` (None) reloads nothing, whatever men are in it, until men are added or a
qualified officer takes the seat (no reduced pace; the
earlier Minimal-pace fallback is gone). The stock Type IIA starts its careers with 5 men in
its bow room, whose level comes to about 4.7 against `Interval1` 5.1, so its first
reload waits for a man more (the start crew's level is printed by the ignored real-data
test `real_crew_under_manned_iia_bow_room_reloads_nothing`); an
empty room does not reload, nor does any room while rigged for silent running (`weapons::reload_rates`). So the stock medium boat reloads a tube in 120 s at a Normal crew with the
switch off (two tubes fired together are ready after about 2 and 4 min) and in about 8 min
fresh, 12 min Normal, 24 min Minimal with it on. Fatigue and a
short crew lower the level (the men's effect, `1 − CoefFatigue·fatigue` each, against the
`[COMPARTMENT]` thresholds, see "Crew"), so they lengthen the reload. Each room reloads one
tube at a time, oldest first, and the bow and stern rooms work at the same time;
`TubeView::reload_seconds` includes the wait.

**In a storm** (`Tuning::storm_reload`, OAE and GWX; stock none) a boat's tube work (loading,
unloading, restowing) is held while the wind at her is above her own storm limit's wind
(`[Properties] StormConditions` of the boat `.cfg`, *data*: OAE 7 m/s for the II, 8 for the
VIIB, 9 for the VIIC and IX, 13 for the XXI; the rain value does not count here) and her
own depth gauge reads less than the packs' patch settings file `Val24` (16 m, *data*);
from that depth it goes on in any wind (`weapons::storm_holds_reload`). Every boat, AI
boats too, is judged by her own wind limit and her own gauge. A boat without
`StormConditions` is never held (its reader logs the missing key). The held work keeps
what is done and goes on when the wind drops or the boat goes deeper.
`StoresView::reload_held_by_sea` is set while the sea holds tube work under way (its start
is "held by the sea", its end "reloading resumes").

**Stores and moves** (`weapons::stores`; `Command::Weapons(WeaponsCommand)`). Each store is
a row of places from the `Basic.cfg` counts (`StoreSlots`: `ForeResIntern`, `ForeResExtra`,
`AftResIntern`, `ForeResExtern`, `AftResExtern`, *data*); the bow room's extra places
(`ForeResExtra`, the page's red "Extra Reserves": torpedoes under the forward room's floor
plates) are the **last places of the bow room's store**, loaded like the others (same reload
time and crew); the yearly entries fill them too (stock: 2 on the VII and IX types, 0 on
the II and XXI). A tube
reloaded by itself takes the last filled place; a torpedo pulled out of a tube goes to the
**first free place** (normal racks before the red ones); red places get no special
treatment on the page. `WeaponsCommand::AutoLoading(bool)` sets the switch (on: empty tubes
start reloading at once). `WeaponsCommand::Move { from, to }` (`StorePlace`: tube, bow/stern
store, bow/stern deck group, and the index) is a drag (`move_torpedo`); a refusal emits
`TorpedoMoveRefused { unit, reason }` (`TransferRefusal`; the game says "Transfer not
possible!", string 721, except for a drop on a loaded tube, which just springs back).
Rules:
- **In port** (`stores::set_in_port`): anything, at once, a restow under way finished at
  once (not set by the game yet: the sim has no port state).
- **A torpedo moves only as a crew does it.** No torpedo moves instantly at sea: every move
  below is work of the room's crew that takes time, and the places it touches stay as they
  are until it is done. A tube's outer door must be shut for the crew to work the tube: a
  tube whose door is ordered open can be neither loaded nor unloaded (`DoorOpen`).
- **Tube work, same room, at sea**, also submerged: store → empty tube (loading) and tube →
  its own room's store (unloading, to swap a type) take one tube load time
  (`Launcher::tube_seconds`, at the room's crew pace) in the room's queue, one tube at a
  time per room. Unloading is refused while the tube is at work (`Busy`) or the store has no
  place left (`NoRoom`; places promised to torpedoes on their way count as taken); a store
  torpedo being restowed cannot be loaded (`Busy`); a drop on a loaded or working tube is
  refused (`Occupied`). **No tube → tube**: a torpedo goes from one tube to another only
  through the store (`NotAllowed`). A torpedo that finds its store full when its unloading
  ends stays in the tube (`an_unloaded_torpedo_finding_the_store_full_stays_in_its_tube`).
- **Restowing** (`Restow`, `weapons::stores`): a drag from one place of a room's store to
  another, red and normal alike, a drop on a filled place swapping the two. It is room
  work: **one tube load time** at the crew's pace (the pace of its tube work,
  `reload_rates`, so none under silent running or too few men), and it works only while the
  room works no tube; deck work for that room waits meanwhile too. Both places count as
  taken until it ends (no reload takes from them, nothing is put into them, no other order
  touches them) and the swap happens at the end, both torpedoes in that one work time.
  Orders queue per room, the one nearest done works; only finishing ends one (diving, silent
  running or an alarm merely hold it). Restows are saved (`restows_survive_a_save`).
- **Bow ↔ stern**: never at sea (`OtherRoom`), the deck groups included (each group serves
  its own room).
- **Deck orders** (`DeckOrder`): a drag from a deck container onto its own room's store
  orders that torpedo down; nothing goes back up into a container at sea and containers
  are not rearranged (`NotAllowed`). Needs the surface (`NotSurfaced`) and a free place in
  the room when ordered (`NoRoom`); an order for a container already ordered is a no-op, and
  none is taken while the crew secures the deck (`Busy`). Every container has its own
  order, kept in one queue per container group (**bow and stern in parallel**): the order
  **nearest done** works first (ties: the lower container). The work takes the transfer
  time of `weapons::load` (`xfer_time` *(data: 6.6 on every boat)* × 60 s = 6.6 min, 40 min
  with `RealisticReload`) at the **crew's pace**
  (`transfer::deck_paces`); it is paused while the room's tubes are badly hurt (the tube
  system's health below `DECK_WORK_MIN_HEALTH` = 0.5, *guess*) or the boat is rigged for
  silent running, and it **waits while that room works a tube or restows**. The torpedo
  stays in its container until the work is done, then goes to the first free place of the
  room; the room full by then, it stays on deck. **Diving drops every order**: the work done
  is lost and the torpedoes stay on deck (`deck_transfer_needs_the_surface_and_diving_drops_it`).
  `weapons::start_transfer(state, unit, stern)` orders the first container torpedo of a
  group not yet ordered (API kept for tests). Orders from an older save are turned back
  into deck orders at the next tick (`adopt_old_transfer`).
- **What holds deck work.** Stock checks only that the boat is surfaced
  (`deck_containers_need_only_the_surface_in_stock`). The packs' rules
  (`Tuning::external_reload`; OAE and GWX, stock none):
  - **Weather.** Checked every tick while an order stands: the weather above the boat's
    storm limit, wind or rain (`RoughSea`: the wind or the rain at the boat above her
    `StormConditions`, see "Guns"; without that data a significant wave height above
    `TRANSFER_MAX_WAVE_HEIGHT`, *guess 1 m*). An order with at most
    `DECK_WORK_NEARLY_DONE` (a quarter, *reference*) of its work left is then **finished at
    once**; any other is **held** as it stands (the work done is kept, *ours*) and goes on
    when the weather allows (`Launcher::weather_turns`). Nobody is on deck while it is
    held (`WeaponsState::deck_work_held`): held work neither caps the telegraph nor keeps
    the boat from diving, and a dive, crash dive included, drops it as diving drops every
    order (no alarm, no securing; test
    `deck_work_held_by_the_weather_neither_caps_the_telegraph_nor_stops_a_dive`). A drag is
    refused in that weather when ordered.
  - **Speed.** The work never pauses for speed. While a transfer (not one held by the
    weather) or the securing below runs, the boat's telegraph is held to at most `ExternalReloadSpeedCap` of flank, ahead
    or astern (a quarter in both packs, *reference*; profile): every tick the order layer
    (`physics::refuse_dives`) cuts a telegraph or speed order for more back to an exact
    speed at the cap (the telegraph shows the nearest step) and rings a boat that is
    faster when the work starts down to it. The cut order stands after the work.
  - **Dives.** With `Tuning::dive_waits_for_transfer` a dive order while a transfer runs (not one
    held by the weather) is refused with the time left ("We must wait N minutes to dive", `DiveRefused`).
  - **The alarm.** Only the **crash-dive order** breaks running work off
    (`weapons::interrupt_transfer`, from `physics::refuse_dives`). Every order is dropped
    (the torpedoes stay in their containers, the work done is lost) and the crew secures
    the deck for a whole number of seconds drawn evenly between the two values of
    `ExternalReloadSecure` (270-781 s in both packs: 270 s and a draw of 0..511 s,
    *reference*; profile); every dive order meanwhile is refused with the time left (the
    crash dive's with the alarm line, "Alaaaarm! We must wait …"), no new transfer starts
    (`Busy`) and the telegraph stays capped. `StoresView::securing` carries the seconds left.
  - **An enemy near** stops nothing in Faithful. With OpenSH's extra
    `deck_work_enemy_watch` (`../fidelity.md`) a hostile ship, aircraft or surfaced boat the
    boat holds within the tunable `weapons.deck_work_enemy_range` (`DECK_WORK_ENEMY_RANGE`,
    *guess* 10 km) refuses a transfer (`EnemyNear`) and breaks a running one off as the
    crash dive does.
  The packs' lines "Reloading external torpedoes." / "External torpedoes reloaded." / "Bad
  weather. Cannot reload external torpedoes." / "We can dive now" (menu strings 4819–4821,
  4824) are the interface's: `EventLog::observe_status` says them when
  `StoresView.transfer` starts or ends with a torpedo brought down and `securing` runs out
  (not when an alarm broke the transfer off or a dive dropped it), and the refused start in a rough sea says 4821 (`Report::DeckWork`); only
  where the data has the string (stock does not).
Snapshot: `StoresView` (places as `Option<type index>`, `fore_extra`, `auto_loading`,
`transfers` (every deck order, with the work left and whether it has begun), `transfer`
(the one nearest done), `securing`: seconds left to secure the deck; `reload_held_by_sea`:
the storm holds the tube work under way; `tube_work` (per tube the
torpedo, loading or unloading, work left and total, begun or queued), `restows`, `crew_pace`
and `room_pace` per room, `room_damage` per room: what the weapons page shows,
`game/weapons-screen.md`). Tests: `tests/it/weapons.rs` `deck_transfer_*`, `auto_loading_*`,
`moves_*`, `a_refused_move_is_reported`, `deck_containers_*`, `deck_work_caps_the_telegraph_at_a_quarter_and_never_pauses_for_speed`,
`an_enemy_near_breaks_deck_work_off_only_with_the_extra`,
`a_crash_dive_breaks_the_work_off_and_the_deck_is_secured_in_whole_seconds`,
`drags_during_deck_work_with_eight_bow_containers_lose_nothing`,
`a_storm_holds_the_reload_near_the_surface_by_the_boats_own_limit`,
`a_held_reload_does_not_advance_and_resumes_with_its_work_kept`,
`an_ai_boat_is_held_by_its_own_depth`, `the_bow_and_stern_crews_bring_torpedoes_down_at_once`,
`the_stern_room_restows_in_a_load_time_once_its_tube_is_loaded`, `an_emptied_tube_reloads_by_itself`;
unit tests in `weapons/stores.rs` (`deck_orders_queue_and_the_one_nearest_done_runs`,
`deck_work_waits_while_the_room_works_on_a_tube`,
`under_the_weather_rule_nearly_done_finishes_and_the_rest_is_held`,
`an_enemy_near_stops_deck_work_only_with_the_extra`,
`restowing_takes_the_rooms_load_time_at_the_crews_pace`, `a_restow_onto_a_filled_place_swaps_both_in_one_work_time`,
`deck_work_stops_with_badly_damaged_tubes_or_silent_running`,
`an_alarm_drops_the_deck_orders_and_the_crew_secures_the_deck`; `weapons/transfer.rs`
`the_securing_draw_is_whole_seconds_from_270_to_781`); real data
`tests/it/real_weapons_page.rs`.
