# Env/ — sea-region map and environment colour tables

| | |
|-|-|
| **Status** | Confirmed (`SeaInf.raw`, `SeaInf.bmp`, `Env.cfg`); Unknown-to-Likely (`EnvColors_*.dat`, `SkyColors_*.dat` internals) |
| **Provenance** | Bytes of every file in `data/Env/` of all three sets; `Env.cfg` text; rendered `SeaInf.raw` as an image; compared with `Maps/Map1` and `TerrainTypes.raw`. |
| **Files** | `data/Env/`: `Env.cfg`, `SeaInf.raw`, `SeaInf.bmp`, `EnvColors_{Atl,Med,Arct}.dat`, `SkyColors_{Atl,Med,Arct}.dat`: 9 files in each of stock, OAE, GWX. |
| **OpenSH parser** | not yet |

## Env.cfg (text)
INI. `[Environment]`: `SeaTypeImageDimX=4320`, `SeaTypeImageDimY=2160`, `LandIDX=255`,
`DefaultSeaType=0`, `SeaTypesNo=1`. `[SeaInfo01]`: `StartDate=0101`, `EndDate=1231` (date range, MMDD),
`SeaInfName=SeaInf.raw`, `Compressed=NO` (a compressed variant is evidently possible; not present).
`[EnvColors]` and `[SkyColors]`: `SeaType00=..._Atl.dat`, `SeaType80=..._Med.dat`, `SeaType150=..._Arct.dat`,
i.e. a colour table per **sea type id** where the id is the pixel value in `SeaInf.raw`.
Byte-identical in the three sets.

## SeaInf.raw
9,331,200 bytes = 4320 x 2160 x 1 byte; same raster convention as `raw.md` (12 px/degree, north
first, -180..180 deg). Value set (stock; identical in all three sets):

| Value | Meaning | Samples | Extent |
|-------|---------|---------|--------|
| 0 | sea type 0, `Atl` colour table (default sea) | 5,297,271 | everywhere between lat 66 N and ~85 S |
| 80 | sea type 80, `Med` colour table | 36,816 | one blob lon -5.9..36.1 E, lat 30.3..45.8 N: the Mediterranean (the Black Sea is *not* included, it stays 0) |
| 150 | sea type 150, `Arct` colour table | 911,760 | everything north of lat 66.08 N (rows 0..287 = a hard latitude cutoff, plus sea only), all longitudes |
| 255 | land (`LandIDX`) | 3,085,353 | continents; 99.91% of these samples are >= 46 (sea level) in `Maps/Map1`; 3.1% of non-255 samples are >= 46 (lakes, coastal differences) |

The only latitude cut in the data is at 66 degrees north (the Arctic circle; ~66.1), no cut for the
Antarctic. Rendered image: land white, Atlantic/Pacific black, Mediterranean dark grey,
Arctic mid grey: exactly the world outline.

## SeaInf.bmp
9,332,280 bytes: an uncompressed 8 bit palettised BMP (BITMAPFILEHEADER + 40-byte info header,
4320 x 2160, 1 plane, 8 bpp, compression 0, 2834 px/m, palette of 256 grey entries i,i,i,
data offset 1078), then 2 trailing zero bytes. Pixel data = `SeaInf.raw` **flipped vertically**
(bottom-up as usual for BMP): equal in 100% of samples (9,331,200/9,331,200). It is a viewing
copy of the raw; `Env.cfg` references only the `.raw`.

## EnvColors_{Atl,Med,Arct}.dat and SkyColors_{Atl,Med,Arct}.dat
Not decoded. Both start with the same 4-byte signature `a4 0d 6d 71`, shared with the
`Forests/*.dat` and `Locations/*.dat|.dsd` files, so they use a common tagged serialisation
container written by an editing tool (header with a version, a `0x3e8` value, a free text
"Created/Modified using ..." string, then nested named records). To be documented once as a
shared container (not here).
- `EnvColors_*.dat` (stock 8,792 bytes each): readable key names: an `EnvColors` record ->
  `WeatherTypes` -> 3 `Colors` lists, each with 7 repeated sets (21 in total) of 16 named
  properties: `SunAltitudeAngle` (float, e.g. 90.0), `CloudsColor`, `FogColor`, `UnderwaterFogColor`,
  `SunColor`, `SunHaloColor`, `SunLightColor`, `SunReflectColor`, `AmbientLightColor`, `WaterLightColor`,
  `WaterDarkColor`, `UnderwaterUpColor`, `UnderwaterDownColor`, `ShipWakeAboveWaterColor`,
  `ShipWakeUnderWaterColor`, `SunLightMultiplication` (colours as 3 bytes RGB). I.e. lighting/fog
  and water colours as a function of sun altitude, per weather type.
- `SkyColors_*.dat` (1,074,453 / 1,074,451 bytes stock): a large binary float table (apparently a sky
  colour/direction grid: triplets of float32 with a repeated constant float). Not analysed.

## Stock vs OAE vs GWX
- `Env.cfg`, `SeaInf.raw`, `SeaInf.bmp`: identical in all three sets (md5).
- `EnvColors_*` : stock 8,792 bytes with three different files (Atl/Med/Arct); OAE and GWX 7,654
  bytes and the three files are **byte-identical to each other** within each set, and OAE ==
  GWX (18 property sets in total, 6 per list, instead of 21).
- `SkyColors_*` : stock three differing files (1,074,453; 1,074,451; 1,074,453); OAE 1,079,034
  (the three identical to each other), GWX 1,078,044 (the three identical). So the mod
  packs use one common sky/env table for all sea types, while stock has per-region tables.

## Open questions
- Is a sea type chosen only by `SeaInf.raw` position, or also by season (`StartDate/EndDate`)? One
  entry (`[SeaInfo01]`) exists: 01 Jan to 31 Dec.
- Structure and use of the two `.dat` colour tables (shared container to be documented separately).
- Why the Black Sea is type 0 and why the Arctic starts at a straight latitude line.
