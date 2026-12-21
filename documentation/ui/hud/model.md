# HUD: model and commands

## Model and commands
- `HudModel` (all optional data `Option`/defaults): `station`, `unavailable` (stations that
  cannot be manned now: their stations-column buttons disabled, `UiState::set_enabled`),
  `clock` (s since midnight: the HUD clock, the time of day at the boat's longitude,
  `opensh_hud::game_hud::hud_clock`; `dials-and-tdc.md`, "The HUD clock"),
  `compression`, `compression_limited`, `paused`, `heading`, `ordered_course`, `speed` and
  `ordered_speed` (knots), `telegraph` (the order), `answered_telegraph` (the engine room's
  answer), `rudder` (degrees, + = starboard), `ordered_rudder` (`None` while steering a
  course), `depth`,
  `ordered_depth`, `periscope_depth` (the height scale's red marker: at a periscope station
  the keel depth at which its head would stand at the water, else the class's periscope
  depth), `crush_depth` (readout red at 90 %), `battery`, `battery_banks` (the fore and aft
  batteries' charge 0..1, dial types 37 and 38), `shaft_rpm` (port and starboard, signed,
  negative astern; dial types 2 and 3),
  `fuel` (0..1), `co2` (the type-39 dial, 0..1: stock the CO₂ level, the packs the bottled
  oxygen used), `compressed_air` (share 0..1, drawn on the dial's own kg/cm² `RealVal` scale),
  `silent_running`, `noise` (0..1, own radiated noise), `detection_time` (seconds until an
  enemy gains the boat, `opensh_sim::attention::player_detection_time`: the stealth meter
  shows the first level whose name's minutes reach it, `3 min - highest` .. `1000 min -
  lowest`, the quietest with no enemy in reach; green at flank alone),
  `noise_meter_hidden` (realism `NoNoiseMeter`: the meter's levels stay hidden), `contacts`, `tubes` (`TubeModel{stern, lamp, torpedo}`), `tube_doors` (each tube's outer door, 0 shut
  ..= 1 open, dial types 48–53), `selected_tube`,
  `torpedoes_running`, `tdc` (`TdcModel`: bearing, range, AOB, target speed, gyro,
  torpedo depth/speed, magnetic, salvo/spread, auto-update, lock, target name, run time),
  `periscope_raised`, `periscope_cover` (the periscope cover's share slid off the view,
  `None`: shown or hidden by `periscope_raised`), `zoom`, `night`, `chronometer`,
  `stopwatch_running` (the stopwatch items' second frame), `recognition_manual`, `log`
  (`LogLine{time, role, text}`, newest last; an empty `role` drops the role column),
  `orders` (mission orders text), `captains_log` (entries, `|` = line break),
  `radio_messages` (`LogLine`s, newest last, each with its `category`, received or sent:
  the radio page's upper or lower list; the message log ignores it); the three lists are `SharedList`s: the game
  keeps them between frames and each model copies a pointer; a change gives a list a new
  revision, and the HUD lays a list's text out again only on a new revision (readouts are
  formatted again only when their value changed), `recognition` (`RecognitionModel{entry,
  selected}`, the manual's open page), `stadimeter` (`StadimeterModel{mast, angle, range,
  measuring}`, the notepad's range sheet), `crew` (`CrewModel{date, boat, hull_integrity,
  boat_type, compartments: [CompartmentModel{name, efficiency, crew: [look], members,
  dead, officers, badges, capacity, fatigue, wounded, needs_rest, files: [ManView]}]}`,
  looks by `crew_look(officer, wounded, dead)`, per man his fatigue, wound, needs-rest mark
  and file (`ui/hud/crew-and-damage.md`); names are
  the layout's compartment strings, e.g. `bow torpedo`; `None` leaves the page as drawn),
  `attack` (`AttackModel{pattern_tubes, pattern: PatternModel{straight_run, auto_run,
  second_gyro, leg, angle}, solution_valid}`: TDC data beyond `TdcModel`, which the game
  fills field by field), `damage` (`DamageModel{boat_type, compartments:
  [DamageCompartmentModel{id, level, flooding, repair_time, flood_time, destroyed}],
  systems: [DamageSystemModel{slot, status, health, variant}], team, team_order,
  team_available, team_power}`; `id` = crew compartment id, `level` the colour 0–3,
  `status` 0 functional .. 3 destroyed; `None` hides the overlays).
- `AttackCommand` (from `take_attack_commands`, a third list so the game's matches over
  `HudCommand`/`TdcSetting` stay complete): `StraightRun(m)`, `SecondGyro(deg)`,
  `PatternLeg(m)`, `PatternAngle(deg)` from the TDC page's pattern dials (data types
  20–23). Game side: `TdcCommand::StraightRun(Some(m))`, `SecondGyro(rad)`,
  `PatternLeg(Some(m))`, `PatternAngle(|rad|)` (the dial runs −180..180°; the sign's
  meaning is Unknown).
- `PageCommand` (from `take_page_commands`, a separate list so `HudCommand` stays as the
  game matches it): `RecognitionPage(±1)`, `RecognitionSelect`, `Stadimeter` (the range
  sheet's measure button), `LogEntry(text)` (captain's log editor OK), `SendStatusReport`,
  `SendContactReport`, `TorpedoCard(Option<type>)` (weapons screen: a torpedo clicked;
  `None` when its open card was clicked again).
- `HudModel.card` (`TargetCard`: ship, range, AOB, speed, each optional): the optics'
  notepad rows, drawn as `2942m`, `46Port`, `8Kts` (strings 2027, 2704/2705, 2700), dashes
  when empty. The notepad's row labels are transparent `Display=0` buttons with their own
  `StatesColors`; `draw` gives such labels the state colour alone.
- `HudModel.weapons` (`WeaponsModel`: boat type, auto loading, bow and stern tubes as
  `WeaponsTube` {torpedo type, lamp, work}, bow/stern stores and external containers place by
  place as `Option<type>`, `fore_extra` (the bow room's last places, drawn on red plates in
  the "Extra Reserves" row; `WeaponGroup::place` maps screen slots to store places), the
  open card): shows `Page torpedo` (`hud::weapons`) over the station; slot pictures are
  cell = type of `tmstor00.tga`, the card is menu string 622 + type. Torpedoes are dragged
  (`PageCommand::MoveTorpedo`; the picture follows the pointer through `UiState::set_offset`)
  and the tick sends `PageCommand::ToggleAutoLoading` (`game/weapons-screen.md`, "Weapons screen").
  The work under way on a place comes as `SlotWork {kind: Loading / Unloading / Moving /
  Arriving, torpedo, queued, seconds_left, stern, done}` on the tubes (`WeaponsTube::work`) and in
  `fore_external_work`, `aft_external_work`, `fore_reserve_work`, `aft_reserve_work` (the game
  builds them in `opensh_hud::game_hud::weapons_model` from the simulation's stores: nothing
  moves instantly, every move or swap is work done at the room's pace); the model also carries
  the two torpedo rooms' structure damage (`room_damage`; above 0.6, `WRECKED_ROOM_DAMAGE`, every tube of that room shows a stand-in
  picture, loaded or not, and opens no card) and `submerged` (the deck containers show stand-ins while dived). What the
  page does with them, its pictures and its tooltips: `game/weapons-screen.md`;
  `UiState::set_fill(id, Some((cell, share)))` draws a second cell over a bitmap array's left
  `share` of its width (a place's picture changing over as the work goes on).
- `UiState::set_tint(id, Some(rgba))`: draws a bitmap item in that colour instead of its
  `Color` (the red extra-reserve plates).
- `recognition::load_book(&vfs, lang)`: the manual's pages, one per sea unit with a
  silhouette (`data/Sea/<unit>/<unit>.cfg` `[Unit]` ClassName, UnitType, Length, Width,
  Displacement, MaxSpeed, Draft, Mast; `<unit>_sil.tga`; display names from
  `data/Sea/<Language>Names.cfg`), merchants first, then by type and class id, the same
  in every language (stock 49, OAE 185, GWX 170; the units without a silhouette are the
  props: icebergs, buoys, barriers). The game's own pages use this list and order.
  The game keeps the index and passes `book[i].entry` in `HudModel.recognition`.

## `HudCommand` → simulation
`HudCommand` → simulation (`opensh-sim` `Command`), the game's job:

| `HudCommand` | `Command` |
|---|---|
| `Telegraph(t)` | `Telegraph(EngineOrder)` (same ten steps, four astern) |
| `Speed(kn)` | `Speed(kn × 1852/3600 m/s)` |
| `Course(deg)` | `Course(rad)` |
| `Rudder(deg, + stb)` | `Rudder(rad)` |
| `Depth(m)` | `Depth(m)` |
| `Surface` / `PeriscopeDepth` | `Depth(0)` / `Depth(depths.periscope)` |
| `CrashDive` | `CrashDive` |
| `EmergencySurface` | blow ballast (`Depth(0)` until the sim has it) |
| `SilentRunning(b)` | `SilentRunning(b)` |
| `Tdc(TdcSetting::…)` | `Tdc(TdcCommand::…)` (bearing, range, AOB, speed, depth, speed setting, pistol, salvo, spread, auto-update); `SalvoPreset(n)` → the boat's preset `n` as `SalvoTubes` + `Salvo(true)` |
| `Fire` / `ToggleLock` / `SelectTube(i)` | `Tdc(Fire)` / `Tdc(Lock)` / `Tdc(Tube(i))` |
| `PeriscopeLever(1 / -1 / 0)` | `Periscope{scope, extension: 1 / 0}` while held, `Periscope{scope, extension: current}` when let go (the station's scope) |
| `Station(s)`, `TimeCompression(±1)`, `TogglePause`, `TogglePeriscope`, `ToggleRecognitionManual`, `OpenPage`, `MapTool`, `UnknownMapButton`, `Shortcut` | game / camera, not the simulation |
| `OfficerOrder{officer, order}` | the remaining officer orders by their layout name (`&Report ...` etc.); the chief's report dials with tooltip 2819 / 2821 / 2822 are bound as the orders "Fuel Level", "CO2 Level", "Compressed Air Level" (`bind_supply_report`) |
| `DamageCommand::AssignTeam(id)` (from `take_damage_commands`) | `Crew(CrewCommand::Repair(id.and_then(\|k\| Compartment::from_id(k.into()))))` |
| `PageCommand::MoveCrewman{member, to}` / `BuryDead` / `ManStation(name)` (from `take_page_commands`) | `Crew(CrewCommand::MoveMember{member, to})` (`to` by `game_hud::compartment_named`) / `Crew(CrewCommand::BuryDead)` / `Crew(CrewCommand::Station(c))` |
