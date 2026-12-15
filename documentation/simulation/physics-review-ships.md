# Physics review: surface ships (merchants, escorts, warships)

Review of how `opensh-sim` moves, turns, rolls, floods and sinks surface ships, against real
1939–45 ship behaviour (`notes/history/ship-hydrodynamics.md`, plus the class notes it links),
with a ranked list of problems and a proposed 20 Hz model. Most ranked items are now in
`simulation/physics.md`; the rest stay proposals. Current model: `documentation/simulation/physics.md` (Physics, Sea, Damage, AI, Escorts),
code in `src/crates/opensh-sim/src/physics/`, `damage.rs`, `ai.rs`, `asw/`.

Value precedence stays as `simulation/README.md` states: data, then black-box observation, then
history, then a guess. Every proposal below says which.

## What the data gives per class

Stock ship classes as loaded by `data::UnitCatalog` (dumped with the crate's own
loader, read only): length, beam, draught, mass (`obj_Hydro.mass`, t), flank speed, power
(`eng_power`, hp), `eng_rpm`, `gc_height` (read as KG). Samples:

| Class | L × B × T (m) | Mass t | kt | hp | KG m | Fn at flank |
|---|---|---:|---:|---:|---:|---:|
| `KSS` small merchant | 78.3 × 10.6 × 6.8 | 2325 | 11 | 2000 | 4.4 | 0.20 |
| `LL` Liberty | 147 × 18.1 × 5.8 | 11 000 | 11 | 2500 | 5.3 | 0.15 |
| `KLS` C2 | 140.5 × 19.5 × 7.8 | 14 225 | 16.5 | 10 000 | 6.5 | 0.23 |
| `OTMST2` T2 tanker | 152.7 × 18.8 × 9.5 | 21 880 | 14.5 | 6600 | 8.0 | 0.19 |
| `PPL` liner | 199 × 28.3 × 12.6 | 24 000 | 21.5 | 25 000 | 12.0 | 0.25 |
| `COFlower` | 60.6 × 9.7 × 3.5 | 950 | 16 | 2750 | 3.5 | 0.34 |
| `DERiver` | 91.5 × 11.3 × 4.0 | 1350 | 20 | 5500 | 3.0 | 0.34 |
| `DDFletcher` | 115 × 14 × 4.9 | 2325 | 38 | 60 000 | 3.0 | 0.58 |
| `CLFiji` | 169 × 18.9 × 5.0 | 10 450 | 31.5 | 72 500 | 5.0 | 0.40 |
| `BBKingGeorgeV` | 244 × 36 × 8.5 | 35 900 | 28.5 | 125 000 | 7.5 | 0.30 |

- The data has **no manoeuvring values**: `Rudders.drag` is 0.03 and `drag.LR` 0.5 for every
  stock ship, `UD` 0.3 or 1.0. Turning, rudder rate, astern power and machinery type must
  come from history (or from black-box measurement of the original).
- Machinery type is not in the data either; it follows from the class (history:
  `merchant-ships.md`, `escort-ships.md`, `capital-ships.md`).
- The cfg `Displacement` and the `.sim` mass differ for some merchants (`KLS` 6200 vs
  14 225 t, `LL` 7170 vs 11 000 t; the cfg value matches the gross tonnage of the type). The
  loader rightly prefers the `.sim` mass.
- Length and beam are overall (the cfg `Width` includes bulges on battleships), so `C_b`
  from `m/(ρLBT)` comes out low for warships (Fletcher 0.27, clamped to 0.35; real about
  0.5).

## The current model in numbers

Reproduced from `physics/model.rs` (same equations, DT 0.05 s, telegraph ramp 0.2/s,
rudder 4.4°/s to 32°) for the classes above, starting at flank, hard over:

| Class | 0→90 % | coast to 1 kn | crash stop (full astern −0.53) | tactical dia. | 180° | heel in turn | roll period (GM) |
|---|---:|---:|---:|---:|---:|---:|---:|
| `KSS` | 99 s | 237 s, 5.6 L | 89 s, 2.6 L | 3.8 L | 109 s | 0.8° | 8.5 s (0.99 m) |
| `LL` Liberty | 207 s | 314 s, 4.4 L | 133 s, 2.1 L | 3.7 L | 186 s | 0.5° | 9.9 s (2.15 m) |
| `KLS` C2 | 180 s | 358 s, 6.7 L | 124 s, 3.1 L | 3.9 L | 127 s | 1.1° | 12.9 s (1.47 m) |
| `OTMST2` T2 | 229 s | 364 s, 5.9 L | 139 s, 2.9 L | 3.9 L | 150 s | 0.9° | 24.6 s (0.38 m) |
| `PPL` liner | 192 s | 403 s, 6.5 L | 128 s, 3.0 L | 4.0 L | 139 s | 1.4° | 22.1 s (1.06 m) |
| `COFlower` | 71 s | 248 s, 9.1 L | 70 s, 3.9 L | 4.2 L | 64 s | 2.0° | 10.2 s (0.58 m) |
| `DERiver` | 77 s | 287 s, 8.1 L | 74 s, 3.5 L | 4.2 L | 78 s | 2.1° | 6.1 s (2.19 m) |
| `DDFletcher` | 49 s | 318 s, 9.8 L | 53 s, 3.8 L | 5.0 L | 60 s | 5.6° | 5.8 s (3.80 m) |
| `CLFiji` | 100 s | 383 s, 8.3 L | 89 s, 3.5 L | 4.4 L | 92 s | 2.9° | 8.6 s (3.14 m) |
| `BBKingGeorgeV` | 138 s | 407 s, 6.1 L | 108 s, 2.7 L | 4.1 L | 136 s | 1.7° | 9.7 s (8.83 m) |

(L = ship lengths; tactical diameter = transfer at 180°; GM from `HullResponse::for_ship`.)

## What is right

- **The structure**: per-mass surge with thrust that balances the drag at the ordered
  speed (so steady speeds are exact and the telegraph is a speed fraction), Nomoto first-order
  yaw, rudder rate limit, turn drag, a hull response to the sea with per-class periods, and
  damage that poses the flooding hull. All of it is cheap and deterministic and can stay.
- **Power-based inertia**: κ = η·P/(m'·v³) ties acceleration to the data's power and mass;
  η = 0.6 and 5–10 % added mass are textbook values.
- **Speed loss in a turn** as a drag ∝ (r·L)² and **wave speed loss** ∝ H_s²/L with a
  heading weight have the right shape (history: the loss grows with wave height squared and
  falls with length, largest head to sea; the Townsin–Kwon coefficients could not be checked).
- **Escort attack speed** 15 kn (history: about the sonar limit) and the zig-zag offsets
  of ±30° (a plausible plan; it costs 13 % of the speed of advance).
- **Heave and pitch periods** (C2 7.3 / 7.2 s) agree with the 2.4·√T rule (6.7 s).
- **Damage aggregates** (one hit sinks about half, two hits about nine in ten; most sinkings
  within 15 min) are already calibrated (`notes/history/sinking.md`).

## What is wrong or missing, ranked

Ranked by how much it changes what the player sees and does.

1. **Flooding law and ship type in sinking** (damage). Inflow is a constant 6 m³/s per
   torpedo hole until the compartment is full; Torricelli gives about 100–160 m³/s for a
   torpedo hole 4 m down, falling to zero as the inside level reaches the outside level.
   Every ship has the same reserve (0.35 V), permeability (0.85) and compartment length, so
   a loaded ore ship, a tanker and a liner sink alike. History: ore and heavy cargo ships went
   in 1–3 min; tankers (oil cargo only adds 15 % of the flooded tank volume as weight) often
   floated for hours or broke in two; liners took about 1 h (2 hits) to 15 h (1 hit); small
   escorts broke up and sank in seconds to minutes; battleships capsized in 4–13 min after 3–4
   hits; carriers listed for hours. There is no stability (list → capsize) or progressive
   flooding; the loss modes (founder, plunge, capsize, break) are chosen by a coin, not by the
   physics.
2. **The linear drag term dominates slow heavy ships** (physics). `λ = 1/150 s` is, at full
   speed, 2.3 times the quadratic drag of the Liberty ship (λv = 0.038 m/s² against
   κv² = 0.016 m/s²) and 0.24 times on a Fletcher. Merchants therefore behave as if their
   engines were 2–3 times stronger than the data's power: a Liberty reaches 90 % in 207 s
   where its data power and mass allow about 10 min, and coasts to 1 kn in 5 min where the
   quadratic drag alone gives about 50 min (our arithmetic; no trial figure was found).
3. **Crash stops are 2–3 times too short** (physics). Full astern gives a stop in 2–4 L and
   1–2 min for every class; history (modern diesel ship, the closest figure) is 5–12 L in
   4–10 min, with weak astern power on turbine ships (a cruiser's engines needed 90 s to
   reach half astern from 14 kn). Causes: item 2, astern thrust equal to ahead thrust at the
   same rpm fraction, no reversing delay, and one throttle rate (0.2 of flank per second)
   for every machinery.
4. **One turning calibration for every hull** (physics). The VIIC's K′₀ = 1.17, β = 1.15 and
   32° at 4.4°/s give every ship a tactical diameter of 3.7–5.0 L. History: Iowa-type
   battleship 2.6–2.8 L nearly independent of speed (model KGV 4.1 L); Fletcher about 7.6 L at
   30 kn (model 5.0 L), a destroyer about 3.3 L at 15 kn and 6.1 L at 30 kn; merchants 3–4 L at
   35°. Merchant rudders turn at about 2.3°/s (post-war rule; steam steering gear 10–20 s to
   hard over), not 4.4°/s. Speed in a merchant's hard-over turn falls by a third to a half,
   in the model by 13–23 %.
5. **GM and roll from the data's `gc_height`** (sea). Read as KG with overall length and
   beam, it gives Fletcher GM 3.8 m (roll 5.8 s), KGV 8.8 m (9.7 s), River 2.2 m (6.1 s), but
   T2 0.38 m (24.6 s). History: destroyers about 0.6–1.2 m (roll about 8–10 s), battleships
   1.5–3 m (about 14–16 s), laden merchants about 10–14 s, ballast 6–8 s; the Flower rolled
   40° each way. Either the KG reading is wrong for warships or the overall beam / `C_b`
   clamp spoil BM. Since the reading is Likely, not Confirmed, measure roll periods in the
   original before trusting it.
6. **Heel in a turn** misses the lever: the model heels `u·r/g` rad (Fletcher 5.6°, merchants
   under 1.5°). The standard formula tan φ = u·r·(KG − T/2)/(g·GM) gives about 6–15° for
   destroyers at speed with a sane GM; the brief initial inward heel is missing (cosmetic).
7. **No loading state.** A merchant in ballast floats at 40–60 % of its laden draught, has a
   large reserve buoyancy and a stiff, quick roll, and is about 0.5–1 kn faster; westbound
   convoys were mostly in ballast. The data has one draught and mass per class.
8. **No collisions or ramming.** Hulls pass through each other; escorts cannot ram, ships in
   a convoy cannot collide; a ram cost the escort weeks in dock or the ship (Borie).
9. **No voluntary speed reduction** for AI ships in heavy weather (destroyers came down to
   10–15 kn in an Atlantic gale; convoys slowed); no fouling (optional; 3 %/month of fuel).
10. **Convoy behaviour**: no station keeping controller (history: ±1 kn and ±10° station
    errors, never fall astern), single zig-zag plan for all; escorts' patrol plans used
    15–17 changes an hour.
11. **Visuals**: the renderer's Kelvin amplitude `0.09·u²/g·√(B/8)` grows with speed as it
    should; the bow wash starts at a fixed 1.5–7 m/s regardless of length (should follow the
    Froude number, rising sharply above Fn 0.3); smoke does not react to throttle changes.

## Proposed model

All state stays per unit in the existing tables; the new per-class numbers live in
`ShipParams` (a `Handling` block filled from a type table keyed on `UnitType` and class,
overridable per class). Order of the steps per tick is unchanged.

### Surge (physics)

State: `u` (speed), `throttle` (signed rpm fraction), new `reversing` timer.

- Drag per unit mass: `D(u) = κ·(u|u| + u_f·u)` with `u_f` = 0.3 m/s *(guess)*: the low-speed
  term is proportional to κ, so it never outweighs the quadratic drag at service speed (5 %
  on a Liberty) but still ends a coast in finite time. Replaces `λ = 1/150 s`.
- κ as now from the data: `κ = η·P_s/(m'·v_max³)`, η = 0.6, m' = 1.1 m; `P_s` = `eng_power` ×
  0.85 for reciprocating engines (indicated horsepower, *historical/NA*).
- Thrust ahead: `T = D(f·v_max)` as now (steady speeds unchanged). Astern:
  `T = −e_a·D(|f|·v_max)` with the astern factor `e_a` per machinery.
- Engine response per machinery: throttle rate `ṅ_max` and a dead time `t_rev` whenever the
  sign of the throttle changes (the engine passes through stop).

| Machinery | Classes (history) | ṅ_max (flank/s) | t_rev | e_a | source |
|---|---|---:|---:|---:|---|
| Triple-expansion steam | Liberty, tramps (`KSS`, `KSQ`), Flower, River, trawlers, Hog Islanders | 0.10 | 10 s | 0.8 | NA (valve gear reverses in seconds); guess |
| Geared turbines | destroyers, cruisers, battleships, C2/C3, Victory, liners | 0.05 | 30 s | 0.5 | history (weak astern, 90 s to half astern) + NA |
| Turbo-electric | T2-SE-A1 | 0.08 | 15 s | 0.7 | NA, guess |
| Diesel | motor tankers, `LST`, small craft, S-boats | 0.08 | 20 s | 0.7 | history (modern diesel) + NA |

`Stop` sets the target 0; `BackEmergency` (stock −0.66) is `EngineOrder::EmergencyAstern`,
the data's fraction like the other steps.

### Yaw (physics)

Keep Nomoto: `T·ṙ + r = r_s(δ)`, `T = T′·L/u`, with the steady rate

`r_s = min(K′(Fn)·u/L·δ, r_cap·δ/δ_max)`, `K′₀ = 2/((D_min/L)·δ_max)`.

Two numbers per type set the turning: `D_min/L` (hard-over steady diameter at low speed)
and `r_cap` (largest turn rate at hard over: the circle grows ∝ speed above `D_min·r_cap/2`).
`β` stays 1.15 for submarines (VIIC calibration) and 0 for ships (the cap does that job).
Rudder `δ_max`, rudder rate and turn-drag `c` per type:

| Type | D_min/L | r_cap °/s | δ_max | rudder °/s | c | T′ | basis |
|---|---:|---:|---:|---:|---:|---:|---|
| Slow merchant, cargo liner | 3.5 | none | 35° | 2.3 | 5 | 2.0 | history 3–4 L, rule 28 s; c guess |
| Tanker | 3.4 | none | 35° | 2.3 | 5 | 3.0 | NA (full form, sluggish) |
| Liner, troopship | 4.0 | none | 35° | 2.5 | 5 | 2.0 | guess |
| Corvette, frigate, trawler | 3.0 | 5 | 35° | 3.0 | 5 | 1.5 | guess (must out-turn a VIIC's 4.0 L) |
| Destroyer, DE | 3.3 | 1.9 | 35° | 3.0 | 5 | 1.5 | history (3.3 L at 15 kn, about 7.6 L at 30 kn) |
| Cruiser | 3.5 | 1.5 | 35° | 3.0 | 5 | 1.7 | history (2.7–6.7 L, fast cruisers wide) |
| Battleship, carrier | 2.7 | 2.2 | 35° | 2.5 | 5 | 2.0 | history (Iowa 2.6–2.8 L) |

Twin screws (later): the AI may turn on its screws below 3 kn (one ahead, one astern)
with a turn rate of about `0.3·r_cap` *(guess)*; one shaft lost = 7–10° of weather helm.

### Heel, roll and loading (sea, physics)

- GM: keep the data's KG but clamp the result to a per-type band *(history/NA)*: laden
  merchants 0.03–0.07 B, ballast 0.08–0.15 B, escorts and destroyers 0.06–0.10 B, cruisers and
  battleships 0.05–0.09 B. Use the waterline beam where the cfg beam includes bulges (no data;
  0.9 B for battleships, *guess*). Roll period `T_φ = 2π·k/√(g·GM)` with `k = 0.40 B` (as now).
- Heel in a steady turn: `φ = atan(u·r·(KG − T/2)/(g·GM))`, outward, lag 4 s; first
  `−0.2·φ` inward for about 3 s *(NA, guess)*; clamp 20°.
- Loading state per merchant at spawn: `laden` (data draught and mass) or `ballast`
  (draught × 0.55, mass = light ship + ballast ≈ 0.45 × laden mass, reserve and GM larger,
  flank + 0.5 kn, roll band ballast) *(NA, guess)*; mission data or the convoy's direction
  chooses it.

### Flooding and loss (damage)

State per compartment: water volume `w_i`, hole area `A_i` and depth `z_i` below the
waterline, permeability `μ_i` (cargo 0.60, machinery 0.85, empty or void 0.95; tanker cargo
tanks 0.95 with an effective density `ρ_sw − ρ_oil` = 0.15 ρ_sw, *history: regulations, NA*).

- Inflow `Q_i = C_d·A_i·√(2g·max(0, h_out − h_in))`, C_d = 0.6 *(history)*; `h_out` = hole
  depth + current sinkage + trim and list at the hole; `h_in` = `w_i/(μ_i·l_i·B·0.9)` above
  the hole. A torpedo opens `A` ≈ 20–40 m² *(history: about 40 × 9 m on a carrier's bottom;
  guess for merchants)*. Explicit Euler at 20 Hz is stable if `Q·DT` is capped at the room
  left.
- Progressive flooding to the next compartment through a leak area `A_b` = 0.02 × the
  bulkhead area once the head difference exceeds 2 m, more if the hit damaged it
  *(guess)*; above the bulkhead deck (deck edge under) the compartments spill over freely.
- Equilibrium posture as now (sinkage, trim, list from moments), plus stability:
  `GM_eff = GM − Σ free surface (μ·i_i/V)` and the list from off-centre water; **capsize**
  when `GM_eff < 0` with list > 20°, or list > the deck-edge angle `atan(2f/B) + 10°`;
  **plunge** when the trim puts the low end's deck under (`trim·L/2 > freeboard`);
  **founder** when Σ w ≥ reserve; **break** as now (structural damage ≥ hit points) or a hit
  within 0.15 L of midships on a ship under 120 m whose damage exceeds half its hit points
  *(guess; history: small escorts and Juneau broke in two)*. The sinking motion follows the
  mode that fired first.
- Pumps: merchants 0.1–0.3 m³/s, escorts 0.3–0.6 m³/s per hull *(guess; no figure found)*.

### Collision and ramming (new)

- Broad phase: pairs whose centres are closer than `(L₁ + L₂)/2`; narrow phase: 2-D oriented
  boxes `L × B` (cheap, a few per tick near the player).
- Response: normal relative speed `v_n`, reduced mass `μ = m₁'m₂'/(m₁' + m₂')` (surge added
  mass 1.1, sway 1.5); energy `E = ½·μ·v_n²`; both bodies stop their normal motion (perfectly
  plastic). Damage: each hull takes `E` as structural damage scaled by its own hit points,
  and the struck hull gets a breach of length `E / (e_s·T)` with `e_s` ≈ 3 MJ/m² *(guess in
  place of Minorsky's coefficients, which were not verified)* at the contact; the rammer's
  bow compartment floods. Validation: a destroyer at 15–20 kn into a surfaced VIIC
  (75–130 MJ) destroys it and floods the escort's forepeak, leaving it at about 10 kn
  (Borie, Hesperus); a 5 kn glancing touch between merchants dents plating only.

### Weather, convoy, visuals

- AI speed cap in head seas: `u ≤ v_max·(1 − 0.5·max(0, H_s − 0.06 L)/H_s)` for ships under
  130 m *(guess, history: destroyers 10–15 kn in a gale)*; the convoy uses its slowest
  ship's capped speed.
- Station keeping: speed = convoy speed + clamp(k·along-track error, ±1 kn), course + clamp
  of the cross-track error, ±10° *(history ranges)*; ships behind station may close faster
  than ships ahead fall back (history: never fall astern).
- Zig-zag plans as data: several plans of 4–10 legs; escorts use the patrol plans' rate of
  about 15 changes an hour.
- Bow wash and smoke (renderer): bow-wave height `0.4·u²/(2g)` scaled by the Froude number
  above 0.3; funnel smoke density × (1 + 2·|ṅ|/ṅ_max) for a minute after a throttle change,
  coal-fired types denser *(guess)*.

## Validation numbers the sim should reproduce

The proposed surge and yaw were run in the same scratch reproduction (same tick, same
data), starting at flank, hard over:

| Class | 0→90 % | crash stop | coast to 1 kn | tactical dia. | 180° | speed in turn | target |
|---|---:|---:|---:|---:|---:|---:|---|
| `LL` Liberty | 586 s | 375 s, 6.5 L | 52 min | 3.9 L | 218 s | 0.61 | stop 5–12 L, 4–10 min; TD 3–4 L |
| `KLS` C2 | 376 s | 355 s, 9.6 L | 51 min | 3.9 L | 142 s | 0.61 | same |
| `OTMST2` T2 | 659 s | 470 s, 10.2 L | 79 min | 4.2 L | 183 s | 0.63 | same |
| `COFlower` | 104 s | 77 s, 5.4 L | 13 min | 3.1 L (189 m) | 60 s | 0.56 | TD < VIIC 270 m |
| `DDFletcher` 30 kn | 66 s | 89 s, 7.7 L | 18 min | 7.4 L (855 m) | 112 s | 0.84 | TD about 870 m at 30 kn |
| `DDFletcher` 15 kn | | | | 3.5 L (401 m) | 133 s | 0.60 | about 3.3 L at 15 kn |
| `BBKingGeorgeV` | 234 s | 230 s, 6.5 L | 54 min | 3.1 L (745 m) | 130 s | 0.49 | 2.6–2.8 L, little change with speed (20 kn: 2.9 L) |

Further targets once the other parts exist:
- Roll period (beam sea, stopped): laden merchant 10–14 s, ballast 6–8 s, Flower about
  8–9 s with ±40° in a gale, destroyer 8–10 s, battleship 14–16 s.
- Heel in a hard-over turn at 30 kn: destroyer 6–15°; merchant under 3°.
- One torpedo: ore/dense-cargo `KSS` under water within 1–3 min; laden C2 or Liberty
  survives or sinks within 10–30 min; T2 floats for hours (fire aside); liner 1 hit hours,
  2 hits about 1 h by the bow; Flower or destroyer amidships breaks and sinks within 1–5 min;
  battleship 3–4 hits capsizes in 4–15 min. The aggregate checks in `notes/observed/combat/sinking.md` must still
  hold.
- Ramming: see above.

Everything here is a candidate for black-box measurement in the original first (list in
`simulation/physics-validation.md`, "To measure"): turning circles and crash stops of a merchant and a
destroyer, roll periods, and time to sink by type. Where the original differs, its
behaviour wins over these historical targets.

## Open questions

- The Admiralty handling book's Tables 1–5 (turning, gaining and losing way, for capital
  ships, destroyers and sloops) are only readable as page images: reading them would replace
  most *guess* marks in the machinery and turning tables.
- No WWII merchant turning or stopping trial was found; no corvette tactical diameter.
- The Townsin–Kwon coefficients were not verified (wave speed loss stays a guess).
