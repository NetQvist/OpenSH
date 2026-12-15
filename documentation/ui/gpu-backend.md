# 2D interface: GPU backend and preloading

## GPU backend
`opensh_ui::gpu::GpuUi` (one per renderer) uploads each `TextureStore` texture once, level 0
only (`Renderer::add_ui_texture`), and converts `DrawList::cmds` to
`opensh_render::UiCommand`s for `Renderer::set_ui`; the renderer draws them into a
screen-sized linear premultiplied layer and composites it after tonemapping
(`documentation/rendering/ui-backend.md`, "2D interface"). Call `set` whenever the list changes; the
layer is reused by frames in between. `set_over` adds an opaque background fill;
`gpu::render_image` renders a list alone headless. The shader reproduces the CPU
raster's rules (texel fetches premultiplied in linear light, crop clamp per mip level,
Catmull-Rom up, trilinear down, area-coverage edges, the same side extension) at the
renderer's defaults; the graphics options' other filters and crisp text are GPU only
(`documentation/rendering/ui-scaling.md`). Font atlases fit for crisp text are marked in
the `TextureStore` (`mark_text`) and passed on at upload (`Renderer::set_ui_texture_text`).

**Mip chains on demand.** The shader samples the mips only where a quad minifies (more
than one source texel per screen pixel); at 1:1 or larger it reads level 0 with the
chosen filter (Smooth, Edges, Pixels alike). Most of the interface is drawn at its size
or larger (the mod packs' 1920×1080 art at 1080 lines and up, the stock 1024×768 art
from 768 lines), so a texture gets its chain only when a list first draws it smaller
(`GpuUi::add_mips`, footprint above 1.0001; `Renderer::add_ui_mips`): the chain is made
on the GPU from level 0 (`opensh-render` `pass/ui2d_mips.rs`, `ui2d_mips.wgsl`) with the
CPU's filter (`mipmap::generate`: alpha-weighted, linear light, the same sRGB tables) in
the same frame, before the layer is drawn, so the first minified frame already samples
it. Decided per texture from how it is drawn, at any window size, UI scale or zoom (a
chart zoomed out, a small window, a turned needle); no layout analysis. The look: real
pages (`real_ui_gpu_mips_on_demand`, main menu, attack periscope, TDC on the three data
sets) against the chains uploaded from the store: identical at 1920×1080 on stock, at
most one step on a few pixels on the mod packs (mean ≤ 0.00005), at most one step at
1280×720 where everything minifies (mean ≤ 0.014); the synthetic test
(`gpu_mips_on_demand_match_uploaded_chains`) is identical. Memory at 1920×1080 (the
pages' textures): stock 5.2 → 3.9 MB (main menu), OAE 101 → 76–78 MB (periscope, TDC),
GWX 69–76 → 55–59 MB; at 1280×720 the mod packs' art minifies and gets its chains as
it is shown. `GpuUi::with_full_chains` keeps the old way for comparisons.

Headless: `cargo run --release -p opensh-ui --example page -- --data ../assets/stock --page
background --page main --gpu --bench 100 --out ../tools/local/ui-gpu/main.png`.

Match with the CPU raster (`real_ui_gpu_matches_cpu`, main menu, attack periscope and TDC at
1920x1080 and 1440x1080 on all three data sets): mean absolute difference
0.000–0.062 of 255, largest single-channel difference 1–2, no pixel off by more than 2,
PSNR 60–84 dB; images in `tools/local/ui-gpu/` (`<set>-<screen>-<size>-{cpu,gpu}.png`).
The synthetic test (`gpu_ui_matches_cpu_raster`) gives mean 0.10, max 1.

Cost (RTX 4090, Vulkan, 1920x1080, `--bench 300`, differences of whole frames with readback,
so noisy on a shared GPU): redrawing the layer (convert, upload, draw) 0.3–1.6 ms for the
main menu (9 draw calls incl. the side extension's 3 passes) and 0.6–1.0 ms for the HUD
`layout` page (235 commands, 93 draw calls); reusing the layer costs about 0.1 ms
(composite only). The CPU raster takes 130–230 ms for the same frames. First use uploads
the textures (main menu: 5, under 1 s with the TGA decode and mips on the CPU).

## Preloading the stations

The first switch to a station used to load what it shows on the spot: its pages' bitmaps
decoded one by one on the main thread (TGA, mip chain) and uploaded, its room read and
uploaded, the deck crew built; with the mod packs' large art that took up to a second per
station page set and 2–10 s for the command room. The game now loads all of it behind the
mission's loading screen (`opensh/src/preload.rs`, `Game::load_step`):

- **When.** `Preload::start` runs at the first loading step that has the first snapshot:
  the boat's stations are known (`preload::boat_stations`: every `Station` but the deck gun
  and flak pages on a boat without such guns); the rooms' worker builds while the unit
  models build on others (`game/loading.md`; it starts earlier, with the game's prelude),
  and so does the HUD's. `Preload::step` puts each part on the GPU as it finishes, a part of the
  step's budget at a time between the models' uploads (at least `preload::MIN_STEP`), so
  no loading frame waits for a whole part.
- **HUD.** `GameHud::preload_paths` lists the textures not loaded yet that the boat's
  station pages, the HUD page, the recognition manual, the weapons page and the event
  camera's window can show: every material slot of every item under those pages (all
  button states, check marks, needles; videos are not decoded), the damage page's sprites
  for the boat type and every font atlas (`Hud::preload_paths`, `Ui::preload_paths`). They
  stream beside the model build (decoded all at once they were 420–466 MB of the mod
  packs' first mission, most of the load's heap peak; `game/load-benchmark/README.md`): a
  worker decodes them in path order on a few threads (`assets::decode_textures_on`,
  `preload::HUD_THREADS`) and hands them over a part of about 16 MB at a time, at most
  `preload::HUD_PARTS_AHEAD` parts ahead of the uploads; `GameHud::add_decoded` adds each
  part (`TextureStore::add_decoded`; ids in path order, as one whole decode) and
  `GameHud::upload_some` uploads it a budget at a time (`GpuUi::upload_ids`, level 0;
  chains come when a texture is first drawn minified, above) and frees the CPU pixels of
  every texture on the GPU. After the last part `GameHud::add_preloaded` loads the fonts
  and `GameHud::upload_step` uploads what is left and makes the optics' mask
  (`GameHud::finish_preload` does it all at once from one decode). A HUD kept from an
  earlier mission has them already. Run-time pictures outside the layout (the recognition
  manual's silhouettes) still load when shown.
- **Rooms.** `Interiors::prepare` hands the room cache and crew kit to the other worker,
  which reads and builds every room the boat's stations show and prepares their upload
  (mip chains) (command room, its second
  spot, radio room; `game/interiors.md`, "Interiors"; two rooms at a time,
  `game/loading.md`); `Interiors::begin_prepared` takes them and
  `Interiors::upload_step` uploads them in steps. They
  stay loaded for the mission, so a switch between rooms loads nothing either (before, the
  command room was read again after every visit to the radio room).
- **Deck crew and pipelines.** As soon as the unit models are in (the crews need the
  boat's), a worker builds the bridge watch and gun crews (`Crews::prepare_job`, the
  crew kit and cache go with it) and the steps upload them (`Crews::upload_step`); the
  last step the tonemap variant of the event camera's picture format
  (`Renderer::prepare_secondary_view`). The other render pipelines are made when the
  renderer starts.
- **Tests.** `real_stations_preloaded` (`opensh/src/window/station_tests.rs`): after the
  load every HUD texture is on the GPU and the rooms are in, and a switch to each of the
  boat's stations adds no texture and no room (stock, OAE, GWX).
  `stress_stations_first_open` prints the first and second open of every station.

Measured (`stress_stations_first_open`, mission `slice`, 1920×1080, release, RTX 4090
Vulkan; the machine was shared with other builds, so single values vary by
±20 ms): the first frame at a station, before → after. A later visit costs 11–20 ms (the
navigation map 40–50 ms: its chart is drawn on the CPU).

| Station (first open) | stock | OAE | GWX |
|---|---|---|---|
| Command room | 632 → 14 ms | 9840 → 15 ms | 2100 → 16 ms |
| Radio room | 169 → 13 | 34 → 14 | 15 → 15 |
| Attack / observation periscope | 40 / 19 → 12 / 14 | 652 / 160 → 9 / 11 | 228 / 130 → 14 / 14 |
| UZO / binoculars | 57 / 17 → 15 / 13 | 144 / 178 → 12 / 12 | 579 / 253 → 20 / 15 |
| Navigation map | 138 → 63 | 1060 → 36 | 459 → 52 |
| Attack map (TDC) | 36 → 25 | 127 → 20 | 67 → 28 |
| Crew / orders / log / radio messages | 25–33 → 14–17 | 80–108 → 10–14 | 64–79 → 15–18 |
| First frame after loading | 533 → 78 | 3530 → 198 | 1230 → 210 |

The navigation map's first open still scales its paper to the screen (now on several
threads, about 10 ms; it was 70 ms) and draws its chart cells. Loading takes longer by
what the main thread does (uploads; the decoding overlaps the models): about 0.4–0.8 s on
stock, about 1 s on OAE and GWX (2–4 s while the machine was busy) (330 textures, 311 MB on the GPU, 414 MB with every mip chain uploaded; GWX 219 textures, 291 MB (388 MB);
stock 150, 51 MB (68 MB); the seat portraits of the crew page are among them). The HUD's GPU textures were already kept for the whole session, so this
is what visiting every station used to leave loaded, now loaded at once.
