# Crew

## Crew

Module `crew` (`src/crates/opensh-sim/src/crew/`; data: `notes/content/rules/crew.md`;
manual: `notes/manual/crew-and-damage.md`). Runs after the TDC in the tick
(`crew::update`), reading the boat's depth and the tick's torpedo events.

| Item | Rule |
|------|------|
| Who | Only units given a `Crew` (`CrewState::assign`); the player's boat via `crew::load_player_crew(vfs, state, crew_rating)`. `crew::efficiency` is 1.0 for every other unit. |
| Loading | `load_crew(vfs, class, tier)`: rules from `Basic.cfg` (`[CREW_n]`, `[COMPARTMENT]`, `[FATIGUE_COEF]`), layout from the `[SUBMARINEn]` whose version name ends the class name (else the roman type after `Type`, else Type VII), roster `data/Cfg/crew_config_<II\|VII\|IX\|XXI>_<tier>.cfg` *(data)*. Tier from the mission's `CrewRating`: 0-1 → 1, 2 → 2, 3-4 → 3 *(guess)*. |
| Placement | Named roster slots in slot order; each man in his start compartment while it has a free slot (`RosterEntry::start_compartment`, observed on four boats' barracks pages at career start, `notes/content/rules/crew.md`): `NrComp`, except id 4 = the bow torpedo room (the tier-1 rosters' torpedo crew), the gun crews (ids 9 and 10) = the bow quarters (stern quarters on a boat without them), in port and at sea, surfaced or submerged (observed: the barracks page at career start; the damage page at the start of a mission at sea, a surfaced stock VIIC with the deck casing and the flak empty, `notes/observed/crew/repair.md`, "Who was where"; the guns are manned by order), another compartment the boat lacks (the II's and XXI's stern torpedo room) = the quarters of his roster slot (67-82 bow, 83-98 stern), else not aboard; `NrComp = -1` = not aboard (`ashore`); men of a full compartment go to the quarters, bow first. |
| Compartments | Ids 0 bridge, 1 radio/sonar, 2 command room, 3 diesel, 4 electric, 5 bow torpedo, 6 bow quarters, 7 stern quarters, 8 stern torpedo, 9 deck gun, 10 flak, 11 damage-control team *(data: one numbering for rosters, `[SUBMARINEn]` and `[FATIGUE_COEF]`)*. A boat has the `Comp<k>` ids of its section plus both quarters and the team. |
| Slots | Observed on the crew screen per type in screenshots of the original (`notes/observed/crew/crew-screen.md`; leader seat + places): `[II, VII, IX, XXI]` bridge 5, radio 2, command 6 (CE, NO, WP + 3), diesel and electric 7/9/9/11, bow torpedo 11/15/15/13, bow quarters 15/17/17/17, stern quarters 7/9/13/17, stern torpedo –/7/9/–, deck gun –/3/3/–, flak –/1/2/– (VIIB 1939, IXC 1943). With the boat's fit (`guns::fitted::fit_crew_places`, after the fit is put on the boat; `Crew::set_gun_places`) the flak has one place per `A01`/`A02` gun position and two per `S0<k>`, the deck casing its type's places only with a deck gun (*guess* fitting the eight stock boats' crew screens, `notes/content/rules/crew.md`); men beyond the new places go to the quarters; a compartment listed with no places stays as a title (`BoatLayout::labels`, `CrewView::labels`). Team 11 (1 + 10), observed on a Type VIIC's crew page in the original stock game (observed: the reference), the other types the same *(guess)*; its thresholds from the data's next larger row (12 men: 6.1 / 7.8 / 16). |
| Effect of a man | `QualEffect` of his rank if he holds the compartment's qualification, else 1 *(guess: key name; manual: specialists raise efficiency)*; × `1 − CoefFatigue·fatigue` × `1 − CoefMorale·(MoraleMax − morale)` *(guess: key names)*; wounded × 0.5 *(guess)*, dead 0. Qualification per compartment: bridge watch, radio radioman, command helmsman, engines machinist, torpedo rooms torpedoman, quarters medic, guns gunner / flak gunner, team repair *(data: roster petty officers carry the matching one)*. |
| Efficiency | Sum of the men's effect against the `[COMPARTMENT]` row whose `NumberOfCrew` equals the compartment's slots (next larger, else largest): below `Interval1` None, to `Interval2` Minimal, to `Interval3` Normal, else High *(data; key = slot count: Likely)*. The bridge officer leads the three top stations: the deck gun and flak add `BRIDGE_OFFICER_SHARE` (0.84, *fitted* to the observed bars) × his effect there; a gun is None without a man at its own places (observed, confirmed in play: officer + one man works the deck gun, the officer alone not the flak). `EfficiencyLevel::factor`: None 0, Minimal 0.5, Normal 1, High 1.25 *(guess)*. |
| Fatigue | Per 10 minutes (`FATIGUE_RATE_SECONDS` = 600; the data's rates fit it), `k` = 0 surfaced, 1 submerged *(Likely)*: `RegularFactor<c><k>`, + `SpecificFactor<c><k>` while the compartment works, + `BadWeather<c>` surfaced in rough sea; clamped to the rank's `FatigueMin..Max`. Working: bridge, radio, command always; diesel surfaced with the telegraph off stop; electric submerged with it off stop; torpedo rooms while a tube of the room reloads; guns while firing and the team while repairing (hooks `Crew::set_guns_firing`, `set_repairing`). Quarters: rest recovers the rank's `FatigueStep` per 10 min (seaman about 30 min from the maximum, petty officer 50 min, officer 2 h; observed), the quarters' negative `SpecificFactor` if the rank has no step. Stock: hard station 0.05 per 10 min (worn out in 100 min), quiet 0.01 (8.3 h); `BadWeather` 0.02 in rough sea surfaced. |
| Fatigue rules of a set | Decorations: a man's fatigue ceiling is his rank's `FatigueMax` less `CrewMember::fatigue_ceiling_cut`, the career's medal bonus (`Basic.cfg [MEDALS_CREW] DecreaseFatigueMax` 0.1 per medal, all three sets, *data*; `Crewman::roster_entry`). `CrewMember::fatigue_immune`: he no longer tires (rest still recovers); set when a career crew is built (`outfit::career_crew`) for holders of the German Cross under `tuning::CrewTuning::fatigue_immunity` (profile `[CREW] FatigueImmune`: OAE officers, GWX everyone; stock nobody; `FatigueImmuneQualified=true`, OAE: only men holding every qualification their rank allows, `Crewman::fully_qualified`, *our* reading of "enough qualifications"). `CrewMember::compartment_boost`: while he is alive in a compartment its effect sum is × (1 + boost) (several holders: the largest), set when a career crew is built for holders of the Knight's Cross under `CrewTuning::knights_cross_boost` (profile `[CREW] KnightsCrossBoost`: GWX 0.25, *our choice*: the pack's documents say only that a holder raises his compartment's efficiency; stock and OAE none). `CrewTuning::idle_engines_rest` (GWX, `[CREW] IdleEnginesRest`): men in an engine room that is not working rest as in the quarters (the rank's `FatigueStep`). `CrewState::fatigue_held` (set by the order `Command::HoldFatigue`, which the game gives for the GWX compression rule, `attention.md`; saved): fatigue neither builds nor recovers; wounds still heal. |
| Rough sea | WMO sea state ≥ 4 *(guess)*: guns cannot be manned, bad-weather fatigue. |
| Automatic moves | Dive (or start submerged): the diesel crew moves to the electric room while it has slots (manual); bridge and gun crews go to the quarters (menu: nobody outside submerged). Surface: the men moved come back to the diesels *(guess: the manual names the dive only)*; an empty bridge gets the watch officer back first (if healthy in the quarters, *our choice*) and a watch from the quarters (manual). Guns manned: the watch goes to the quarters, its officer staying (observed, `notes/observed/crew/crew-screen.md`); guns empty again: that watch returns (manual). |
| Orders | `crew::apply_command(state, unit, CrewCommand)`: `Man(c)` (men from the quarters until Normal or full; the damage-control team every place (1 + 10, observed), from the quarters, then the bridge watch (its officer stays) and the gun crews, so surfaced and dived give the same team (filling to Normal left 4 / 3 men surfaced in stock / GWX, whose deck crews held the rest, against 8 dived); a gun station already full of men, as the crew config mans them at the start, is accepted rather than refused; other full rooms still give "compartment full"), `ToQuarters(c)`, `MoveCompartment { from, to }` (as many as needed, or all), `MoveMember { member, to }`, `BuryDead` (surfaced), `Station(c)` (the crew page's double click on a top title: every place of the bridge, deck gun or flak from the quarters, qualified men first, officers not taken; the bridge sends the gun crews below, a gun the watch but its officerscreenshots; other compartments as `Man`). Refusals (`CrewRefusal`, kept in the view) follow the game's messages: compartment / quarters full, no crew, same compartment, already in quarters, outside while submerged, guns in rough sea, watch and guns together, bury submerged, not accessible; men sent into a destroyed or flooded (90 %) compartment are refused with the data's "Compartment / Quarters destroyed!" (416 / 415) and "Compartment / Quarters flooded!" (381 / 380) (`damage::repair::blocked`, our reading), a dead or wounded man moved to the damage-control team with 409 / 410; the team's own orders: "Damage control". |
| Officers' posts | `crew::posts`: six posts (`Post`), one per bottom-bar portrait. Roster `Index` 5 the watch officer (bridge), 3 / 13 / 8 the CE / NO / WP (command room) *(guess: order)*; the radioman and the sound man the radio room's first and second man in roster order (the data's compartment 1 has two places and every roster two radiomen; *our reading*). `Crew::at_post(Post)`: an officer alive in his post's compartment (an officer's post nobody holds counts as held); submerged the watch officer, gone below with the watch, holds his post while alive aboard (his portrait stays lit, observed in the original; *Likely*); a radio-room post while a living man sits in its place (no radio room: held). Wounds and fatigue do not empty a post. `refuse_orders` (before the orders are applied) drops each order whose post is empty (`post_of`: the CE's telegraph, speed, course, rudder and depth orders from every control, crash dive, blow ballast, snorkel, silent running, propulsion, decoys; the navigator's `EchoSounding`; the sound man's ping; the radioman's radar, warning receiver and reports; the watch officer's gun orders) with `PostEmpty(post)` (strings 4970–4975, each post its own line; the helm's 4970 as observed in the original). The player's recharge mode submerged without the snorkel (`RechargeSubmerged`, 4408) and the snorkel without one or with the keel more than 1 m below `SnorkelDepth` (`SnorkelNotAvailable`, 4417; lowering always works) are refused; fire at will at a fitted gun that is not crewed too (`DeckGunNotCrewed` 647, `FlakNotActive` 655 with the flak empty, `FlakCrewShort` 661 with men there but too few). The HUD's refusals for missing equipment are `CrewRefusal`s too (`NoDeckGun` 4522, `NoFlakGun` 4523, `SonarOff` 4909). Each with `SimEventKind::OrderRefused`; nothing else changes. `CrewView::away` lists the posts not held; `CrewView::voices` (`Crew::post_voices`) each post's man's voice, the roster's `VoiceIdx` (`CrewMember::voice`, saved; the officers' reports are said in it, `game/sound.md`). The HUD's own checks: `ui/officer-orders.md`. |
| Morale | Wounded / killed (`Crew::wound`, `kill`): every man aboard changes by his rank's `Wounded` / `Dead`; a hit by one of the boat's torpedoes `TorpedoHit`; a ship it hit sinking `SunkShips`; clamped to `MoraleMin..Max` *(data values, use Likely)*. `MoraleStep` unused (meaning unknown); `FatigueStep` is the quarters' recovery. |
| Health | `Crew::wound(member, hp)` lowers hit points (0 = dead); the dead keep their slot until buried. Wounded men in the quarters regain 1 hit point per hour *(guess)*. |
| On deck | The crew on deck are men of the quarters (`Crew::on_deck`; `simulation/fittings.md`, "Deck men"): they keep their places, and a shell on the deck casing may wound them as the deck-gun crew. |
| Snapshot | `PlayerView::crew`: per compartment the men, slots, level, factor, the bar (effect / `Interval3`, 0..1; *guess*: the bars in screenshots of the original, are continuous) and mean fatigue; per man rank, qualifications, morale and fatigue as fractions of the rank's maximum, health. |

**Arrangements** (`crew/arrange.rs`, `CrewCommand::Arrange(Arrangement)`; the crew page's six
squares, strings 423..428: Damage Control, Submerged Attack, Submerged Cruise, Surface Attack,
Surface Cruise, Surface Anti-Air). One order rearranges the whole crew; no fatigue change,
speech, sound or message, and the realism settings do not matter. Damage Control works at any
time, the two submerged ones only dived, the three surface ones only surfaced; one of the
wrong state does nothing and is not a refusal (`last_refusal` stays). `Arrangement::plan` is
one table per arrangement: rooms to man (most needed first, some only surfaced or dived),
rooms to draw men from (the quarters always are) and rooms emptied to the quarters first.
No arrangement mans the bridge and a gun together (Surface Attack and Anti-Air empty the
bridge, Surface Cruise empties the guns). Rooms the boat lacks are skipped
(`BoatLayout::has`), so are outside rooms dived, the guns in a sea too rough for them
(`Env::guns_rough`) and rooms destroyed or flooded to `arrange::SKIPPED_FLOODING` (0.99, the
observer's "practically full"; not the repair work's `INACCESSIBLE_FLOODING`; found by
`DamageState::ruined_rooms`, passed in by `apply_command`); the skip is silent. By hand bridge,
deck gun and flak can be manned together (`CrewRefusal::WatchAndGuns` is no longer given; a
watch put on the bridge while the guns are manned stays). Remaining refusals: destroyed
room, flooded room, gun not accessible, full room. A room is manned until it works at Normal
(the damage-control team: every place), each man the best for it by `best_man` (qualification,
effect, lower fatigue) among the allowed sources; rooms being manned are never drawn from; the
bridge officer stays on the bridge. The rooms are our reading of the observer's account
(`notes/observed/crew/crew-screen.md`), the places and qualifications are the data's.

**Where efficiency applies** (`crew::efficiency(state, unit, System)`, 1.0 for units without
a crew; a factor of 0 means the system does not work). Together with the boat systems' health
(`damage::system_health`, 1.0 for ships), all *guess* in form:

| System | Effect |
|--------|--------|
| `Propulsion` (diesel room surfaced, electric room submerged) | Plant's maximum speed × min(efficiency, 1) × engine health (diesels surfaced, electric motors submerged) × propeller health (a High crew does not exceed the rating). |
| `Diving` (command room) | Ballast flood/blow rate and the helmsman's depth rate × efficiency; the dive planes' share of the depth rate × mean bow/stern plane health (wrecked planes: ballast only). |
| `Steering` (command room) | Rudder rate × efficiency × rudder health (0: the rudder stays where it is). |
| `BowReload` / `SternReload` | Reload work (the data's seconds) runs down at the room's reload speed × bow/stern tube health per second (`crew::reload_speed`; a room below `Interval1` with men in it at the Minimal speed scaled by its effect / `Interval1`, `simulation/weapons.md`); 0 (an empty room) stops the reload (`TubeView::reload_stopped`). `TubeReloaded` when done. |
| `Lookouts` (bridge surfaced, command room submerged) | Effective visual range × efficiency. |
| `Hydrophone` (radio room) | Hydrophone and sonar ranges × efficiency × set health (clamped to 1). |
| `Repair` (damage-control team) | The team's efficiency where it is: its place and leak sealing ("Damage control"; the local crews seal at 0.5 × their factor on their own, manual); repairs scale with `Crew::strength` instead (the compartment's crew, the team's on top); 0 while rigged for silent running (manual). `CrewCommand::Repair(Option<Compartment>)` sends it (handled by `damage::repair::assign`). While it seals or repairs the team counts as working (fatigue). |

Start crews (`real_missions_slice_wired`, slice Type VIIC, tier 3): stock every system High
(1.25) except the empty damage-control team; OAE torpedo rooms below Minimal (the roster keeps
the torpedo men in the quarters: no reloads until the player mans them), propulsion and
hydrophone Normal; GWX stern room and engines Normal, the rest High.

Crew orders go through the order stream (`Command::Crew`). Missions and the slice load the
player's crew (`mission::finish_scenario`).

Tests: `tests/it/crew.rs` (synthetic rules and roster: placement, the four states, system
factors, fatigue and rest rates, dive/surface and gun moves, rough sea, orders and refusals,
wounds and burial, snapshot, determinism over 4000 ticks); real data `tests/it/real_crew.rs`
(`real_crew`): all 12 rosters of each set load (stock, OAE, GWX; about 50 ms per set), the
`[COMPARTMENT]` keys are 13 distinct slot counts with rising thresholds, and every stock start
crew runs the diesels and the command room.

Wiring tests: `tests/it/wiring.rs` (synthetic crew, all compartments Normal): full ahead 120 s
8.05 m/s with or without the crew model, 0 with the diesel room empty, 3.65 with the diesels
at 50 %; a 60 s dive from 10 m reaches 34.1 m, 10.0 m with the control room empty, 24.0 m
with wrecked planes; the rudder after 2 s 9.0°, 0° unmanned, 4.5° at half rudder health;
reload 600 s (Normal), stopped with the room empty, 1200 s with half-health tubes; a merchant at
4 km seen after 18 s, never with the bridge empty; no hydrophone contact with the radio room
empty; a 0.1 m³/s leak stopped after 5526 s by the team, 11 052 s by the local crew, never
while silent; heavy boat; snapshot additions; realism; determinism over 900 s; real data
`real_missions_slice_wired`.
