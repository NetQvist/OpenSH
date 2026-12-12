# Status

## Done
- Repository, instructions, docs/notes structure (`instructions/`, `documentation/`,
  `notes/`, `tools/`, `mistakes.md`), GPL-3.0-or-later licence.
- Cargo workspace with the `opensh` skeleton binary (prints its data root).
- Tooling: guard hook for read-only data, forbidden-name checker + git hooks (no hosted CI since 2026-12-11), decision records 0001–0005.
- Research data: data files and stock manuals only.
- Original install available for black-box observation via `OPENSH_GAME`.
- Background research (2026-12-11): gameplay overview from public pages (ADR 0007,
  `notes/game-overview.md`) and paraphrased notes from the stock manuals (`notes/manual/`).
- Format survey (2026-12-11): every data format of stock/OAE/GWX documented from the bytes
  (`notes/formats/`): shared binary container walks 100%, 3D models decoded (meshes, materials,
  nodes), INI dialect, missions, terrain database, fonts, menu layout, media variants.

- Phase 1 start (2026-12-11): `opensh-vfs` (overlays, case-insensitive lookup),
  `opensh-formats` (cp1252, INI dialect, TGA, container, scene records) parsing every file
  of stock/OAE/GWX, and the `opensh-inspect` CLI.
- Phase 1 milestone (2026-12-11): typed controller reader (stock 12328/12328 strict),
  font/RL/raw parsers, `opensh-assets` (engine frame, normals, materials, texture lookup,
  `.eqp` mounting; all 64 stock ship/submarine units build), `opensh-render` v1 (wgpu,
  Vulkan, HDR forward, MSAA, reverse-Z) and `opensh-viewer`. The stock Type VIIC renders
  headless with tower, deck gun and flak mounted: 39,650 triangles, scene build 0.69 s,
  frame 1.2 ms (RTX 4090).
- Viewer (2026-12-11): first-person fly camera, F1 controls list, model search with
  background loading on a worker thread; tried interactively in a live window.
- Renderer v2 (2026-12-11): cascaded sun shadow maps and a physically based sky (Hillaire
  atmosphere with transmittance and multiple-scattering tables) with matching daylight
  (`Lighting::daylight`); bloom (glare) and a larger apparent sun disc; viewer sun, glare
  and shadow keys and flags (`documentation/rendering.md`).
- Renderer frame graph (2026-12-11): one module per pass and an explicit ordered pass list
  (shadow, forward + sky, bloom, tonemap); byte-identical output.
- Auto-exposure (2026-12-11): GPU luminance histogram, trimmed log average, partial
  adaptation (strength 0.75) and eye-like temporal adaptation; no CPU readback in the frame;
  instant (deterministic) without a frame delta time; Manual mode reproduces the old output.
- Ocean surface (2026-12-12): render pass from the `opensh-ocean` grids: camera-centred
  polar grid to 100 km with mip-filtered displacement and curvature drop, Fresnel sky
  reflection, filtered GGX sun glint, water-body colour, Jacobian whitecaps matched to
  Monahan coverage, shadows, haze; +0.28 ms at 1080p. Not yet wired into the game.
- Vertical slice playable (2026-12-12): `opensh` (`game.md`): the built-in scenario (VIIC
  and a C2 cargo ship) or a `.mis`; steer, dive, fire, hits and sinking; sun from
  `astro`; stand-in flat sea. Headless `--script` runs are deterministic.
- Simulation core (2026-12-12): `opensh-sim` (ADR 0016, `simulation.md`): 20 Hz integer
  ticks, state tables, orders/events/snapshots; physics (telegraph, Nomoto steering, diving,
  crash dive, battery), torpedoes (tubes and fits from the data, gyro, depth, hits, duds),
  damage (compartment flooding, founder and plunge), visual sensors (Sim.cfg model),
  `.mis` missions and AI helmsmen. Every ship/submarine class and single mission of
  stock/OAE/GWX loads. Constants: data first, then history, then guesses (marked).
- TDC (2026-12-12): `opensh-sim::tdc` (`simulation.md`, "TDC"): target data with AOB kept
  through bearing changes, auto-update dead reckoning, contact lock (automatic data unless
  manual targeting), firing solution with the gyro turn and tube offset, salvos with spread,
  point and shoot. In the game, Enter fires along the solution, `L` locks, and the HUD shows
  the solution. Open: notepad tools, attack-map solution line, pattern-torpedo dials.
- Ocean wave model (2026-12-11): `opensh-ocean` (ADR 0015): spectrum, own FFT, choppy
  cascades and a direct sampler for the simulation; textbook H_s/T_p verified; 3 × 256²
  evaluates in about 5 ms on 16 threads. Not yet rendered.
- Animation v1 (2026-12-11): node keyframe clips from controller tracks (427/576/504 clips
  load and sample in stock/OAE/GWX; pivot and quaternion rules verified against node
  transforms). Units bind their gun traverse/elevation clips through `ExtAnimCtl`; the viewer
  plays them (`P`, `,`/`.`, `--anim`, `--anim-time`). Not yet: vertex morphs, light tracks,
  crew characters, simulation-driven clips (`animation.md`).
- Astronomy (2026-12-11): `opensh-core::astro` (`astronomy.md`): sun and moon positions from
  UTC and latitude/longitude (Meeus ch. 25/47, ΔT, nutation, parallax, refraction), moon
  phase, day phase, sunrise/twilight events incl. polar day/night; within 0.003° (sun) of
  Meeus' worked examples. Not yet wired into the sky.
- Phase 2 world foundations (2026-12-11): ADR 0014 (world coordinates = the data's flat map
  metres, f64 `WorldPos`, f32 `LocalFrame`); `opensh-core::coords`; `opensh-formats::bfd`;
  `opensh-world` (`world.md`): terrain database (index ≈ 15–40 ms, 0.1–0.5 ms per cell,
  parallel-safe), coastlines, sea regions, overview maps. Real-data groups `real_bfd` and
  `real_world` pass on stock, OAE and GWX. Open: relief→metres scale, the gameplay distance
  metric (black-box tests in ADR 0014).

- Attack and threat (2026-12-12): periscopes, UZO, binoculars, TDC panel with per-tube
  solutions and FaT/LuT dials, recognition manual, navigation and attack maps (`game.md`);
  salvos and pattern/acoustic torpedoes; escorts with hydrophone, active sonar and
  depth-charge patterns, silent running, boat damage with flooding and crush depth
  (`simulation.md`). Scripted attacks sink the merchant on real data.
- Crew (2026-12-12): rosters, compartment efficiency from `[COMPARTMENT]`, fatigue, the
  manual's automatic moves, crew orders in the order stream; slots per boat type from the
  observed crew screen (`notes/observed/crew-screen.md`); efficiency and damage scale
  engines, diving, rudder, reloads, lookouts, hydrophone and repairs. F7 crew screen.
- Game integration (2026-12-12): effects (wakes, torpedo tracks, hits, depth-charge columns,
  smoke, fire), spinning propellers, escort scenario, HUD messages in the original wording,
  noise meter. Ships render with full superstructure and paint schemes; underwater view
  (`rendering.md`); calm-sea foam fixed.
- 2D interface (2026-12-12): `opensh-ui` draws the original's screens from the layout file
  (ADR 0008 placement, 1024x768 stock / 1920x1080 mods; `ui.md`). Not yet driven by game state.
- Audio (2026-12-12): `opensh-audio` (ADR 0018, `audio.md`): the original's sound table and
  files, own real-time mixer, 3D sound, underwater/inside-hull filter. Not yet in the game.
- Physics research (2026-12-12): submarine and surface-ship hydrodynamics reviews with ranked
  model changes (`physics-review-submarine.md`, `physics-review-ships.md`).

## In progress
Sound in the game; music playlists and streaming; GPU drawing of the 2D screens; campaign
traffic (`opensh-campaign`); the physics pass from the reviews; unit collision and ramming.

## Next
Phase 1 of `roadmap.md` (video playback, multiplayer and the mission editor are later
phases, but the roadmap lists what must be designed for them now).
0. Workspace layout per ADR 0006 (layered libraries, game, viewer and inspector; headless
   screenshots). Create crates as they are needed.
1. ~~Survey data formats~~ done; remaining open questions in `notes/formats/README.md`.
2. ~~`opensh-vfs`~~ done.
3. ~~First parsers: `.tga`, `.cfg`, the container and scene records~~ done.
4. ~~`opensh-assets`: unit assembly~~ done.
5. ~~`opensh-render` + `opensh-viewer`: headless render of a stock U-boat (milestone)~~ done.
6. Phase 1 remainder: ~~try the viewer interactively~~ done; ~~first ADR 0009 passes
   (shadows, sky)~~ done; auto-exposure (the physically based sky makes shaded sides dark at
   exposure 1) ~~done~~; ~~a small frame graph~~ done; node animation from the controller tracks;
   Phase 2 (world) started: ~~coordinates, terrain, coastlines~~, ~~astronomy~~ done; ocean.
7. Vertical slice (Phase 3 start, `documentation/simulation.md`): one VIIC, one merchant,
   torpedoes, played in the `opensh` executable. ~~done~~
8. Phase 3 remainder: the original-art HUD and station screens on `opensh-ui`; career and
   front-end menus; campaign patrols from `opensh-campaign`; aircraft; deck gun and flak;
   convoys with escorts; harbours.
