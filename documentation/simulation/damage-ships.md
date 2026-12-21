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
| Structure | A ship's hit points are her hull record's `Hit_Points` × 4 (`HULL_POINT_HIT_POINTS`, the boats' scale; *data*: the `ColisionableObject` on the root node of her `.zon`, `physics::params::HullRecord`, read at load; a key the record lacks takes 120 hit points, armour 0, crush depth 300 m, crush speed 1, *reference*). A blast or shell wears them by its effect on the data's scale × 4 (`damage::ship_points`: one stock torpedo 150 × 4 = 600); a collision, net or homing weapon's contact comes in hull points already; a fire's charge counts by the same scale. A blast's effect below her hull's armour bar (`ArmorLevel`, `hull_bar` against the blast's `AP`) leaves them whole. A ship without a record has 6 charge units × (tonnes)^(2/3) in hull points, armoured hulls (cruisers, carriers, battleships, types 6–11) × 2 *(guess)*. **Death:** once her hit points are spent, from any source, every zone of her hull is wrecked and she is lost at once (`flooding::flood`): by her flooding model's mode where it has one, else **break** if her hull broke, else **founder**; the `Sunk` event carries the sink credit (`credit`). |
| Crush | Per tick, while her hit points last (*reference*, `flooding::ship_upkeep`): her effective crush depth is 10 m + the share of her hit points left × (`CrashDepth` − 10), or that share × `CrashDepth` for a record of 10 m or less (`crush_limit`); past 0.7 of it at her centre of mass (her model's `KG` above the keel) her hull wears `CrashSpeed` × (depth − 0.7 k) / (0.3 k) hit points a second (× 4), growing with no cap (`crush_wear`). Each flotation zone with a `Crash Depth` (`Zones.cfg`, *data*: the packs' keels 18 m) fails past 0.8 of its share of it (a = the share left × `Crash Depth`): judged at the zone box's centre (*ours*: stock `Zones.cfg` gives `NFloodF`/`NFloodB` a `Crash Depth` of 5 m and `NEFloodF`/`NEFloodB` 4 m, so judged at a box's deepest point intact ships at rest would fail; whether any intact ship's zone centre lies past 0.8 of its `Crash Depth` is to be checked on the real data), it takes `CrashSpeed` / its `HitPoints` × (depth − 0.8 a) / (0.2 a) a second on its wreck and its hole (`zone_crush`). A ship that settles as she loses hit points so fails zone by zone. |
| Break | Ships without keel data (below): the hull girder breaks on a contact hit rolling below 0.05 *(data: magazine, boiler, keel)*, or on a contact hit within 0.15 L of midships of a ship under 120 m once her damage reaches 0.44 of her hit points (tunable `damage.girder_share`, `ship::GIRDER_SHARE`) *(guess; history: small escorts broke in two from one torpedo: one torpedo, 600 hull points in stock and OAE and 539 in GWX, breaks every hull of up to 300 record hit points (all of stock's hulls under 120 m, its destroyers, sloops, corvettes and small merchants; most of the packs' destroyers and small merchants) and none of 400 (some of the packs' destroyers and torpedo boats, which one torpedo leaves afloat))*. A broken hull opens every bulkhead to 0.3 of its area and a hole of 0.3 × B × T at the break, at the keel *(guess)*. |
| Keel (`damage::keel`) | A ship whose model carries keel boxes breaks on a contact hit they cannot take *(data)*. The keel zones are the `Zones.cfg` sections with `Category=Keel` (`KeelTable`: `HitPoints`, `Multiplier`, `Critical Chance`); the boxes are the `.zon` boxes of those zone ids, placed through the `.dat` node tree (on the root hull node, often also on the hidden halves `<hull>_F` / `<hull>_B`). A hit's strain on a box = effect at the box (the explosion falloff from the box, in effect units: one torpedo = the set's torpedo effect = charge 2000, `EffectScale`) × multiplier / hit points; the strains of a box's hits add up (`KeelState::load`: the zone's `HitPoints` are a pool, *data reading, Likely*) and a total ≥ 1 on any box breaks the keel (stock `NKeel` 120 hp × 5: one torpedo breaks a C2 within about 28 m of midships, not at its ends). Contact hits (a magnetic detonation under the keel is one, at 3 × the warhead, "Weapons"; the flotation zones take that warhead once, not three times), a collision's small blast (`damage::keel_collision`, `KeelState::load_with`, `collisions.md`: the figure off the zone's `HitPoints` as it stands, with no `Multiplier`) and cargo explosions inside the ship (`fire`, from the exploding zone's centre with its strength) load the keel. Such a ship breaks only by her keel or the critical roll, not by the short-hull rule *(data over the guesses)*; her hit points spent she dies as any ship (Structure). The ship is lost (`Sunk`, mode **break**) 2 s later (`BREAK_LOSS_DELAY`), whatever its flooding. A ship with both hull halves (`KeelData::sections`: each half's z span from its mesh bounds, the break at their meeting) has its sections drawn by the renderer ("Sinking ships" in `rendering/sinking.md`): its body stays level at its float height for 60 s (`SECTIONS_GONE`) and then goes down. The break starts fires (intensity 0.8) in every burn zone within 15 m of the hit: fuel zones (bunkers, oil cargo) as oil fires, the rest big, and a ship with any fuel zone spills burning oil on the sea at the break (`fire::break_fires`) *(guesses)*. Loaded per model at mission load (`keel::equip`, `equip_units`); `KeelState::of`, `has_sections`. Armour level ignored. |
| Flotation zones (`damage::flotation`) | A ship whose data marks out her buoyant spaces floods by zones instead of by holes (below). The zones are `Zones.cfg`'s (`Flotability`, `FloodingTime`, `Critic Flotation`, `HitPoints`, `Armor Level`, `Multiplier`, `Critical Chance`; `FloatTable`), the boxes of the unit's `.zon` placed in model space through the `.dat` node tree (`plan_of`, loaded per model by `keel::equip`; `FloatPlan`) and the torpedo `.zon`'s record for the warhead's reach (`Reach::load`, the set's first record: stock 3 / 7 m, OAE 4.3 / 5.2 m, GWX 4.3 / 5.5 m, `AP` 100, *data*; the stock record where a set has none). Only the zones of the hull's own node hold buoyancy (`FloatBox::afloat`); the zones of her parts (hull halves, rudder, propellers, boats) take blasts and strain the hull but hold none. A ship none of whose zones has `Flotability` has no plan and keeps the hole model. |
| A blast on the zones (`flotation::strike`, `damage::apply::zoned_hit`) | Each blast gives every zone within its reach the effect × the blast fall-off (whole within the inner radius, a sixteenth at the outer, `blast_fall`) over the zone's hit points, unless the zone's armour stops it (the box's own `ArmorLevel`, else the zone's `Armor Level`, against the bar of the armour rule, `hull_bar`; a zone without armour meets none). That share wrecks the zone; where the zone's nearest point lies under the sea it also holes it. A blast that finds a zone already wrecked, or wrecks it past whole, strains the hull by the zone's hit points × the rest. A zone's share arrives `0.2 + 1.6 × distance` s after the burst (`ARRIVAL_AT_EDGE`, `ARRIVAL_PER_METRE`, `arrival`; `land` ticks it in). The hull itself wears by the blast where it meets her, × 4 against her hit points, unless her hull's armour bar stops it (Structure). |
| Filling and swamping (`flotation::fill`, `swamped`) | A zone holed (or wrecked: whole) to at least its `Critic Flotation` fills while its lowest point is under the sea, at its hole share over its `FloodingTime` per second (slowed by the realism pace like every flow), and a full zone holds its `Flotability` percent of the reserve. Each tick's gain is poured, as that share of the reserve in m³, into the compartments the zone's box spans, in proportion to the overlap and on its side, and what a full compartment cannot take overflows to the nearest ones with room (`Flood::pour`). Zone water weighs as sea water whatever the space held (density 1), the pumps cannot clear it (`Flood::zone_water`), and the compartments' side term (`Flood::lean`) lists the ship to the zone's side. The ship is lost when the zone shares reach 100 % (`swamped`): **founder**, or **break** if her hull has broken. When the hull's hit points are spent every zone of the hull is wrecked (`wreck_hull`) and she dies (Structure). |
| Square hit | Any explosive hit (torpedo, depth charge, mine, bomb, shell, cargo blast) whose burst lies inside a box of a hull zone hits that zone squarely when the shooter aimed at that zone type (`Hit::aimed`; no weapon aims yet), or when the zone has a `Critical Chance`, its roll comes up (`SQUARE_SALT`) and the hit's piercing, spread by the armour rule's threshold, reaches the box's armour (`FloatPlan::square_hit`) *(reference)*. It then counts the zone's `Multiplier` times on the zones and on the hull, and both its radii stretch by the multiplier. |
| Breaking in two (`flotation::break_odds`) | A ship with a seam (the meeting of her hull halves, `KeelData::break_z`) breaks only when the load on the hull is at least 10, the burst is below the waterline, within a tenth of her length of the seam, and she has settled no more than 1 m (`BREAK_DEPTH_LIMIT`). The chance is 0.1 × load ÷ effect × (1 + the share of her hit points spent past), falling in a straight line to nothing a tenth of the length off the seam. A drawn break (`BREAK_SALT`) breaks the hull as above and starts the break fires. |
| Weapons on the zones | Each weapon reaches the zones by its own record (`Hit::burst`, `blast_record`): a depth charge or mine by its damage record's radii, `AP` and rolled effect; a bomb that struck a hull by the air library's contact-fused store of that strength (its mean effect; none where two stores of that strength have different records); a torpedo by the torpedo record's reach and the warhead's effect. Under the keel (`TorpedoUnderKeel`) the warhead is one warhead, not three: the burst lies at the keel (`FloatPlan::bottom_above`: the lowest bottom of the hull's boxes over it), which is what lets it reach the bottom zones. A shell (`damage::shell_hit_record`) by its round's record: the effect drawn between `MinEF` and `MaxEF`, the fall-off 1 / s², s = 1 + 3 (d − `MinRadius`) / (`MaxRadius` − `MinRadius`), each zone's bar (armour − `AP` × 1 ± the `Penetration Threshold`) × `Armor Level Factor`, holes where the zone lies under the sea; a round with no reach (a direct hit) strikes the box it bursts in (the nearest of her hull's boxes) alone and opens no hole in it, so it sinks her only by her hit points. The guns and shore batteries pass every round with its own record. A ship without zones takes a shell's hull points only. Collisions keep their small blast (`collisions.md`). |
| Holes | (Ships without a flotation plan, and collisions on every ship.) An explosion below 1 m above the sea opens 1.6 × ∛charge metres of hull (20 m for a torpedo) with an area of 25 m² × (charge / 2000)^(2/3) *(guess within history's 20–40 m² for a torpedo on a merchant)*, shared by the compartments it overlaps, at the hit's height above the keel and on its side. Armoured hulls: 0.2 of it gets past the side protection *(guess; history: capsizes 4–15 min after 3–4 hits)*. Bulkheads within 10 m of the hole's ends leak 0.001 of their area, others 0.0005 *(guess)*. |
| Inflow | Torricelli: `Q = C_d·A·√(2g·Δh)`, C_d 0.6 *(historical)*; Δh = outside level at the hole (draught + sinkage − trim × x + list × side × B/2) − the higher of the hole and the inside water (water height = volume / (μ·C_b·l·B)). Out-flow when the ship rises. Each tick's volume is capped at what levels the water (stable at 20 Hz). A full compartment (water at the deck) passes water on only through its deck openings. |
| Progress | Bulkheads leak once the head across them exceeds 2 m *(guess)*; a deck under water at the centre line lets the sea in through openings of 0.005 of its area *(guess)*; water above a full compartment's deck goes on to the neighbour with room. |
| Pumps | The kind's pump capacity empties the fullest compartment without a hole (not on a broken hull) *(guess; review 0.1–0.3 m³/s merchants, 0.3–0.6 escorts)*. They clear only what the zones did not bring: zone water (`Flood::zone_water`) is beyond them. |
| Posture | Added weight W (tanker cargo tanks 0.15 of it): sinkage `W/(ρ·A_wp)`, trim `atan(−M_L/(Δ·BML))`, effective `GM = KB′ + BM′ − KG′ − Σ i_fs/V′` (the water's weight at half its height lowers G; the added layer raises B; BM falls with the volume; free surface `μ·l·b³/12` of each partly filled compartment, its breadth growing with the fill up to 20 % *(guess)*), list from the off-centre water of holed compartments (lever × B/4 to the hole's side) by the wall-sided formula `sin φ·(GM + ½·BM·tan² φ) = M_T/Δ` (a negative GM lolls). The pose follows the equilibrium with 10 s (sinkage, trim) and 8 s (list) lags *(guess)*; damage writes `Body` `y`, `pitch`, `roll` after physics; physics and the wave offset leave a flooding ship's pose alone. |
| Loss | First of: **capsize** (list beyond the deck-edge angle `atan(2(f − s)/B)` + 10°, or GM < 0 with list > 20°), **plunge** (midships still dry but the deck under at more than 40 % of the compartments: by the bow or the stern), **founder** (sinkage ≥ freeboard: reserve buoyancy gone). A broken hull's loss is reported as **break**. A ship that floods by zones is also lost by **founder** when her filled zones reach 100 % of the reserve (`swamped`), whatever room her compartments have left. `Sunk`, `alive = false`, `DamageState::loss_mode` and `UnitView::loss` give the mode. |
| Sinking pace | Every flow of a ship's flooding runs at the pace tuned to the observed sinkings. With the OpenSH extra `realistic_damage_factors` on (`fidelity.md`; off in Faithful) the realism switch `RealisticShipSinkingTime` (string 2346, "the time it takes for a ship to sink is increased") runs every flow (holes, zones, decks, bulkheads, pumps) at 1 / the tunable `damage.realistic_sinking_factor` (default `ship::REALISTIC_SINKING_FACTOR` 3, *guess*, `open-values.md`) of its pace (`flooding::sinking_pace`, `Flood::step_at`); otherwise the switch only counts toward the realism percentage. The keel's break-up loss and the posture's time constants are the same either way. |
| Afloat queries | `integrity` = min(1 − damage / hit points, 1 − W / reserve), reserve = waterplane × freeboard; `flooding` = W / reserve; `compartments` = fill per compartment; `posture` (sinkage, trim, list, effective GM, broken); `ship_model` (kind and hull figures); `speed_factor` for physics: a ship's throttle × (1 − 2 × flooding), none from half; a submarine's top speed × (1 − 0.7 × flooding) (*ours*). |
| Sinking motion | Founder: over 60 s + 0.02 s/t (60..600 s) the wreck settles to deck awash (freeboard ≈ 0.45 × draught + 1 m), trims 8..20° by the heavier end and lists 5..20° to its side. Plunge: in a third of that, trim 35..60° by its end. Capsize: in 30..70 s, rolls over to 150..175°. Break: in 30..60 s, 25..45° by the heavier end; a keel break with sections stays level for 70 s instead (`keel::SECTIONS_GONE`: the renderer moves the sections, the overturned one still high 40 s after the loss). Then down at 0.15 m/s² to 3 m/s (trims below 30° steepen to 1.8×); rest with the keel on the sea floor where `seabed` knows it (in water shallower than the awash depth the wreck settles onto the bottom), else at 500 m (or 50 m below a deeper start). Way decays with a 30 s time constant. Signs follow the pose, else a seeded coin *(guesses)*. |
| Events | `Damaged { integrity }` once per hit unit and tick; `Sunk` once. |
| Randomness | Critical roll, coins and magnitudes from `SimState::seed` hashed with tick, unit id and a per-use salt (`rng::unit_random`, SplitMix64; salts start from the named `rng::Stream` values). |

Ships with flotation zones (measured on OAE's merchants, `damage/flotation/in_play.rs` for the
rules on a small merchant): one contact hit on a small merchant leaves her afloat, settled
about 0.8 m (the hole model sank her about 380 s after the hit); three contact hits make her
founder about 4.5 min after the last. A C2 freighter hit once on contact stays afloat, settled
0.7 m, listing 2.5°; stock C2 with freight breaks in 1 of 6 runs. The tables below were
measured with the hole model and the size rule's hit points; they stand for ships without a
plan and for what the zones do not touch (the keel rule, collisions), and are to be measured
again with the hull records' hit points and the death at their end. Open points: air torpedoes
take the torpedo record's reach; small coastal steamers capsize quickly (check in play).

Validation (tests `tests/it/damage.rs` with stock-like hulls and `tests/it/real_damage.rs` with the
stock classes; one stock torpedo 4 m down on the starboard side; against the review's table):

| Class (stock) | Hits | Model: lost / under water | Mode | History |
|---|---|---|---|---|
| `KSS` small merchant (dense cargo) | 1 | 0.2 / 1.2 min | break | 1–3 min |
| `KLS` C2 | 1 off the keel | 25 / 31 min | founder | survives or 10–30 min |
| `KLS` C2 (stock keel data) | 1 amidships | 2 s / about 70 s (deck under 98 s after the shot) | break (keel) | – |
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

One contact torpedo amidships on a stock C2 breaks her only by the flotation zones' roll
(about 9 % at the seam; `tests/it/real_breakup.rs`,
`real_breakup_one_torpedo_amidships_on_a_c2` for the observed attack,
`real_breakup_contact_against_magnetic` for the odds): measured, the hit lands 0.7 m from
midships with odds 0.09 against a draw of 0.10, so she is not broken and floods slowly, afloat
180 s after the shot. Broken, she is lost within 4 s of the hit, the wreck lies level 40 s
later and goes under 80–120 s after the shot. A hit that does not break the keel keeps the
slow flooding above; that path is open (to check in play). One torpedo on the keel boxes
breaks (`real_breakup_merchant_sections`):

| Set | Merchant classes | With halves | With keel boxes | Broken amidships / at 0.4 L aft |
|---|---:|---:|---:|---:|
| Stock (`NKeel` 120 hp × 5) | 23 | 12 | 13 | 11 / 4 |
| OAE (`NKeel` 200 hp × 1, also `TKeel`, `AISKeel`) | 124 | 71 | 103 | 26 / 25 |
| GWX (`NKeel` 351 hp × 1) | 86 | 37 | 65 | 2 / 2 |

The packs' larger keels mean their C2 does not break on one hit (strain 0.38 OAE, 0.22 GWX)
and goes down by flooding. The aim in the packs: a single torpedo amidships rarely breaks a medium
merchant; she lists, settles and goes down slowly, often over many minutes, sometimes needing
a second torpedo; breaking her back mostly comes from a magnetic shot under the keel or a hit
that sets off cargo or ammunition. Per set, with the flotation zones' break rule
(`tests/it/real_breakup.rs`, `real_breakup_contact_against_magnetic`: merchant classes with
keel boxes, one torpedo at the seam on contact against one under the keel; the mean chance
of breaking in two, `break_odds`):

| Set | Break on contact | Break under the keel |
|---|---:|---:|
| Stock | 13.9 % | 37.6 % |
| OAE | 12.4 % | 44.2 % |
| GWX | 13.2 % | 24.0 % |

(With the keel strain rule alone, before the zones, a contact hit broke 85 % of stock's
classes, 25 % of OAE's and 3 % of GWX's, and nearly all broke under the keel.)

The C2 through the whole damage path with the flotation zones (`real_breakup_c2_contact_cargo_magnetic`,
6 seeds, 120 s): with freight a contact hit breaks the stock C2 in 1 of 6 and the OAE and GWX
C2 never; with ammunition aboard (`CargoInt` 1) the hit hold cooks off every time
(`AmmoForceMultiplyer` 1.5, *data*) and its blast still breaks OAE's C2 6 of 6 and GWX's 1 of 6
(the critical roll). An under-keel hit is one warhead (the data has no under-keel multiplier:
the torpedo `.sim`'s `under_explosion` is an effect link only); it goes off at the keel and so
floods more zones than a contact hit: the OAE C2 breaks 0 of 6 (7 % of her reserve held at
2 min, 59 % at 30 min), the stock C2 3 of 6. A pack C2 hit once amidships with freight
(`real_breakup_pack_c2_settles_slowly`) stays afloat: OAE settles 0.70 m with a list of 2.5°
(2.6° at most), her zones holding 22 % of her reserve.

Cargo that goes up blasts with the set's own multipliers (`Zones.cfg` `[Global Params]`,
*data*; `fire::data::ZoneTable`): ammunition × `AmmoForceMultiplyer` (stock 4.0, OAE and GWX
1.5), fuel and other cargo × `FuelForceMultiplyer` (0.5 in all three sets); a set without the
lines uses 2 and 1 (*guess*). The multiplier scales both the blast's strength and its reach
(`fires.md`, "Fires", row Cargo explosions).

