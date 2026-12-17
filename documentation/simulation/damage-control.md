# Damage: damage control

Part of [damage.md](damage.md): repairs, the men who do them, estimates and the damage-control orders.

## Damage control

Module `damage::repair` (`src/crates/opensh-sim/src/damage/repair.rs`). Each tick for a live
boat: the damage-control team's place, and at every place all its work at once (leak
sealing, clearing the water, the structure and its hole, every item), and the reports.
The page's data is `PlayerView.damage` (`BoatDamageView`). A boat with nothing to repair
(no leak, no hole letting water in, no structure, outer-zone or item damage;
`Row::nothing_to_repair`) and its team at rest takes a short path with the same outcome:
an order where nothing waits is dropped, nobody works, the pumps as below.

| Step | Rule |
|------|------|
| Who works | Each location's own crew (crew compartment of the same id) at its strength `Crew::strength`: the men's effect now (fatigue, morale, wounds, deaths, moves) over that of the men placed there at the start, fresh and healthy (a compartment nobody manned at the start: over its slots of unit-effect men; 1 without a crew model). The work speed is in proportion: two thirds of the crew ≈ ×1.5 time, a third ≈ ×3, unmanned: no repair. A place works only with at least `MIN_MEN` (2) men not dead there, `MIN_MEN_DIESEL` (4) in the diesel room, the team's men counting where it works (twoteam/damage_control_spec_two_team.md 4.2 (A); wounded men count toward it, A?, though they add nothing to the strength): a room of one living man repairs nothing. Only a living man at the place counts: the bridge officer's share in the deck stations (he leads their guns, `crew.md`) repairs nothing on an empty deck casing or flak (manual: "crew present at a location repair any minor damage there"; observed: the deck casing nobody stood on stayed damaged). The damage-control team (crew compartment 11) adds its own strength, capped at 1, on top where it works, so a place works at most twice the full pace (`repair::work_speed`; twoteam/damage_control_spec_two_team.md 4.2, 4.3 (A)); a team of two or more repairs alone in a place nobody mans (the stock rosters place nobody in it, so by default only the compartment crews repair; observed in the original stock game: the team box held one icon and stayed empty). The minimum men hold at the tower, deck casing and flak too while surfaced. Leak sealing keeps its own rates (below). Nobody works (no repair, no clearing of water, no leak sealing) while rigged for silent running, with no exception (twoteam/damage_control_spec_two_team.md 4.5 (A)), outside the pressure hull while submerged, in a destroyed compartment, nor in one 99 % flooded (`INACCESSIBLE_FLOODING`) or 99 % damaged (`WRECKED_ROOM`): its men work at nothing (spec 4.1 (A)). |
| The team's place | The player's order (`CrewCommand::Repair(Some(location))`) while work waits there; else the most urgent reachable place: leaks first, then structure beyond 30 % damage, then equipment beyond 30 % (or not working), then the rest by damage. `RepairTeamMoved`. Refusals, with the data's lines and in this order (`repair::assign`): `NotAccessible` for a place the boat lacks (399); a destroyed compartment `CompartmentDestroyed` / `QuartersDestroyed` (416 / 415) and one flooded to `INACCESSIBLE_FLOODING` (0.99, spec 4.1 (A)) `CompartmentFlooded` / `QuartersFlooded` (381 / 380) (`repair::blocked`, also refusing crew moves into it: `crew::apply_command`); `Submerged` for the bridge, deck gun and flak under water (109); `NoDamageToRepair` where nothing waits, also where only destroyed items or items at whole damage are (they wait for port; 41); `NoRepairTeam` without a live man in the team (504). A dead or wounded man moved to the team: `DeadToRepairTeam` / `WoundedToRepairTeam` (409 / 410). The lines are the data's; when the original gives each is *not observed* (our reading of their wording). `CrewCommand::Repair(None)` returns to automatic. |
| Leaks | A location's scripted and sea-floor leaks are sealed while the rest of its work goes on: the leak decays with time constant 150 s (the repair pace, twoteam/behaviour_spec_two_team.md 6.15 (A)) / the best worker's rate (the team's efficiency, or the local crew at 0.5 × its efficiency factor) *(Normal team: 0.1 m³/s sealed in 1382 s)*, `LeakStopped` below 10⁻⁵ m³/s; the same in every set and with either realism setting. Breaches (torpedo and shell openings) are not sealed at sea. |
| Repairs | The men of a place do every job there at once, each at the place's full speed (twoteam/damage_control_spec_two_team.md 4.6 (A)): the structure (a compartment's, or the tower's, casing's or flak's zone: `CompartmentRepaired` with its location index) and every damaged item, all at one basic pace: a full fresh compartment crew repairs damage share `d` to whole in `base_time(d)` = 150 s × d (`BASE_PACE`, linear at every level; twoteam/damage_control_spec_two_team.md 5.1 (A); stock, realistic repair off: 15 s at 10 %, 45 s at 30 %, 105 s at 70 %, 142.5 s at 95 %, against the observed ~15 s / ~45 s / ~1¾ min / ~2½ min). The work is done in whole-second steps (`WORK_STEP_TICKS`): each second the share falls by speed × 1 s / (pace × modifiers); the spec's loss of the part-second remainder at each frame does not arise at the fixed tick. Modifiers: (1) "Realistic repair time" (realism option, strings 2315/2345; off on Easy, on in the Normal, Hard and Realistic presets) × `Tuning::realistic_repair_factor` = 2 for every repair; (2) the crew's speed (above); (3) the team on top; (4) equipment only (not structure, not leaks) × `Tuning::equipment_repair_factor`: stock 1, OAE and GWX 60 from the packs' patch settings file `Val1` (data), so a 10 % / 30 % / 70 % / 95 % item takes 15 min / 45 min / 1¾ h / 2½ h (realistic on: 30 min / 1½ h / 3½ h / 5 h). Jobs are not queued and the pace is not shared between them: a room with three damaged items repairs each as fast as one alone (spec 4.6, correcting twoteam/behaviour_spec_two_team.md 6.3 in its 12.1). The structure's hole shrinks with its damage at the same pace (spec 5.4 (A)): a stock command room holed by a half with realistic repair on stops taking water after about 75 s (its `Critic Flotation` 0.25). The item's `TimeRecovery` class (1–3, data) is not used for the time: one pace holds for every repair (the class's meaning stays Likely, `notes/content/rules/damage-zones.md`). Long-lasting damage (observed: hull, deck casing, electric engines, compressor and stern quarters damaged for 5–9 minutes and more while the torpedo room, hydrophone and radio were fixed in about 10 s) comes from where the men are, not from per-item times: the items that stayed damaged were all in places nobody was in (the electric room and the stern quarters of a surfaced boat, the deck casing with the gun crews below, where they start: `simulation/crew.md`), and the hull is never repaired at sea. Repairs run on game time (one tick of `DT`), so time compression speeds them up in real time. `CompartmentRepaired`, `EquipmentRepaired { slot }`. Destroyed items and compartments, items at whole damage whatever their `Destructible` (spec 5.6 (A)) and rooms 99 % damaged (spec 5.4) are not repaired at sea in any set: they wait for port. |
| Page clocks | A room's clock (`LocationView::clock`, drawn at the page data's "clock damage till 30 %" position, which is only a name) runs while its structure damage is above its `Critic Flotation` and ends there: the time to bring it down to that line at the place's speed, so it ends when the hole stops letting water in (twoteam/damage_control_spec_two_team.md 5.7 (A)); nothing below the line, nor for a destroyed room. A location's info text (`LocationView::repair_time`) is the time until its leaks are sealed and its shown damage (the larger of structure and the mean of its equipment) is down to nothing, every job at once at the place's speed; items that wait for port keep their share; `LocationView::estimate` is what the page shows: rounded up to whole `Tuning::repair_estimate_step`s (OAE and GWX: one hour, so even a short job reads "01:00", `hh:mm`, mod-pack documentation (clean-room rewrite) and observed play); stock shows the time as it is (`mm:ss`, `h:mm:ss` from an hour). Flooding clocks are never rounded; the flooding clock (`LocationView::flood_time`) runs to the room being full at its present inflow (observed, `notes/observed/crew/repair.md`; spec 5.7). `EquipmentView::repair_time` is an item's time to whole (`None` for an item at whole damage). |
| Flood water | The crew clears the water standing in its room at the repair pace: a whole room in `FLOOD_CLEAR_PACE` (150 s) for a full fresh crew, linear in the room's share (a tenth-flooded room about 15 s), divided by the crew's speed (the team on top where it works) and slowed by "Realistic repair time" as every repair (twoteam/behaviour_spec_two_team.md 6.15 (A), twoteam/damage_control_spec_two_team.md 5.5 (A); the observation that the damage page's recovery clock follows the men in the room, `notes/observed/crew/repair.md`, agrees). The water is cleared while the hole still lets water in, at the same time as the hole is mended: the level falls only once the clearing beats the inflow (spec 5.5). A room 99 % flooded or more is never cleared at sea and its men work at nothing (spec 4.1, 5.5); nothing is cleared while rigged for silent running, nor in a destroyed room. The page's "Flooding Recovery" clock (`LocationView::recovery_time`) is the time for the water standing now, the inflow not allowed for (observed). |
| Pumps | The pumps move ballast and trim water only, never flood water (twoteam/behaviour_spec_two_team.md 6.16 (A)): they no longer empty the compartments (`physics`' trim pumps keep their own account). Their output, shown on the page (`BoatDamageView::pump_capacity`), is 0.025 m³/s (`PUMP_RATE`, twoteam/diving_spec_two_team.md 2.6 (A): about 25 litres a second) × pump health × (1 − keel / 180 m), falling in a straight line to nothing at 180 m (`PUMP_LIMIT_DEPTH`, spec 6.16 (A), twoteam/damage_control_spec_two_team.md 6.2 (A); no data value in any set); `physics`' pumps stop at the same depth (`PUMP_DEPTH`). Electric: with a flat battery and no diesel running they stop (`repair::pump_health`); no power draw or rule is in any set's data, so they do not drain the battery (open value). Blowing the tanks is physics'. |
| Open hatches | None: no rule passes water from one room to another and a ruined room does not flood its neighbours (twoteam/damage_control_spec_two_team.md 4.1 (A?)); the interior hatches are a fitting only (`simulation/fittings.md`, "Hatches"). Men sent into a room at 99 % damage or flooding are refused with 416 / 381 (415 / 380 for the quarters); whether the team's own order is refused the same way was not traced (A?). |
| Reports | `FloodingChanged { level }` when a compartment's flooding level rises (leaking, light ≥ 5 %, serious ≥ 30 %, critical ≥ 70 % *(guess)*; strings 570–574); `FloodingUncontrolled` when the inflow the crew cannot stop (breaches, destroyed compartments) exceeds what the crew clears from the room (a whole room per `FLOOD_CLEAR_PACE`, string 4518), again after it fell under 90 % of it. |

Numbers (`tests/it/damage_control.rs`, VIIC-sized stand-in, its three-man command room): the
main pump repaired from 10 / 30 / 70 / 95 % damage in 15 / 45 / 105 / 142.5 s with realistic
repair off and twice that with it on (page estimate and run agree); with the packs' factor
60 the pump at 30 % reads 45 min (1½ h realistic) while the command room's structure at
30 % still takes 45 s; one man dead ×1.5, two (one man left, under the two a place needs) or three: no repair; the full team sent
there halves the time (at most twice the pace) and repairs in an empty room; the refusals above, each with its
line (`repair_refusals_follow_the_data_lines`). Each class's compartments on the data
(`tests/it/real_damage_control.rs`, all three sets: `real_damage_control_compartment_sets`
for IIA, IID, VIIB, VIIC, IXB, IXC, IXD2 and XXI, with the crew layout and the damage page;
`real_damage_control_type_ii_compartment_floods`: a IIA's bow room breached at 0.3 m³/s
(at 50 m) 30 m down is 0.65 / 0.92 / 1.0 full after a minute in stock / OAE / GWX, its
neighbours dry). A stock charge about 6 m off the hull abreast the control room of a boat
at 60 m opens two leaks that the team seals in 65 s (the local crews alone 102 s); a breach
of 0.03 m³/s (at 50 m) is held by the pumps down to 67 m, at 30 m nothing stays, at 120 m
it is reported uncontrolled and the boat fills. On the data (`opensh/tests/it/real_repair.rs`,
the slice's VIIC and data crew, all three sets): the factor read from the data, the pump
at 30 % 45 s × factor, the command room's structure at 30 % 45 s in every set. History
has repairs at sea from hours (re-welding a seam, 3–4 h) to two days (tanks) and dock
work for batteries and structure (`notes/history/uboat-damage-and-losses.md`): the packs'
60-fold times come close to it, stock does not. The observed quick repairs (≤ 8–11 s at
the default realism, realistic repair on) fit damage of about 3 % on this curve; the
observed 10 s at about 7 % is the same curve with realistic repair off
(`notes/observed/crew/repair.md`). Still to observe: a timed repair of a known damage with
realistic repair on and off (`open-values.md`). Before tuning the quick repairs (17–55 s
in the shelling runs against about 10 s observed) compare like with like (observed): the realism option "Realistic repair time" and the packs' patch settings file repair
factor (`Val1`, 60) both stretch repairs a lot, so the observed run's settings must be
matched first. Long-lasting damage on the data (`tests/it/real_damage_control.rs`,
`real_damage_control_long_lasting_damage_where_nobody_works`, the slice's VIIC surfaced with
its data crew, the gun crews below where they start, realistic repair on, all three sets; the
packs' gun crewmen the bow quarters cannot hold, who start in the stern quarters, are moved to
the manned rooms): 3 % damage on the hydrophone, the command room, the bow torpedo room and
the tower's zone is repaired in 8–9 s; the port motor, compressor, aft batteries and snorkel
at 30 %, the electric room and stern quarters at 10 % and the deck casing's zone at 10 % are
untouched after 9 minutes; the hull keeps its integrity. `real_damage_control_outer_zones`:
every class's tower, casing and flak zones with their set's values, their items' parents and
the casing box; `tests/it/damage_control.rs`
`the_tower_casing_and_flak_are_repaired_by_the_men_posted_there`: the watch repairs the
tower in the basic time, the empty casing and flak wait until the deck gun is manned, nobody
works outside submerged.
`real_damage_control_realistic_vulnerability`: an explosion of 2000 15 m off the slice's
boat takes 0.33 of the stock hull (packs 0.16), 1.5 times that with the switch on.

Gaps: the compressor's health is linked to the tanks through the HP air it refills
(`supplies.md`); the team refusals 409/410 and the class compartment sets are modelled
(above). The tower, casing and flak zones' structure does nothing by itself yet (the gear on
them carries the effects); explosions above the water (`apply_hit` on a boat) do not reach
them.

**Damage zones later:** `Hull` and the compartment vector are the seam. The `.zon` boxes
(`Boxes[].Type` = `Zones.cfg` zone id, `notes/formats/zon.md`) become the compartments: each
with its own position range, `HitPoints`, `Armor Level` (penetration), `Flotability` (its
share of R instead of equal shares), `FloodingTime` (instead of the charge-scaled inflow),
`Critical`/`Critical Chance` (ships: `damage::critical_chance`), `Crash Depth` (read by no consumer: the sinking model has no per-zone collapse) and effects (`fire`, `ZoneEffect` events); hits pick zones by box test instead
of the length overlap. The boat's compartments add crew, systems and repair
(`notes/content/rules/damage-zones.md`). The events and the public queries
(`integrity`, `flooding`, `compartments`) stay.

To measure in the original: time from one torpedo hit to the sinking message and to
disappearance for a small merchant, a large cargo ship, a tanker, a liner and an escort; how
many hits each needs; trim/list direction and size while afloat; whether ships capsize, go by
the bow or break in two; whether near misses damage; whether pumps or cargo matter.
