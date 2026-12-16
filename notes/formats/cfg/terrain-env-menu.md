# .cfg: terrain, env, sound, museum, media and menu files

Part of [cfg.md](../cfg.md) (the shared INI dialect and the other cfg families); same status and provenance.

## Terrain, Env, Sound, Museum, Media
| File | Content |
|------|---------|
| `Terrain/Terrain.cfg` | `[Terrain]` (type-image size `2160x1080`, `TerrTypesNo=11`, `TexTilesPerKM=3`, `DetailTextureTileFactor`, `MaxHeightForTex01`, gradient/transparency floats), `[IdxConversion]` (`IDX n=<terrain type 0-9>` with the source class as a trailing comment; keys contain a space), `[TerrainTypeDefN]` (`TerrainType`, `StartDate`/`EndDate` as `MMDD` (seasonal), `Tex1..`, `ForestName`) - seasons select textures (62 defs over all sets) |
| `Terrain/TerMaps.cfg` | `[TerrainMaps] MapsNo=3, InitialZoom=40000`, `[MapN] Format (raw|data), Resolution=w,h,density, ZoomLevels=list, Tiles=a,b, File=` (backslash path, relative to the install `data` parent) |
| `Terrain/Locations.cfg` | `[Config]` (`MinBuildingTerrainHeight`, `MaxBuildingSlope`), `[Location N]`: `Long`, `Lat` (degrees), `Heading` (0-360), `OnLand` (true/false), `FileName` (model/city object name), `ShowOnMap`, `LocationName`. Counts: stock 209, OAE 740, GWX 747 locations; one `Lat` in each OAE/GWX file is out of range/garbage (3.7e7) |
| `Env/Env.cfg` | `[Environment]` sea-type image size 4320x2160, `LandIDX=255`, `SeaTypesNo`; `[SeaInfo01]` (`StartDate`/`EndDate` `MMDD`, `SeaInfName=SeaInf.raw`, `Compressed=NO`), `[EnvColors]`, `[SkyColors]` (`SeaType<NN>=<file>.dat`, NN = 00/80/150 = Atlantic/Mediterranean/Arctic by file name) |
| `Sound/Music/music.cfg` | `[GENERAL]` (`CertainityTime`, `MinDuration`, `FadeTime`), `[STATES]` (`States=8`, `State1..8` names BEGIN NORMAL BATTLE TENSION HIGH TENSION VICTORY DEFEAT JOY), one section per state with `Tracks=n`, `Track1..n=<file>.ogg` (OAE/GWX trim to few tracks) |
| `Museum/Media.cfg`, `NavalAcademy/**/Media.cfg`, `SingleMissions/<lang>/<Mission>/Media.cfg` | `[Loading]`: `Map=<tga>` (loading screen map image: `museum.tga`, `map.tga`, `SingleMissions.tga`), optional `Path=x,y x,y ...` (route markers, usually commented out) and `EndZone=` | loading screen description (see `notes/observed/ui/loading-screens.md`) |

Loading pictures (`data/Menu/Loading/`, stock, from the bytes): `SingleMissions.tga` and
`museum.tga` are 1024x1024 16-bit (1 alpha bit, clear in every pixel sampled), `Intro.tga`
and `Map.tga` 1024x1024 24-bit; the image occupies the top 1024x768 (the 4:3 screen; rows
below 764 are black). Every picture carries the empty progress-bar frame (thin light
outline round a dark rectangle) but its place differs per data set (from the pixels,
1024x768 canvas, inside rectangle x, y, w, h; the 1440x1440 GWX pictures are the same layout
scaled by 1440/1024):

| Data set | Pictures | Frame inside |
|----------|----------|--------------|
| stock | `SingleMissions`, `museum`, `Map` | 59, 690, 555, 14 (outline x 57-615, y 688-705; black inside) |
| stock | `Intro` (start-up logo) | 303, 679, 410, 14 |
| OAE | `SingleMissions`, `Museum`, `Map` | 59, 378, 532, 36 (middle left; white outline, dark grey inside, luma about 29) |
| OAE | `Intro` | tick marks inside the bar; not found by the detector |
| GWX | `SingleMissions`, `Map` | 57, 686, 535, 21 (faint outline, luma about 45, black inside) |
| GWX | `museum` | 210, 688, 581, 20 (translucent over the picture, inside luma 28-32) |
| GWX | `intro` | 302, 676, 412, 20 |

The frame matches the bar observed in the observer's screenshots of the original (2026-12-11, `notes/observed/ui/loading-screens.md`). Likely: the engine draws the
picture opaque and fills the inside of that frame (the fill length may be capped by the
frame; GWX's is shorter than stock's). OpenSH finds the frame per picture
(`detect_frame`) and fills its inside; `crates/opensh/src/loading.rs`, real-data test
`tests/it/real_loading.rs`.

## Menu cfg (UI fragments, `Menu/cfg/...`, `Menu/MouseCurs/Mouse.cfg`)
Each file is a set of UI element definitions with rectangles and texture crops:
`Pos=x,y,w,h` (pixels at 1024x768), `Pos<K>`/`PosFlot<K>`/`PosBase<K>` variants, `Materials=n`, `Mat <J>=<tga path>` and `Crop <J>=l,t,w,h` (UV
fractions) as paired indexed keys (key text includes a space and 1-2 indices: `Mat 0`, `Crop0 1`, `Mat3 3`), `NameIdx<K>` (string
ids), `Nb`/`GunIdx`. Sections: `[A<n>] [M<n>] [S<n>] [Z<n>]` gun icons per boat, `[CT]` conning tower,
`[ICON<n>] [ID<n>] [SUBS<n>]` damage icons, `[Radar] [Sonar] [Hydrophone] [Snorkel]` equipment overlays, `[FL<n>] [CLK_DAM<n>]` flooding/clock
gadgets, `[Dial<n>]` (`Name`, `Type`, `Dial`/`CrtVal`/`NewVal` hex ids, `DialVal`/`RealVal` min,max pairs, `Circular`, `Cmd`, `SndList`),
`[Map<n>]` (`MapId`, `Position`, `Resolution`, `MajorSqrs`, `ZoomLevels`, ... ), `[Pattern<n>]` (`Name`, `Command`, `File`), `[Cursor N]`
(`Name`, `XO`, `YO` hot spot). Duplicated keys occur in 8 stock menu files (copy slips). Layout semantics belong to
`../menu-ini/README.md`.

