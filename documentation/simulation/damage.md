# Damage and damage control

## Damage

Module `damage` (`src/crates/opensh-sim/src/damage.rs` state, rows and the tick; in
`damage/`: `constants.rs` tuning and depth-charge laws, `api.rs` queries and setters,
`hits.rs` hit collection, collision and seabed hits, `shells.rs` shell hits, `apply.rs`
explosions and depth-charge shocks, `flooding.rs` upkeep and flooding, `sinking.rs` the
wreck's motion; surface-ship flooding in `ship.rs`). Data used: hull length, beam, draught, mass, cfg `Mast` and `UnitType`
and the metacentric height of `physics::HullResponse` (from `gc_height`, clamped to the
type's band, see "Sea"); the stock torpedo charge (`.sim` `amun_Torpedo.Detonating.impulse`
= 2000) as the reference for every damage constant; `Zones.cfg` `Critical Chance` (0.05).
Everything else is history or a **guess** (marked), to be measured black-box
(`instructions/original-install.md`). The model follows `simulation/physics-review-ships.md`,
"Flooding and loss"; the structural constants are calibrated to historical aggregates
(`notes/history/sinking.md`: one hit sank about half of the ships hit, two hits about nine in
ten; about 70 % of the ships sunk went down within 15 minutes).

**Surface ships** (`damage::ship`). A hull is split lengthwise into compartments (stern
first) whose length, permeability, freeboard and pumps follow a cargo kind chosen from the
cfg `UnitType` and length (`CargoKind::of`; the data has no cargo):

| Kind | Types | Cargo μ | Water weight | Freeboard / T | Compartment | Free-surface breadth | Off-centre lever | Pumps m³/s |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| Ore (dense cargo) | cargo (102) under 100 m | 0.70 | 1 | 0.20 | 20 m | 1.0 B | 0.15 | 0.15 |
| General cargo | cargo ≥ 100 m, coastal, other | 0.60 | 1 | 0.40 | 15 m | 0.8 B | 0.15 | 0.2 |
| Tanker | tanker (101), replenishment (100) | 0.95 | 0.15 (sea water replaces oil) | 0.30 | 12 m | 0.33 B | 0.33 | 0.3 |
| Liner | troop transport (103), auxiliary cruiser (13) | 0.95 | 1 | 0.60 | 12 m | 0.6 B | 0.15 | 0.5 |
| Warship | 0–12 | 0.85 | 1 | 0.90 | 10 m | 0.5 B | 0.4 | 0.3 + 0.05 per 1000 t |

Permeabilities (*historical: regulations*, review): cargo 0.60, machinery 0.85, empty spaces
and accommodation 0.95; the machinery space is amidships (tankers: aft), the peaks are empty.
The rest of the table is *guess* within history's ranges (ore ships went in 1–3 min, tankers
floated for hours, liners had close subdivision and a high bulkhead deck, warships side
spaces). The deck has the standard sheer, L/60 + 0.5 m at the bow and half that aft
*(naval architecture; guess that the data's hulls follow it)*. n = round(L / compartment
length), 3..30. Block coefficient `C_b = V/(LBT)` (0.35..0.9), waterplane `(1 + 2C_b)/3·LB`,
`KB`, `BM`, `BML` as in "Sea"; `KG = KB + BM − GM`.

| Step | Rule |
|------|------|
| Hits | This tick's `TorpedoHit` takes the charge of the `Explosion` at its point (weapons emits both; fallback: the torpedo class impulse) and that explosion spares the hit unit. Every other live ship/submarine gets each `Explosion` with falloff: full within 5 m of the hull box, then × (5 / d)², ignored below 20 (e.g. 2000 reaches 50 m; 100 at 100 m does nothing). Depth charges and mines take their damage from their record instead (Shock). Collisions are hits without the critical roll at the contact point, plus shares on the zones whose `.zon` boxes the other hull struck: a ship's keel zones load her keel, a boat's compartments and items take theirs (`collisions.md`, "Damage"). |
| Structure | Effective charge adds to the damage against the hit points: 6 × (tonnes)^(2/3), armoured hulls (cruisers, carriers, battleships, types 6–11) × 2 *(guess, calibrated to history: one torpedo breaks up to about 6100 t, two up to 17 000 t; battleships took 3–5 hits and capsized)*. |
| Break | Ships without keel data (below): the hull girder breaks at damage ≥ hit points, on a contact hit rolling below 0.05 *(data: magazine, boiler, keel)*, or on a contact hit within 0.15 L of midships of a ship under 120 m past half its hit points *(guess; history: small escorts broke in two)*. A broken hull opens every bulkhead to 0.3 of its area and a hole of 0.3 × B × T at the break, at the keel *(guess)*. |
| Keel (`damage::keel`) | A ship whose model carries keel boxes breaks on a contact hit they cannot take *(data, observed)*. The keel zones are the `Zones.cfg` sections with `Category=Keel` (`KeelTable`: `HitPoints`, `Multiplier`, `Critical Chance`); the boxes are the `.zon` boxes of those zone ids, placed through the `.dat` node tree (on the root hull node, often also on the hidden halves `<hull>_F` / `<hull>_B`). A hit's strain on a box = effect at the box (the explosion falloff from the box, in effect units: one torpedo = the set's torpedo effect = charge 2000, `EffectScale`) × multiplier / hit points; the strains of a box's hits add up (`KeelState::load`: the zone's `HitPoints` are a pool, *data reading, Likely*) and a total ≥ 1 on any box breaks the keel (stock `NKeel` 120 hp × 5: one torpedo breaks a C2 within about 28 m of midships, not at its ends). Contact hits (a magnetic detonation under the keel is one, at 3 × the warhead, "Weapons") and cargo explosions inside the ship (`fire`, from the exploding zone's centre with its strength) load the keel. Such a ship breaks only by her keel or the critical roll: the hull's hit points, the short-hull rule and fire damage no longer break her *(data over the guesses; observed: in the packs one torpedo amidships rarely breaks a medium merchant)*. The ship is lost (`Sunk`, mode **break**) 2 s later (`BREAK_LOSS_DELAY`), whatever its flooding. A ship with both hull halves (`KeelData::sections`: each half's z span from its mesh bounds, the break at their meeting) has its sections drawn by the renderer ("Sinking ships" in `rendering/sinking.md`): its body stays level at its float height for 60 s (`SECTIONS_GONE`) and then goes down. The break starts fires (intensity 0.8) in every burn zone within 15 m of the hit: fuel zones (bunkers, oil cargo) as oil fires, the rest big, and a ship with any fuel zone spills burning oil on the sea at the break (`fire::break_fires`) *(guesses, after the same observation: fire and smoke on the break, then a fire on the water beside the sinking sections that outlasted them)*. Loaded per model at mission load (`keel::equip`, `equip_units`); `KeelState::of`, `has_sections`. Armour level ignored. |
| Holes | An explosion below 1 m above the sea opens 1.6 × ∛charge metres of hull (20 m for a torpedo) with an area of 25 m² × (charge / 2000)^(2/3) *(guess within history's 20–40 m² for a torpedo on a merchant)*, shared by the compartments it overlaps, at the hit's height above the keel and on its side. Armoured hulls: 0.2 of it gets past the side protection *(guess; history: capsizes 4–15 min after 3–4 hits)*. Bulkheads within 10 m of the hole's ends leak 0.001 of their area, others 0.0005 *(guess)*. |
| Inflow | Torricelli: `Q = C_d·A·√(2g·Δh)`, C_d 0.6 *(historical)*; Δh = outside level at the hole (draught + sinkage − trim × x + list × side × B/2) − the higher of the hole and the inside water (water height = volume / (μ·C_b·l·B)). Out-flow when the ship rises. Each tick's volume is capped at what levels the water (stable at 20 Hz). A full compartment (water at the deck) passes water on only through its deck openings. |
| Progress | Bulkheads leak once the head across them exceeds 2 m *(guess)*; a deck under water at the centre line lets the sea in through openings of 0.005 of its area *(guess)*; water above a full compartment's deck goes on to the neighbour with room. |
| Pumps | The kind's pump capacity empties the fullest compartment without a hole (not on a broken hull) *(guess; review 0.1–0.3 m³/s merchants, 0.3–0.6 escorts)*. |
| Posture | Added weight W (tanker cargo tanks 0.15 of it): sinkage `W/(ρ·A_wp)`, trim `atan(−M_L/(Δ·BML))`, effective `GM = KB′ + BM′ − KG′ − Σ i_fs/V′` (the water's weight at half its height lowers G; the added layer raises B; BM falls with the volume; free surface `μ·l·b³/12` of each partly filled compartment, its breadth growing with the fill up to 20 % *(guess)*), list from the off-centre water of holed compartments (lever × B/4 to the hole's side) by the wall-sided formula `sin φ·(GM + ½·BM·tan² φ) = M_T/Δ` (a negative GM lolls). The pose follows the equilibrium with 10 s (sinkage, trim) and 8 s (list) lags *(guess)*; damage writes `Body` `y`, `pitch`, `roll` after physics; physics and the wave offset leave a flooding ship's pose alone. |
| Loss | First of: **capsize** (list beyond the deck-edge angle `atan(2(f − s)/B)` + 10°, or GM < 0 with list > 20°), **plunge** (midships still dry but the deck under at more than 40 % of the compartments: by the bow or the stern), **founder** (sinkage ≥ freeboard: reserve buoyancy gone). A broken hull's loss is reported as **break**. `Sunk`, `alive = false`, `DamageState::loss_mode` and `UnitView::loss` give the mode. |
| Sinking pace | The realism switch `RealisticShipSinkingTime` (string 2346, "the time it takes for a ship to sink is increased") runs every flow of a ship's flooding (holes, decks, bulkheads, pumps) at 1 / `ship::REALISTIC_SINKING_FACTOR` (3, *guess*, `open-values.md`) of its pace (`Flood::step_at`); off (Easy, Normal, Hard presets) the pace is the one tuned to the sinkings observed at the Normal preset. The keel's break-up loss and the posture's time constants are the same either way. |
| Afloat queries | `integrity` = min(1 − damage / hit points, 1 − W / reserve), reserve = waterplane × freeboard; `flooding` = W / reserve; `compartments` = fill per compartment; `posture` (sinkage, trim, list, effective GM, broken); `ship_model` (kind and hull figures); `speed_factor()` = 1 − 0.7 × flooding for physics. |
| Sinking motion | Founder: over 60 s + 0.02 s/t (60..600 s) the wreck settles to deck awash (freeboard ≈ 0.45 × draught + 1 m), trims 8..20° by the heavier end and lists 5..20° to its side. Plunge: in a third of that, trim 35..60° by its end. Capsize: in 30..70 s, rolls over to 150..175°. Break: in 30..60 s, 25..45° by the heavier end; a keel break with sections stays level for 70 s instead (`keel::SECTIONS_GONE`: the renderer moves the sections, the overturned one still high 40 s after the loss, observed). Then down at 0.15 m/s² to 3 m/s (trims below 30° steepen to 1.8×); rest with the keel on the sea floor where `seabed` knows it (in water shallower than the awash depth the wreck settles onto the bottom), else at 150 m (or 50 m below a deeper start). Way decays with a 30 s time constant. Signs follow the pose, else a seeded coin *(guesses)*. |
| Events | `Damaged { integrity }` once per hit unit and tick; `Sunk` once. |
| Randomness | Critical roll, coins and magnitudes from `SimState::seed` hashed with tick, unit id and a per-use salt (`rng::unit_random`, SplitMix64; salts start from the named `rng::Stream` values). |

Validation (tests `tests/damage.rs` with stock-like hulls and `tests/real_damage.rs` with the
stock classes; one stock torpedo 4 m down on the starboard side; against the review's table):

| Class (stock) | Hits | Model: lost / under water | Mode | History |
|---|---|---|---|---|
| `KSS` small merchant (dense cargo) | 1 | 0.2 / 1.2 min | break | 1–3 min |
| `KLS` C2 | 1 off the keel | 25 / 31 min | founder | survives or 10–30 min |
| `KLS` C2 (stock keel data) | 1 amidships | 2 s / about 70 s (deck under 98 s after the shot) | break (keel) | observed: in two within 2 s, nearly gone by 80 s |
| `KLS` C2 (the slice merchant) | 2 close | 0.4 / 1.2 min | break | nearly all ships hit twice sank |
| `LL` Liberty | 1 | 35 / 40 min | founder | survives or 10–30 min |
| `OTMST2` T2 tanker | 1 | afloat after 4 h | – | floats for hours |
| `PPL` liner | 1 | 3.2 h | founder | 1–15 h |
| `PPL` liner | 2 forward | 20 / 24 min | plunge by the bow | about 1 h |
| `COFlower`, `DDFletcher` | 1 amidships | 0.5–1.0 / 0.7–1.3 min | break | 1–5 min |
| `BBKingGeorgeV` | 3 / 4 on one side | 7.1 / 2.6 min (8.5 / 3.1 under) | capsize / break (critical roll) | capsize in 4–15 min |

One torpedo amidships on every ship class (`real_damage_one_hit_survey`, 15 min): stock 57 %
of 44 classes lost, OAE 56 % of 188, GWX 60 % of 163, nearly all by break (history: about half
the ships hit once sank). Two hits apart on a C2-like hull break it (loss in 22 s, under
water in about 80 s).

Observed in the original stock game (`notes/observed/combat/sinking.md`):
one torpedo amidships broke a C2 in two within about 2 s ("Enemy Unit Destroyed"), the
sections lay over, one overturned, and they were nearly gone 80 s after the shot. The keel
rule reproduces it (`tests/real_breakup.rs`, `real_breakup_one_torpedo_breaks_a_c2`: loss
2.0 s after the hit, level 40 s later, deck under 98 s after the shot). A hit that does not
break the keel keeps the slow flooding above; that path is *not observed in detail* (one
stern hit on a C2 left it afloat for the rest of the observation). One torpedo on the keel
boxes breaks (`real_breakup_merchant_sections`):

| Set | Merchant classes | With halves | With keel boxes | Broken amidships / at 0.4 L aft |
|---|---:|---:|---:|---:|
| Stock (`NKeel` 120 hp × 5) | 23 | 12 | 13 | 11 / 4 |
| OAE (`NKeel` 200 hp × 1, also `TKeel`, `AISKeel`) | 124 | 71 | 103 | 26 / 25 |
| GWX (`NKeel` 351 hp × 1) | 86 | 37 | 65 | 2 / 2 |

The packs' larger keels mean their C2 does not break on one hit (strain 0.38 OAE, 0.22 GWX)
and goes down by flooding. Observed input (ranks above
guesses, below data): in the packs a single torpedo amidships rarely breaks a medium
merchant; she lists, settles and goes down slowly, often over many minutes, sometimes needing
a second torpedo; breaking her back mostly comes from a magnetic shot under the keel or a hit
that sets off cargo or ammunition. Per set (`tests/real_breakup.rs`,
`real_breakup_contact_against_magnetic`: merchant classes with keel boxes, one torpedo
amidships on contact 4 m down at the side against one 1.5 m under the keel):

| Set | Classes | Break on contact | Break under the keel | Medium (4000–12 000 t) on contact |
|---|---:|---:|---:|---:|
| Stock | 13 | 11 (85 %) | 13 (100 %) | 3 of 3 |
| OAE | 103 | 26 (25 %) | 101 (98 %) | 1 of 39 |
| GWX | 65 | 2 (3 %) | 64 (98 %) | 0 of 15 |

The C2 through the whole damage path (`real_breakup_c2_contact_cargo_magnetic`, 6 seeds,
120 s): stock breaks on contact every time; OAE and GWX never with freight; with ammunition
aboard (`CargoInt` 1) the hit hold cooks off every time (`AmmoForceMultiplyer` 1.5, *data*)
and its blast adds 0.67 (OAE) or 0.42 (GWX) of the keel's hit points to the torpedo's: OAE's
C2 breaks 6 of 6, GWX's 1 of 6 (the critical roll); under the keel all three break 6 of 6.
The data has no under-keel multiplier (the torpedo `.sim`'s `under_explosion` is an effect
link only), so `UNDER_KEEL_FACTOR` 3 stays a *guess*. A pack C2 hit once amidships with
freight (`real_breakup_pack_c2_settles_slowly`) lists 5–7° to the hit side within a minute
and settles slowly: OAE sinkage 1.7 m at 1 min, 2.3 m at 5, 2.5 m at 10, lost (founder)
after 16.6 min; GWX 1.7, 2.4, 2.5, 2.9 m at 1, 5, 10, 20 min, lost after 23.7 min. Not
observed in the original.

**Submarines** (unchanged model):

| Step | Rule |
|------|------|
| Hull | Displaced volume V = mass / 1.025 t/m³. Reserve buoyancy R = 0.12 V *(guess)*. Hit points 12 × (tonnes)^(2/3) (VIIC ≈ 1100) *(guess; `notes/history/asw.md`: the hull failed only within 3–6 m of a charge)*. Height: the tower top above the waterline from the model (`SubmarineParams::tower_height`, stock VIIC 5.72 m *(data)*; without a model 4.7 m *(historical: VIIC)*). Breach inflow 6 m³/s per 2000 charge at the hit's depth *(guess)* into the compartments the opening overlaps, kept as a breach the crew cannot seal (it scales with depth like leaks, "Damage control"); loss when the flooded volume reaches R. Not posed while alive (physics owns them). |
| Heavy boat | A dived submarine's depth rate loses 0.5 m/s × (flooded / R) × main-tank flood state *(guess)*: it settles below an ordered depth (40 % of R: 1.9 m deeper at slow) and surfaces later (blowing the tanks carries the water while R lasts: 99 s vs 87 s from 40 m). |
| Scripting | `set_system_health`, `set_equipment_health`, `set_compartment_damage`, `add_leak`, `add_breach`, `add_water`, `reserve_buoyancy` for scenario scripts and tests. |
| Realistic vulnerability | The realism switch `RealisticVulnerability` (string 2344, "Damage taken by the submarine will be more severe"; on in the Hard and Realistic presets; 5 % in stock and OAE, 6 % in GWX) multiplies every hit on the player's boat by `REALISTIC_VULNERABILITY` (1.5, *guess*, `open-values.md`; `damage::vulnerability`): torpedoes and explosions (`apply_hit`), depth charges and mines (`apply_shock`: the hull's share and every compartment's, with their equipment), shells (`shell_hit`: the round's charge; its penetration against the armour is unchanged), collisions (`collision_hit`, `hull_collision_hit`: the hull and the struck zones' shares) and the sea floor (`seabed_hit`: structure, outside gear, leaks and breaches). Fire, flooding and the sea's pressure below the crush depth are the same either way; other boats and ships too. Off (Easy, Normal) the damage is the one fitted to the observed play at the Normal preset (the shelling runs at 29 %: hull 83–93 %, `notes/observed/crew/repair.md`). The switch is saved with the realism; the factor is a constant, the same in every set (the data gives no amount). |
| Boat compartments | Submarines get the compartments of `Zones.cfg` (stern torpedo room, electric motors, diesels, aft quarters, control room, radio room, forward quarters, bow torpedo room; `damage::BOAT_COMPARTMENTS`, the index order everywhere) that their class has, where its data puts them *(data)*: those its `[SUBMARINEn]` lists as `Comp<k>` (`BoatEquipment::hull_present`) and its `.zon` has a box of (`equipment::compartment_spans`, `DamageState::set_compartment_spans`, at `damage::load_equipment`). Type II and XXI have seven, no stern torpedo room, in all three sets; VII and IX eight. Along the hull (stern to bow): II stern quarters, electric, diesel, control room (the radio room's box inside it), bow quarters, bow room; XXI electric, diesel, stern quarters, control room, radio room, bow quarters, bow room; stock VII and IX stern room, stern quarters, electric, diesel, control room, radio room, bow quarters, bow room (OAE's VII puts the stern quarters forward of the diesels). Hits, shocks, breaches, shell holes, fire zones (`fire::set_boat_compartments`) and the sea floor's stations go to the compartment whose span holds the point (the shortest where spans nest; the forward one on a bulkhead), else the nearest; a compartment the boat lacks holds no water, takes no hit and is no damage-page location (`compartment_views` keeps eight rows, its own at zero). Without its `.zon` (or a box missing) the listed compartments get equal lengths; boats whose data is not loaded keep eight equal ones. Capacity weighted by the `Flotability` of the compartments the boat has *(data)*; together they hold four times the reserve R, so two average compartments full lose the boat (`LOST_COMPARTMENTS` 2: each compartment's base volume is R / 2, *fitted* to the observed "lost for good only with two compartments fully flooded"; one part-flooded compartment surfaces heavy). Stock VIIC-sized boat (R 89 m³): control room, forward quarters and bow room 0.73 R each, diesels and stern room 0.49 R, electric room and radio room 0.29 R, aft quarters 0.24 R. Each boat takes its set's `HitPoints`, `Flotability` and `FloodingTime` of those sections with its equipment (`equipment::compartment_zones`, `BoatEquipment::compartments`, `DamageState::compartment_zones`) *(data: stock 200 hit points each; OAE and GWX 400 (control room, radio room, bow room, both engine rooms) and 450 (both quarters, stern room), flotability 20–35, flooding 80–140 s; `Armor Level` -1, no armour, in all three)*; a boat without loaded data keeps the stock values. |
| Tower, deck casing, flak | The three places outside the pressure hull are damage zones of their own (`damage::OUTER_ZONES`, `OuterZone`; *data*: `Zones.cfg` `TowerWatch` (31), `DeckGun` (43), `Flak` (44): stock 200 hit points each, OAE and GWX 330 / 195 / 160; `Armor Level` 15 / 1 / 1; `Flotability` 0, `Destructible=No`, so they hold no water and are never destroyed; their damage stops at their hit points). A boat has those her `[SUBMARINEn]` lists (`Comp0`, `Comp9`, `Comp10`; the II and XXI have no deck casing; `BoatEquipment::outer_present`). Where every item of a place is the child (`Father`) of another zone that zone is used: the XXI's flak guns are children of `FlakXXI` (116: 200 hit points, no armour, all three sets; its second flak slot maps to a fuel-tank zone of the control room, a data slip, ignored). Placed by their `.zon` boxes where the class has one (`equipment::outer_spans`: in all three sets only the VII's and IX's casing, over the forward deck about 7–12 m forward of midships; no stock or OAE class has a tower or flak box, GWX's XXI a tower box); else the tower and the flak stand over the control room and the casing over the forward quarters (`equipment::host_index`, *history/guess*). Damage: shells (below, "Shells"), a depth charge's or mine's outside share on the compartment under them (`compartment_hit`, the share their gear takes), and collisions with their boxes or their gear's boxes (the share goes to the zone, not the compartment under it). Their damage is the page's structure of those places (`LocationView::structure`), reported as the location ("Watch Tower damaged", "Forward Deck damaged", "Flak Gun damaged": strings 633 and 636 + id) with location index 8, 9, 10 (`equipment::location_index`; `CompartmentDamaged` / `CompartmentRepaired` count 0..7 the hull compartments, then these), repaired by the men posted there ("Damage control"), saved (older saves load them whole). Queries `outer_zones`, `outer_spans`, `location_damage`; `set_location_damage` for scripts and tests. |
| Shock (depth charges) | The damage of a depth charge comes from its damage record alone (`AmmoDamageInfo` of the library's damage-zone file, read by `AswLibrary::load` and `AirLibrary::load`; *data*: stock ship charge effect 170–230, `MinRadius` 4.5 m, `MaxRadius` 40 m; OAE 85–260 (`MinRadius` 6, `MaxRadius` 40) and 95–320 (8, 50); GWX's ship charges as stock; air charges stock 100–200 (1, 25), OAE as its ship charges, GWX 100–200 (1, 30) and the Japanese 170–220 (15, 25)); each charge rolls its effect uniformly in the record (`asw::Detonation`). On a boat (`damage::boat_depth_charge_damage`): effect × 4 hit points (`HULL_POINT_HIT_POINTS`: the stock VIIC's 250-point hull is about 1000 of ours) within `MinRadius` of the hull box, falling linearly to nothing at `MinRadius` + 0.183 × (`MaxRadius` − `MinRadius`) (`DC_DAMAGE_EDGE`), the same at any depth. The 0.183 is fitted on the stock charge to observed play (a charge within about 4–5 m takes about 170–230 points off a hull of about 250, two lose the boat; at 8–10 m it barely gets through the plating, beyond about 11 m nothing; close misses add up for good; a dozen at 20 m leave the boat untouched, three at 8 m finish it): 11.0 m on stock, OAE 12.2 m and 15.7 m. The impulse (`explosion_impulse`) does no damage: it only jolts the boat (below). Damage adds to the hull and is never restored at sea; the compartments take their share by their distance ("Shock spread"), the equipment in and over them the same. Ships (`damage::ship_depth_charge_damage`): effect × 2000 / 150 charge units (the shells' scale) × the same taper as on a boat (full within `MinRadius`, nothing past the edge, 11.0 m on stock) *(our reading: the record is the charge's only damage data and names no kind of hull)*. An escort at attack speed therefore clears her own pattern: rack charges go off behind her stern and thrower charges abeam, past the edge, even at the shallowest setting the attack makes (10 m − 5 m precision = 5 m; at 0.8 × 16 kt a stern charge goes off about 11 m astern, 2 m below the keel) (test `an_escort_is_not_hurt_by_her_own_pattern_at_attack_speed`; observed in the original: escorts are not hurt by their own charges in normal use). The explosion falloff to `explosion_range` used before reached 40 m (a stock charge 12 m off took about 80 % of a corvette's hit points), so escorts broke themselves on shallow patterns. A slow ship over a shallow charge is still hurt: nothing spares the ship that dropped it. Mines keep the explosion falloff out to their `MaxRadius` against ships (`ship_depth_charge_effect`). |
| Jolt (depth charges) | A charge within its `explosion_range` of a boat jolts it (`asw::jolt_boats`): strength impulse / 1000 × (1 − d / range)² (*data* impulse: stock 1000, OAE ship charges 500 and air 200, GWX 750–1000 and 1500), a lurch of 4° roll away from the blast side, 2° pitch and 0.6 m/s heave away from it at full strength, then two smaller kicks after 0.6 s (0.4 of it) and 1.5 s (0.2) (observed: the boat lurches, then a couple of smaller kicks a moment later; sizes and delays *guesses*). Physics lets roll, pitch and vertical speed lag back. A data set may add a push off the depth (`Tuning::charge_push`; GWX 3 m at full strength, *guess*; stock 0): a dived boat is carried that far × the kick's strength away from the blast vertically (up from a charge below, down from one above) at `PUSH_SPEED` *(guess 1.5 m/s)*, and her planes then bring her back. `AswState::jolt(unit, tick)` gives the shake (0..1, fading over 1 s) for the camera and the interior. Test `the_impulse_only_jolts`: 7 m from the hull, impulse 1000 and 500 do the same damage (integrity 0.455), the lurch 3.5° and 1.7° of roll; 15 m from the hull no damage, still a 2° lurch. |
| Shells | A shell below the waterline hits the compartment (and its equipment) with its charge and the bridge and guns over it with 0.1 of it; above the waterline the casing takes 0.1 and the bridge, guns and snorkel over it the full charge *(guess)*. A round on the tower damages the tower's zone (the flak's when the item it strikes is a flak gun), one on the casing within the casing's `.zon` box (± `CASING_REACH` 2 m, *guess*; without a box: over the compartment under the casing) the casing's: the round's effect × the share of its `AP` that gets through the zone's `Armor Level` × `Armor Level Factor` (the hull's rule, `Penetration::share`; stock tower 60: the 4.7-inch's AP 25 gets 0.42 through, 20 mm nothing; casing and flak 4: everything) against the zone's hit points × 2.5; the men there may be wounded (`guns::wound_crew`, also under the land batteries' rounds): the tower's watch, the flak's or the deck gun's crew, whichever place was struck. Fire damages the compartment and the equipment inside. Shell hits on the player's or another boat follow the softer rule in "Guns", "Hits" (`boat_shell_hit`). |
| Holes (flooding) | The original's rule (observed; *data*: `Zones.cfg` `Critic Flotation`, `FloodingTime`, `Flotability` per compartment): a blast under water (depth charge, mine) holes every compartment it damages by the damage it does there (`Row::open_to_sea`; on a dived boat every hit counts as at the waterline); water comes in once the holed share passes the zone's `Critic Flotation` (stock 0.1–0.3, packs 0.01–0.03), never into a compartment of `Flotability` 0, at holed share × the compartment's volume / its `FloodingTime` (a whole hole fills it in `FloodingTime`, 10 % in ten times that; `Row::hole_inflow`), the same at any depth (observed: flooding does not get faster with depth), until the compartment is full; `Leak` when a compartment starts taking water. The structure repair closes the hole with the damage (`hole` never above `zone_damage`); below `Critic Flotation` the water stops (`LeakStopped`). A compartment at its hit points floods regardless (`Compartments`). Shared with the shell path (`shell_hole`): `Row::open_to_sea`, `hole_share`, `hole_inflow`, `sea_inflow` (all inflow of a compartment). Scripted leaks (`add_leak`) still decay by the crew's sealing ("Damage control"). `pumping(id)`. |
| Shock spread | A charge or mine damages every compartment by the distance from the blast to the middle of that compartment's length on the hull's side (`compartment_distances`: the boat's compartment spans, above; eight equal lengths for a boat without her data; *our reading* of the observed account: the hit compartment's neighbours lie 8–15 m from a close blast, which their middles are and their nearest parts, 5–7 m, are not; a charge abeam a bulkhead is half a compartment from both), with the record's effect × the hull's taper (`depth_charge_fall`: full within `MinRadius`, linear to nothing at `MinRadius` + 0.183 × (`MaxRadius` − `MinRadius`); the observed "steadily out to `MaxRadius`" is not used because it would put a 20 m charge at more than half a compartment, against the observed "a dozen at 20 m do nothing") against its own `HitPoints`: share 0.85 × effect × fall / `HitPoints` (`SHOCK_ZONE_SHARE`, *fitted* to the observed "about 170–230 of 200 points, floods at nearly the full rate": the stock charge holes the compartment abeam 0.72–0.98, short of destruction). Stock charge 4.5 m abeam a compartment's middle: that compartment 0.72–0.98, its neighbours (9.5 m) 0.17–0.22, enough to pass the low thresholds of the torpedo and engine rooms (0.1, 0.15) but usually not the quarters' or the control room's (0.2, 0.25), the rest nothing; abeam a bulkhead (6.2 m from both): both about 0.63. The hull keeps its own share (`boat_depth_charge_damage`). |
| Compartments | Compartment damage ≥ 2.5 × its `Zones.cfg` hit points (stock 200 → 500, packs 400–450 → 1000–1125) destroys it: it floods in its `FloodingTime` (stock 120 s, packs 80–140 s) *(data)*, `CompartmentDestroyed`. A destroyed compartment alone holds at most 0.73 R: the boat is lost once the water reaches R (two compartments full, *observed*); the manual's "a destroyed pressure-hull compartment loses the boat" yields to that observation. |
| Equipment | Each boat carries the equipment of its `Basic.cfg` `[SUBMARINEn]` section (`damage::equipment`: slot, location, zone, `TimeRecovery` (kept, not used for repair times)), with `Zones.cfg` hit points × 2.5 and `Destructible` *(data × guess)*; until the game loads it (`damage::load_equipment`, from `crew::load_player_crew`) a boat has the stock Type VII table (`BoatEquipment::type_vii`). Items in the pressure hull sit in their compartment; the bridge's (periscopes, antennas) and the flak's over the control room, the deck gun's and the snorkel over the forward quarters *(guess)*. An item at its hit points is destroyed if `Destructible` (tubes, rudders, deck gun; not repairable at sea), else not working. `EquipmentDamaged { slot, status, health }` on each status change (functional, damaged, not working ≤ 30 % health, destroyed; strings 556–559). |
| Systems | 12 aggregate systems (`damage::BoatSystem`: hydrophone, sonar, diesels, electric motors, batteries, pumps, bow and stern planes, rudder, propellers, bow and stern tubes) read the mean working health of their items (an item at ≤ 30 % or destroyed counts 0; `equipment::system_of`); `SystemDamaged { health }` once per system hit. `system_health(id, system)` 0..1; hydrophone and sonar health scale their ranges. |
| Crush depth | `crush_depth` (where the sea starts to wear the hull) = `MaxDepth` *(data)* × max(0.8 − 0.77 × hull damage share, 0.25); below it the hull loses 0.0178 × (excess / `MaxDepth`)^1.7 of its hit points per second, gradual wear until the hull is gone, then the boat is lost at once (broken hull); `CrushDepth` every 10 s. Fitted to observed play (stock VIIC, `MaxDepth` 300 m, rated 150 m): no damage until about 240 m; at about 80 % hull from about 195 m (model 194 m), at half hull about 125 m (125 m); holding 300 m she lasts 3½–4 min (225 s), 350 m about 2 min (120 s) (`tests/pressure.rs`). The floor (`CRUSH_FLOOR` 0.25: stock VIIC 75 m, *guess* after the observed "a boat left with about a fifth of her hull by one close charge may keep sinking slowly at 60 m until the team catches up") stops the straight line below half hull: without it one close charge (hull at about 20 %) put the onset near 40–55 m and the wear there fed on itself until the hull broke within minutes. Classes and data sets scale with their `MaxDepth` (OAE VIIC 280 m → 224 m). Observed: the boat cfg's `CrashDepth` (stock 70 m, packs 80 m) is only the crash-dive order's target and does nothing to the hull, and the `Crash Depth` keys in `Zones.cfg` belong to surface ships' flooding zones, not the boat's compartments (`notes/observed/combat/hazards.md`). The depth of the crew's "critical depth" / "too deep" calls is not in the data (the message tables give priorities only): 0.9 × and 1 × the crush depth *(guess)*. |

Boat numbers (`tests/asw.rs`, VIIC-sized stand-in at 60 m, one stock charge at hull depth):
a charge 8 m off the centreline (4.9 m from the hull) breaks the hull; 15 m leaves 80 %
integrity, 30 m 96 %, 45 m (beyond the 40 m range) nothing. Two charges 4 m off break the
hull and the boat is lost after 54 s.

One close charge (`tests/damage_control.rs`, the stand-in at 60 m, the stock charge at its
mean 200, its full crew and team): 4.5 m abeam the diesel room, answered at once with a
blow and flank speed, she surfaces after 112 s without going deeper than 60.6 m, the diesel
room 37 % flooded, the electric room leaking slowly (2 %), 0.19 R heavy
(`one_close_charge_answered_at_once_surfaces_heavy`). 4.5 m abeam the bulkhead between the
aft quarters and the control room, ordered up at standard speed 11 s after the blast: both
holed about 0.63, she holds about 60–66 m while the team stops the control room first, then
rises (about 0.3 R heavy) and lives; two such charges lose her, two at 8 m leave her at 26 %
hull and afloat, three at 8 m break her, a dozen at 20 m do nothing
(`depth_charges_by_distance`).

### Damage control

Module `damage::repair` (`src/crates/opensh-sim/src/damage/repair.rs`). Each tick for a live
boat: the damage-control team's place, leak sealing, repairs, pumping, and their reports.
The page's data is `PlayerView.damage` (`BoatDamageView`). A boat with nothing to repair
(no leak, no hole letting water in, no structure, outer-zone or item damage;
`Row::nothing_to_repair`) and its team at rest takes a short path with the same outcome:
an order where nothing waits is dropped, nobody works, the pumps as below.

| Step | Rule |
|------|------|
| Who works | Each location's own crew (crew compartment of the same id) at its strength `Crew::strength`: the men's effect now (fatigue, morale, wounds, deaths, moves) over that of the men placed there at the start, fresh and healthy (a compartment nobody manned at the start: over its slots of unit-effect men; 1 without a crew model). The work speed is in proportion: two thirds of the crew ≈ ×1.5 time, a third ≈ ×3, unmanned: no repair. Only a living man at the place counts: the bridge officer's share in the deck stations (he leads their guns, `crew.md`) repairs nothing on an empty deck casing or flak (manual: "crew present at a location repair any minor damage there"; observed: the deck casing nobody stood on stayed damaged). The damage-control team (crew compartment 11) adds `TEAM_BONUS` (1, *guess*) × its strength where it works (the stock rosters place nobody in it, so by default only the compartment crews repair; observed in the original stock game: the team box held one icon and stayed empty). Leak sealing keeps its own rates (below). Nobody works while rigged for silent running (manual) unless the crew pumps anyway (`physics::PhysicsState::pumps_anyway`), outside the pressure hull while submerged, in a destroyed compartment or one ≥ 90 % flooded *(guess)*. |
| The team's place | The player's order (`CrewCommand::Repair(Some(location))`) while work waits there; else the most urgent reachable place: leaks first, then structure beyond 30 % damage, then equipment beyond 30 % (or not working), then the rest by damage. `RepairTeamMoved`. Refusals, with the data's lines and in this order (`repair::assign`): `NotAccessible` for a place the boat lacks (399); a destroyed compartment `CompartmentDestroyed` / `QuartersDestroyed` (416 / 415) and one flooded to `INACCESSIBLE_FLOODING` (0.9) `CompartmentFlooded` / `QuartersFlooded` (381 / 380) (`repair::blocked`, also refusing crew moves into it: `crew::apply_command`); `Submerged` for the bridge, deck gun and flak under water (109); `NoDamageToRepair` where nothing waits, also where only destroyed items are (they wait for port; 41); `NoRepairTeam` without a live man in the team (504). A dead or wounded man moved to the team: `DeadToRepairTeam` / `WoundedToRepairTeam` (409 / 410). The lines are the data's; when the original gives each is *not observed* (our reading of their wording). `CrewCommand::Repair(None)` returns to automatic. |
| Leaks first | A location with a leak only seals it: the leak decays with time constant 600 s / the best worker's rate (the team's efficiency, or the local crew at 0.5 × its efficiency factor) *(guess; Normal team: 0.1 m³/s sealed in 5526 s)*, `LeakStopped` below 10⁻⁵ m³/s; the same in every set and with either realism setting. Breaches (torpedo and shell openings) are not sealed at sea. |
| Repairs | Then the structure (a compartment's, or the tower's, casing's or flak's zone: `CompartmentRepaired` with its location index), then the most damaged item, all at one basic pace: a full fresh compartment crew repairs damage share `d` to whole in `base_time(d)` = 150 s × d + 30 s × max(0, d − 0.7) (stock, realistic repair off: 15 s at 10 %, 45 s at 30 %, 105 s at 70 %, 150 s at 95 %, the observed ~15 s / ~45 s / ~1¾ min / ~2½ min exactly; 159 s whole). The form: linear at 150 s per whole item, the last 30 % of a wrecked item 1.2 times slower; the four points fix nothing finer. Per tick the share falls by speed × dt / (pace × modifiers), pace 150 s (180 s beyond 70 %). Modifiers: (1) "Realistic repair time" (realism option, strings 2315/2345; off on Easy, on in the Normal, Hard and Realistic presets) × `Tuning::realistic_repair_factor` = 2 for every repair; (2) the crew's speed (above); (3) the team on top; (4) equipment only (not structure, not leaks) × `Tuning::equipment_repair_factor`: stock 1, OAE and GWX 60 from the packs' patch settings file `Val1` (data), so a 10 % / 30 % / 70 % / 95 % item takes 15 min / 45 min / 1¾ h / 2½ h (realistic on: 30 min / 1½ h / 3½ h / 5 h). A location's crew works on one thing at a time (structure first, then the most damaged item). The item's `TimeRecovery` class (1–3, data) is not used for the time: one pace holds for every repair (the observer, 2026-12-12) (the class's meaning stays Likely, `notes/content/rules/damage-zones.md`). Long-lasting damage (observed: hull, deck casing, electric engines, compressor and stern quarters damaged for 5–9 minutes and more while the torpedo room, hydrophone and radio were fixed in about 10 s) comes from where the men are, not from per-item times: the items that stayed damaged were all in places nobody was in (the electric room and the stern quarters of a surfaced boat, the deck casing with the gun crews below, where they start: `simulation/crew.md`), and the hull is never repaired at sea. Repairs run on game time (one tick of `DT`), so time compression speeds them up in real time. `CompartmentRepaired`, `EquipmentRepaired { slot }`. Destroyed items and compartments are not repaired at sea in any set: they wait for port. |
| Page clocks | A location's clock (`LocationView::repair_time`, the page data's "clock damage till 30 %") is the time until its leaks are sealed and its shown damage (the larger of structure and the mean of its equipment) is down to 30 %, the crew working in the order above; `LocationView::estimate` is what the page shows: rounded up to whole `Tuning::repair_estimate_step`s (OAE and GWX: one hour, so even a short job reads "01:00", `hh:mm`, mod-pack documentation (clean-room rewrite) and observed play); stock shows the time as it is (`mm:ss`, `h:mm:ss` from an hour). Flooding clocks are never rounded. `EquipmentView::repair_time` is an item's time to whole. |
| Pumps | The bilge pumps deliver 0.05 m³/s × pump health / (1 + keel / 150 m), nothing below 210 m (`PUMP_LIMIT_DEPTH`: the pumps have a depth limit, a flooded boat must come shallower; no data value in any set, *estimate*: twice the history's 105 m head) *(guess; history: the VIIC main ballast pump 80 m³/h at the surface, 30 m³/h against 105 m head, which this curve gives with 63 m; the milder guess keeps `tests/asw.rs`' silent boat savable)*, from the fullest intact compartment, plus the trim pumps' share ("Physics"). Stopped while silent unless the boat must pump. Blowing the tanks is physics'. |
| Open hatches | With the interior hatches open the command room and the compartments next to it share their water (`simulation/fittings.md`, "Hatches"). |
| Reports | `FloodingChanged { level }` when a compartment's flooding level rises (leaking, light ≥ 5 %, serious ≥ 30 %, critical ≥ 70 % *(guess)*; strings 570–574); `FloodingUncontrolled` when the inflow the crew cannot stop (breaches, destroyed compartments) exceeds what the pumps could remove at this depth (string 4518), again after it fell under 90 % of it. |

Numbers (`tests/damage_control.rs`, VIIC-sized stand-in, its three-man command room): the
main pump repaired from 10 / 30 / 70 / 95 % damage in 15 / 45 / 105 / 150 s with realistic
repair off and twice that with it on (page estimate and run agree); with the packs' factor
60 the pump at 30 % reads 45 min (1½ h realistic) while the command room's structure at
30 % still takes 45 s; one man dead ×1.5, two ×3, three: no repair; the full team sent
there halves the time and repairs in an empty room; the refusals above, each with its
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
the casing box; `tests/damage_control.rs`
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
`Critical`/`Critical Chance`, `Crash Depth` and effects; hits pick zones by box test instead
of the length overlap. The boat's compartments add crew, systems and repair
(`notes/content/rules/damage-zones.md`). The events and the public queries
(`integrity`, `flooding`, `compartments`) stay.

To measure in the original: time from one torpedo hit to the sinking message and to
disappearance for a small merchant, a large cargo ship, a tanker, a liner and an escort; how
many hits each needs; trim/list direction and size while afloat; whether ships capsize, go by
the bow or break in two; whether near misses damage; whether pumps or cargo matter.
