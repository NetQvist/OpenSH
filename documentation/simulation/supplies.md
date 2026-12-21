# Supplies

## Supplies

Module `supplies` (`src/crates/opensh-sim/src/supplies/`; one tick after the TDC, before
the crew). Fuel, compressed (HP) air and the air the crew breathes, for every submarine.
Everything starts full; `supplies::replenish` fills fuel, HP air, the oxygen bottles and the
battery and vents the boat. At sea the living world calls `supplies::top_up` (a U-tanker:
a share of the tanks added, capped at full; a number of torpedoes of a named kind, else the
boat's most common, into the empty places among the bow room's first four; a share of the
hull's hit points restored, `DamageState::restore_hit_points`, no equipment or flooding) or,
with the extra `mid_patrol_refit`, `supplies::refit` (a friendly or foreign port, a supply
ship: `replenish`, every empty reserve place loaded, the hull repaired), both returning the
torpedoes taken aboard (`campaign/living-world.md`, "Resupply"); a career patrol ends in base and the
next starts full.
Each realism switch off makes its supply unlimited (`GameplaySettings.cfg`; the `[Normal]`
preset limits only O2 of the three).

**Fuel** (`supplies::fuel`; `Realism::limited_fuel`). While the diesels run (surfaced on
diesels, or on the snorkel) they burn what they give (`fuel::plant_burn`). A driving diesel
gives what its screw needs: r³ of its rated power, r the screw's revolutions share that holds
the ordered speed (the throttle's share of the diesels' flank speed, astern
`handling::SUBMARINE_ASTERN_SPEED` of it)
against the hull's resistance `k·u·(1 + u)`, `r³ = v²(1 + v) / (V²(1 + V))` (the law the
screws and the battery's drain use, `physics::model::motor_revolutions`; the same on the
snorkel), × the diesels' share of their power now (fading as she goes under, none while
engaged without power), less in proportion to the screws' damage (`BoatSystem::Propellers`
health; the rule *reference*). A charging diesel gives the charge's power, ½ × the motors' rated power × r₀ × (r₀ −
c²) (`fuel::charge_load`, the charge law of "Physics"; r₀ = ∛(P_d/P_e) at full revolutions,
c the battery's charge; *reference*), as a share of the rated power. Each of the two diesels
burns half the rated burn at full revolutions times its own load, never below
`fuel::IDLE_BURN` = 0.1 of it (*reference*), also while engaged without power; the screws'
r³ reaches it below about 46 % of the revolutions (about 7.5 kt on a Type VIIC). With both
diesels whole, a charge (recharge mode, the battery short of full) runs on one declutched at
full revolutions while the other drives; with one damaged, the other charges at its shaft's
revolutions and drives with what the charge leaves (`fuel::Charge`). The burn takes the
charge the physics ran that tick (`PhysicsState::charge_mode`: none, declutched, or shared at
the charging screw's share of its full revolutions within the revolutions' cap), so the two
never disagree. The rated burn, both
diesels driving at flank, is set so that the boat's `Ranges.Surfaced` (*data*, the `.sim`;
one point per boat, 12 kt in every set) comes out exactly at its speed
(`fuel::rated_burn`), so the range at a steady `v` is `R_ref · (v / u_ref) · max(r_ref³,
0.1) / max(r³, 0.1)` (`fuel::range_at`). VIIC (`real_supplies_viic_fuel_range`): stock
6 500 nm at 12 kt (the data), about 9 100 at 10, about 3 400 at flank (the other sets scale
with their data range). Charging an empty battery stopped burns about a third of the rated
burn on a stock-valued VIIC (3200 hp diesels, 750 hp motors: the charge about 0.31 of the
rated power, the driving diesel at its floor), falling as the battery fills. Since the output,
not the speed made good, sets the burn, a head sea shortens the range. Dry tanks: no
diesels, the motors drive the surfaced hull on the battery (as when diving,
`surfaced_motor_speed`), no snorkel, no charging. Classes without `Ranges` in their `.sim`
(OAE and GWX IIB, VIIC/41, XIV, XXIII) never run dry. A damaged fuel tank (`Basic.cfg` slot
`FuelTank`, equipment health from "Damage control") leaks while the fuel is above its
remaining health (its hit points alone, `damage::equipment_condition`: 0.3 keeps 30 %, no
"not working" cut-off): a tenth of the excess per second (`FUEL_LEAK_RATE`), so
the tanks fall to that share within about half a minute and stay there; only a destroyed tank
empties.

**Compressed air** (`Realism::limited_compressed_air`). The store is the physics row's share
(`PhysicsState::air`; capacity: "Physics", vertical plane, *historical* 800 m³ free air on a
VIIC). Used by blowing the main tanks (physics, Boyle: more at depth; a stopped VIIC blowing
up from 50 m used 29 % of the bank in `tests/it/supplies.rs`), blowing the dive (negative)
tank (physics: its volume, `NEGATIVE_SHARE` of the mass, at the depth's pressure, on the
same free-air scale: about 1 % of a VIIC's bank at 20 m). Torpedo launches and diesel starts
cost no air and the compressor does not leak. The compressor refills it whenever the boat counts as surfaced (the keel above
the engines' line, or on the snorkel), whether the diesels drive or not: empty to full in
8 h for a stock VIIC, the time in proportion to the boat's reserve (`vertical::air_recharge`;
*guess* for the 8 h), × the compressor's health (`Basic.cfg` slot `Compressor`;
`supplies::compressor_health`; the fuel tank's and the compressor's slots are found by name
once per boat fit, `SupplyItem`). *Air costs* (the extra `air_costs`, off in Faithful,
`fidelity.md`): each torpedo launch takes 1 % (`supplies.torpedo_air`) and each diesel start
0.5 % (`supplies.diesel_start_air`) of the capacity, and a damaged compressor loses
(1 − health) × 2 % of the capacity per hour (`supplies.compressor_leak`; all three *guesses*,
tunables, `tuning.md`). Empty: neither the main tanks nor the dive
tank can be blown (a stopped boat stays down; she can still rise on the planes under way,
and the diesel exhaust finishes on the surface; the chief's "We're out of compressed air"
(4425) when the bank runs dry). Off: nothing is used. No set's data carries a bank size, a
compressor rate or an air cost (`Basic.cfg`, the boat `.cfg`/`.sim`/`.upc` and the
settings files searched in all three sets: only the realism switch `LimitedCompressedAir`
and the `Compressor` equipment slot), so the amounts above stay ours (`open-values.md`).

**Breathing air** (`supplies::atmosphere`; `Realism::limited_o2`; `Tuning::air`). The air is used in steps of 10 minutes of game
time while the boat does not count as surfaced (on the snorkel she counts as surfaced) and
the realism option is on; surfaced, on the snorkel or with the option off each step is a
reset instead, so the air comes back at the next 10-minute step, not gradually.
- **Stock**: one fixed time per boat type, by the boat's family (the crew layout's
  `Basic.cfg` `[SUBMARINE0..3]`, the same in all three sets: II = IIA, IID; VII = VIIB, VIIC,
  VIIC/41, VIIC/42; IX = IXB, IXC, IXC/40, IXD2; XXI): Type II 30 h, VII 36 h, IX 40 h, XXI
  46 h (a boat in no family, the packs' XXIII, takes the VII's: ours, *guess* for a single
  mission's boat). The men aboard, the hull's
  size, silent running, reloading and repairs change nothing. A reset clears it. The
  type-39 dial (`Dials.cfg` "CO2 level", 0..1) shows the share used.
- **OAE and GWX (oxygen)**: a step uses the type's rate times the healthy men aboard over
  the type's reference crew (II 25, VII 37, IX 44, XXI 50; the wounded and the dead use
  none; a boat without a crew model counts as the reference crew), times a load: 1.5 while
  the crew repairs or fights flooding, else 1.3 while torpedoes are reloaded, else 0.7
  under silent running, else 1. The renewable air, shown as the oxygen falling from 21 % to
  17.5 % (`O2_BOTTLED`, *reference*), lasts the type's 5½ / 6¼ / 7 / 7¾ h times the
  renewable factor, then the bottles the type's 35½ / 44 / 49 / 98 h times the bottled
  factor; they are never refilled at sea. When the bottles open the boat raises
  `SimEventKind::BottlesOpened` once (again only after the air was renewed surfaced), and
  for a player's boat the compression drops to ×1 (`attention.md`). Factors (profile `[AIR]`): OAE 3.5 / 1
  (Type VII with 37 men 21.9 h and 44 h), GWX 2 / 2.5 (12.5 h and 110 h). A reset restores
  21 %, not the bottles. The type-39 dial shows the bottles used (0 = full; GWX names it "O2
  level" and runs it backwards, `RealVal=1,0`; *Likely*).
- **The end**: when the air is spent (stock: the type's hours; the packs: the bottles
  empty) every man aboard is lost at once (`SimEventKind::AirSpent`; the log line is the
  data's string 1950, stock and GWX "No more oxygen!", OAE "Can't breathe!"). Nothing harms
  the men before that moment. The air rule ends nothing else: the air stays at its
  end, the line comes again at every 10-minute step while the boat stays submerged, and the
  boat stays with every station empty (no drive); no rule sinks her or ends
  the patrol or career for this. The separate patrol end "Not enough crew." (414)
  is not built (*guess*: whether the men lost to the air count for it).

Views: `PlayerView::supplies` (`SuppliesView`: fuel, HP air share, the air model and the
air (the share used, oxygen percent, bottles left), the type-39 dial value, the range left
at the current output, the reported air reserve `oxygen_reserve` (stock 1 − the share used, the packs
the bottles left), `on_bottles` (the packs' breathing apparatus in use), the fuel tank's and
the compressor's health). The HUD's fuel (type 34),
compressed-air (type 35, the share on the dial's own kg/cm² scale: stock and OAE 0–200,
GWX 0–205) and type-39 dials and the command room's gauges show them
(`opensh-hud/src/game_hud/`, `interior.rs`).

Tests: `supplies` unit tests (fuel law, timelines, breathing rate, no air drop at a torpedo
launch by default and the launch's air with `air_costs`);
`tests/it/supplies.rs` (range at 12 and 10 kt, switches off, charging, dry tanks, blowing with
and without air, compressor refill surfaced and snorkelling, the refill at the compressor's
health (half at half, none wrecked, no leak) and an empty bank blown again once refilled, the diesel start's air with `air_costs`, stock air by
type and its reset, the packs' timelines, the whole crew lost when the air is spent, only
healthy men breathing towards the packs' use, the bottles opening once with one drop to ×1); real data `real_supplies_viic_fuel_range`
(opensh-sim) and `real_supplies_*` (opensh: each set's air model and timelines with the
VIIC's roster crew: stock 42 men, spent after 36.0 h; OAE 34 men, 17.5 % after 23.8 h, then the
bottles 47.9 h; GWX 42 men, 11.0 h and 96.9 h).

**Engineer's reports** (`opensh-gamesound`: `events.rs`, `speech.rs`; text only, the data has no
voice lines for them). Unasked, the chief reports the battery, the fuel, the HP air and the air
reserve falling to 50, 25 and 10 %, gone at 5 %, and the battery and both airs restored to 50,
75 and 100 % (said one percent early; *reference*; `events::steps`), a step again only once the
supply was 5 % on its other side (*ours*), with the data's strings 4418–4425 and 4429–4431 ("Diesel fuel reserve down to %d%%", "Oxygen down
to %d%%", OAE "Resource balance of breathing cartridges %d%%", "Compressed air down to
%d%%", the "out of" lines, "Battery recharged: %d%%"). A game started or loaded with a low supply is
not told of it. At 10 % and at 5 % the compression drops to ×1 once (`attention.md`). Asked (`EventLog::engineer_report` with `SupplyReport`, the
chief's "Fuel Level", "CO2 Level" and "Compressed Air Level" menu entries 2819, 2821,
2822): fuel with "Range:" (string 113) in nautical miles at the current speed, "Oxygen
reserve %d%%" (4430) and "Compressed air reserve %d%%" (4431). Under the packs' oxygen
model the chief also reports the oxygen content (`EventLog::observe_oxygen`, strings
4815–4817 of both packs, not in stock's file): the shown value, the oxygen rounded to the
nearest whole percent (half to even, as the line's `%02.0f` prints it), each time it falls
(4815, "20", "19", "18"; the first "20" below 20.5 %), the limit at 17.5 % where the bottles take over, said when they open (`SimEventKind::BottlesOpened`, once per opening; 4817: OAE asks whether to surface
or use the breathing cartridges, GWX says the supply is in use; the bottles open on their
own either way), each further percent once they are empty, and the return to 21 % after
venting (4816); rising he says nothing until normal (*our choice*). Asked through stock's and
OAE's report dials in the chief's menu, GWX's gauges on its station pages (`Fuel gauge`,
`CA dial`, the bottled-oxygen `O2 dial`, string 4989; `opensh_ui::hud::layout::
bind_supply_gauges`) and OpenSH's own keys Ctrl+Shift+F / O / A (`game/controls.md`).

Open: the fuel range of a boat carrying the snorkel equals its surfaced law; a U-tanker
tops up neither HP air nor the oxygen bottles (the packs name fuel, torpedoes and repairs);
there is no food or provisions model.
