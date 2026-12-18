# Aircraft torpedoes: pylons, the torpedo record and the torpedo-bomber library

| | |
|-|-|
| **Status** | Confirmed for values (parsed by OpenSH); Likely for semantics (names and property names only) |
| **Provenance** | OpenSH's own parsers on `assets/{stock,oae,gwx}` (2026-12-15): `opensh_sim::air::AirLibrary::load` (`load_torpedoes`, `torpedo_racks`), `opensh_assets::unit::select_equipment` on the aircraft's `.eqp`, `opensh-inspect scene --full --values` on the library files; real-data tests `real_combat_aircraft_torpedoes` and `real_combat_aircraft_torpedo_racks_follow_the_fit_date` (`src/crates/opensh-sim/tests/it/real_combat.rs`). |
| **Files** | `data/Air/<F>/<F>.eqp` and `.cfg`; `data/Library/Bombs.zon`; GWX's torpedo-bomber library `data/Library/AiRTorp&Fido_v2.dat/.sim`. |

## `T` pylons

An aircraft's `.eqp` names its underwing pylons `T01`, `T02`... beside the bomb pylons
`B01`...; entries carry `Loadout` labels and date windows like every equipment entry.

- Stock: no `T` pylon carries anything.
- OAE: `T` pylons carry bombs and rockets, dated (the Beaufighter's `Bomb100Kg` pair gives
  way to `3InchRocketGB` on 1942-11-02, the Martlet and Wildcat gain `Rocket_rack1`, the
  Swordfish's `T02`/`T03` gain `Rocket_rack1` on 1943-04-02). No torpedo. In OAE's gun
  library (`data/Library/guns.dat` / `.sim`, inspected with `opensh-inspect scene --full
  --values`, 2026-12-16) `3InchRocketGB` is a node with a `wpn_Cannon` (`shell_speed` 480,
  `clip_size` 4, `reload_time` 29, an `AP` slot of 4 rounds of its own shell, `Range.range`
  35 260); `Rocket_rack1` is a mesh with no controller in `guns.dat` and `guns_SB.dat`.
  Aircraft whose `.eqp` names `3InchRocketGB` on other pylons get those rails as guns on the
  date (OAE 4 classes, GWX 4, stock none: `real_combat_aircraft_underwing_stores_follow_the_fit_date`).
- GWX: torpedoes on five classes: the torpedo bomber `TBAvenger` (`AirTorpedo` on its
  `FIDO` loadout), `TBHeinkel111h4` (`T01`, `T02`), and three classes of the torpedo-bomber
  library without cfg loadouts (their `.eqp` basic set): `LBSM79SparvieroATB`,
  `ATBSSwordfish` and `ATBAvenger` (`AiR_torp_rack` until 1943-02-28, `AiR_torp_rack_FIDO`
  from 1943-03-01; that link carries a `0x1F` control character inside the name, as does the
  library node it names).
- Nothing in the data marks a pylon's link as a torpedo other than its name (`torp`,
  `FIDO`). An Italian bomber class's cfg loadout `Torpedo` (`Type=4`, the only type-4
  loadout of the three sets) holds only `BombDummy` on its pylons: no torpedo store.

Loadout `Type` survey (cfg `[Loadout N] Type`, all aircraft): stock 2:13, 3:9, 5:3; OAE 1:17,
2:28, 3:16, 5:4; GWX 1:20, 2:51, 3:48, 4:1, 5:16. Meaning not settled.

## The torpedo record

`AirTorpedo` (GWX): a node of `Bombs.dat` (its mesh) with an `AmmoDamageInfo` in `Bombs.zon`:
`MinEF` 100, `MaxEF` 200, `AP` 15, `MinRadius` 0.5, `MaxRadius` 20. No `amun_Bomb` controller
(no fall or fuse values). No running speed, depth or range anywhere.

## The torpedo-bomber library (GWX)

A `.dat` beside a `.sim` whose roots are racks: `AiR_torp_rack` and `AiR_torp_rack_FIDO`
(a `FIDO` mesh under the latter), each with `AiR_torp_drop_barrel` and a `VTcannon_rack`
(`wpn_Cannon`, `Range.range` 4389 m) whose ammunition slots name shells of the same file:
`Dummy_drop_shell` (damage record all zero) and `VTcannon_shell` / `VTcannon_FIDO_shell`.

| Shell | Where its `AmmoDamageInfo` lies | `MinEF`–`MaxEF` | `AP` | Radii |
|-------|---------------------------------|-----------------|------|-------|
| `VTcannon_shell` | the `.sim` | 120–180 | 100 | 3–7 |
| `VTcannon_FIDO_shell` | the `.dat` | 90–150 | 80 | 3–7 |

The `.sim` also gives 90–150 / AP 80 to four `AcusticTorp_Final_*` nodes (an acoustic
torpedo's stages, Likely). Other roots: drop shells (`AiR_torp_drop_shell`, `..._Acoustic`),
particles and explosions (`@AiRtorp_explosion_AT`, `@FIDO_explosion_AT_Under`...), the
library's own AI sensors (`AI_Radar_ATB`, `AI_Visual_ATB`) and an `Acoustic_Torp generator`
with four direction nodes. Reading (Likely): the pack models the torpedo as a slow gun round
from the rack, its range the gun's.

## What OpenSH takes

`documentation/simulation/aircraft.md`, "Aircraft torpedoes". Since round 4 (r4weap), by the
analysis team's answer (twoteam/behaviour_spec_two_team.md 11.5 (A?, as read); precedence
in `instructions/sources.md`): only bomb-type stores are dropped, so no aerial torpedo runs.
`AirTorpedo` is a bomb-type store with its own damage record; the `AiR_torp_rack` and
`_FIDO` links are gun mounts, read from their own library file beside the `.sim`
(`wpn_Cannon` controllers: a drop barrel whose shell speed is nearly 0 and a rack barrel at
1000 m/s, 4389 m). The earlier reading (the strongest damage record of a rack's shells as a
running torpedo, homing from the `FIDO`/`Acoustic` names, historical running speed and
depth) is no longer used.
