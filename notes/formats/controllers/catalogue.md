# Controller class catalogue (all extensions)

Split by topic from the controller-classes note; status, provenance, file counts and open questions: [overview.md](overview.md).

## Class catalogue

Cells are headers per extension as stock/OAE/GWX; targets are the kinds of the node a controller attaches to
(`node`, `light`, `room box`, `material`, `controller`, `none` = id 0, `unresolved` = id not found in the same set).
`<abbrev>ZonesCtrl` is the zones class (its name starts with the game abbreviation). Ordered by home extension
(dat, sim, zon, dsd, val, cam). Property schemas of the `.dat`-home classes are in the `dat-*.md` files of this folder ([README.md](README.md)); the others are in their
extension's note.

| Class | .dat | .sim | .zon | .dsd | .val | .cam | Targets (all sets) |
|---|---|---|---|---|---|---|---|
| `AimCannon` | 4/4/4 |  |  |  |  |  | node 12 |
| `AnimatedTexture` | 0/2/1 |  |  |  |  |  | node 3 |
| `ArcherGlass` | 0/1/0 |  |  |  |  |  | material 1 |
| `AxisRotation` | 20/8/8 |  |  |  |  |  | node 36 |
| `BezierWP` | 58/58/58 |  |  |  |  |  | node 174 |
| `BirdCtrl` | 1/1/1 |  |  |  |  |  | node 3 |
| `BumpMap` | 32/101/30 |  |  |  |  |  | node 163 |
| `CameraEffects` | 2/8/9 |  |  |  | 0/1/0 |  | node 20 |
| `CameraParams` | 28/28/28 |  |  |  | 0/1/0 |  | node 85 |
| `CameraPositioner` | 5/6/6 |  |  |  |  |  | node 17 |
| `Caustics` | 211/643/571 |  |  |  |  |  | node 1423, material 2 |
| `CharacterInstantiation` | 0/2/6 |  |  |  |  |  | node 8 |
| `CityLights` | 6/7/16 |  |  |  |  |  | material 28, map 1 |
| `CityLightsR` | 0/20/0 |  |  |  |  |  | node 20 |
| `Clouds` | 1/1/1 |  |  |  |  |  | node 3 |
| `ConfigureBumpMap` | 151/263/272 |  |  |  |  |  | node 686 |
| `Debris` | 12/33/33 |  |  |  |  |  | node 78 |
| `DisableTransparentSorting` | 1/1/1 |  |  |  |  |  | node 3 |
| `DynamicShadow` | 167/193/120 |  |  |  |  |  | node 480 |
| `DynamicShadowCast` | 1071/653/160 |  |  |  |  |  | node 1882, unresolved 2 |
| `EffectChoices` | 9/14/13 |  |  |  |  |  | node 36 |
| `EffectLauncher` | 0/12/9 |  |  |  |  |  | node 21 |
| `EffectsProximityCtrl` | 0/12/1 |  |  |  |  |  | node 13 |
| `EnvColors` | 3/3/3 |  |  |  |  |  | node 9 |
| `EnvData` | 1/1/1 |  |  |  |  |  | node 3 |
| `EnvSim` | 1/1/1 |  |  |  |  |  | node 3 |
| `Environment` | 4/4/4 |  |  |  |  |  | node 12 |
| `EventLaunchDepthCharge` | 2/8/3 |  |  |  |  |  | node 13 |
| `EventLaunchTorpedo` | 11/11/12 |  |  |  |  |  | node 34 |
| `EventProps` | 16/16/16 |  |  |  |  |  | node 48 |
| `ExtAnimCtl` | 67/362/264 |  |  |  |  |  | node 693 |
| `EyeBall` | 16/46/16 |  |  |  |  |  | node 78 |
| `FacialExpression` | 8/23/8 |  |  |  |  |  | node 39 |
| `Flash` | 1/1/1 |  |  |  |  |  | node 3 |
| `FloatingObject` | 4/31/22 |  |  |  |  |  | node 57 |
| `Fog` | 391/536/426 |  |  |  |  |  | node 1348, light 5 |
| `FogDistance` | 1/1/1 |  |  |  |  |  | node 3 |
| `FogParameters` | 11/11/12 |  |  |  |  |  | room box 34 |
| `FollowParent` | 22/39/38 | 0/0/1 |  |  | 0/1/0 |  | node 101 |
| `FreeMove` | 4/13/13 |  |  |  | 0/1/0 |  | node 31 |
| `GenHeightControl` | 0/7/2 |  |  |  |  |  | node 9 |
| `GenSpeedControl` | 0/8/3 |  |  |  |  |  | node 11 |
| `GenericAxisRotation` | 0/2/2 |  |  |  |  |  | node 4 |
| `GlobalWind` | 8/14/13 | 0/0/18 |  |  |  |  | node 53 |
| `InsertLight` | 5/22/5 |  |  |  |  |  | light 32 |
| `InteriorLight` | 11/11/12 |  |  |  |  |  | light 34 |
| `LightEffect` | 11/11/12 |  |  |  |  |  | light 34 |
| `LipsSync` | 8/23/8 |  |  |  |  |  | node 39 |
| `LipsSyncMng` | 29/29/29 |  |  |  |  |  | none 87 |
| `LookAt` | 159/203/167 |  |  |  |  |  | node 529 |
| `MechShocksPendulum` | 5/6/6 |  |  |  |  |  | node 17 |
| `MeshAnimation` | 83/378/278 |  |  |  | 1/1/1 |  | node 742 |
| `MinRenderDim` | 126/418/181 |  |  |  |  |  | node 725 |
| `MipMapBias` | 46/52/52 |  |  |  |  |  | material 150 |
| `MngExtAnim` | 18/112/72 |  |  |  |  |  | node 202 |
| `Moon` | 1/1/1 |  |  |  |  |  | node 3 |
| `MoveCannon` | 1/1/1 |  |  |  |  |  | node 3 |
| `ObjectRemains` | 31/31/66 |  |  |  |  |  | node 128 |
| `Optical` | 9/10/10 |  |  |  | 0/2/0 |  | node 31 |
| `ParticleGenerator` | 599/1005/892 | 0/2/1 |  |  | 0/2/0 |  | node 2499, unresolved 2 |
| `Rain` | 1/1/1 |  |  |  |  |  | node 3 |
| `RandomGenericAxisRotation` | 0/1/0 |  |  |  |  |  | node 1 |
| `RangeFog` | 1/1/1 |  |  |  |  |  | node 3 |
| `RayTracedHalo` | 228/381/375 |  |  |  |  |  | node 984 |
| `RestrictedRotation` | 11/9/9 |  |  |  | 0/1/0 |  | node 30 |
| `RotSpring` | 3/4/4 |  |  |  |  |  | node 11 |
| `ScalableParticleEffect` | 6/7/13 |  |  |  |  |  | node 26 |
| `SearchLightEffect` | 4/26/43 |  |  |  |  |  | node 73 |
| `SensorData` | 22/32/24 |  |  |  |  |  | node 78 |
| `ShellCounter` | 55/104/93 |  |  |  |  |  | node 252 |
| `ShocksCollision` | 5/5/5 |  |  |  |  |  | node 15 |
| `Sky` | 3/3/3 |  |  |  |  |  | node 9 |
| `SonarSound` | 7/10/10 |  |  | 1/1/1 |  |  | node 30 |
| `SpecularMask` | 99/157/90 |  |  |  |  |  | material 346 |
| `Speech` | 8/23/8 |  |  |  |  |  | node 39 |
| `SphericalMove` | 2/2/2 |  |  |  | 0/1/0 |  | node 7 |
| `StateMachineClass` | 22/45/53 | 0/27/0 |  |  |  |  | none 147 |
| `StateMachineCtl` | 163/364/322 |  |  |  |  |  | node 849 |
| `StaticObject` | 46/60/59 |  |  |  |  |  | node 165 |
| `SubFolow` | 1/1/1 |  |  |  |  |  | node 3 |
| `Sun` | 1/1/1 |  |  |  |  |  | node 3 |
| `SynchroMesh` | 39/41/59 |  |  |  |  |  | node 139 |
| `TerrainCollider` | 1/3/3 |  |  |  |  |  | node 7 |
| `TrailParticleGenerator` | 0/2/2 |  |  |  |  |  | node 4 |
| `UnderWaterFloatingObject` | 1/1/1 |  |  |  |  |  | node 3 |
| `UnifiedRenderControler` | 0/21/2 |  |  |  |  |  | node 23 |
| `UrbanismData` | 0/20/0 |  |  |  |  |  | node 20 |
| `VisibleUnderWater` | 244/926/1229 | 0/0/18 |  |  | 197/714/644 |  | node 3949, unresolved 23 |
| `VisualDamageManager` | 1/1/1 |  |  |  |  |  | node 3 |
| `WatchMan` | 125/250/243 |  |  |  |  |  | node 618 |
| `WaterInteraction` | 71/1744/2200 | 0/8/1 |  |  | 0/46/91 |  | node 4161 |
| `WaterReflection` | 803/4641/2569 | 0/0/18 |  |  |  |  | node 8020, controller 6, light 5 |
| `WaterSurfaceTransition` | 0/32/30 |  |  |  |  |  | node 62 |
| `obj_Sensor` | 39/47/52 |  |  |  |  |  | node 138 |
| `AldisLamp` |  | 0/1/1 |  |  |  |  | unresolved 2 |
| `Dial` | 0/16/0 | 455/993/961 |  |  |  | 35/35/35 | node 2476, unresolved 28, none 26 |
| `InteriorEffectsManager` |  | 4/4/4 |  |  |  |  | room box 12 |
| `InteriorSMProxy` |  | 4/4/4 |  |  |  |  | room box 12 |
| `SelfColor` |  | 86/96/76 |  |  |  |  | node 257, unresolved 1 |
| `SensorStation` |  | 6/6/6 |  |  |  |  | node 18 |
| `StateMachineWrapper` |  | 31/31/31 |  |  |  |  | room box 93 |
| `TextureChanger` |  | 50/50/47 |  |  |  |  | node 147 |
| `_SimLabel` | 0/0/2 | 18/71/47 |  |  |  |  | node 133, unresolved 5 |
| `_SimMan` |  | 1/1/1 |  |  |  |  | node 3 |
| `amun_AcousticTorpedo` | 0/0/4 | 3/3/3 |  |  |  |  | node 13 |
| `amun_Bold` |  | 5/5/5 |  |  |  |  | node 15 |
| `amun_Bomb` | 0/0/2 | 4/13/15 |  |  |  |  | node 34 |
| `amun_DepthCharge` | 0/2/2 | 2/8/1 |  |  |  |  | node 15 |
| `amun_FaTorpedo` |  | 2/2/2 |  |  |  |  | node 6 |
| `amun_LuTorpedo` |  | 2/2/2 |  |  |  |  | node 6 |
| `amun_Shell` | 0/0/5 | 49/80/72 |  |  |  |  | node 206 |
| `amun_Torpedo` |  | 4/4/4 |  |  |  |  | node 12 |
| `cmdr_AIAirplane` |  | 13/30/67 |  |  |  |  | node 110 |
| `cmdr_AICostalDefense` |  | 5/12/9 |  |  |  |  | node 25, unresolved 1 |
| `cmdr_AIHumanSub` |  | 8/8/8 |  |  |  |  | node 24 |
| `cmdr_AIShip` |  | 49/213/197 |  |  |  |  | node 458, unresolved 1 |
| `cmdr_AIUnit` |  | 7/0/0 |  |  |  |  | node 7 |
| `obj_ConningTower` |  | 12/24/23 |  |  |  |  | node 59 |
| `obj_Extensible` |  | 42/85/81 |  |  |  |  | node 166, none 23, unresolved 19 |
| `obj_Funnel` |  | 63/244/214 |  |  |  |  | node 519, unresolved 2 |
| `obj_Hydro` |  | 7/0/0 |  |  |  |  | node 7 |
| `obj_Pendulum` | 0/0/1 | 26/160/162 |  |  |  |  | node 344, none 4, unresolved 1 |
| `obj_Snorkel` |  | 4/13/9 |  |  |  |  | node 23, unresolved 3 |
| `obj_Turret` | 0/0/100 | 590/2214/2019 |  |  |  |  | node 4767, unresolved 150, none 6 |
| `unit_Airplane` |  | 13/31/68 |  |  |  |  | node 111, unresolved 1 |
| `unit_CostalDefense` |  | 5/12/9 |  |  |  |  | node 25, unresolved 1 |
| `unit_Ship` |  | 49/212/196 |  |  |  |  | node 456, unresolved 1 |
| `unit_Submarine` |  | 8/9/9 |  |  |  |  | node 26 |
| `wpn_BoldsLauncher` |  | 5/5/5 |  |  |  |  | node 15 |
| `wpn_Cannon` | 0/0/33 | 88/577/528 |  |  |  |  | node 1210, unresolved 12, none 4 |
| `wpn_DCRack` | 0/0/7 | 1/20/10 |  |  |  |  | node 29, unresolved 9 |
| `wpn_Hedgehog` |  | 1/1/1 |  |  |  |  | node 3 |
| `wpn_KGun` | 0/0/14 | 3/16/1 |  |  |  |  | node 34 |
| `wpn_Searchlight` | 0/0/1 | 4/29/79 |  |  |  |  | node 113 |
| `wpn_SubTorpedoSys` |  | 8/12/12 |  |  |  |  | node 32 |
| `AmmoDamageInfo` | 0/2/8 | 0/0/6 | 67/106/101 |  |  |  | node 288, unresolved 2 |
| `ColisionableObject` | 0/34/16 |  | 77/253/276 |  |  |  | node 653, unresolved 3 |
| `Explossive` |  |  | 1/3/3 |  |  |  | node 7 |
| `<abbrev>ZonesCtrl` |  |  | 1467/4152/4085 |  |  |  | node 9167, unresolved 534, instance 3 |
| `SinkingEffects` |  |  | 49/214/251 |  |  |  | node 511, unresolved 3 |
| `AirplaneSound` |  |  |  | 13/31/67 |  |  | node 111 |
| `AmbientSound` |  |  |  | 1/1/1 |  |  | node 3 |
| `AmbientVolume` |  |  |  | 245/344/276 |  |  | node 861, unresolved 4 |
| `Label` |  |  |  | 70/240/260 |  |  | node 561, unresolved 9 |
| `ShipSound` |  |  |  | 49/186/171 |  |  | node 403, unresolved 3 |
| `SonarTarget` |  |  |  | 28/67/35 |  |  | node 129, unresolved 1 |
| `SoundPlaylist` |  |  |  | 5/6/5 |  |  | room box 12, node 4 |
| `SoundPlaylist2` |  |  |  | 19/23/21 |  |  | node 63 |
| `SoundProxyStop` |  |  |  | 3/3/3 |  |  | node 9 |
| `SoundSource` |  |  |  | 788/1977/1814 |  |  | node 4498, unresolved 81 |
| `SplashWave` |  |  |  | 8/20/20 |  |  | node 43, unresolved 5 |
| `SubmarineSound` |  |  |  | 8/24/23 |  |  | node 52, unresolved 3 |
| `FastGenHeightControl` | 0/3/1 |  |  |  | 196/713/645 |  | node 1535, unresolved 23 |
| `FastGenSpeedControl` | 0/4/2 |  |  |  | 196/711/644 |  | node 1535, unresolved 22 |
| `FastParticleGenerator` | 26/57/203 | 0/0/18 |  |  | 196/716/646 |  | node 1838, unresolved 24 |
| `Float` | 0/14/5 |  |  |  | 196/711/644 |  | node 1544, unresolved 26 |
| `ShipWake` | 3/3/4 | 0/1/0 |  |  | 97/305/270 |  | node 645, unresolved 38 |
| `VisualDamage` |  |  |  |  | 70/232/217 |  | node 513, unresolved 6 |
| `AxisRotationCfg` |  |  |  |  |  | 4/4/4 | node 12 |
| `CamUserData` | 32/32/33 |  |  |  | 0/1/0 | 143/147/143 | node 527, unresolved 4 |
| `CamUserDataCfg` |  |  |  |  |  | 23/25/23 | node 71 |
| `CameraParamsCfg` |  |  |  |  |  | 1/1/1 | node 3 |
| `EditObjPos` |  |  |  |  |  | 83/83/79 | node 245 |
| `Focusable3DObj` | 3/1/2 |  |  |  |  | 659/677/647 | node 1979, unresolved 8, none 2 |
| `HideObj` |  |  |  |  |  | 31/31/33 | node 93, unresolved 2 |
| `HideObjCfg` |  |  |  |  |  | 18/18/18 | node 54 |
| `RadarView` |  |  |  |  |  | 3/3/3 | node 9 |
| `ShellUserData` |  |  |  |  |  | 11/11/11 | node 33 |
| `ShellUserDataCfg` |  |  |  |  |  | 29/34/29 | node 91, unresolved 1 |
| `UnitMark` |  |  |  |  |  | 8/13/8 | node 28, unresolved 1 |
| `AnimationObject` | 24/39/49 |  |  |  |  |  | none 1507 |
