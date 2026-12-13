//! Per-class property-tree schemas, transcribed from the "Property | Type" tables of
//! `notes/formats/controllers/README.md` and the extension notes (`notes/formats/sim/README.md zon.md dsd.md val.md
//! cam.md`), in the order of those notes. Review this table against the notes, row by row.
//!
//! Format: a class name at column 0, then one indented line per table row:
//! `path : type`, with the path and the type string exactly as in the note. A class name
//! starting with `*` matches by suffix (`*ZonesCtrl`: the zones class, whose name starts with
//! the game abbreviation). Type strings are parsed by `schema::parse_type`.

/// The schema table (see the module docs).
pub(super) const TABLE: &str = r#"
AimCannon
AnimatedTexture
    XTiles : i32
    YTiles : i32
    Tiles_number : i32
    Speed : f32
    PlayMode : i32
    StartDelay : i32 (always 0)
    ReverseDelay : f32
    TexUnit : i32
AxisRotation
    RotationSpeed : f32
    RotationInertia : f32
    Radius : f32
    Angles : struct
    Angles.Min : f32
    Angles.Max : f32
    Axe : i32
BezierWP
    Link : id (8)
    Tangent : f32[3]
    Speed : f32
    WaitTime : i32 (always 0)
    Flags : i32
    Events : (empty value)
BirdCtrl
BumpMap
    LightDirection : f32[2]
    AmbientColor : rgba
    AmbientScale : f32
    ParallelColor : rgba
    ParallelScale : f32
    SpecularColor : f32
    SpecularExponent : f32
    BackLightFactor : f32
    Inverse : bool
    UTangent : bool
CameraEffects
    DropsDuration : f32
    BlurDuration : f32
    Radius : f32
CameraParams
    AngularAngle : f32
    ClipDistance : f32
    FarDistance : f32
    FreeMode : bool
    Environment : i32
    Viewport : struct
    Viewport.Left : f32
    Viewport.Right : f32
    Viewport.Top : f32
    Viewport.Bottom : f32
CameraPositioner
    VirtualCameras : array
    VirtualCameras[].Object : id (8)
    VirtualCameras[].Translation : u8[3]
    VirtualCameras[].Rotation : u8[3]
    VirtualCameras[].Always : bool
Caustics
    ScaleX : f32
    ScaleY : f32
    OffsetY : f32
    ScaleZ : f32
    FPS : f32
CharacterInstantiation
    CharacterName : string
CityLights
    NightIntensity : f32
    DayIntensity : f32
CityLightsR
    NightIntensity : f32
    DayIntensity : f32
Clouds
    Wind : struct
    Wind.CurrentWeather : i32
    Wind.ChangeToWeather : i32
    Wind.CloudsTransitionTextureName : string
    Wind.CloudsTilingFactor : f32
    Wind.SunLightScale : f32
    CloudTextures : list of strings
    SceneParameters : array
    SceneParameters[].CloudsReflection : f32
    SceneParameters[].GlobalFresnel : f32
    SceneParameters[].GlobalReflectionIntensity : f32
ConfigureBumpMap
    Body : struct
    Body.LightDirection : f32[2]
    Body.AmbientColor : rgba
    Body.AmbientScale : f32
    Body.ParallelColor : rgba
    Body.ParallelScale : f32
    Body.SpecularColor : f32
    Body.SpecularExponent : f32
    Body.BackLightFactor : f32
    Body.Inverse : bool
    Body.UTangent : bool
    Head : struct
    Head.LightDirection : f32[2]
    Head.AmbientColor : rgba
    Head.AmbientScale : f32
    Head.ParallelColor : rgba
    Head.ParallelScale : f32
    Head.SpecularColor : f32
    Head.SpecularExponent : f32
    Head.BackLightFactor : f32
    Head.Inverse : bool
    Head.UTangent : bool
    Eyes : struct
    Eyes.LightDirection : f32[2]
    Eyes.AmbientColor : rgba
    Eyes.AmbientScale : f32
    Eyes.ParallelColor : rgba
    Eyes.ParallelScale : f32
    Eyes.SpecularColor : f32
    Eyes.SpecularExponent : f32
    Eyes.BackLightFactor : f32
    Eyes.Inverse : bool
    Eyes.UTangent : bool
    Helm : struct
    Helm.LightDirection : f32[2]
    Helm.AmbientColor : rgba
    Helm.AmbientScale : f32
    Helm.ParallelColor : rgba
    Helm.ParallelScale : f32
    Helm.SpecularColor : f32
    Helm.SpecularExponent : f32
    Helm.BackLightFactor : f32
    Helm.Inverse : bool
    Helm.UTangent : bool
Debris
DynamicShadow
    Light : id (8)
DynamicShadowCast
    UseObjectVisibility : bool
EffectChoices
    Water : struct
    Water.Under : bool
    Water.Height : f32
    Water.Alternative : id (8)
EffectLauncher
    Delay : f32
    Direction : struct
    Direction.Position : zero[3]
    Object : id (8)
EffectsProximityCtrl
    DropletsMinimumDistance : f32
    DropletsSizeScale : f32
    DropletsMaxDuration : f32
    DropletsPerSec : i32
EnvColors
    WeatherTypes : array
    WeatherTypes[].Colors : array
    WeatherTypes[].Colors[].SunAltitudeAngle : f32
    WeatherTypes[].Colors[].CloudsColor : rgba
    WeatherTypes[].Colors[].FogColor : rgba
    WeatherTypes[].Colors[].UnderwaterFogColor : rgba
    WeatherTypes[].Colors[].SunColor : rgba
    WeatherTypes[].Colors[].SunHaloColor : rgba
    WeatherTypes[].Colors[].SunLightColor : rgba
    WeatherTypes[].Colors[].SunReflectColor : rgba
    WeatherTypes[].Colors[].AmbientLightColor : rgba
    WeatherTypes[].Colors[].WaterLightColor : rgba
    WeatherTypes[].Colors[].WaterDarkColor : rgba
    WeatherTypes[].Colors[].UnderwaterUpColor : u32 f32
    WeatherTypes[].Colors[].UnderwaterDownColor : u32 f32
    WeatherTypes[].Colors[].ShipWakeAboveWaterColor : rgba
    WeatherTypes[].Colors[].ShipWakeUnderWaterColor : rgba
    WeatherTypes[].Colors[].SunLightMultiplication : f32
EnvData
    Scale : f32 f32 f32 f32 i32
    BumpScale : f32[3]
    EarthRadius : f32
    LightColor : rgba
    DarkColor : rgba
    WaterOpacity : i32
    FresnelCoef : f32
    ReflIntensity : f32
    ReflBias : f32
    ReflDeformation : f32
    MaxWaveHeight : f32
    param_WindSpeed : f32
    SupressWaves : struct
    SupressWaves.SmallWaves : f32
    SupressWaves.LargeWavesArmonics : i32
    SupressWaves.LargeWavesCoef : f32
    SeaSpeed : f32
    ChoppyWave : f32
    WindDirection : char[8]
    Fog : f32[3]
    Camera : f32[3]
    LodFactor : f32
    Underwater : struct
    Underwater.FresnelCoef : f32
    Underwater.Fog : f32[3]
    Underwater.UpLight : u32 f32
    Underwater.DownLight : u32 f32
EnvSim
    Debug : struct
    Debug.ShowInfo : bool
    UseCotrollersWeatherData : bool
    UpdateTime : f32
    Horizon : struct
    Horizon.OverHorizon : f32
    Horizon.UnderHorizon : f32
    Horizon.LightOverHorizon : f32
    Horizon.SunAltitudeAngleScale : f32
    Horizon.SunReflectAngle : f32
    Horizon.MaxUnderwaterSunLightAngle : f32
    Horizon.SunHaloStartFade : i32 (always 0)
    Horizon.SunHaloEndFade : f32
    Horizon.SunHaloReflectionStartFade : f32
    Horizon.SunHaloReflectionFade : f32
    SkyObjRadius : struct
    SkyObjRadius.SunRadius : f32
    SkyObjRadius.MoonRadius : f32
    SkyObjRadius.StarsRadius : f32
    Wind : struct
    Wind.StartWindSpeed : f32
    Wind.StartWindHeading : i32 (always 0)
    Wind.EndWindSpeed : f32
    Wind.EndWindHeading : f32
    Wind.WindHeadingChangeSpeed : f32
    Wind.WindSpeedChangeSpeed : f32
    Wind.WavesProperties : array
    Wind.WavesProperties[].WindSpeed : f32
    Wind.WavesProperties[].Scale : struct
    Wind.WavesProperties[].Scale.X : f32
    Wind.WavesProperties[].Scale.Y : f32
    Wind.WavesProperties[].Scale.Z : f32
    Wind.WavesProperties[].Scale.Normal : f32
    Wind.WavesProperties[].BumpScale : struct
    Wind.WavesProperties[].BumpScale.U : f32
    Wind.WavesProperties[].BumpScale.V : f32
    Wind.WavesProperties[].BumpScale.Amplitude : f32
    Wind.WavesProperties[].FresnelCoef : f32
    Wind.WavesProperties[].LargeWavesArmonics : i32
    Wind.WavesProperties[].LargeWavesCoef : f32
    Wind.WavesProperties[].SeaSpeed : f32
    Wind.WavesProperties[].ReflIntensity : f32
    Wind.WavesProperties[].ReflBias : i32 (always 0)
    Wind.WavesProperties[].WindCoef : f32
    Fog : struct
    Fog.StartFog : i32 (always 0)
    Fog.EndFog : i32 (always 0)
    Fog.FogChangeSpeed : f32
    FogDistances : array
    FogDistances[].ObjectsRelativeZMin : f32
    FogDistances[].ObjectsRelativeZMax : f32
    FogDistances[].UnderwaterObjectsRelativeZMin : f32
    FogDistances[].UnderwaterObjectsRelativeZMax : f32
    FogDistances[].CloudsRelativeZMin : f32
    FogDistances[].CloudsRelativeZMax : f32
    FogDistances[].SkyRelativeZMin : f32
    FogDistances[].SkyRelativeZMax : f32
    FogDistances[].SeaRelativeZMin : f32
    FogDistances[].SeaRelativeZMax : f32
    FogDistances[].YScaleForFog : i32 (always 0)
    SeaFoam : struct
    SeaFoam.UseSlope : bool
    SeaFoam.IncreaseSpeed : f32
    SeaFoam.DecreaseSpeed : f32
    SeaFoam.IncreaseAngleMin : f32
    SeaFoam.IncreaseAngleMax : f32
    SeaFoam.TextureScale : f32
    SeaFoam.MaskTextureScale : f32
    SeaFoam.WindSpeed : f32
    SeaFoam.AnimationSpeed : f32
    Sky : array
    Sky[].SunAltitudeAngle : f32
    Sky[].SunRelativeSize : f32
    Sky[].SkyTextureIndex : i32
Environment
EventLaunchDepthCharge
EventLaunchTorpedo
EventProps
    Event : i32
    Priority : i32
    IntrSamePrio : i32
    LifeTime : f32
    WpCameraStart : string
    WpTargetStart : string
ExtAnimCtl
    MinValue : f32
    MaxValue : f32
    AnimName : string
EyeBall
    UpLimit : f32
    DownLimit : f32
    RightLeftLimit : f32
    TargetToTarget : f32
FacialExpression
    InterpTime : f32
    LowTime : f32
    HighTime : f32
    SpeedDown : f32
    SpeedUp : f32
    StayDown : f32
    ExpressionNames : list of strings
Flash
    Debug : bool
    EffectNames : list of strings
    Height : f32
    MinDistance : f32
    MaxDistance : f32
    MinTime : f32
    MaxTime : f32
FloatingObject
Fog
FogDistance
    ZMin : i32 (always 0)
    ZMax : f32
FogParameters
    NearDistance : f32
    FarDistance : f32
    Color : rgba
FollowParent
    Translation : u8[3]
    Rotation : u8[3]
    Default : 0 f32 0 0 f32 f32
FreeMove
    MoveSpeed : f32
    MoveInertia : f32
    MoveRun : f32
    RotationSpeed : f32
    RotationInertia : f32
    RotationRun : f32
    InclAngle : f32
    InclInertia : f32
    MaxAngle : f32
    MaxHeight : f32
GenHeightControl
    Min : f32
    Max : f32
GenSpeedControl
    Min : f32
    Max : f32
GenericAxisRotation
    RotationSpeed : f32
    RotationInertia : f32
    Angles : struct
    Angles.Min : f32
    Angles.Max : f32
    Axe : i32
InteriorLight
    DayLightColor : rgba
    NightLightColor : rgba
LightEffect
    Categories : array
    Categories[] : array
    Categories[][].Value : f32
    Categories[][].Time : f32
    SetToPlay : i32 (always 0)
LipsSync
    Phrases : (empty value)
    MorphSetNames : list of strings
LookAt
MechShocksPendulum
    CMechPendulum : struct
    CMechPendulum.CElasticPendulum : struct
    CMechPendulum.CElasticPendulum.Elasticity : f32
    CMechPendulum.CElasticPendulum.Dumper : f32
    CMechPendulum.CElasticPendulum.MaxAngle : f32
    Coef : f32
MeshAnimation
MinRenderDim
    MinRenderDim : f32
MipMapBias
    Bias : f32
MngExtAnim
    MinValue : f32
    MaxValue : f32
    AnimName : string
    AnimGroup : string
    AnimList : list of strings
MoveCannon
    LookAtHorizon : bool
    MinRange : f32
    MaxRange : f32
    RangeStep : f32
    TravInert : f32
ObjectRemains
    Object : string
Optical
    MinZoom : f32
    MaxZoom : f32
    ZoomLevels : list<4B: f32>
ParticleGenerator
    IsDensityModifierActive : bool
    EmissionArea : f32[2]
    LifeTime : f32
    NoDeleteChildren : bool
    RunMode : i32
    Transparent : bool
    DepthBias : f32
    Wind : struct
    Wind.LocalWind : f32[3]
    Wind.GlobalWind : f32 0 f32
    GlobalScale : struct
    GlobalScale.LifeScale : f32
    GlobalScale.DensityScale : f32
    GlobalScale.VelocityScale : f32
    GlobalScale.WeightScale : f32
    GlobalScale.SizeScale : f32
    GlobalScale.SpinScale : f32
    GlobalScale.Distance : f32
    GlobalScale.OpacityScale : f32
    BitmapParticles : array
    BitmapParticles[].Name : char[16] / string
    BitmapParticles[].Report : bool
    BitmapParticles[].Blending : i32
    BitmapParticles[].DepthWrite : bool
    BitmapParticles[].DepthTest : bool
    BitmapParticles[].Alignement : i32
    BitmapParticles[].Direction : f32[3]
    BitmapParticles[].RefPoint : f32[2]
    BitmapParticles[].LocalMovement : bool
    BitmapParticles[].SequenceParameters : struct
    BitmapParticles[].SequenceParameters.Run : i32
    BitmapParticles[].SequenceParameters.StartFrame : i32
    BitmapParticles[].SequenceParameters.Forward : bool
    BitmapParticles[].SequenceParameters.Frames : i32
    BitmapParticles[].SequenceParameters.XTiles : i32
    BitmapParticles[].SequenceParameters.YTiles : i32
    BitmapParticles[].SequenceParameters.FPS : f32
    BitmapParticles[].Material : id (8)
    BitmapParticles[].MaxParticles : i32
    BitmapParticles[].Life : f32[2]
    BitmapParticles[].Creation : struct
    BitmapParticles[].Creation.Rate : f32
    BitmapParticles[].Creation.Variation : f32
    BitmapParticles[].Creation.OverLife : list<8B: f32 f32>
    BitmapParticles[].Size : struct
    BitmapParticles[].Size.AspectRatio : f32
    BitmapParticles[].Size.Size : f32
    BitmapParticles[].Size.Variation : f32
    BitmapParticles[].Size.OverLife : list<8B: f32 f32>
    BitmapParticles[].Velocity : struct
    BitmapParticles[].Velocity.SpeedDirection : f32[3]
    BitmapParticles[].Velocity.Velocity : f32
    BitmapParticles[].Velocity.Variation : f32
    BitmapParticles[].Velocity.OverLife : list<8B: f32 f32>
    BitmapParticles[].Velocity.Drag : f32
    BitmapParticles[].Weight : struct
    BitmapParticles[].Weight.Weight : f32
    BitmapParticles[].Weight.Variation : f32
    BitmapParticles[].Weight.OverLife : list<8B: f32 f32>
    BitmapParticles[].Opacity : struct
    BitmapParticles[].Opacity.Opacity : f32
    BitmapParticles[].Opacity.Variation : f32
    BitmapParticles[].Opacity.OverLife : list<8B: f32 f32>
    BitmapParticles[].Opacity.OverGeneratorLife : list<8B: f32 f32>
    BitmapParticles[].Spin : struct
    BitmapParticles[].Spin.InitialRot : f32[3]
    BitmapParticles[].Spin.SpinAxis : f32[3]
    BitmapParticles[].Spin.SpinAngle : f32
    BitmapParticles[].Spin.Variation : f32
    BitmapParticles[].Spin.OverLife : list<8B: f32 f32>
    BitmapParticles[].Color : list<8B: f32 rgba>
    BitmapParticles[].RandomMotion : struct
    BitmapParticles[].RandomMotion.RandomInterval : f32[2]
    BitmapParticles[].RandomMotion.Dispersion : f32[2]
    BitmapParticles[].RandomMotion.Renormalize : bool
    BitmapParticles[].WindCoef : f32
    BitmapParticles[].InertiaCoef : f32
    BitmapParticles[].GlobalColorScale : rgba
    BitmapParticles[].GlobalColorFactor : rgba
    BitmapParticles[].TimeToStart : f32[2]
    BitmapParticles[].GlobalWindCoef : f32
    ObjectParticles : array
    ObjectParticles[].Name : char[16] / string
    ObjectParticles[].Report : bool
    ObjectParticles[].Object : id (8)
    ObjectParticles[].Alignement : i32
    ObjectParticles[].Direction : 0 f32 0
    ObjectParticles[].MaxParticles : i32
    ObjectParticles[].Life : f32[2]
    ObjectParticles[].Creation : struct
    ObjectParticles[].Creation.Rate : f32
    ObjectParticles[].Creation.Variation : f32
    ObjectParticles[].Creation.OverLife : list<8B: f32 f32>
    ObjectParticles[].Velocity : struct
    ObjectParticles[].Velocity.SpeedDirection : 0 f32 f32
    ObjectParticles[].Velocity.Velocity : f32
    ObjectParticles[].Velocity.Variation : f32
    ObjectParticles[].Velocity.OverLife : list<8B: f32 f32>
    ObjectParticles[].Velocity.Drag : i32 (always 0)
    ObjectParticles[].Weight : struct
    ObjectParticles[].Weight.Weight : f32
    ObjectParticles[].Weight.Variation : f32
    ObjectParticles[].Weight.OverLife : list<8B: f32 f32>
    ObjectParticles[].Spin : struct
    ObjectParticles[].Spin.InitialRot : 0 f32 0
    ObjectParticles[].Spin.SpinAxis : f32 0 f32
    ObjectParticles[].Spin.SpinAngle : f32
    ObjectParticles[].Spin.Variation : f32
    ObjectParticles[].Spin.OverLife : list<8B: f32 f32>
    ObjectParticles[].WindCoef : f32
    ObjectParticles[].InertiaCoef : f32
    SphereRadius : f32
    NoActionMatureOutOfFrustum : bool
    GlobalScaleFar : struct
    GlobalScaleFar.Distance : f32
    GlobalScaleFar.DensityScale : f32
    GlobalScaleFar.OpacityScale : f32
    DepthTestBias : i32 (always 0)
    UseInteriorStencilTest : bool
    TimeToStart : f32[2]
Rain
    RandomWind : struct
    RandomWind.ChangeTimeMin : f32
    RandomWind.ChangeTimeMax : f32
    RandomWind.RandomWindSpeedMax : f32
    RandomWind.RandomWindSpeedVariationSpeed : f32
    RandomWind.RandomWindHeadingVariationSpeed : f32
    DropsNumber : i32
    FallSpeed : f32
    RainIntensityChangeSpeed : f32
    MinSize : f32
    MaxSize : f32
    HeadColor : rgba
    HeadAlpha : f32
    TailColor : rgba
    TailAlpha : f32
RandomGenericAxisRotation
    MinimumRotationSpeed : f32
    MaximumRotationSpeed : f32
    MinimumRotationDelay : f32
    MaximumRotationDelay : f32
    RotationInertia : f32
    Angles : struct
    Angles.Min : i32 (always 0)
    Angles.Max : f32
    Axe : i32
RayTracedHalo
    Halo : bool
RestrictedRotation
    Azimunth : struct
    Azimunth.Min : f32
    Azimunth.Max : f32
    Elevation : struct
    Elevation.Min : f32
    Elevation.Max : f32
    Tight : bool
    Targetable : bool
RotSpring
    Spring : struct
    Spring.Elasticity : f32
    Spring.Friction : f32
    Target_point : f32[3]
ScalableParticleEffect
    EmissionArea : f32[2]
    GlobalScale : struct
    GlobalScale.LifeScale : f32
    GlobalScale.DensityScale : f32
    GlobalScale.VelocityScale : f32
    GlobalScale.WeightScale : f32
    GlobalScale.SizeScale : f32
    GlobalScale.SpinScale : f32
    MoveTo : id (8)
    Scale : f32
SearchLightEffect
    Angle : f32
    Color : rgba
    Range : f32
    Atenuation : struct
    Atenuation.A : f32
    Atenuation.B : f32
    HaloSize : f32
SensorData
    SensorType : i32
    PreciseRange : f32
    MaxRange : f32
    MinHeight : f32
    MaxHeight : f32
    MinSensorHeight : f32
    MaxSensorHeight : f32
    Surface : f32
    RPMDetLevel : f32
    SweepPeriod : f32
    SweepArc : f32
    ProbInsideArc : f32
    Revolving : bool
    SkipSweep : bool
    Bearing : array
    Bearing[].BearingMin : f32
    Bearing[].BearingMax : f32
    Elevation : array
    Elevation[].ElevationMin : i32 (always 0)
    Elevation[].ElevationMax : f32
ShellCounter
ShocksCollision
    CElasticPendulum : struct
    CElasticPendulum.Elasticity : f32
    CElasticPendulum.Dumper : f32
    CElasticPendulum.MaxAngle : f32
    Coef : f32
Sky
SonarSound
SpecularMask
Speech
    BaseFolder : string
SphericalMove
    FreeMove : struct
    FreeMove.MoveSpeed : f32
    FreeMove.MoveInertia : f32
    FreeMove.MoveRun : f32
    FreeMove.RotationSpeed : f32
    FreeMove.RotationInertia : f32
    FreeMove.RotationRun : f32
    FreeMove.InclAngle : i32 (always 0)
    FreeMove.InclInertia : i32 (always 0)
    FreeMove.MaxAngle : f32
    FreeMove.MaxHeight : f32
StateMachineCtl
    GraphName : string
    ShowDebug : i32 (always 0)
    DebugDefault : bool
StaticObject
    SquareLength : f32
SubFolow
    Y : f32
SynchroMesh
TerrainCollider
    Radius : f32
TrailParticleGenerator
    EmissionArea : zero[2]
    LifeTime : i32 (always 0)
    NoDeleteChildren : bool
    RunMode : i32
    Transparent : bool
    DepthBias : i32 (always 0)
    Wind : struct
    Wind.LocalWind : zero[3]
    Wind.GlobalWind : zero[3]
    GlobalScale : struct
    GlobalScale.Distance : f32
    GlobalScale.LifeScale : f32
    GlobalScale.DensityScale : f32
    GlobalScale.VelocityScale : f32
    GlobalScale.WeightScale : f32
    GlobalScale.SizeScale : f32
    GlobalScale.OpacityScale : f32
    GlobalScaleFar : struct
    GlobalScaleFar.Distance : f32
    GlobalScaleFar.DensityScale : f32
    GlobalScaleFar.OpacityScale : f32
    BitmapParticles : array
    BitmapParticles[].Name : char[16]
    BitmapParticles[].Report : bool
    BitmapParticles[].Blending : i32
    BitmapParticles[].DepthWrite : bool
    BitmapParticles[].DepthTest : bool
    BitmapParticles[].Alignement : i32 (always 0)
    BitmapParticles[].Direction : 0 f32 0
    BitmapParticles[].RefPoint : f32[2]
    BitmapParticles[].LocalMovement : bool
    BitmapParticles[].SequenceParameters : struct
    BitmapParticles[].SequenceParameters.Run : i32 (always 0)
    BitmapParticles[].SequenceParameters.StartFrame : i32 (always 0)
    BitmapParticles[].SequenceParameters.Forward : bool
    BitmapParticles[].SequenceParameters.Frames : i32
    BitmapParticles[].SequenceParameters.XTiles : i32
    BitmapParticles[].SequenceParameters.YTiles : i32
    BitmapParticles[].SequenceParameters.FPS : f32
    BitmapParticles[].Material : id (8)
    BitmapParticles[].MaxParticles : i32
    BitmapParticles[].TimeToStart : i32 (always 0)
    BitmapParticles[].Life : f32 0
    BitmapParticles[].Creation : struct
    BitmapParticles[].Creation.Rate : f32
    BitmapParticles[].Creation.Variation : i32 (always 0)
    BitmapParticles[].Creation.OverLife : list<8B: f32 f32>
    BitmapParticles[].Size : struct
    BitmapParticles[].Size.AspectRatio : f32
    BitmapParticles[].Size.Size : f32
    BitmapParticles[].Size.Variation : i32 (always 0)
    BitmapParticles[].Size.OverLife : list<8B: f32 f32>
    BitmapParticles[].Velocity : struct
    BitmapParticles[].Velocity.SpeedDirection : 0 f32 0
    BitmapParticles[].Velocity.Velocity : i32 (always 0)
    BitmapParticles[].Velocity.Variation : i32 (always 0)
    BitmapParticles[].Velocity.OverLife : list<8B: f32 f32>
    BitmapParticles[].Weight : struct
    BitmapParticles[].Weight.Weight : i32 (always 0)
    BitmapParticles[].Weight.Variation : i32 (always 0)
    BitmapParticles[].Weight.OverLife : list<8B: f32 f32>
    BitmapParticles[].Opacity : struct
    BitmapParticles[].Opacity.Opacity : f32
    BitmapParticles[].Opacity.Variation : i32 (always 0)
    BitmapParticles[].Opacity.OverLife : list<8B: f32 f32>
    BitmapParticles[].Color : list<8B: f32 rgba>
    BitmapParticles[].RandomMotion : struct
    BitmapParticles[].RandomMotion.RandomInterval : zero[2]
    BitmapParticles[].RandomMotion.Dispersion : zero[2]
    BitmapParticles[].RandomMotion.Renormalize : bool
    BitmapParticles[].WindCoef : f32
    BitmapParticles[].InertiaCoef : i32 (always 0)
    BitmapParticles[].GlobalColorScale : rgba
    BitmapParticles[].GlobalColorFactor : i32 (always 0)
    BitmapParticles[].LinkToEmitor : bool
    BitmapParticles[].UTiles : f32
    BitmapParticles[].VTiles : f32
    NoActionMatureOutOfFrustum : bool
    RenderOnlyInReflection : bool
UnderWaterFloatingObject
UnifiedRenderControler
    MediumLODDistance : f32
    LowLODDistance : f32
    BumpEnable : bool
    SpecularMaskEnable : bool
    SelfOccEnable : bool
    UseSpecularFromDiffuse : bool
    Caustics : struct
    Caustics.Enabled : bool
    Caustics.MaxAltitude : f32
    Caustics.MinAltitude : f32
    Caustics.Strength : f32
    Caustics.Scale : f32
    Caustics.Speed : f32
UrbanismData
    UrbanismPercentageIntervalMin : f32
    UrbanismPercentageIntervalMax : f32
    SinkValueMin : i32 (always 0)
    SinkValueMax : i32 (always 0)
VisibleUnderWater
    Under : bool
WatchMan
    LeftLimit : f32
    RightLimit : f32
    IniAngle : f32
    RotSpeed : f32
    Active : bool
WaterInteraction
    StopAllParticles : bool
    CreateObject : id (8)
    WorldLink : bool
    Depth : f32
    DeleteMe : bool
WaterReflection
    ClipHeight : f32
    Reflection : bool
    Refraction : u8
    FrustumTest : bool
    MinVisDim : f32
    MaxVisDim : f32
    MaxVisDistance : f32
WaterSurfaceTransition
    Diving : bool
    UsePreciseWaterHeight : bool
    Depth : i32 (always 0)
obj_Sensor
    Type : i32
    MinRange : f32
    MaxRange : f32
    MinHeight : f32
    MaxHeight : f32
    MinBearing : f32
    MaxBearing : f32
    MinElevation : f32
    MaxElevation : f32
    MinSurface : f32
    Sensitivity : f32
AldisLamp
Dial
    Type : i32
    Display : i32
    DispVal : f32[2]
    RealVal : f32[2]
    LogFactor : f32
    Command : char[64]
    CmdOnDrag : bool
    RelativeDrag : bool
InteriorEffectsManager
    Categories : array
    Categories[].Objects : list<id (8)>
    TotalToPlay : i32 (always 0)
SelfColor
    Variable : i32
    ColorsList : array
    ColorsList[].Red : i32
    ColorsList[].Green : i32
    ColorsList[].Blue : i32
    ColorsList[].Alpha : i32
    ColorsList[].Strength : f32
SensorStation
    SensorType : i32
StateMachineWrapper
    GraphName : string
    ShowDebug : i32
    DebugDefault : bool
TextureChanger
    Channel : i32 (always 0)
    OffsetX : f32
    OffsetY : f32
_SimLabel
    label : i32 (always 0)
_SimMan
amun_AcousticTorpedo
    amun_Torpedo : struct
    amun_Torpedo.type : i32
    amun_Torpedo.depth : f32
    amun_Torpedo.max_dive_angle : f32
    amun_Torpedo.Speeds : array
    amun_Torpedo.Speeds[].speed : f32
    amun_Torpedo.Speeds[].range : f32
    amun_Torpedo.max_turn_angle : f32
    amun_Torpedo.Detonating : struct
    amun_Torpedo.Detonating.impulse : f32
    amun_Torpedo.Detonating.splash : id (8)
    amun_Torpedo.Detonating.dud_effect : id (8)
    amun_Torpedo.Detonating.water_explosion : id (8)
    amun_Torpedo.Detonating.under_explosion : id (8)
    amun_Torpedo.Detonating.above_explosion : id (8)
    straight_run : f32
amun_Bold
    bubbles : id (8)
    life_time : f32
    surface : f32
    noise : i32 (always 0)
amun_Bomb
    amun_DepthCharge : struct
    amun_DepthCharge.fall_speed : f32
    amun_DepthCharge.detonate_depth : f32
    amun_DepthCharge.depth_precision : f32
    amun_DepthCharge.explosion_range : f32
    amun_DepthCharge.explosion_impulse : f32
    amun_DepthCharge.splash : id (8)
    amun_DepthCharge.bubbles : id (8)
    amun_DepthCharge.water_explosion : id (8)
    amun_DepthCharge.under_explosion : id (8)
    amun_DepthCharge.above_explosion : id (8)
amun_DepthCharge
    fall_speed : f32
    detonate_depth : f32
    depth_precision : f32
    explosion_range : f32
    explosion_impulse : f32
    splash : id (8)
    bubbles : id (8)
    water_explosion : id (8)
    under_explosion : id (8)
    above_explosion : id (8)
amun_FaTorpedo
    amun_Torpedo : struct
    amun_Torpedo.type : i32
    amun_Torpedo.depth : f32
    amun_Torpedo.max_dive_angle : f32
    amun_Torpedo.Speeds : array
    amun_Torpedo.Speeds[].speed : f32
    amun_Torpedo.Speeds[].range : f32
    amun_Torpedo.max_turn_angle : f32
    amun_Torpedo.Detonating : struct
    amun_Torpedo.Detonating.impulse : f32
    amun_Torpedo.Detonating.splash : id (8)
    amun_Torpedo.Detonating.dud_effect : id (8)
    amun_Torpedo.Detonating.water_explosion : id (8)
    amun_Torpedo.Detonating.under_explosion : id (8)
    amun_Torpedo.Detonating.above_explosion : id (8)
    Ladder : array
    Ladder[].leg_length : f32
amun_LuTorpedo
    amun_Torpedo : struct
    amun_Torpedo.type : i32
    amun_Torpedo.depth : f32
    amun_Torpedo.max_dive_angle : f32
    amun_Torpedo.Speeds : array
    amun_Torpedo.Speeds[].speed : f32
    amun_Torpedo.Speeds[].range : f32
    amun_Torpedo.max_turn_angle : f32
    amun_Torpedo.Detonating : struct
    amun_Torpedo.Detonating.impulse : f32
    amun_Torpedo.Detonating.splash : id (8)
    amun_Torpedo.Detonating.dud_effect : id (8)
    amun_Torpedo.Detonating.water_explosion : id (8)
    amun_Torpedo.Detonating.under_explosion : id (8)
    amun_Torpedo.Detonating.above_explosion : id (8)
    straight_run : f32
amun_Shell
    trace : id (8)
    splash : id (8)
    explosion : id (8)
    Detonation : struct
    Detonation.range : f32
    Detonation.effect : id (8)
amun_Torpedo
    type : i32
    depth : f32
    max_dive_angle : f32
    Speeds : array
    Speeds[].speed : f32
    Speeds[].range : f32
    max_turn_angle : f32
    Detonating : struct
    Detonating.impulse : f32
    Detonating.splash : id (8)
    Detonating.dud_effect : id (8)
    Detonating.water_explosion : id (8)
    Detonating.under_explosion : id (8)
    Detonating.above_explosion : id (8)
cmdr_AIAirplane
    cmdr_AIShip : struct
    cmdr_AIShip.cmdr_AIFight : list of strings
    min_height : f32
    level_bomber : bool
cmdr_AICostalDefense
    cmdr_AIFight : list of strings
cmdr_AIHumanSub
    cmdr_AIShip : struct
    cmdr_AIShip.cmdr_AIFight : list of strings
    cmdr_AIMerchant : (empty value)
cmdr_AIShip
    cmdr_AIFight : list of strings
cmdr_AIUnit
obj_ConningTower
obj_Extensible
    type : i32
    max_height : f32
    ext_time : f32
obj_Funnel
    smoke : id (8)
    shaft : i32
obj_Hydro
    Debug : struct
    Debug.params : bool
    Debug.GC : bool
    Debug.SD : bool
    mass : f32
    gc_height : i32 (always 0)
    fr_ratio : f32
    put_on_water : bool
    Surfaced : struct
    Surfaced.displacement : i32 (always 0)
    Surfaced.draught : i32 (always 0)
    Surfaced.drag : struct
    Surfaced.drag.LR : i32 (always 0)
    Surfaced.drag.UD : f32
    Surfaced.drag.FR : i32 (always 0)
    Submerged : struct
    Submerged.displacement : i32 (always 0)
    Submerged.draught : i32 (always 0)
    Submerged.drag : struct
    Submerged.drag.LR : i32 (always 0)
    Submerged.drag.UD : f32
    Submerged.drag.FR : i32 (always 0)
obj_Pendulum
obj_Snorkel
    obj_Extensible : struct
    obj_Extensible.type : i32
    obj_Extensible.max_height : f32
    obj_Extensible.ext_time : f32
obj_Turret
    Debug : struct
    Debug.show_restr : bool
    Debug.restr_dist : f32
    Train : string
    Barrel : string
    Traverse : struct
    Traverse.min : f32
    Traverse.max : f32
    Traverse.speed : f32
    Traverse.anm_train : string
    Traverse.anm_human : string
    Traverse.gun_anim : struct
    Traverse.gun_anim.anim_name : (empty value)
    Traverse.gun_anim.mask_name : (empty value)
    Traverse.gun_anim.start_index : i32 (always 0)
    Traverse.gun_anim.end_index : i32 (always 0)
    Elevation : struct
    Elevation.min : f32
    Elevation.max : f32
    Elevation.speed : f32
    Elevation.anm_barel : string
    Elevation.anm_human : string
    Elevation.gun_anim : struct
    Elevation.gun_anim.anim_name : (empty value)
    Elevation.gun_anim.mask_name : (empty value)
    Elevation.gun_anim.start_index : i32 (always 0)
    Elevation.gun_anim.end_index : i32 (always 0)
    Fire : array
    Fire[].trav_min : f32
    Fire[].trav_max : f32
    Fire[].elev_min : f32
    Fire[].elev_max : f32
unit_Airplane
    unit_Ship : struct
    unit_Ship.obj_Hydro : struct
    unit_Ship.obj_Hydro.Debug : struct
    unit_Ship.obj_Hydro.Debug.params : bool
    unit_Ship.obj_Hydro.Debug.GC : bool
    unit_Ship.obj_Hydro.Debug.SD : bool
    unit_Ship.obj_Hydro.mass : f32
    unit_Ship.obj_Hydro.gc_height : i32 (always 0)
    unit_Ship.obj_Hydro.fr_ratio : f32
    unit_Ship.obj_Hydro.put_on_water : bool
    unit_Ship.obj_Hydro.Surfaced : struct
    unit_Ship.obj_Hydro.Surfaced.displacement : f32
    unit_Ship.obj_Hydro.Surfaced.draught : f32
    unit_Ship.obj_Hydro.Surfaced.drag : struct
    unit_Ship.obj_Hydro.Surfaced.drag.LR : f32
    unit_Ship.obj_Hydro.Surfaced.drag.UD : f32
    unit_Ship.obj_Hydro.Submerged : struct
    unit_Ship.obj_Hydro.Submerged.displacement : f32
    unit_Ship.obj_Hydro.Submerged.draught : i32 (always 0)
    unit_Ship.obj_Hydro.Submerged.drag : struct
    unit_Ship.obj_Hydro.Submerged.drag.LR : f32
    unit_Ship.obj_Hydro.Submerged.drag.UD : f32
    unit_Ship.Propulsion : struct
    unit_Ship.Propulsion.Propellers : list of strings
    unit_Ship.Propulsion.max_speed : f32
    unit_Ship.Propulsion.max_force : f32
    unit_Ship.Propulsion.eng_power : f32
    unit_Ship.Propulsion.eng_rpm : f32
    unit_Ship.Rudders : struct
    unit_Ship.Rudders.Objects : list of strings
    unit_Ship.Rudders.drag : f32
    unit_Ship.Rudders.prop_fact : i32 (always 0)
    Wings : struct
    Wings.drag : f32
    Wings.Left : list of strings
    Wings.Right : list of strings
    Wings.Back : list of strings
unit_CostalDefense
unit_Ship
    obj_Hydro : struct
    obj_Hydro.Debug : struct
    obj_Hydro.Debug.params : bool
    obj_Hydro.Debug.GC : bool
    obj_Hydro.Debug.SD : bool
    obj_Hydro.mass : f32
    obj_Hydro.gc_height : f32
    obj_Hydro.fr_ratio : f32
    obj_Hydro.put_on_water : bool
    obj_Hydro.Surfaced : struct
    obj_Hydro.Surfaced.displacement : f32
    obj_Hydro.Surfaced.draught : f32
    obj_Hydro.Surfaced.drag : struct
    obj_Hydro.Surfaced.drag.LR : f32
    obj_Hydro.Surfaced.drag.UD : f32
    obj_Hydro.Surfaced.drag.FR : i32 (always 0)
    obj_Hydro.Submerged : struct
    obj_Hydro.Submerged.displacement : f32
    obj_Hydro.Submerged.draught : f32
    obj_Hydro.Submerged.drag : struct
    obj_Hydro.Submerged.drag.LR : f32
    obj_Hydro.Submerged.drag.UD : f32
    obj_Hydro.Submerged.drag.FR : i32 (always 0)
    Propulsion : struct
    Propulsion.Propellers : list of strings
    Propulsion.max_speed : f32
    Propulsion.max_force : i32 (always 0)
    Propulsion.eng_power : f32
    Propulsion.eng_rpm : f32
    Rudders : struct
    Rudders.Objects : list of strings
    Rudders.drag : f32
    Rudders.prop_fact : f32
unit_Submarine
    unit_Ship : struct
    unit_Ship.obj_Hydro : struct
    unit_Ship.obj_Hydro.Debug : struct
    unit_Ship.obj_Hydro.Debug.params : bool
    unit_Ship.obj_Hydro.Debug.GC : bool
    unit_Ship.obj_Hydro.Debug.SD : bool
    unit_Ship.obj_Hydro.mass : f32
    unit_Ship.obj_Hydro.gc_height : f32
    unit_Ship.obj_Hydro.fr_ratio : f32
    unit_Ship.obj_Hydro.put_on_water : bool
    unit_Ship.obj_Hydro.Surfaced : struct
    unit_Ship.obj_Hydro.Surfaced.displacement : f32
    unit_Ship.obj_Hydro.Surfaced.draught : f32
    unit_Ship.obj_Hydro.Surfaced.drag : struct
    unit_Ship.obj_Hydro.Surfaced.drag.LR : f32
    unit_Ship.obj_Hydro.Surfaced.drag.UD : f32
    unit_Ship.obj_Hydro.Submerged : struct
    unit_Ship.obj_Hydro.Submerged.displacement : f32
    unit_Ship.obj_Hydro.Submerged.draught : f32
    unit_Ship.obj_Hydro.Submerged.drag : struct
    unit_Ship.obj_Hydro.Submerged.drag.LR : f32
    unit_Ship.obj_Hydro.Submerged.drag.UD : f32
    unit_Ship.Propulsion : struct
    unit_Ship.Propulsion.Propellers : list of strings
    unit_Ship.Propulsion.max_speed : f32
    unit_Ship.Propulsion.max_force : i32 (always 0)
    unit_Ship.Propulsion.eng_power : f32
    unit_Ship.Propulsion.eng_rpm : f32
    unit_Ship.Rudders : struct
    unit_Ship.Rudders.Objects : list of strings
    unit_Ship.Rudders.drag : f32
    unit_Ship.Rudders.prop_fact : f32
    Front_diveplane : struct
    Front_diveplane.Objects : list of strings
    Front_diveplane.drag : f32
    Front_diveplane.prop_fact : i32 (always 0)
    Rear_diveplane : struct
    Rear_diveplane.Objects : list of strings
    Rear_diveplane.drag : f32
    Rear_diveplane.prop_fact : f32
    E_propulsion : struct
    E_propulsion.max_speed : f32
    E_propulsion.eng_power : f32
    E_propulsion.eng_rpm : f32
    Ranges : struct
    Ranges.Surfaced : struct
    Ranges.Surfaced.miles : f32
    Ranges.Surfaced.knots : f32
    Ranges.Submerged : struct
    Ranges.Submerged.miles : f32
    Ranges.Submerged.knots : f32
    Ballast : struct
    Ballast.ManBT_flood_speed : f32
wpn_BoldsLauncher
    bolds_count : i32
    eject_speed : f32
    eject_effect : id (8)
wpn_Cannon
    obj_Turret : struct
    obj_Turret.Debug : struct
    obj_Turret.Debug.show_restr : bool
    obj_Turret.Debug.restr_dist : f32
    obj_Turret.Train : string
    obj_Turret.Barrel : string
    obj_Turret.Traverse : struct
    obj_Turret.Traverse.min : f32
    obj_Turret.Traverse.max : f32
    obj_Turret.Traverse.speed : f32
    obj_Turret.Traverse.anm_train : string
    obj_Turret.Traverse.anm_human : string
    obj_Turret.Elevation : struct
    obj_Turret.Elevation.min : f32
    obj_Turret.Elevation.max : f32
    obj_Turret.Elevation.speed : f32
    obj_Turret.Elevation.anm_barel : string
    obj_Turret.Elevation.anm_human : string
    obj_Turret.Fire : array
    obj_Turret.Fire[].trav_min : f32
    obj_Turret.Fire[].trav_max : f32
    obj_Turret.Fire[].elev_min : f32
    obj_Turret.Fire[].elev_max : f32
    type : i32
    shell_speed : f32
    recoil_time : f32
    recoil_dist : f32
    clip_size : i32
    reload_time : f32
    anm_reload : string
    Range : struct
    Range.range : f32
    Range.angle : f32
    ammo_storage : struct
    ammo_storage.AP : struct
    ammo_storage.AP.shell : id (8)
    ammo_storage.AP.amount : i32
    ammo_storage.HE : struct
    ammo_storage.HE.shell : id (8)
    ammo_storage.HE.amount : i32
    ammo_storage.AA : struct
    ammo_storage.AA.shell : id (8)
    ammo_storage.AA.amount : i32
    ammo_storage.SS : struct
    ammo_storage.SS.shell : id (8)
    ammo_storage.SS.amount : i32
    Fire : struct
    Fire.effect : id (8)
    Fire.trav_tolerance : f32
    Fire.elev_tolerance : f32
    Fire.barrel : string
    Fire.Muzzles : array
    Fire.Muzzles[].position : f32[3]
wpn_DCRack
    Barrel : string
    ammo_storage : array
    ammo_storage[].type : id (8)
    ammo_storage[].amount : i32
wpn_Hedgehog
    ammo_storage : struct
    ammo_storage.bomb : id (8)
    ammo_storage.launches : i32
    fire_effect : id (8)
    max_range : f32
    diameter : f32
    reload_time : f32
wpn_KGun
    Barrel : string
    ammo_storage : array
    ammo_storage[].type : id (8)
    ammo_storage[].amount : i32
    ranges : list<4B: f32>
    reload_time : f32
    fire_effect : id (8)
wpn_Searchlight
    obj_Turret : struct
    obj_Turret.Debug : struct
    obj_Turret.Debug.show_restr : bool
    obj_Turret.Debug.restr_dist : f32
    obj_Turret.Train : string
    obj_Turret.Barrel : string
    obj_Turret.Traverse : struct
    obj_Turret.Traverse.min : f32
    obj_Turret.Traverse.max : f32
    obj_Turret.Traverse.speed : f32
    obj_Turret.Traverse.anm_train : string
    obj_Turret.Traverse.anm_human : string
    obj_Turret.Elevation : struct
    obj_Turret.Elevation.min : f32
    obj_Turret.Elevation.max : f32
    obj_Turret.Elevation.speed : f32
    obj_Turret.Elevation.anm_barel : string
    obj_Turret.Elevation.anm_human : string
    obj_Turret.Fire : array
    obj_Turret.Fire[].trav_min : f32
    obj_Turret.Fire[].trav_max : f32
    obj_Turret.Fire[].elev_min : f32
    obj_Turret.Fire[].elev_max : f32
    beam : string
wpn_SubTorpedoSys
    auto_open : bool
    eject_time : f32
    eject_effect : id (8)
    Tubes : array
    Tubes[].door : string
    Tubes[].ext_door : string
    Tubes[].torpedo : i32 (always 0)
    Rooms : struct
    Rooms.Fore : struct
    Rooms.Fore.Storage : list<4B: 0>
    Rooms.Fore.load_time : f32
    Rooms.Aft : struct
    Rooms.Aft.Storage : list<4B: 0>
    Rooms.Aft.load_time : f32
    External : struct
    External.Fore : struct
    External.Fore.Storage : list<4B: 0>
    External.Fore.xfer_time : f32
    External.Aft : struct
    External.Aft.Storage : list<4B: 0>
    External.Aft.xfer_time : f32
AmmoDamageInfo
    MinEF : f32
    MaxEF : f32
    AP : f32
    MinRadius : f32
    MaxRadius : f32
ColisionableObject
    ArmorLevel : f32
    Hit_Points : f32
    CrashDepth : f32
    CrashSpeed : f32
    Rebound : f32
Explossive
    AmmoDamageInfo : struct
    AmmoDamageInfo.MinEF : f32
    AmmoDamageInfo.MaxEF : f32
    AmmoDamageInfo.AP : i32 (always 0)
    AmmoDamageInfo.MinRadius : f32
    AmmoDamageInfo.MaxRadius : f32
    Explosion_Effect : id (8)
    Water_Effect : id (8)
*ZonesCtrl
    Spheres : array
    Spheres[].Center : f32[3]
    Spheres[].Radius : f32
    Spheres[].Type : i32
    Spheres[].Collision : bool
    Spheres[].ArmorLevel : f32
    Spheres[].LinkTo : zero[2]
    Boxes : array
    Boxes[].Min : f32[3]
    Boxes[].Max : f32[3]
    Boxes[].Type : i32
    Boxes[].ArmorLevel : f32 / u8
    Boxes[].LinkTo : id (8)
SinkingEffects
AirplaneSound
AmbientSound
AmbientVolume
    ObjectWaterLevel : f32
    Sounds : array
    Sounds[].Identifier : string
    Sounds[].ObjectAboveWater : f32
    Sounds[].ObjectBelowWater : f32
    Sounds[].CameraAboveWater : f32
    Sounds[].CameraBelowWater : f32
    Sounds[].CameraInterior : f32
    Sounds[].CameraSonar : f32
Label
    Label : string
ShipSound
    StdByMaxRpm : f32
    LodDistance : f32
SonarTarget
    SoundIdentifier : string
SoundPlaylist
    Name : string
    Identifier : string
    PlayMode : i32
    Preload : bool
    Delay : i32 (always 0)
    RandomDelay : f32
    Sounds : list of strings
SoundPlaylist2
    Name : string
    Identifier : string
    Directory : bool
    PlayMode : i32
    Preload : i32
    PreloadMode : i32 (always 0)
    WaitMode : i32 (always 0)
    DelayMin : f32
    DelayMax : f32
    CanUseEqualizer : i32 (always 0)
    UseEqualizer : i32 (always 0)
    Sounds : list of strings
SoundProxyStop
    SoundIdentifier : string
    Category : i32
SoundSource
    Name : string
    Identifier : string
SplashWave
SubmarineSound
FastGenHeightControl
    Min : f32
    Max : f32
FastGenSpeedControl
    Min : f32
    Max : f32
    MinParameters : struct
    MinParameters.VelocityScale : f32
    MinParameters.WeightScale : f32
    MinParameters.SizeScale : f32
    MinParameters.OpacityScale : f32
    MinParameters.LifeScale : f32
    MinParameters.DensityScale : f32
    MinParameters.LocalWind : f32[3]
    MinParameters.LocalWind2 : f32[3]
FastParticleGenerator
    IsDensityModifierActive : bool
    SphereRadius : f32
    EmissionArea : f32[2]
    LifeTime : f32
    NoDeleteChildren : bool
    RunMode : i32
    Transparent : bool
    DepthBias : f32
    MaxParticleSize : f32
    UseShipWakeColor : bool
    Wind : struct
    Wind.LocalWind : f32[3]
    Wind.GlobalWind : f32[3]
    GlobalScale : struct
    GlobalScale.LifeScale : f32
    GlobalScale.DensityScale : f32
    GlobalScale.VelocityScale : f32
    GlobalScale.WeightScale : f32
    GlobalScale.SizeScale : f32
    GlobalScale.OpacityScale : f32
    GlobalScale.Distance : f32
    GlobalScale.SpinScale : f32
    BitmapParticles : array
    BitmapParticles[].Name : char[16]
    BitmapParticles[].Report : bool
    BitmapParticles[].Blending : i32
    BitmapParticles[].DepthTest : bool
    BitmapParticles[].LocalMovement : bool
    BitmapParticles[].Material : id (8)
    BitmapParticles[].MaxParticles : i32
    BitmapParticles[].Life : f32[2]
    BitmapParticles[].Creation : struct
    BitmapParticles[].Creation.Rate : f32
    BitmapParticles[].Creation.Variation : f32
    BitmapParticles[].Creation.OverLife : list<8B: f32 f32>
    BitmapParticles[].Size : struct
    BitmapParticles[].Size.Size : f32
    BitmapParticles[].Size.Variation : f32
    BitmapParticles[].Size.OverLife : list<8B: f32 f32>
    BitmapParticles[].Velocity : struct
    BitmapParticles[].Velocity.SpeedDirection : f32[3]
    BitmapParticles[].Velocity.Velocity : f32
    BitmapParticles[].Velocity.Variation : f32
    BitmapParticles[].Velocity.OverLife : list<8B: f32 f32>
    BitmapParticles[].Weight : struct
    BitmapParticles[].Weight.Weight : f32
    BitmapParticles[].Weight.Variation : f32
    BitmapParticles[].Weight.OverLife : list<8B: f32 f32>
    BitmapParticles[].Opacity : struct
    BitmapParticles[].Opacity.Opacity : f32
    BitmapParticles[].Opacity.Variation : f32
    BitmapParticles[].Color : list<12B: f32 rgba f32>
    BitmapParticles[].WindCoef : f32
    BitmapParticles[].InertiaCoef : f32
    BitmapParticles[].GlobalColorScale : rgba
    NoActionMatureOutOfFrustum : bool
    GlobalScaleFar : struct
    GlobalScaleFar.Distance : f32
    GlobalScaleFar.DensityScale : f32
    GlobalScaleFar.OpacityScale : f32
Float
    FloatingHeight : f32
    ShipFrontAngle : f32
ShipWake
    UseDummyForwardDirection : bool
    TotalWakeTime : f32
    MaxWakeQuads : i32
    FollowShipDistance : f32
    FollowShipVTextureCoordinate : f32
    StartParameters : struct
    StartParameters.LeftVertex : struct
    StartParameters.LeftVertex.StartPosition : f32[2]
    StartParameters.RightVertex : struct
    StartParameters.RightVertex.StartPosition : f32[2]
    Speed : array
    Speed[].ShipSpeed : f32
    Speed[].Layer1TextureSpeed : f32[2]
    Speed[].Layer2TextureSpeed : f32[2]
    Speed[].Layer3TextureSpeed : f32[2]
    Speed[].Layer4TextureSpeed : f32[2]
    WakeTextureName : string
    Layer1TextureSize : f32
    Layer2TextureSize : f32
    Layer3TextureSize : f32
    Layer4TextureSize : f32
    Height : struct
    Height.MinHeight : f32
    Height.MaxHeight : f32
    Height.FadeInSpeed : f32
    Height.FadeOutSpeed : f32
    GlobalTransparency : struct
    GlobalTransparency.MinOpacitySpeed : f32
    GlobalTransparency.FullOpacitySpeed : f32
    LayerAnimation : list of strings
    Layer1Speed : f32
    Layer2Speed : f32
    Layer3Speed : f32
    Layer4Speed : f32
    DisplayLayer1 : bool
    DisplayLayer2 : bool
    DisplayLayer3 : bool
    DisplayLayer4 : bool
    StartOffset : f32
    Length : f32
    FixedLength : f32
    FrontWidth : f32
    ApertureAngle : f32
    MaxAltitude : f32
    MinAltitude : f32
    UseRootAltitude : bool
    MaxOpacitySpeed : f32
    TextureName : bool
VisualDamage
    MinDamage : f32
    MaxDamage : f32
    MinDamageRange : f32
    MaxDamageRange : f32
    MinDamageAlpha : f32
    MaskTextureName : string
    DirtTextureName : string
    DirtTileFactor : f32
    DirtRotationAngle : f32
AxisRotationCfg
    AxisRotation : struct
    AxisRotation.RotationSpeed : f32
    AxisRotation.RotationInertia : f32
    AxisRotation.Radius : f32
    AxisRotation.Angles : struct
    AxisRotation.Angles.Min : i32 (always 0)
    AxisRotation.Angles.Max : i32 (always 0)
    AxisRotation.Axe : i32
    InstaceOccurence : i32
CamUserData
    Camera : i32
CamUserDataCfg
    CamUserData : struct
    CamUserData.Camera : i32
    InstaceOccurence : i32 (always 0)
CameraParamsCfg
    CameraParams : struct
    CameraParams.AngularAngle : f32
    CameraParams.ClipDistance : f32
    CameraParams.FarDistance : f32
    CameraParams.FreeMode : bool
    CameraParams.Environment : i32
    CameraParams.Viewport : struct
    CameraParams.Viewport.Left : i32 (always 0)
    CameraParams.Viewport.Right : f32
    CameraParams.Viewport.Top : f32
    CameraParams.Viewport.Bottom : i32 (always 0)
    InstaceOccurence : i32 (always 0)
EditObjPos
    UseInitialLocalPos : bool
    InitialLocalPos : f32[3]
Focusable3DObj
    Tooltip : i32
    Command : char[32]
    Param : i32
    Hide : bool
    AllowSelection : bool
    Link : id (8)
    CamerasList : list<4B: i32>
    Highlightable : bool
HideObj
    CamerasList : list<4B: i32>
HideObjCfg
    HideObj : struct
    HideObj.CamerasList : list<4B: i32>
    InstaceOccurence : i32 (always 0)
RadarView
    Tga_file : char[260]
    Tex_dim : i32
    Border : i32
    RangeDim : struct
    RangeDim.RangeSteps : i32
    RangeDim.Ranges : list<8B: i32 i32>
    LogFactor : f32
ShellUserData
    GunPos : u32
ShellUserDataCfg
    ShellUserData : struct
    ShellUserData.GunPos : i32
    InstaceOccurence : i32 (always 0)
UnitMark
    Tga_file : char[260]
    XDim : f32
    YDim : f32
    Depth : f32
"#;
