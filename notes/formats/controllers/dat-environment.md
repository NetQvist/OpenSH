# `.dat` controller schemas: sky, weather, fog and city lights

Split by topic from the controller-classes note; status, provenance, file counts and open questions: [overview.md](overview.md).

#### `CityLights`

`NightIntensity`, `DayIntensity`; 28 of 29 targets are materials. `CityLightsR` same fields.
Targets, the window pictures and the reading of the two levels: [state-materials.md](state-materials.md).

29 bodies.

| Property | Type | Values |
|---|---|---|
| `NightIntensity` | f32 | 0,0.08,0.1 |
| `DayIntensity` | f32 | 0,0.22,0.33 |

#### `CityLightsR`

Same fields as `CityLights` (OAE).

20 bodies.

| Property | Type | Values |
|---|---|---|
| `NightIntensity` | f32 | 0,0.2 |
| `DayIntensity` | f32 | 0,0.5 |

#### `Clouds`

`Wind` (weather indices, transition texture, tiling, sun-light scale), `CloudTextures` (list of `.tga`), `SceneParameters[3]`.

3 bodies.

| Property | Type | Values |
|---|---|---|
| `Wind` | struct |  |
| `Wind.CurrentWeather` | i32 | 0,1 |
| `Wind.ChangeToWeather` | i32 | 0,1 |
| `Wind.CloudsTransitionTextureName` | string | e.g. `CloudsTransition.tga` |
| `Wind.CloudsTilingFactor` | f32 | 0..1.5 |
| `Wind.SunLightScale` | f32 | 0,0.2,0.5 |
| `CloudTextures` | list of strings | e.g. `Senin.tga`, `Nori00.tga`, `Nori01.tga` |
| `SceneParameters` | array |  |
| `SceneParameters[].CloudsReflection` | f32 | 0..1 |
| `SceneParameters[].GlobalFresnel` | f32 | 0,1,1.5 |
| `SceneParameters[].GlobalReflectionIntensity` | f32 | 0..1 |

#### `EnvColors`

`WeatherTypes[3].Colors[6 or 7]`: per `SunAltitudeAngle` (-15..90) 15 colours (clouds, fog, underwater fog, sun, halo, sun light, reflection, ambient, water light/dark, underwater up/down (rgba + f32), ship wake above/below water) and `SunLightMultiplication`. One body per data set kind.

9 bodies.

| Property | Type | Values |
|---|---|---|
| `WeatherTypes` | array |  |
| `WeatherTypes[].Colors` | array |  |
| `WeatherTypes[].Colors[].SunAltitudeAngle` | f32 | -15..90 |
| `WeatherTypes[].Colors[].CloudsColor` | rgba | 8c616000,8f8f8f00,98929400 |
| `WeatherTypes[].Colors[].FogColor` | rgba | 805e4c00,91a2a900,96abaf00 |
| `WeatherTypes[].Colors[].UnderwaterFogColor` | rgba | 00000000,01020300,02030400 |
| `WeatherTypes[].Colors[].SunColor` | rgba | 89929200,cebbb400,cfd1d600 |
| `WeatherTypes[].Colors[].SunHaloColor` | rgba | 84848400,cb925f00,d2805700 |
| `WeatherTypes[].Colors[].SunLightColor` | rgba | 81675400,8d612800,a68e7900 |
| `WeatherTypes[].Colors[].SunReflectColor` | rgba | 00000000,05060700,07070600 |
| `WeatherTypes[].Colors[].AmbientLightColor` | rgba | 808a8c00,84817100,89938b00 |
| `WeatherTypes[].Colors[].WaterLightColor` | rgba | 01040600,01050800,02040600 |
| `WeatherTypes[].Colors[].WaterDarkColor` | rgba | 00020600,01020500,01040600 |
| `WeatherTypes[].Colors[].UnderwaterUpColor` | u32 f32 | -2122080256..2125575168; 0..0.9 |
| `WeatherTypes[].Colors[].UnderwaterDownColor` | u32 f32 | 0..488777984; 0..1 |
| `WeatherTypes[].Colors[].ShipWakeAboveWaterColor` | rgba | 89663f00,939fac00,98929400 |
| `WeatherTypes[].Colors[].ShipWakeUnderWaterColor` | rgba | 9db6c400,a28e8800,af998f00 |
| `WeatherTypes[].Colors[].SunLightMultiplication` | f32 | 0..5 |

#### `EnvData`

Sea/render constants (`Scale`, `BumpScale`, `EarthRadius`, `LightColor`, `DarkColor`, `WaterOpacity`, `FresnelCoef`, reflection values, `MaxWaveHeight`, `SupressWaves`, `SeaSpeed`, `ChoppyWave`, `WindDirection` (8 bytes = 2 f32), `Fog`, `Camera`, `LodFactor`, `Underwater`). 3 bodies.

3 bodies.

| Property | Type | Values |
|---|---|---|
| `Scale` | f32 f32 f32 f32 i32 | 0,5,10; 0,0.33,5; 0,5,10; 0,1,2.6; 0,15,90 |
| `BumpScale` | f32[3] | 0,16,18; 0,10,20; 0,0.73,1 |
| `EarthRadius` | f32 | 0,337813,1e+07 |
| `LightColor` | rgba | 39505e00 |
| `DarkColor` | rgba | 030b0c00 |
| `WaterOpacity` | i32 | 0,255 |
| `FresnelCoef` | f32 | 0,10 |
| `ReflIntensity` | f32 | 0,0.9,1 |
| `ReflBias` | f32 | 0,0.027,0.5 |
| `ReflDeformation` | f32 | 0,0.6,0.7 |
| `MaxWaveHeight` | f32 | 0,250,256 |
| `param_WindSpeed` | f32 | 0,10 |
| `SupressWaves` | struct |  |
| `SupressWaves.SmallWaves` | f32 | 0,2e-05,5e-05 |
| `SupressWaves.LargeWavesArmonics` | i32 | 0,1 |
| `SupressWaves.LargeWavesCoef` | f32 | 0,0.18,0.3 |
| `SeaSpeed` | f32 | 0,0.06 |
| `ChoppyWave` | f32 | 0,0.03,0.0375 |
| `WindDirection` | char[8] | NUL-padded text; e.g. `333?333?` |
| `Fog` | f32[3] | 0,300; 0,1000; 0,878016 |
| `Camera` | f32[3] | 0,0.08; 0..3000; 0,0.8 |
| `LodFactor` | f32 | 0,1,90 |
| `Underwater` | struct |  |
| `Underwater.FresnelCoef` | f32 | 0,3,3.6 |
| `Underwater.Fog` | f32[3] | -4,0; 0,15,18; 0,0.012104 |
| `Underwater.UpLight` | u32 f32 | 1962725120..1962725120; 0,0.4 |
| `Underwater.DownLight` | u32 f32 | 34545152..34545152; 0,0.7 |

#### `EnvSim`

Environment simulation: `Horizon`, `SkyObjRadius`, `Wind` (+`WavesProperties[4]` per wind band), `Fog`, `FogDistances[4]`, `SeaFoam`, `Sky[13]` (sun altitude to sun size and sky texture index). 3 bodies, one per set.

`Wind.WindSpeedChangeSpeed` and `Wind.WindHeadingChangeSpeed` read 0.01 from each set's scene (`real_storm`; the 0 in the table's value list is not the scene's value): the rates at which the actual wind follows the wind aimed at, m/s and degrees per game second (twoteam/answers_round9_misc.md confB B 5.1 (D as read; A)); read by `opensh_world::environment::wind_change_speeds`.

3 bodies.

| Property | Type | Values |
|---|---|---|
| `Debug` | struct |  |
| `Debug.ShowInfo` | bool | true 0 / 3 |
| `UseCotrollersWeatherData` | bool | true 0 / 3 |
| `UpdateTime` | f32 | 0,0.01,1 |
| `Horizon` | struct |  |
| `Horizon.OverHorizon` | f32 | 0,20 |
| `Horizon.UnderHorizon` | f32 | 0,10 |
| `Horizon.LightOverHorizon` | f32 | 0,25 |
| `Horizon.SunAltitudeAngleScale` | f32 | 0,1 |
| `Horizon.SunReflectAngle` | f32 | 0,55 |
| `Horizon.MaxUnderwaterSunLightAngle` | f32 | 0,15 |
| `Horizon.SunHaloStartFade` | i32 (always 0) | 0 |
| `Horizon.SunHaloEndFade` | f32 | -1,0 |
| `Horizon.SunHaloReflectionStartFade` | f32 | 0,1 |
| `Horizon.SunHaloReflectionFade` | f32 | -1,0 |
| `SkyObjRadius` | struct |  |
| `SkyObjRadius.SunRadius` | f32 | 0..2275 |
| `SkyObjRadius.MoonRadius` | f32 | 0..2275 |
| `SkyObjRadius.StarsRadius` | f32 | 0..2275 |
| `Wind` | struct |  |
| `Wind.StartWindSpeed` | f32 | 0,4 |
| `Wind.StartWindHeading` | i32 (always 0) | 0 |
| `Wind.EndWindSpeed` | f32 | 0,4 |
| `Wind.EndWindHeading` | f32 | 0,180 |
| `Wind.WindHeadingChangeSpeed` | f32 | 0,0.01 |
| `Wind.WindSpeedChangeSpeed` | f32 | 0,0.01 |
| `Wind.WavesProperties` | array |  |
| `Wind.WavesProperties[].WindSpeed` | f32 | 0..15 |
| `Wind.WavesProperties[].Scale` | struct |  |
| `Wind.WavesProperties[].Scale.X` | f32 | 0,5,6 |
| `Wind.WavesProperties[].Scale.Y` | f32 | 0..0.33 |
| `Wind.WavesProperties[].Scale.Z` | f32 | 0,5,6 |
| `Wind.WavesProperties[].Scale.Normal` | f32 | 0..2 |
| `Wind.WavesProperties[].BumpScale` | struct |  |
| `Wind.WavesProperties[].BumpScale.U` | f32 | 0..12 |
| `Wind.WavesProperties[].BumpScale.V` | f32 | 0..10 |
| `Wind.WavesProperties[].BumpScale.Amplitude` | f32 | 0..0.8 |
| `Wind.WavesProperties[].FresnelCoef` | f32 | 0..12 |
| `Wind.WavesProperties[].LargeWavesArmonics` | i32 | 0,1,3 |
| `Wind.WavesProperties[].LargeWavesCoef` | f32 | 0..1 |
| `Wind.WavesProperties[].SeaSpeed` | f32 | 0..1.6 |
| `Wind.WavesProperties[].ReflIntensity` | f32 | 0..1 |
| `Wind.WavesProperties[].ReflBias` | i32 (always 0) | 0 |
| `Wind.WavesProperties[].WindCoef` | f32 | 0..1 |
| `Fog` | struct |  |
| `Fog.StartFog` | i32 (always 0) | 0 |
| `Fog.EndFog` | i32 (always 0) | 0 |
| `Fog.FogChangeSpeed` | f32 | 0,0.001,1 |
| `FogDistances` | array |  |
| `FogDistances[].ObjectsRelativeZMin` | f32 | -0.03,-0.01,0 |
| `FogDistances[].ObjectsRelativeZMax` | f32 | 0..0.9 |
| `FogDistances[].UnderwaterObjectsRelativeZMin` | f32 | -0.004,0 |
| `FogDistances[].UnderwaterObjectsRelativeZMax` | f32 | 0..0.018 |
| `FogDistances[].CloudsRelativeZMin` | f32 | 0..2 |
| `FogDistances[].CloudsRelativeZMax` | f32 | 0..2.1 |
| `FogDistances[].SkyRelativeZMin` | f32 | 0,2 |
| `FogDistances[].SkyRelativeZMax` | f32 | 0,2.1 |
| `FogDistances[].SeaRelativeZMin` | f32 | 0,0.005 |
| `FogDistances[].SeaRelativeZMax` | f32 | 0..0.7 |
| `FogDistances[].YScaleForFog` | i32 (always 0) | 0 |
| `SeaFoam` | struct |  |
| `SeaFoam.UseSlope` | bool | true 3 / 3 |
| `SeaFoam.IncreaseSpeed` | f32 | 0..2 |
| `SeaFoam.DecreaseSpeed` | f32 | 0,0.4,0.6 |
| `SeaFoam.IncreaseAngleMin` | f32 | 0..0.4 |
| `SeaFoam.IncreaseAngleMax` | f32 | 0,0.2,0.6 |
| `SeaFoam.TextureScale` | f32 | 0,30 |
| `SeaFoam.MaskTextureScale` | f32 | 0,1.2,1.5 |
| `SeaFoam.WindSpeed` | f32 | 0,0.01,0.03 |
| `SeaFoam.AnimationSpeed` | f32 | 0,16 |
| `Sky` | array |  |
| `Sky[].SunAltitudeAngle` | f32 | -90..90 |
| `Sky[].SunRelativeSize` | f32 | 0..1.6 |
| `Sky[].SkyTextureIndex` | i32 | -1..7 |

#### `Environment`

No properties.

12 bodies.

| Property | Type | Values |
|---|---|---|


#### `Fog`

No properties; marker (1353 bodies, revision 1001 in 48).

1353 bodies.

| Property | Type | Values |
|---|---|---|


#### `FogDistance`

`ZMin`, `ZMax`.

3 bodies.

| Property | Type | Values |
|---|---|---|
| `ZMin` | i32 (always 0) | 0 |
| `ZMax` | f32 | 0,10 |

#### `FogParameters`

`NearDistance`, `FarDistance`, `Color`; targets are room boxes (34/34).

34 bodies.

| Property | Type | Values |
|---|---|---|
| `NearDistance` | f32 | -5..0 |
| `FarDistance` | f32 | 0..50 |
| `Color` | rgba | 11111100,22222200,33383c00 |

#### `Rain`

`RandomWind`, `DropsNumber`, `FallSpeed`, `RainIntensityChangeSpeed`, sizes, `HeadColor`, `HeadAlpha`, `TailColor`, `TailAlpha`.

3 bodies.

| Property | Type | Values |
|---|---|---|
| `RandomWind` | struct |  |
| `RandomWind.ChangeTimeMin` | f32 | 0,2,3 |
| `RandomWind.ChangeTimeMax` | f32 | 0,5 |
| `RandomWind.RandomWindSpeedMax` | f32 | 0,0.005,0.01 |
| `RandomWind.RandomWindSpeedVariationSpeed` | f32 | 0,0.005,0.007 |
| `RandomWind.RandomWindHeadingVariationSpeed` | f32 | 0,0.005,0.007 |
| `DropsNumber` | i32 | 0,2000 |
| `FallSpeed` | f32 | 0,0.6,0.7 |
| `RainIntensityChangeSpeed` | f32 | 0,0.01,0.017 |
| `MinSize` | f32 | 0,0.02,0.03 |
| `MaxSize` | f32 | 0,0.04,0.08 |
| `HeadColor` | rgba | a9c9e200,51515100 |
| `HeadAlpha` | f32 | 0..0.25 |
| `TailColor` | rgba | d2dde100,49494900 |
| `TailAlpha` | f32 | 0,0.12 |

#### `Sky`

No properties.

9 bodies.

| Property | Type | Values |
|---|---|---|


#### `UrbanismData`

`UrbanismPercentageIntervalMin/Max`, `SinkValueMin/Max` (OAE).

20 bodies.

| Property | Type | Values |
|---|---|---|
| `UrbanismPercentageIntervalMin` | f32 | 0,2,5 |
| `UrbanismPercentageIntervalMax` | f32 | 0,100 |
| `SinkValueMin` | i32 (always 0) | 0 |
| `SinkValueMax` | i32 (always 0) | 0 |
