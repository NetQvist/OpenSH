# `.sim` schemas: AI commanders (`cmdr_*`)

Split by topic from the .sim note; status, provenance, file counts and open questions: [overview.md](overview.md).

#### `cmdr_AIAirplane`

Embedded `cmdr_AIShip` plus `min_height`, `level_bomber`. OpenSH reads `min_height` as the
lowest height of an attack in metres (Likely, from the name and the values: the patrol
aircraft have 100; a plausibility check only: roughly consistent with historical low-level
attack heights of 15–100 m) and `level_bomber` true as
"attacks from its patrol height" (Likely from the name; the stock level bombers set it).

110 bodies.

| Property | Type | Values |
|---|---|---|
| `cmdr_AIShip` | struct |  |
| `cmdr_AIShip.cmdr_AIFight` | list of strings | e.g. `cmdr_AIUnit` |
| `min_height` | f32 | 0..250 |
| `level_bomber` | bool | true 21 / 110 |

#### `cmdr_AICostalDefense`

`cmdr_AIFight` list only.

26 bodies.

| Property | Type | Values |
|---|---|---|
| `cmdr_AIFight` | list of strings | e.g. `cmdr_AIUnit` |

#### `cmdr_AIHumanSub`

Embedded `cmdr_AIShip` or empty `cmdr_AIMerchant`.

24 bodies.

| Property | Type | Values |
|---|---|---|
| `cmdr_AIShip` | struct |  *(9/24)* |
| `cmdr_AIShip.cmdr_AIFight` | list of strings | e.g. `cmdr_AIUnit` |
| `cmdr_AIMerchant` | (empty value) |  *(15/24)* |

#### `cmdr_AIShip`

AI commander for ships: `cmdr_AIFight` = list of strings naming a behaviour class (always `cmdr_AIUnit` in samples). `cmdr_AIAirplane` embeds it and adds `min_height` (1..250) and `level_bomber`; `cmdr_AIHumanSub` holds either an embedded `cmdr_AIShip` (9) or an empty `cmdr_AIMerchant` property (15); `cmdr_AICostalDefense` has `cmdr_AIFight` only; `cmdr_AIUnit` has no properties.

459 bodies.

| Property | Type | Values |
|---|---|---|
| `cmdr_AIFight` | list of strings | e.g. `cmdr_AIUnit` |

#### `cmdr_AIUnit`

No properties (stock only, 7).

7 bodies.

| Property | Type | Values |
|---|---|---|
