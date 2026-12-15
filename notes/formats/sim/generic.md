# `.sim` schemas: dials, lamps, labels and other generic classes

Split by topic from the .sim note; status, provenance, file counts and open questions: [overview.md](overview.md).

#### `AldisLamp`

No properties; marker (mod files only, 2 bodies; name suggests a signalling lamp).

2 bodies.

| Property | Type | Values |
|---|---|---|


#### `Dial`

Interactive gauge or knob in an interior; the target node is the needle/handle. `Type` is an enum (0..62, kinds not decoded). `DispVal` = (min, max) of the displayed range, `RealVal` = (min, max) of the real quantity (Likely). `Command` is a command name: 577 of 616 non-empty values (sim and cam, all sets) are `Name=` entries of `Cfg/Commands_en.cfg`. `CmdOnDrag`/`RelativeDrag` control mouse-drag behaviour (Likely). Also used in `.cam` (35 stock) and 16 OAE `.dat` bodies.
Interior dials: the types used in the rooms, the rotation axis and sense and the `Display` slide mode are in [../interior.md](../interior.md#dials-sim-controller-dial).

2530 bodies.

| Property | Type | Values |
|---|---|---|
| `Type` | i32 | 0..62 |
| `Display` | i32 | 0,1 |
| `DispVal` | f32[2] | -6480..360; -1000..5.81782e+06 |
| `RealVal` | f32[2] | -600..600; -600..12500 |
| `LogFactor` | f32 | 0,30 |
| `Command` | char[64] | NUL-padded text; e.g. `Set_telegraph`, `Set_TDC_bearing`, `Set_course` |
| `CmdOnDrag` | bool | true 411 / 2530 |
| `RelativeDrag` | bool | true 29 / 2530 |

#### `InteriorEffectsManager`

On compartment (room box) nodes. `Categories[].Objects` lists 8-byte ids of effect nodes; 183 of 195 ids resolve to nodes that carry particle, fog or sound controllers. Probably selects interior effects per category (our note).

12 bodies.

| Property | Type | Values |
|---|---|---|
| `Categories` | array |  |
| `Categories[].Objects` | list<id (8)> | elements resolve to nodes |
| `TotalToPlay` | i32 (always 0) | 0 |

#### `SelfColor`

`Variable` (0..11) and `ColorsList[]` of (`Red`, `Green`, `Blue`, `Alpha` as four i32, values 0 or 255, `Strength` 1.0). The bulb glows in the colour its variable's state picks (Likely; variables, nodes and readings: [../controllers/state-materials.md](../controllers/state-materials.md)).

258 bodies.

| Property | Type | Values |
|---|---|---|
| `Variable` | i32 | 0..11 |
| `ColorsList` | array |  |
| `ColorsList[].Red` | i32 | 0,255 |
| `ColorsList[].Green` | i32 | 0,255 |
| `ColorsList[].Blue` | i32 | 0,255 |
| `ColorsList[].Alpha` | i32 | 0,255 |
| `ColorsList[].Strength` | f32 | 0,1 |

#### `SensorStation`

One property `SensorType` (1 or 2); interior sensor-station nodes (Likely).

18 bodies.

| Property | Type | Values |
|---|---|---|
| `SensorType` | i32 | 0,1,2 |

#### `StateMachineWrapper`

`GraphName` names a state-machine graph (the graphs are `StateMachineClass` bodies in `.dat`, layout Unknown); `ShowDebug`/`DebugDefault` debug values. Targets room boxes (93/93).

93 bodies.

| Property | Type | Values |
|---|---|---|
| `GraphName` | string | e.g. `Graph_$Gen_Flansha_03`, `Graph_$Gen_Flansha_02`, `Graph_$Gen_Flansha_01` |
| `ShowDebug` | i32 | 0,161 |
| `DebugDefault` | bool | true 0 / 93 |

#### `TextureChanger`

`Channel` (always 0), `OffsetX`, `OffsetY` (always 0.5). Moves the gauge glass's texture to the shattered disc of its 2 × 2 sheet (Likely; [../controllers/state-materials.md](../controllers/state-materials.md)).

147 bodies.

| Property | Type | Values |
|---|---|---|
| `Channel` | i32 (always 0) | 0 |
| `OffsetX` | f32 | 0,0.5 |
| `OffsetY` | f32 | 0,0.5 |

#### `_SimLabel`

`label` (always 0). Tag on unit-part nodes.

138 bodies.

| Property | Type | Values |
|---|---|---|
| `label` | i32 (always 0) | 0 |

#### `_SimMan`

No properties; marker (3 bodies).

3 bodies.

| Property | Type | Values |
|---|---|---|
