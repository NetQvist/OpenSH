# Anti-submarine library: acoustic sets, depth charges, launchers, escort fits

| | |
|-|-|
| **Status** | Confirmed for values (parsed by OpenSH); Likely for semantics (property names only) |
| **Provenance** | OpenSH's own parsers on `assets/{stock,oae,gwx}` (2026-12-12): `opensh_sim::asw::AswLibrary::load` and the real-data group `real_asw` (`src/crates/opensh-sim/tests/it/real_asw.rs`); controller trees from `opensh-assets`' `.sim`/`.dat` reader, unit fits from `opensh_assets::unit::select_equipment`. Cross-read with `../rules/sensors.md`, `../rules/sim.md`, `../rules/damage-zones.md` and the manual (`notes/manual/enemy-threats.md`). |
| **Files** | `data/Library/AI_Sensors.dat`, `Sensors.dat`, `DepthCharges.sim/.dat`, `DC_R_KG.sim/.dat`, `DC_X_H.sim/.dat`, `Bombs.sim`; unit folders' `.sns` and `.eqp`. |

## Acoustic sets (stock)

`obj_Sensor` (AI) and `SensorData` (boat) controllers. Ranges in metres, angles in degrees
(bearing = off the bow, either side; elevation 90 = level, above 90 = downwards).

| Set | Kind | Range | Target height | Bearing | Elevation | Other |
|-----|------|-------|---------------|---------|-----------|-------|
| `AI_Hydrophone` | hydrophone (Type 2) | 10..6000 | −300..−10 | 0..135 | 80..170 | |
| `AI_Sonar` | active (Type 3) | 100..4000 | | 0..90 | 90..100 | |
| Named hydrophones (`...P`) | hydrophone | up to 6500..9500 by mark | as `AI_Hydrophone` | | | |
| Named active sets (`...A`) | active | 1200..2200 by mark, MinRange 0 | | | 90..100 | sensitivity 0.04..0.07 |
| Boat hydrophone (GHG) | `SensorType` 3 | 20000 | −300..0 | 10..150 | | sensor depth −500..−8; `RPMDetLevel` 0.25; `SweepArc` 16 |
| Boat active set (S-Gerät) | `SensorType` 2 | 4000 | | 0..120 | | sensor depth ≤ −5; `SweepArc` 5; `Surface` 50 |

The hydrophones' bearing window leaves a blind arc straight astern: stock `AI_Hydrophone`
and every named `...P` set 0..135° either side (90° deaf astern); OAE and GWX narrow
`AI_Hydrophone` to 0..130° (100° deaf astern) and keep the named sets at 135°
(`real_asw_library`, 2026-12-14). A boat trailing an escort inside that arc is not heard.

The data's sonar elevation window (90..100°) leaves a blind cone under the set: a target
Δ metres below is out of the beam closer than Δ / tan 10° ≈ 5.7 Δ (264 m at 46 m).

## Depth charges

`amun_DepthCharge` controllers (fall speed m/s, detonation depth m, precision ± m,
explosion range m, impulse; the torpedo's impulse is 2000).

| Set | Charge | Fall | Depth | ± | Range | Impulse |
|-----|--------|------|-------|---|-------|---------|
| stock | depth charge (`DepthCharges`) | 3.0 | 25 | 5 | 40 | 1000 |
| stock | hedgehog bomb (`DC_X_H`) | 7.3 | 2500 | 0 | 30 | 1000 |
| stock | air depth charge (`Bombs`) | 5.0 | 10 | 5 | 30 | 1000 |
| OAE | 6 charges (national marks) | 3.0 | 20..25 | 15 | 45..60 | 500 |
| GWX | depth charge | 2.4 | 25 | 15 | 34 | 750 |
| GWX | a German charge | 3.5 | 25 | 5 | 40 | 1000 |
| GWX | hedgehog bomb | 7.3 | 2500 | 0 | 30 | 750 |

The charges' damage records (`AmmoDamageInfo` in the library's damage-zone files, under the
charge's node id; read by OpenSH's `AswLibrary::load` and `AirLibrary::load`, 2026-12-12),
with OpenSH's hull-damage edge for ships `MinRadius + 0.183 × (MaxRadius − MinRadius)`
(boats take the 1 / s² fall-off of twoteam/behaviour_spec_two_team.md 6.5 (A);
`documentation/simulation/damage.md` Damage, Shock):

| Set | Charge | Effect | `MinRadius` | `MaxRadius` | Edge | Range | Impulse |
|-----|--------|--------|------------:|------------:|-----:|------:|--------:|
| stock | ship depth charge | 170–230 | 4.5 | 40 | 11.0 | 40 | 1000 |
| stock | hedgehog bomb | 50–100 | 2 | 4 | 2.4 | 30 | 1000 |
| stock | air depth charge | 100–200 | 1 | 25 | 5.4 | 30 | 1000 |
| OAE | German charge | 170–230 | 4.5 | 40 | 11.0 | 40 | 1000 |
| OAE | four Allied charges | 85–260 | 6 | 40 | 12.2 | 45–60 | 500 |
| OAE | two heavy Allied charges | 95–320 | 8 | 50 | 15.7 | 60 | 500 |
| OAE | hedgehog bomb | 25–130 | 2 | 4 | 2.4 | 30 | 750 |
| OAE | air depth charges (4) | 85–260 / 95–320 | 6 / 8 | 40 / 50 | 12.2 / 15.7 | 60 | 200 |
| GWX | German charge | 170–230 | 4.5 | 40 | 11.0 | 40 | 1000 |
| GWX | depth charge | 170–230 | 4.5 | 40 | 11.0 | 34 | 750 |
| GWX | hedgehog bomb | 50–100 | 2 | 4 | 2.4 | 30 | 750 |
| GWX | air depth charge | 100–200 | 1 | 30 | 6.3 | 30 | 1000 |
| GWX | Japanese air charges (4 depths) | 170–220 | 15 | 25 | 16.8 | 55 | 1500 |

The stock effect matches the observer's figure (2026-12-12: 170–230 points off a hull of about
250 within about 4–5 m). OpenSH takes the damage from the record alone; the impulse only
jolts the boat (the observer, 2026-12-12). So the OAE charges hit about as hard as stock on
average, with a wider deadly core, and shove half as hard.

The hedgehog's 2500 m detonation depth reads as "contact only".
The launcher is a gun-library entry (`wpn_Hedgehog`, stock and GWX alike): `ammo_storage`
names the bomb and gives `launches` 10; `max_range` 172 m, `diameter` 61 m (the ring the
bombs land on), `reload_time` 180 s.

The charges' own root nodes carry no geometry; what is drawn for them, the hedgehog bomb
and the aircraft stores: `weapon-models.md`.

## Launchers

`wpn_DCRack` (stern rack) and `wpn_KGun` (thrower; `ranges` = throw distances m,
`reload_time` s). Ammunition = sum of `ammo_storage[].amount`.

| Set | Launcher | Ammunition | Ranges | Reload |
|-----|----------|------------|--------|--------|
| stock | `DCRack` | 40 | | |
| stock | `KGun` | 40 | 50, 75, 120 | 15 |
| stock | `YGun`, `YGun02` | 40 | 55, 82, 137 | 30 |
| OAE | racks (5) | 30 | | |
| OAE | throwers (3) | 5 | as stock | |
| GWX | 21 launchers | 1..40 | e.g. 36; 54; 40, 80, 110; 50, 100 | 15..180 |

OAE adds launchers in further library files; GWX keeps its charge and launcher controllers
in depth-charge `.dat` files that have no `.sim`.

## Escort fits

`.sns` nodes `H01` (hydrophone) and `N01` (active set) and `.eqp` weapon nodes `W..` are
dated (`select_equipment`). Stock corvette (`COFlower`) on 1941-06-01: hydrophone `Type123P`,
active set `Type128A`, two `KGun`, two `DCRack` (hydrophone `Type138P` from 1943; active
`Type123A` until 1941-01-01, `Type128A` until 1944, `Type147A` after; a `Hhog` from 1943-09).
OAE's corvette resolves to the generic `AI_Hydrophone` / `AI_Sonar` and racks first; GWX's
to one rack and one thrower.

## Config

`Sim.cfg` `[Hydrophone]` (detection time 1 s, sensitivity 0.03, waves 0.5, speed 15 kt,
noise 1.0), `[Sonar]` (20 s, 0.03, waves 0.5, speed 20 kt, surface 200, lose time 30 s),
`[AI detection]` lost contact time 15 min: see `../rules/sim.md`. `Sensors.cfg` hydrophone and
sonar factors: `../rules/sensors.md`.

## Open questions

- What the named sets' `Sensitivity` and the boat's `RPMDetLevel` scale.
- ~~How the original shapes the fall between `MinRadius` and `MaxRadius`~~: answered,
  twoteam/behaviour_spec_two_team.md 6.5 (A), round 5 (1 / s², s from 1 to 4 between the
  radii). OpenSH's ships keep the linear fit to 0.183 of the way (an open question).
- How the original uses the throw `ranges` (one per thrower position, or a choice).
