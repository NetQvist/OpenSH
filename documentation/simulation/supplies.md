# Supplies

## Supplies

Module `supplies` (`src/crates/opensh-sim/src/supplies/`; one tick after the TDC, before
the crew). Fuel, compressed (HP) air and the air the crew breathes, for every submarine.
Everything starts full; `supplies::replenish` fills fuel, HP air, the oxygen bottles and the
battery and vents the boat. At sea the living world's docking calls `supplies::refit` (a
friendly or foreign port, a supply ship: `replenish`, every empty reserve place loaded, the
hull repaired) or `supplies::top_up` (a U-tanker: fuel up to a share, never down, a number of
torpedoes into the empty places, part of the hull damage), both returning the torpedoes
taken aboard (`campaign/living-world.md`, "Resupply"); a career patrol ends in base and the
next starts full.
Each realism switch off makes its supply unlimited (`GameplaySettings.cfg`; the `[Normal]`
preset limits only O2 of the three). Data and sources: `notes/content/rules/supplies.md`.

**Fuel** (`supplies::fuel`; `Realism::limited_fuel`). While the diesels run (surfaced on
diesels, or on the snorkel) the tank loses `(u / u_ref)^k / t_ref` per second, the battery
model's form: `u_ref` and the range `R_ref` of the boat's `Ranges.Surfaced` (*data*, the
`.sim`; one point per boat, 12 kt in every set), `t_ref = R_ref / u_ref`, `u` the engine
output as a speed (throttle × surfaced flank; on the snorkel the surfaced speed of the same
share of the motors' power, `V_s·(u/V_e)·∛(P_e/P_d)`), so the data's range at its speed
comes out exactly and the range at `u` is `R_ref·(u/u_ref)^(1−k)`. `k` = 3 (the burn goes
as the cube of the revolutions, so the range as the inverse square of the speed;
twoteam/behaviour_spec_two_team.md 1.8 (A), corrected from the square). The rated burn is the
burn at the diesels' flank speed; a running diesel never burns below `fuel::IDLE_BURN` = 0.1
of it, which the cube reaches below about 46 % of the revolutions (about 8 kt on a Type VIIC),
also while engaged without power (spec 1.8 (A); the observed "burning fuel at the least
rate" of a diving boat, `notes/observed/handling/dive-sequence.md`); `fuel::range_at`
includes the floor. Damaged screws (`BoatSystem::Propellers` health) scale the propulsion
burn down with their health, never below the floor (`fuel::burn_rate_damaged`, spec 1.8 (A)).
VIIC (`real_supplies_viic_fuel_range`): stock 6 500 nm at 12 kt (the data), about 9 400 at
10, about 3 000 at flank (the other sets scale with their data range). A diesel charging the
battery (battery below full) burns 0.7 × the 12-kt rate on top (*guess*). Since the output,
not the speed made good, sets the burn, a head sea shortens the range. Dry tanks: no
diesels, the motors drive the surfaced hull on the battery (as when diving,
`surfaced_motor_speed`), no snorkel, no charging. Classes without `Ranges` in their `.sim`
(OAE and GWX IIB, VIIC/41, XIV, XXIII) never run dry. A damaged fuel tank (`Basic.cfg` slot
`FuelTank`, equipment health from "Damage control") leaks while the fuel is above its
remaining health (its hit points alone, `damage::equipment_condition`: 0.3 keeps 30 %, no
"not working" cut-off): a tenth of the excess per second (`FUEL_LEAK_RATE`; spec 1.8 (A)), so
the tanks fall to that share within about half a minute and stay there; only a destroyed tank
empties.

**Compressed air** (`Realism::limited_compressed_air`). The store is the physics row's share
(`PhysicsState::air`; capacity: "Physics", vertical plane, *historical* 800 m³ free air on a
VIIC). Used by blowing the main tanks (physics, Boyle: more at depth; a stopped VIIC blowing
up from 50 m used 29 % of the bank in `tests/it/supplies.rs`), blowing the dive (negative)
tank (physics: its volume, `NEGATIVE_SHARE` of the mass, at the depth's pressure, on the
same free-air scale: about 1 % of a VIIC's bank at 20 m), each torpedo launch 1 % and each
diesel start 0.5 % of the capacity (*guesses*; the OAE manual names the three uses, no
amounts). The compressor refills it whenever the boat counts as surfaced (the keel above
the engines' line, or on the snorkel), whether the diesels drive or not: empty to full in
8 h for a stock VIIC, the time in proportion to the boat's reserve (`vertical::air_recharge`;
twoteam/diving_spec_two_team.md 5.4 (A; A? for the 8 h)), × the compressor's health (`Basic.cfg` slot `Compressor`;
`supplies::compressor_health`; the fuel tank's and the compressor's slots are found by name
once per boat fit, `SupplyItem`); a damaged compressor also loses (1 − health) × 2 % of the
capacity per hour (`AIR_LEAK_RATE`, *guess*). Empty: neither the main tanks nor the dive
tank can be blown (a stopped boat stays down; she can still rise on the planes under way,
and the diesel exhaust finishes on the surface; the chief's "We're out of compressed air"
(4425) when the bank runs dry). Off: nothing is used. No set's data carries a bank size, a
compressor rate or an air cost (`Basic.cfg`, the boat `.cfg`/`.sim`/`.upc` and the
settings files searched in all three sets: only the realism switch `LimitedCompressedAir`
and the `Compressor` equipment slot), so the amounts above stay ours (`open-values.md`).

**Breathing air** (`supplies::atmosphere`; `Realism::limited_o2`; `Tuning::air`, ADR 0019
step 3, no data). Submerged and not snorkelling the crew fouls the air at a rate `load` =
(men aboard / 50) / (submerged mass / 865 t) (the crew uses it, the hull's volume holds it;
the reference is the stock VIIC with 50 men, *guess*; a boat without a crew model counts
as the reference crew), × 1.25 while torpedoes are reloaded, × 1.25 while the crew repairs
or fights flooding, × 0.75 under silent running (*guesses*; the packs' documents give the
directions only). Surfaced or on the snorkel the boat is vented in 15 min (*guess*; mod-pack
documentation, clean-room rewrite, `gwx/stock-1.4-readme`: the stock patch made the snorkel renew
the air).
- **Stock (CO2)**: the CO2 level rises to 1 (the limit) in 40 h × `1/load` (mod-pack
  documentation, clean-room rewrite, `gwx/kc-manual`, about the stock game; to observe). The
  type-39 dial (`Dials.cfg` "CO2 level", 0..1) shows the level.
- **OAE and GWX (oxygen)**: 21 % falls to 17 % in 6 h × the renewable factor × `1/load`
  (the documents' "about 5–7 h" at factor 1), then the engineer opens the bottles, which
  hold 17 % for 50 h × the bottled factor × `1/load` (the documents: 30–100 h by boat type;
  50 h for the VIIC a *guess*) and are never refilled at sea; then the oxygen falls on at
  the renewable rate (floor 8 %). Factors (profile `[AIR]`): OAE 3.5 / 1 (21 h, 50 h), GWX
  2 / 2.5 (12 h, 125 h). Surfacing restores 21 %, not the bottles. The type-39 dial shows
  the bottled oxygen used (0 = full; GWX names it "O2 level" and runs it backwards,
  `RealVal=1,0`; *Likely*).
- **Effects** (*guesses*, `open-values.md`): distress 0 → 1 from CO2 0.75 → 1 or oxygen
  17 % → 13 %: every man aboard tires faster by 0.5 × distress of his fatigue span per hour
  (efficiency falls with fatigue, "Crew"); from distress 1 each man collapses with 2 % ×
  distress per hour, a collapse costing a quarter of his hit points (four kill).

Views: `PlayerView::supplies` (`SuppliesView`: fuel, HP air share, the air model and the
air (CO2, oxygen percent, bottles left), the type-39 dial value, distress, the range left
at the current output, the reported air reserve `oxygen_reserve` (stock 1 − CO2, the packs
the bottles left), `on_bottles` (the packs' breathing apparatus in use), the fuel tank's and
the compressor's health). The HUD's fuel (type 34),
compressed-air (type 35, the share on the dial's own kg/cm² scale: stock and OAE 0–200,
GWX 0–205) and type-39 dials and the command room's gauges show them
(`opensh-hud/src/game_hud/`, `interior.rs`).

Tests: `supplies` unit tests (fuel law, timelines, breathing rate, torpedo air);
`tests/it/supplies.rs` (range at 12 and 10 kt, switches off, charging, dry tanks, blowing with
and without air, compressor refill surfaced and snorkelling, the refill at the compressor's
health (half at half, none wrecked) and an empty bank blown again once refilled, diesel start, stock CO2, the
packs' timelines, foul-air fatigue and losses); real data `real_supplies_viic_fuel_range`
(opensh-sim) and `real_supplies_*` (opensh: each set's air model and timelines with the
VIIC's roster crew).

**Engineer's reports** (`opensh-gamesound`: `events.rs`, `speech.rs`; text only, the data has no
voice lines for them). Unasked, the chief reports fuel, HP air and the air reserve passing
50, 25 and 10 % downwards and empty (*our choice*; the OAE manual: half and critical
fuel), with the data's strings 4418–4425 ("Diesel fuel reserve down to %d%%", "Oxygen down
to %d%%", OAE "Resource balance of breathing cartridges %d%%", "Compressed air down to
%d%%" and the "out of" lines). Asked (`EventLog::engineer_report` with `SupplyReport`, the
chief's "Fuel Level", "CO2 Level" and "Compressed Air Level" menu entries 2819, 2821,
2822): fuel with "Range:" (string 113) in nautical miles at the current speed, "Oxygen
reserve %d%%" (4430) and "Compressed air reserve %d%%" (4431). Under the packs' oxygen
model the chief also reports the oxygen content (`EventLog::observe_oxygen`, strings
4815–4817 of both packs, not in stock's file): each whole percent it falls (4815, "20",
"19", "18"), the limit at 17 % where the bottles take over (4817: OAE asks whether to surface
or use the breathing cartridges, GWX says the supply is in use; the bottles open on their
own either way), each further percent once they are empty, and the return to 21 % after
venting (4816); rising he says nothing until normal (*our choice*; the documents: "the Chief
Engineer reports the oxygen content"). Asked through stock's and
OAE's report dials in the chief's menu, GWX's gauges on its station pages (`Fuel gauge`,
`CA dial`, the bottled-oxygen `O2 dial`, string 4989; `opensh_ui::hud::layout::
bind_supply_gauges`) and OpenSH's own keys Ctrl+Shift+F / O / A (`game/controls.md`).

Open: the fuel range of a boat carrying the snorkel equals its surfaced law; a U-tanker
tops up neither HP air nor the oxygen bottles (the packs name fuel, torpedoes and repairs);
there is no food or provisions model.
