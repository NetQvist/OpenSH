# Rendering: terrain

## Terrain
The land (`src/terrain.rs` API, `src/pass/terrain.rs`, `shaders/terrain.wgsl`), fed with
tiles from `opensh_world::TerrainStreamer` (`documentation/world.md`, "Terrain tiles" and
"Using the terrain in a frame"; the viewer's `coast` module is the reference client).

| Call | Use |
|------|-----|
| `add_terrain_tile(&TerrainTileDesc)` | upload a tile (id, f64 origin, spacing, side, heights, coarse heights, normals, `[blend, coverage, -, -]` attributes, its two terrain types, morph range); replaces the same id |
| `remove_terrain_tile(id)`, `clear_terrain_tiles()`, `terrain_tile_count()` | free tiles |
| `set_terrain(Option<&TerrainFrame { origin, tiles }>)` | each frame: the world position of the frame's origin (f64) and the ids to draw; `None` hides the terrain |
| `set_terrain_look(&TerrainLook)` | ground texture layers (resampled into one 2D array, up to 64 layers of ≤ 1024²) and per terrain type the low, plain and slope layers with tints, the detail layer, and the `Terrain.cfg` rules |
| `terrain_settings()`, `set_terrain_settings(TerrainSettings)` | curvature on/off, morph on/off, skirt depth, micro detail |

- **f64-safe origin**: tiles keep their world origin in f64; each frame the pass computes the
  tile offset from the frame's origin in f64 and sends it as f32 (ADR 0013). Vertex
  positions are tile-local (≤ 3.2 km at level 0), so precision stays at millimetres anywhere
  on the map.
- **Vertices**: 36 bytes (tile-local x, height, z, coarse height; normal and skirt flag;
  packed attributes). One shared index buffer per tile side (grid plus a skirt ring that
  hides cracks between levels). Per-tile instance data: offset, spacing, morph range, two
  terrain types, texture phase (keeps the ground texture continuous across tiles in f64).
- **Vertex shader**: morphs to the parent grid (`coarse`) over the tile's morph range by 3D
  distance, lowers skirts, applies the curvature drop `d²/2R` (the ocean does the same), and
  clamps far vertices onto the far plane.
- **Culling**: per tile against the frustum with its height range (lowered by the curvature).
- **Fragment shader**: per terrain type, the low layer below `LowMaxHeight` (1 m blend), the
  slope layer between `SlopeStart` and `SlopeEnd` (sine of the slope); two types blended by
  the per-vertex land-cover weight; large-scale variation from the plain layer at 1/8
  frequency; the detail layer at the detail factor (normalised by its mean); micro detail up
  close (fades by 400 m); wet darkening below 1 m. Lighting: Lambert sun with the cascaded
  shadow map, hemisphere ambient; under the waterline the water light and fog of the ocean;
  aerial perspective from the atmosphere model (8 steps), so distant mountains fade into haze.
- **Cost** (RTX 4090, 1920 × 1080, 4× MSAA, headless frame plus readback, 2026-12-12): a
  coastal view at 120 km range draws 64–101 tiles, 0.56–0.88 M terrain triangles, and the
  frame with terrain, harbours (2,800–7,400 instances) and sea takes 3.5–6 ms (the
  numbers with and without terrain differ by less than the run-to-run noise when other GPU
  work shares the card). Tile build 0.6–0.9 ms on 8 workers (300–370 tiles in 30–160 ms),
  upload 25–130 ms for a full view, about 50 MB of vertex data.
