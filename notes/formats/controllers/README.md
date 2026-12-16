# Controller classes and property-tree schemas

The controller records (type 10 header / type 6 data) shared by every container file
(`.dat .sim .zon .dsd .val .cam .anm`): how a property tree is encoded, which classes exist,
and the property schemas of the classes whose home is `.dat`. Split by topic from one note;
provenance, status and file counts are in `overview.md`. Record framing: `../dat/README.md`.
Schemas of the other extensions' classes: `../sim/README.md`, `../zon.md`, `../dsd.md`,
`../val.md`, `../cam.md`, `../anm.md`.

| File | Covers | Read when… |
|------|--------|------------|
| `overview.md` | Status/provenance, property-tree grammar, leaf encodings, strict re-parse, non-tree bodies (lip-sync, animation, state machines), the OpenSH reader check, cross-checks, stock vs mods, open questions. | you decode or encode any type-6 body, or need the provenance of a schema. |
| `catalogue.md` | Every controller class with its header counts per extension and set and its target kinds. | you meet an unknown class name or need to know which extension holds a class. |
| `dat-cameras.md` | `CameraEffects`, `CameraParams`, `CameraPositioner`, `EyeBall`, `Optical`. | you work on cameras, periscope/binocular optics or interior views. |
| `dat-characters.md` | `CharacterInstantiation`, `FacialExpression`, `LipsSync`, `Speech`, `WatchMan`. | you work on crew figures, faces, lip-sync or speech. |
| `dat-effects.md` | `Debris`, `EffectChoices`, `EffectLauncher`, `EffectsProximityCtrl`, `ObjectRemains`, `ScalableParticleEffect`. | you work on debris, effect launchers or remains. |
| `dat-particle-generator.md` | `ParticleGenerator` (and the propeller wash). | you work on particles, smoke, explosions or the propeller wash. |
| `dat-trail-particles.md` | `TrailParticleGenerator`, torpedo bubbles, the hull bubbles. | you work on trails, torpedo bubbles or the boats' hull bubbles. |
| `dat-effects-reader.md` | How OpenSH reads the generators: units, `GlobalScale`, curves, flat and additive bitmaps; the charges', shells' and guns' effect links; the `EventCamera.cfg` impact and the packs' lens-drop keys as read. | you change what a data effect looks like or which weapon shows which effect. |
| `dat-environment.md` | `Clouds`, `EnvColors`, `EnvData`, `EnvSim`, `Environment`, `Fog`, `FogDistance`, `FogParameters`, `Rain`, `Sky`, `CityLights`, `CityLightsR`, `UrbanismData`. | you work on sky, weather, fog, light colours or coastal lights. |
| `dat-water.md` | `Caustics`, `FloatingObject`, `UnderWaterFloatingObject`, `VisibleUnderWater`, `WaterInteraction`, `WaterReflection`, `WaterSurfaceTransition`. | you work on the sea surface, reflections, underwater visibility or floating objects. |
| `dat-rendering.md` | `AnimatedTexture`, `BumpMap`, `ConfigureBumpMap`, `DynamicShadow`, `DynamicShadowCast`, `Flash`, `InteriorLight`, `LightEffect`, `MinRenderDim`, `MipMapBias`, `RayTracedHalo`, `SearchLightEffect`, `SpecularMask`, `UnifiedRenderControler`; the survey of texture animation in the data. | you work on materials, bump/specular maps, shadows, lights or animated textures. |
| `state-materials.md` | The state-driven material controllers `SelfColor`, `TextureChanger`, `CityLights`, `CityLightsR`: survey per set, targets, the glass sheet and window pictures, what drives each state. | you work on indicator bulbs, cracked gauge glass or lit windows. |
| `dat-motion.md` | `AxisRotation`, `BezierWP`, `BirdCtrl`, `ExtAnimCtl`, `FollowParent`, `FreeMove`, `GenHeightControl`, `GenSpeedControl`, `GenericAxisRotation`, `LookAt`, `MechShocksPendulum`, `MeshAnimation`, `MngExtAnim`, `RandomGenericAxisRotation`, `RestrictedRotation`, `RotSpring`, `ShocksCollision`, `SphericalMove`, `StateMachineCtl`, `StaticObject`, `SubFolow`, `SynchroMesh`, `TerrainCollider`. | you animate nodes (rotations, paths, springs, state machines) or attach motion helpers. |
| `dat-weapons-sensors.md` | `AimCannon`, `EventLaunchDepthCharge`, `EventLaunchTorpedo`, `EventProps`, `MoveCannon`, `SensorData`, `ShellCounter`, `SonarSound`, `obj_Sensor`. | you work on gun aiming, launch events, sensors or sonar sound. |
