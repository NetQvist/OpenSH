# Physics review: the submarine model against real hydrodynamics

Status: review and proposal; most ranked items are now in `simulation/physics.md`, the rest stay proposals. Compares the current model
(`src/crates/opensh-sim/src/physics/{mod,model,params,waves}.rs`, `sea.rs`; described in
`simulation/physics.md`, "Physics" and "Sea") with the physics and WWII figures collected in
`../../notes/history/submarine-hydrodynamics.md` (sources there; `[H]` below points to it).
Value precedence stays: the original's data, then history, then guesses
(`simulation/README.md`). Every proposal keeps the existing data-driven calibrations (crash dive
27 s from the manual, VIIC turning trials) and stays cheap at 20 Hz: a few flops per boat
per tick, no extra sea queries except where noted.

## What the data gives per boat

Stock values as OpenSH loads them (`data::load_unit_class`; scratch dump, not
kept). Speeds kt, powers hp, masses t, lengths m. `.sim` values win over the cfg.

| Boat | L × B × T | Mass surf / sub | Diesel kt / hp / rpm | E-motor kt / hp / rpm | gc_height | Depths surf / peri / snork / crash / max | Sub. range | `ManBT_flood_speed` |
|------|-----------|-----------------|----------------------|------------------------|----------:|------------------------------------------|------------|-------------------:|
| IIA | 40.9 × 4.1 × 3.8 | 254 / 303 | 13.0 / 700 / 480 | 6.9 / 360 / 290 | 1.90 | 5 / 10.5 / 8 / 70 / 300 | 35 nm at 4 | 6000 |
| IID | 43.9 × 4.9 × 3.9 | 316 / 364 | 12.7 / 700 / 480 | 7.9 / 410 / 290 | 1.95 | 5 / 10.5 / 8 / 70 / 300 | 56 at 4 | 9000 |
| VIIB | 66.5 × 6.2 × 4.7 | 753 / 857 | 17.2 / 2800 / 471 | 8.0 / 750 / 290 | 2.35 | 5.8 / 12 / 10 / 70 / 300 | 90 at 4 | 9000 |
| VIIC | 67.4 × 5.3 × 4.8 | 761 / 865 | 17.0 / 3200 / 480 | 7.6 / 750 / 290 | 2.40 | 5.8 / 12 / 10 / 70 / 300 | 80 at 4 | 10000 |
| IXB | 76.9 × 6.0 × 4.7 | 1120 / 1232 | 18.3 / 4400 / 490 | 7.3 / 1000 / 296 | 2.35 | 5.8 / 12 / 10 / 70 / 300 | 63 at 4 | 7000 |
| IXC | 76.9 × 6.0 × 4.7 | 1120 / 1232 | 18.3 / 4400 / 490 | 7.3 / 1000 / 296 | 2.35 | 5.8 / 12 / 10 / 70 / 300 | 63 at 4 | 7000 |
| IXD2 | 87.7 × 7.6 × 4.7 | 1120 / 1232 | 18.3 / 4400 / 490 | 7.3 / 1000 / 296 | 2.35 | 5.8 / 12 / 10 / 70 / 300 | 63 at 4 | 7000 |
| XXI | 76.7 × 6.6 × 6.3 | 1621 / 1819 | 15.6 / 4400 / 520 | 17.2 / 5000 / 560 | 2.80 | 8 / 15 / 14 / 70 / 300 | 285 at 6 | 20000 |

Also present, meaning Unknown: `drag.LR`/`UD` surfaced (0.3/0.1; XXI 0.97/0.1) and
submerged (0.2/0.15; II 0.5/0.15), `Rudders.drag` (0.02-0.05), dive plane `drag`
(0.01-0.025).

**Data finding (stock, Likely):** the IXD2 `.sim` is a different file from the IXC's but
holds the IXC's physics values (1120 / 1232 t, 18.3 / 7.3 kt, ranges), while its cfg says
19.3 / 6.9 kt and the manual 1616 / 1804 t. Because the `.sim` speed wins, OpenSH's IXD2
runs as an IXC with a longer, wider hull (and the IXB is an IXC throughout, as in the
manual's near-identical figures). Black-box item 1 of `simulation/physics-validation.md` (which speed the
original uses) decides it; record in `../../notes/content/units/submarines.md` when confirmed.

**`ManBT_flood_speed` (Unknown):** across the eight boats, larger values go with the
manual's shorter dive times (XXI 20000 / 25 s, VIIC 10000 / 27 s, IX 7000 / 35-42 s, IIA
6000 / 35 s; IID 9000 / 25 s and VIIB 9000 / 30 s fit too). That is two pieces of the
original's data agreeing, not a field identification: a candidate for the flood rate
(proposal 1), to be tested against black-box dive times per class.

## Ranked findings

Rank = effect on what the player sees and does × how wrong the current model is.

| # | Area | Current | Real behaviour | Verdict |
|---|------|---------|----------------|---------|
| 1 | Planes vs speed | `w_max = 0.25 + u·sin 8°` (linear in u, 0.25 m/s at rest) | Planes set pitch; angle ∝ u² until the limit, `w = u·sin θ`: almost no depth change by planes below 2-3 kt, 0.46 m/s at about 4 kt and 12-15°, fast at speed; at rest only out-of-trim weight moves the boat | **Wrong at low speed** (silent running depth changes far too quick) |
| 2 | Heavy boat, blowing | `HEAVY_SINK_RATE 0.5 m/s × flooded share × flood` | Water taken in is weight; dynamic lift ∝ u² carries some; pumps (slow, noisy) and finite HP air (less at depth, Boyle) remove it | **Missing** the core damage-control dilemma (speed up = noise, or sink) |
| 3 | Battery | drain ∝ (v/v_ref)³, no hotel load, no Peukert; recharge flat 8 h | Hotel load dominates below 3 kt; capacity falls with current (k ≈ 1.25, U-570); charge 6-7 h with a slow finish, using diesel power | **Wrong at both ends** (2 kt lasts 160 h instead of about 65 h; flank 2.9 h, history suggests 1-2.6 h) |
| 4 | Snorkel | none | Diesels at snorkel depth, ≤ 6 kt, head valve shuts in waves, charging | **Missing** (period feature from mid-1943; data has `SnorkelDepth` and the `.eqp` snorkel) |
| 5 | Submerged turning | surfaced Nomoto calibration (about 206-230 m at all submerged speeds) | 280 m at 8 kt down to 180 m at 1.5 kt (VIIC, port) | **Too flat**: separate submerged gain |
| 6 | Submerged inertia | submerged displacement × 1.1 | Free-flooding water moves with the boat: ≈ total displacement (VIIC 1070 t vs 865 t) | **Low by about 20 %** (submerged acceleration and coasting) |
| 7 | Waves at depth | `exp(−0.03·d)` for every sea; submerged boat uses surfaced natural periods | Each component decays with its own k (k_p = ω_p²/g); no heave stiffness submerged, pitch/roll stiffness from BG | **Too much motion at depth in moderate seas** (5-10 m/s wind); right in storms |
| 8 | Periscope depth in waves | heave offset only | Upward suction ∝ H²·exp(−2k_p·d): boat rises/broaches unless trimmed heavy | **Missing** (gameplay at periscope depth in a seaway) |
| 9 | Ballast / dive phases | flood fraction 0..1 gates the downward rate; flood 90 s (crash 60 s), blow 20 s | Reserve buoyancy lost as MBT flood (no historical time; guess 15-20 s with all vents open); negative tank; awash phase; exhaust blowing after surfacing | **Simplified but calibrated**; restructure with #1-2 |
| 10 | Heel in turns | `±(u·r/g)` rad, outward surfaced / inward submerged | Surfaced `(V²/gR)·(KG − T/2)/GM`: about 0 for G at half draught; submerged `(V²/gR)·z_L/BG` inward, about 1° for a VIIC, more for a fast XXI | **Direction right, magnitudes off** (cosmetic) |
| 11 | Propeller | thrust = drag at ordered speed, independent of current speed | Thrust higher at low advance (bollard 1.5-2×), strong braking astern while still going ahead | **Simplified**; affects crash stop and starts |
| 12 | Layers, density, compression | none | Thermocline 1-1.5 t lighter below; salinity retrim; compression about 0.1-0.4 t per 100 m net | **Missing, minor** (compression negligible) |
| 13 | Drift angle, pivot point | velocity always along the heading | Stern skids out, 10-15° drift in tight turns, pivot point about 0.25 L from the bow | **Missing, cosmetic** |
| 14 | Cavitation, noise, wake cues | none in physics | Cavitation-free speed ∝ √(10.1 + d); feather and bow wave ∝ v²/2g | **Missing outputs** for sensors and renderer |

### What is right (keep)

- **Quadratic drag balanced by the data power** (`κ = η·P/(m·(1+a)·v³)`): the range data
  give `P ∝ v^2.9` for the IXC surfaced (cube law fits the VII/IX; `[H]` §2), and the
  submerged VIIC drag it implies (`C_T ≈ 4-5 C_F`) is plausible for a WWII hull with its
  casing. Telegraph fraction ∝ rpm ∝ speed matches the VIIC rpm/speed tables within 3-6 %.
- **Nomoto steering with the Froude correction**, calibrated to the VIIC surfaced trials
  (270 / 230 m, 70 / 143 s); the times are confirmed as surfaced by a kinematic check
  (`[H]` §3). Rudder rate and limits from the trials.
- **Crash dive** calibrated to the manual's 27 s (history 25-30 s); depth rate 0.46-0.54 m/s
  at 3-4 kt matches history, and history's 12-15° at 0.46 m/s itself implies about 4 kt.
- Plant switch diesel/electric at the surface; flat battery = no thrust.
- Heel directions (outward surfaced, inward submerged).
- Wave speed loss `∝ H_s²/L` with a heading weight.
- `MaxDepth` as a helmsman limit, crushing left to damage.

## Proposed model

All new constants follow the existing convention in `model.rs`: *data*, *historical*,
*tuning* (guess). New per-unit state is listed per item; all `f64`, unit order,
deterministic.

### 1. Vertical plane: buoyancy + planes-set pitch (replaces `depth_rate_planes`, `BALLAST_RATE`, `PLANE_ANGLE`, `CRASH_FACTOR`, `HEAVY_SINK_RATE`)

State: `flood` (MBT flooded share, exists), `negative` (negative tank 0..1), `trim_w`
(out-of-trim weight, kg, + = heavy: flooding damage, negative tank, density layers, minus
pumped water), `pitch` becomes dynamic (no longer purely cosmetic), `vertical_speed` (exists).

1. **Net weight** `W = trim_w + flood_excess − R·above(d)`: `R = m_sub − m_surf`
   (*data*: reserve buoyancy, VIIC 104 t). While the hull is near the surface,
   `above(d)` is the share of the reserve still above water: linear from 1 at the
   surfaced reference depth 0 to 0 when the deck/tower is under (`d ≥ h_awash`, VIIC
   about 1.3 m to the deck, 4.7 m to the tower top, *historical*). Flooding the MBT
   removes `R·flood`: the boat settles to where `R·(1 − flood) = R·above(d)` (a cheap
   float: no extra sea queries; the wave offset stays as now).
2. **Planes set pitch**: the depth helmsman orders a vertical speed `w*` (as now, error /
   `DEPTH_TAU`); the wanted pitch `θ* = asin(clamp((w* − w_b)/u, ±sin θ_max(u)))` with
   `θ_max(u) = min(θ_cap, θ_ref·(u/u_ref)²)`; pitch follows `θ*` with a first-order lag
   (`PITCH_TAU`). Tuning: `θ_cap` 15° normal / 25° crash (*historical* 12-15°, up to 30°),
   `θ_ref = 7°` at `u_ref = 2 m/s` (≈ 4 kt) (*tuning*, so that history's 0.46 m/s comes out
   at 4 kt; scaled per class by plane area × lever / (m·BG) when known, else shared).
3. **Vertical speed** `w = u·sin θ + w_b`, lagged by `VERTICAL_TAU`, where the buoyancy
   drift `w_b = −sign(W)·√(2·g·|W − L_dyn|₊ / (ρ·C_D·L·B))` (C_D = 1 cross-flow, *tuning*)
   and the dynamic lift capacity `L_dyn = c_L·u²·m_sub` carries part of a heavy boat
   (`c_L` *tuning*: VIIC holds 10 t heavy at 6 kt with ≤ 10° bow up, i.e.
   `c_L = 0.0012 s²/m²`; at 2 kt it carries about 1 t). The planes' own lift and the
   critical (reversal) speed are left out (below about 1.5 kt the planes simply do
   nothing).
4. **Dive**: opening the vents floods the MBT at `dflood/dt = 1/t_flood`, `t_flood` from
   the class (*tuning*, shared default 20 s; candidate `∝ R / ManBT_flood_speed` once
   checked black-box); the crash dive also floods the negative tank (+ about 2-4 t on a
   VIIC, *historical* tank volume) and blows it automatically below periscope depth. The
   calibration target stays the manual's dive time per class (*data*).
5. **Surface**: blowing empties the MBT at a rate limited by the air (item 2) to about
   `flood = 0.3` (*tuning*), then exhaust blowing finishes over about 3 min (*tuning*, the
   boat rides low meanwhile).

Cost: one `sqrt`, one `asin`, a few multiplies per submarine per tick.

### 2. Damage control: HP air and pumps

State: `hp_air` (free m³, VIIC 800 *historical*: 3.9 m³ at 205 atm), `pump_rate`.

- A blow of the MBT at reference depth `d` delivers `V = Δair/(1 + d/10)` m³ of tank volume
  (Boyle); the blown volume reduces `flood` and, past the MBT, nothing more. Recharge on the
  surface at 2 m³/min free air (*historical*, U-570 compressor).
- Damage flooding adds to `trim_w` at the damage system's inflow rate (it already tracks
  a flooded share; convert with the reserve buoyancy). Pumps remove up to about 20-40 t/h
  (*historical*: VIIC ballast pump 30-80 m³/h, trim pump 18-21.5 m³/h; *tuning*: rate
  × `max(0, 1 − d/d_pump)` with `d_pump` about 200 m), and make noise (sensors' input).
- Outcome: a lightly flooded boat must run faster (louder) or pump (louder) or blow (air,
  bubbles); a heavily flooded one at depth may not have the air to surface.

### 3. Battery (replaces the cube law in `step_battery` and `RECHARGE_TIME`)

`dSoC/dt = −(P_e/P_ref)^k / t_ref`, `P_e = h + (v/v_max)³` (power as a share of the
E-motor rating), with

- `k = 1.25` (*historical*, U-570 capacity at 8 / 5 / 1.5 h rates),
- `h = 0.06` hotel load (*tuning*, matches the IXC 2 kt / 4 kt endurance ratio),
- `t_ref` from the class `Ranges.Submerged` (*data*): `t_ref = (range/v_r)·(P_e(v_r))^k`,
  so the data point is reproduced exactly.

VIIC result: 20 h at 4 kt (data), about 2.6 h at 7.6 kt, 39 h at 3 kt, 67 h at 2 kt, 89 h
at 1 kt (now: 2.9 h, 47 h, 160 h, 1280 h). Air (72 h, *historical*) and fuel are other
limits.

Charging: surfaced (or snorkelling) at `dSoC/dt = r/t_c` with `r = 1` below 80 % and
`r = max(0.25, (1 − SoC)/0.2)` above (slow finish), `t_c = 5.5 h` so that a full charge
from flat takes 7 h (*historical* 7 h; XXI: `t_c` for 4.5 h); 0 → 80 % then takes 4.4 h. While charging, one diesel's power is taken from propulsion: max surfaced
speed × `(1 − f)^(1/3)` with `f = 0.5` (*tuning*; the crew or the player chooses to charge).

### 4. Snorkel

Allowed when the class has a snorkel fitted (`.eqp` `SNK`, date), the keel depth is at
most `SnorkelDepth` (*data*) + 1 m and the speed at most 6 kt (*historical*; faster →
damage chance to the mast). Diesel plant with charging as in item 3 (diesel power ×
0.5, *tuning*). Head valve: shut while the water at midship (`WaveView::surface`, already
sampled) is above the head (snorkel head height above the calm reference point, *tuning*
1.5 m); after 10 s shut the diesels stop (*tuning*) and the crew suffers (crew module).
Outputs: `snorkelling` flag for sensors (radar echo, noise) and renderer (feather).

### 5. Submerged turning

Keep Nomoto; give the submerged boat its own gain law in speed (not Froude):
`K′_sub(u) = K′₀_sub/(1 + β_sub·u_kt)` with `K′₀_sub = 1.54`, `β_sub = 0.098 /kt`
(*historical calibration*: VIIC 180 m at 1.5 kt, 280 m at 8 kt, 32°; same speed-in-turn
convention as the surfaced fit, refit with the test). Other classes scale by length as now.

### 6. Submerged mass

`m_eff_sub = 1.24 × submerged displacement` (*historical*: VIIC total 1070 t / 865 t),
used for surge (κ) and the vertical plane. Surfaced unchanged. VIIC submerged 90 % from
rest then about 79 s instead of 64 s.

### 7. Waves at depth and submerged hull response

- Attenuation: `exp(−a_eff·d)` with `a_eff = max(Waves attenuation, k_p)`,
  `k_p = (2π/T_p)²/g` from the sea's peak period (`Sea::peak_period`). Storms keep the data
  value (0.03 ≈ k_p at 15 m/s, as `simulation/sea.md` notes); moderate seas lose their motion
  at depth as physics says. This changes the reading of the data key (an assumption, not a
  fact), so it must go through a black-box check (boat motion at periscope depth and at
  50 m in 5 and 10 m/s wind, already on the list in `simulation/sea.md`).
- Submerged response: heave without stiffness (follow the attenuated excitation through a
  first-order lag of about 2 s), roll and pitch with `BG = 0.6·GM_surf` (*historical*
  stability ratio 3 : 5) and the same gyradii. VIIC: roll about 5.7 s, pitch long (the
  excitation is small at depth anyway). The periods switch with `SubmarineParams::surfaced`.

### 8. Periscope depth suction

Upward force `F_s = C_s·ρ·g·L·B·k_p·(H_s/4)²·exp(−2·k_p·d_axis)` (*tuning* `C_s = 1`; d_axis
the hull axis depth) enters item 1 as negative weight. The depth helmsman compensates by
pitch (bow down) at speed; at low speed the boat rises unless trimmed heavy: an AI/crew
action "trim heavy" adds `trim_w`. Broaching (tower above the water) is already detected
by sensors. No extra sea query: `k_p` and `H_s` are per-sea values.

### 9. Heel, drift, propeller, layers, effects (low priority)

- Heel: surfaced `φ = (u·r/g)·max(0, KG − T/2 + c_t)/GM` with `c_t = 0.5 m` (*tuning*:
  tower windage and the bridge above water), submerged `φ = (u·r/g)·z_L/BG` inward with
  `z_L = 0.5 m` (*tuning*). VIIC: surfaced hard over at flank about 1°, submerged at
  7.6 kt about 1°.
- Drift angle `β = c_β·r·L/u` (*tuning* `c_β = 0.5`, about 10° at L/R = 0.5) for the
  renderer and the wake only; the track stays as now.
- Propeller: thrust `T = D(v_t)·(1 + s·(1 − v/v_t))` (*tuning* `s = 0.5`) when the
  throttle and the speed have the same sign; with the throttle astern and the boat still
  ahead, `s = 1` (crash stop). Audio/animation rpm follows the throttle, not the speed.
- Density: an optional per-mission layer (depth, Δρ) adds `−Δρ·V_sub` to `trim_w` below
  it; compression is not modelled (≤ 0.4 t per 100 m, `[H]` §1).
- Outputs for sensors and renderer (no physics change): `cavitating = u > u_c·√((10.1 +
  d)/10.1)` (*tuning* `u_c` per class, e.g. VIIC 3 kt at the surface); bow wave height
  `0.5·u²/(2g)`, feather height `u²/(2g)` for masts above water, Kelvin angle 19.5°,
  `deck_wet` when the relative motion at the bow (heave + 0.4 L·pitch − surface height at
  the bow station, all already sampled) exceeds the deck height.

## Validation tests (numbers the simulation should reproduce)

Existing tests stay (surfaced turning 269/231 m and 68/145 s; crash dive 25 s to periscope
depth; steady speeds within 2 %). New or changed, stock VIIC unless stated:

| Test | Target | Source |
|------|--------|--------|
| Depth rate from planes at 4 kt, settled | 0.40-0.55 m/s at 12-15° | history |
| Depth rate from planes at 2 kt | < 0.1 m/s; at rest, trimmed: 0 | physics |
| Out-of-trim drift, stopped, 1 t / 5 t heavy | about 0.2 / 0.5 m/s down | physics estimate |
| 10 t heavy: holds depth at 6 kt (≤ 10° up), sinks at 2 kt | yes / yes | tuning target |
| Crash dive to periscope depth | 27 s ± 3 (manual); IX 35-42 s, XXI 25 s | data |
| Emergency blow from 100 m, all air | 73 m³ of tank volume at depth; boat rises | history + Boyle |
| Battery: hours at 4 / 7.6 / 2 / 1 kt | 20 / 2-3 / 60-70 / 80-95 | data + history |
| Recharge 0 → 100 % surfaced | 7 h ± 0.5; 0 → 80 % about 4.4 h | history |
| Snorkel: diesel allowed at keel 10 m, refused at 13 m or above 6 kt | yes | data + history |
| Submerged turning at 32°, port | 280 m at 8 kt, 205 m at 3 kt, 180 m at 1.5 kt (± 10 %) | history |
| Submerged 90 % speed from rest | about 75-85 s | physics |
| Wave heave at keel depth 12 m, 10 m/s wind | ≤ 0.6 × the surfaced heave | physics |
| Same at 15 m/s wind | unchanged from today (± 5 %) | data reading |
| Heel hard over at flank: surfaced / submerged | ≤ 1.5° outward / 0.5-1.5° inward | physics |
| IXD2 max speeds | whichever the black-box check shows (18.3 or 19.3 kt) | data |
| Determinism | bit-identical replay (unchanged test) | ADR 0016 |

## Black-box items to add to `simulation/physics-validation.md`

- Depth change rate at 1, 2, 4 kt and at flank submerged; can the boat change depth when
  stopped?
- Does a damaged (flooding) boat sink faster at low speed? Is there a limit to blowing at
  depth?
- Battery hours at 1-2 kt; recharge time from flat and from half.
- Snorkel: speed limit, behaviour in high seas.
- Submerged turning circle at slow and at flank.
- IXD2 flank speeds and dive time; dive time per class against `ManBT_flood_speed`.
