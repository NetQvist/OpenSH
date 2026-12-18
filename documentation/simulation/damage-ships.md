# Damage: surface ships

Part of [damage.md](damage.md) (the `damage` module, its data and constants).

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
| Hits | This tick's `TorpedoHit` takes the charge of the `Explosion` at its point (weapons emits both; fallback: the torpedo class impulse) and that explosion spares the hit unit. Every other live ship/submarine gets each `Explosion` with falloff: full within 5 m of the hull box, then × (5 / d)², ignored below 20 (e.g. 2000 reaches 50 m; 100 at 100 m does nothing). Depth charges and mines take their damage from their record instead (Shock). Collisions are hits without the critical roll at the contact point; a ship's zones and keel boxes then take her figure as a small blast there (1 m / 5 m, against each zone's armour bar), a boat's struck compartments and items share the charge (`collisions.md`, "Damage"). |
| Structure | Effective charge adds to the damage against the hit points: 6 × (tonnes)^(2/3), armoured hulls (cruisers, carriers, battleships, types 6–11) × 2 *(guess, calibrated to history: one torpedo breaks up to about 6100 t, two up to 17 000 t; battleships took 3–5 hits and capsized)*. |
| Break | Ships without keel data (below): the hull girder breaks at damage ≥ hit points, on a contact hit rolling below 0.05 *(data: magazine, boiler, keel)*, or on a contact hit within 0.15 L of midships of a ship under 120 m past half its hit points *(guess; history: small escorts broke in two)*. A broken hull opens every bulkhead to 0.3 of its area and a hole of 0.3 × B × T at the break, at the keel *(guess)*. |
| Keel (`damage::keel`) | A ship whose model carries keel boxes breaks on a contact hit they cannot take *(data, observed)*. The keel zones are the `Zones.cfg` sections with `Category=Keel` (`KeelTable`: `HitPoints`, `Multiplier`, `Critical Chance`); the boxes are the `.zon` boxes of those zone ids, placed through the `.dat` node tree (on the root hull node, often also on the hidden halves `<hull>_F` / `<hull>_B`). A hit's strain on a box = effect at the box (the explosion falloff from the box, in effect units: one torpedo = the set's torpedo effect = charge 2000, `EffectScale`) × multiplier / hit points; the strains of a box's hits add up (`KeelState::load`: the zone's `HitPoints` are a pool, *data reading, Likely*) and a total ≥ 1 on any box breaks the keel (stock `NKeel` 120 hp × 5: one torpedo breaks a C2 within about 28 m of midships, not at its ends). Contact hits (a magnetic detonation under the keel is one, at 3 × the warhead, "Weapons"), a collision's small blast (`damage::keel_collision`, `KeelState::load_with`, `collisions.md`: the figure off the zone's `HitPoints` as it stands, with no `Multiplier`) and cargo explosions inside the ship (`fire`, from the exploding zone's centre with its strength) load the keel. Such a ship breaks only by her keel or the critical roll: the hull's hit points, the short-hull rule and fire damage no longer break her *(data over the guesses; observed: in the packs one torpedo amidships rarely breaks a medium merchant)*. The ship is lost (`Sunk`, mode **break**) 2 s later (`BREAK_LOSS_DELAY`), whatever its flooding. A ship with both hull halves (`KeelData::sections`: each half's z span from its mesh bounds, the break at their meeting) has its sections drawn by the renderer ("Sinking ships" in `rendering/sinking.md`): its body stays level at its float height for 60 s (`SECTIONS_GONE`) and then goes down. The break starts fires (intensity 0.8) in every burn zone within 15 m of the hit: fuel zones (bunkers, oil cargo) as oil fires, the rest big, and a ship with any fuel zone spills burning oil on the sea at the break (`fire::break_fires`) *(guesses, after the same observation: fire and smoke on the break, then a fire on the water beside the sinking sections that outlasted them)*. Loaded per model at mission load (`keel::equip`, `equip_units`); `KeelState::of`, `has_sections`. Armour level ignored. |
| Holes | An explosion below 1 m above the sea opens 1.6 × ∛charge metres of hull (20 m for a torpedo) with an area of 25 m² × (charge / 2000)^(2/3) *(guess within history's 20–40 m² for a torpedo on a merchant)*, shared by the compartments it overlaps, at the hit's height above the keel and on its side. Armoured hulls: 0.2 of it gets past the side protection *(guess; history: capsizes 4–15 min after 3–4 hits)*. Bulkheads within 10 m of the hole's ends leak 0.001 of their area, others 0.0005 *(guess)*. |
| Inflow | Torricelli: `Q = C_d·A·√(2g·Δh)`, C_d 0.6 *(historical)*; Δh = outside level at the hole (draught + sinkage − trim × x + list × side × B/2) − the higher of the hole and the inside water (water height = volume / (μ·C_b·l·B)). Out-flow when the ship rises. Each tick's volume is capped at what levels the water (stable at 20 Hz). A full compartment (water at the deck) passes water on only through its deck openings. |
| Progress | Bulkheads leak once the head across them exceeds 2 m *(guess)*; a deck under water at the centre line lets the sea in through openings of 0.005 of its area *(guess)*; water above a full compartment's deck goes on to the neighbour with room. |
| Pumps | The kind's pump capacity empties the fullest compartment without a hole (not on a broken hull) *(guess; review 0.1–0.3 m³/s merchants, 0.3–0.6 escorts)*. |
| Posture | Added weight W (tanker cargo tanks 0.15 of it): sinkage `W/(ρ·A_wp)`, trim `atan(−M_L/(Δ·BML))`, effective `GM = KB′ + BM′ − KG′ − Σ i_fs/V′` (the water's weight at half its height lowers G; the added layer raises B; BM falls with the volume; free surface `μ·l·b³/12` of each partly filled compartment, its breadth growing with the fill up to 20 % *(guess)*), list from the off-centre water of holed compartments (lever × B/4 to the hole's side) by the wall-sided formula `sin φ·(GM + ½·BM·tan² φ) = M_T/Δ` (a negative GM lolls). The pose follows the equilibrium with 10 s (sinkage, trim) and 8 s (list) lags *(guess)*; damage writes `Body` `y`, `pitch`, `roll` after physics; physics and the wave offset leave a flooding ship's pose alone. |
| Loss | First of: **capsize** (list beyond the deck-edge angle `atan(2(f − s)/B)` + 10°, or GM < 0 with list > 20°), **plunge** (midships still dry but the deck under at more than 40 % of the compartments: by the bow or the stern), **founder** (sinkage ≥ freeboard: reserve buoyancy gone). A broken hull's loss is reported as **break**. `Sunk`, `alive = false`, `DamageState::loss_mode` and `UnitView::loss` give the mode. |
| Sinking pace | The realism switch `RealisticShipSinkingTime` (string 2346, "the time it takes for a ship to sink is increased") runs every flow of a ship's flooding (holes, decks, bulkheads, pumps) at 1 / `ship::REALISTIC_SINKING_FACTOR` (3, *guess*, `open-values.md`) of its pace (`Flood::step_at`); off (Easy, Normal, Hard presets) the pace is the one tuned to the sinkings observed at the Normal preset. The keel's break-up loss and the posture's time constants are the same either way. |
| Afloat queries | `integrity` = min(1 − damage / hit points, 1 − W / reserve), reserve = waterplane × freeboard; `flooding` = W / reserve; `compartments` = fill per compartment; `posture` (sinkage, trim, list, effective GM, broken); `ship_model` (kind and hull figures); `speed_factor()` for physics: a ship's throttle × (1 − 2 × flooding), none from half (twoteam/answers_round9_boat.md confB B 1.13 (A)); a submarine's top speed × (1 − 0.7 × flooding) (*ours*). |
| Sinking motion | Founder: over 60 s + 0.02 s/t (60..600 s) the wreck settles to deck awash (freeboard ≈ 0.45 × draught + 1 m), trims 8..20° by the heavier end and lists 5..20° to its side. Plunge: in a third of that, trim 35..60° by its end. Capsize: in 30..70 s, rolls over to 150..175°. Break: in 30..60 s, 25..45° by the heavier end; a keel break with sections stays level for 70 s instead (`keel::SECTIONS_GONE`: the renderer moves the sections, the overturned one still high 40 s after the loss, observed). Then down at 0.15 m/s² to 3 m/s (trims below 30° steepen to 1.8×); rest with the keel on the sea floor where `seabed` knows it (in water shallower than the awash depth the wreck settles onto the bottom), else at 500 m (twoteam/behaviour_spec_two_team.md 7.6 (A); or 50 m below a deeper start). Way decays with a 30 s time constant. Signs follow the pose, else a seeded coin *(guesses)*. |
| Events | `Damaged { integrity }` once per hit unit and tick; `Sunk` once. |
| Randomness | Critical roll, coins and magnitudes from `SimState::seed` hashed with tick, unit id and a per-use salt (`rng::unit_random`, SplitMix64; salts start from the named `rng::Stream` values). |

Validation (tests `tests/it/damage.rs` with stock-like hulls and `tests/it/real_damage.rs` with the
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

One torpedo amidships on every ship class (`real_damage_slow_one_hit_survey`, 15 min): stock 57 %
of 44 classes lost, OAE 56 % of 188, GWX 60 % of 163, nearly all by break (history: about half
the ships hit once sank). Two hits apart on a C2-like hull break it (loss in 22 s, under
water in about 80 s).

Observed in the original stock game (`notes/observed/combat/sinking.md`):
one torpedo amidships broke a C2 in two within about 2 s ("Enemy Unit Destroyed"), the
sections lay over, one overturned, and they were nearly gone 80 s after the shot. The keel
rule reproduces it (`tests/it/real_breakup.rs`, `real_breakup_one_torpedo_breaks_a_c2`: loss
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
that sets off cargo or ammunition. Per set (`tests/it/real_breakup.rs`,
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

