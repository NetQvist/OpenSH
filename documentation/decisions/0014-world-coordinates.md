# 0014 — World coordinates: the data's flat map space

**Status:** Accepted (2026-12-11)

**Context:** ADR 0013 requires `f64` world positions and `f32` origin-relative hot math, with
the conversions in one shared module. It left open *which* world. The data fixes one
coordinate system (`notes/content/world/world.md`, `notes/formats/bfd.md`):
- Every position in the data is in degrees or in "world metres" = **degrees × 120,000 on
  both axes**, with no latitude correction (origin 0 E / 0 N). Mission `Long`/`Lat` are
  stored in these metres. `Locations.cfg` and the terrain cells use degrees. The terrain
  rasters give pixel sizes in the same metres (`TerMaps.cfg`).
- So the data describes a plain equirectangular plane of 43,200 km × 21,600 km. Real
  geography differs: one degree is about 111 km, and an east-west degree shrinks with
  cos(latitude). At 50 N, map space stretches east-west distances by about 1.7 compared
  with the real Earth.

ADR 0009 requires faithful gameplay: distances, ranges and speeds that change what the
player can do must follow the original's rules.

**Options considered:**
1. **A real globe.** Geodetic latitude/longitude on a sphere or ellipsoid, local
   east-north-up tangent frames, true distances.
   - Pro: real geography and real curvature.
   - Con: if the original moves units in map metres, travel times, convoy timings,
     sensor-range geometry and patrol areas all change, by up to the factor above.
   - Con: every local frame needs a rotation, so conversions are no longer exact.
2. **The data's map space, flat** (chosen). World position = map metres + height.
   Distances are Euclidean in map space; the only special case is the wrap at the date
   line.
3. **Map space for positions, with a latitude-scaled metric for distances.** This mixes the
   two and matches neither, unless black-box tests show the original does exactly this.

**What the data says about the gameplay metric:**
- The data stores world positions in map metres, not in degrees. That suggests (Likely,
  not proven) that the original's world space *is* map space, and that it simulates in
  it: missions place units, waypoints and zones in these metres.
- Nothing in the data proves which metric the original uses for movement, sensors or
  weapon ranges. Zone `Radius` and waypoint `Radius` units are not established
  (`notes/formats/mis/README.md`).
- So the decision is: Likely faithful, to be confirmed by black-box tests (see Open).

**Decision:**
1. **The simulation world is the data's flat map space** (`opensh_core::coords`):
   - `WorldPos(DVec3)` in `f64` metres, engine axes (ADR 0011: right-handed, +Y up):
     - `x` = east = `lon × 120,000`;
     - `y` = height above sea level;
     - `z` = south = `−lat × 120,000` (north is −Z).
   - Distances, bearings and speeds are Euclidean in this space.
   - `x` wraps at ±21,600,000 (the date line); `z` is clamped at the poles.
2. **Conversions** are exact and linear (in `opensh_core::coords`):

   | From | To `WorldPos` |
   |------|---------------|
   | mission `Long`, `Lat`, `Height` | `(Long, Height, −Lat)` |
   | degrees `GeoPos { lon, lat, height }` (Locations, terrain) | `(lon × 120,000, height, −lat × 120,000)` |
   | back to degrees | `lon = wrap(x / 120,000)`, `lat = −z / 120,000` |

   - Bearing (clockwise from north) = `atan2(Δx, −Δz)`.
   - Every difference goes through `WorldPos::delta_to`, which takes the shortest
     east-west way across the date line.
3. **Local frames are pure translations.** `LocalFrame` subtracts an origin (unit, pair or
   camera) and casts to `f32`; rebasing is a translation (`LocalFrame::rebase`,
   `shift_to`). There is no rotation per frame, so the conversion is exact up to `f32`
   rounding, and simulation and renderer use the same frame.
4. **Curvature is visual only.** Where a curved Earth matters to the eye, use the *map
   sphere*, the sphere whose circumference is 43,200 km (`MAP_RADIUS` ≈ 6,875 km). That
   covers the horizon distance, objects sinking below the horizon, and sky and ocean
   rendering. Helpers: `horizon_distance`, `curvature_drop` (`d²/2R`). The renderer may
   drop vertices by `curvature_drop` in camera space.
   - Whether *sensor* line of sight uses the horizon is a simulation rule, decided with
     the sensor work (ADR 0009). The same helper serves both.
5. **Geodetic degrees are a derived view.** They serve astronomy (sun and moon from date,
   time and place), map display and terrain-cell lookup. Real-world great-circle distance
   (`GeoPos::great_circle_distance`) exists only for comparisons and for displays that
   should show true geography.

**Consequences:**
- Terrain cells map to map space without resampling: a 1° cell is 120 km × 120 km, mask
  pixels are 200 m, relief samples 1 km (`documentation/world.md`).
- Shapes are stretched east-west the way the original's data is: away from the equator
  the 3D coastline is wider than the real one. This is faithful if the original renders
  map space directly (Unknown).
- Near the poles map space is degenerate (a pole is a line 43,200 km long). Missions stay
  within −73..+85 degrees, so this is accepted.
- Grids for spatial partitioning (ADR 0010) are regular squares in map space.
- Swapping in another metric later (option 1 or 3) changes `coords` and the simulation's
  movement, not the stored data. The data keeps its map metres.

**Open (black-box tests on the original, `instructions/original-install.md`):**
- **Travel speed vs map metres.** Time a boat at a fixed speed over a known span of
  longitude at high latitude (e.g. 60 N), and over the same span of latitude.
  - Equal times per 120 km in both directions confirm map-space movement.
  - East-west running about 2× faster per degree than north-south would indicate a
    latitude-scaled metric.
- **Map scale bar and range readouts.** Compare the map's distance tool and the sensor and
  gun ranges shown against map metres at high latitude.
- **3D proportions.** Is a 3D coastline (e.g. a harbour basin of known proportions) as
  stretched east-west as map space implies?
- **Curvature.** Is it simulated at all? Do ships sink below the horizon, and at what
  distance for a given mast height? That gives the radius, if any.
