# .sim — simulation/behaviour parameters attached to a model's nodes

Split by topic from one note; status, provenance, file counts, the type-column legend, stock
vs mods and open questions are in `overview.md`. Container and records: `../dat/README.md`;
property-tree grammar and the class catalogue: `../controllers/README.md`.

| File | Covers | Read when… |
|------|--------|------------|
| `overview.md` | Status/provenance, layout, class nesting, per-class counts, schema legend, stock vs mods, open questions. | you read a `.sim` file or need the legend for the schema tables. |
| `generic.md` | `AldisLamp`, `Dial`, `InteriorEffectsManager`, `SelfColor`, `SensorStation`, `StateMachineWrapper`, `TextureChanger`, `_SimLabel`, `_SimMan`. | you work on interior dials, lamps, self-lit materials, texture switches or labels. |
| `ordnance.md` | `amun_*`: acoustic, steam/electric, pattern-running torpedoes, decoys (`amun_Bold`), bombs, depth charges, shells. | you need torpedo, shell, bomb or depth-charge data. |
| `ai-commanders.md` | `cmdr_*`: AI aircraft, coastal defence, human sub, ship and unit commanders. | you work on AI behaviour parameters. |
| `objects.md` | `obj_*`: conning tower, extensible masts (periscopes, snorkel), funnels, hydrodynamics (`obj_Hydro`), pendulum, snorkel, turrets. | you work on masts, funnels, hull hydrodynamics or turret traverse/elevation. |
| `units.md` | `unit_*`: aircraft (wings), coastal defence, ships (propulsion, rudders, hull hydrodynamics), submarines (ballast, electric propulsion, dive planes, ranges). | you need a unit's physical/performance parameters. |
| `weapons.md` | `wpn_*`: bold launcher, cannons, depth-charge racks, hedgehog, K-guns, searchlight, the submarine torpedo system (tubes, reload). | you work on guns, ASW launchers, searchlights or torpedo tubes. |
