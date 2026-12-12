# Anti-submarine library: acoustic sets, depth charges, launchers, escort fits

| | |
|-|-|
| **Status** | Confirmed for values (parsed by OpenSH); Likely for semantics (property names only) |
| **Provenance** | OpenSH's own parsers on `assets/{stock,oae,gwx}` (2026-12-12): `opensh_sim::asw::AswLibrary::load` and the real-data group `real_asw` (`src/crates/opensh-sim/tests/real_asw.rs`); controller trees from `opensh-assets`' `.sim`/`.dat` reader, unit fits from `opensh_assets::unit::select_equipment`. Cross-read with `rules-sensors.md`, `rules-sim.md`, `rules-damage-zones.md` and the manual (`notes/manual/enemy-threats.md`). |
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
`[AI detection]` lost contact time 15 min: see `rules-sim.md`. `Sensors.cfg` hydrophone and
sonar factors: `rules-sensors.md`.

## Open questions

- What the named sets' `Sensitivity` and the boat's `RPMDetLevel` scale.
- Whether `explosion_range` is the lethal or the outer radius; how `impulse` maps to damage.
- How the original uses the throw `ranges` (one per thrower position, or a choice).
