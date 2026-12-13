# `.dat` controller schemas: crew figures and speech

Split by topic from the controller-classes note; status, provenance, file counts and open questions: [overview.md](overview.md).

#### `CharacterInstantiation`

`CharacterName` (template name; mods only).

8 bodies.

| Property | Type | Values |
|---|---|---|
| `CharacterName` | string | e.g. `#AM_SOL_MRN_01` |

#### `FacialExpression`

Timing values and `ExpressionNames` (four fixed names). `LipsSync` (`Phrases`, `MorphSetNames`) and `Speech` (`BaseFolder`) belong to the crew-speech group.

39 bodies.

| Property | Type | Values |
|---|---|---|
| `InterpTime` | f32 | 0,0.1 |
| `LowTime` | f32 | 0,0.5 |
| `HighTime` | f32 | 0,6 |
| `SpeedDown` | f32 | 0,0.08 |
| `SpeedUp` | f32 | 0,0.08 |
| `StayDown` | f32 | 0,0.04 |
| `ExpressionNames` | list of strings | e.g. `ExpressionNormal`, `ExpressionHappy`, `ExpressionAngry` |

#### `LipsSync`

See `FacialExpression`.

39 bodies.

| Property | Type | Values |
|---|---|---|
| `Phrases` | (empty value) |  |
| `MorphSetNames` | list of strings | e.g. `SpeechNormal`, `SpeechHappy`, `SpeechAngry` |

#### `Speech`

`BaseFolder` (speech folder path).

39 bodies.

| Property | Type | Values |
|---|---|---|
| `BaseFolder` | string | e.g. `Data/Sound/Speech/` |

#### `WatchMan`

`LeftLimit`, `RightLimit`, `IniAngle`, `RotSpeed`, `Active` (always true).

618 bodies.

| Property | Type | Values |
|---|---|---|
| `LeftLimit` | f32 | -55..270 |
| `RightLimit` | f32 | 0..360 |
| `IniAngle` | f32 | 0..300 |
| `RotSpeed` | f32 | -2..15 |
| `Active` | bool | true 618 / 618 |
