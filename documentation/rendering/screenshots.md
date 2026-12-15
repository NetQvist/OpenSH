# Rendering: headless screenshots

## Screenshots (headless)

```
cd src
cargo run -p opensh-viewer -- --demo --screenshot ../tools/local/render/demo.png --width 1280 --height 720
cargo run -p opensh-viewer -- --demo --screenshot ../tools/local/render/demo.jpg --yaw 20 --pitch 28 [--distance 9]
cargo run -p opensh-viewer -- --demo                       # window (F1 lists every control)
cargo run --release -p opensh-viewer -- --data ../assets/stock   # window: demo + model search open
cargo run -p opensh-viewer -- --demo --exit-after-frames 60   # window smoke test
# a unit from data (equipment mounted from its .eqp; --date YYYYMMDD, --loadout NAME):
cargo run --release -p opensh-viewer -- --data ../assets/stock --unit data/Submarine/<unit>/<unit>.dat --date 19410601 --yaw 35 --pitch 12 --screenshot ../tools/local/render/unit.png
# a coast: land, harbours and sea at a harbour or lat,lon (camera --distance metres away,
# from the most open water unless --bearing; --eye-height, --date YYYYMMDD for the season,
# --map writes a top-down check image of terrain, waterline, harbour pieces and camera):
cargo run --release -p opensh-viewer -- --data ../assets/stock --terrain --place Brest --screenshot ../tools/local/coast/brest.jpg --map ../tools/local/coast/brest_map.png
cargo run --release -p opensh-viewer -- --data ../assets/stock --terrain --at 60.39,5.32 --distance 12000 --eye-height 30 --screenshot ../tools/local/coast/fjord.jpg
```

**Window controls** (full list on F1, source `opensh-viewer/src/ui.rs` `CONTROLS`): orbit
camera (left drag, wheel zoom) and a first-person fly camera (`Tab`/`F`; hold a mouse button
to look, `WASD` move, `E`/`Q` up/down, `Shift`/`Alt` faster/slower, wheel = speed, movement
in m/s independent of frame rate). `Ctrl+F` or `/` opens the model search: every `.dat` in
the data roots, case-insensitive substring match on all typed words, `Enter` swaps the model
in. The load runs on a worker thread (`opensh-app/src/worker.rs`, ADR 0010: one observer
thread for the loader and its asset cache, which is reused across loads); the window stays
responsive, the result arrives as a winit user event and is uploaded on the main thread, and
a newer choice supersedes one still loading. `--unit` at start still loads before the window
opens. `--fly` starts in fly mode,
`--show-controls` opens the list (also drawn into `--screenshot` images).

**Light** (viewer `light.rs`): the viewer ignores a scene's own lighting and uses
`Lighting::daylight` for its sun. Flags: `--sun-azimuth` (default 150°) and `--sun-elevation`
(default 40°; negative for twilight), `--sun-radius` (apparent disc radius in degrees),
`--no-sky` (flat background, same daylight), `--exposure` (multiplier on top of the
auto-exposure; the whole exposure with `--manual-exposure`), `--manual-exposure` (no
metering), `--exposure-comp <EV>` (auto-exposure compensation), `--bloom` (strength, 0 = off),
`--shadows N` (cascades, 0 = off), `--shadow-resolution`, `--shadow-distance`. Keys: `[`/`]`
turn the sun by 15°, `-`/`=` lower/raise it by 5°, `B` sky or flat background, `H` shadows
on/off, `G` glare (bloom) on/off, `X` auto/manual exposure, `;`/`'` exposure compensation
-/+0.5 EV; the current state shows in the overlay. The window passes the real frame time
(capped at 0.1 s) as `delta_time` and keeps redrawing for 4 s after any camera, sun, exposure
or model change so the auto-exposure can adapt; a model swap calls `reset_exposure`. The
headless screenshot logs `read_exposure` after its second frame.

**At sea** (viewer `seascape.rs`, `hull.rs`): the model can be shown on the ocean with its
wake, funnel smoke, a fire and torpedo hits. Flags: `--ocean` (the sea; it replaces the
demo's ground plane), `--wind <m/s>` (default 5; waves, whitecaps, smoke drift),
`--wind-heading <deg>` (direction the wind blows towards, default 60), `--sea-seed` (default
1), `--wake` (under way: the model moves at `--speed <kn>`, default 10, and leaves a wake;
with a unit, the viewer reads the unit's wake strip from its `.val` (`wake_data.rs`, logged)
and hands the foam frames its `LayerAnimation` names, with its layers' sizes, rates and drift, to the renderer (`opensh_app::foam::WakeFoam::apply`); `--procedural-foam`
keeps the procedural pattern),
`--smoke`, `--fire`, `--hit <s>` (a torpedo hit at that clock time on the hull side facing
the camera; repeatable), `--charge <m>` (a depth charge set to that depth going off at clock 0,
40 m off the hull's side facing the camera, with the data's effects; `--own-effects` draws
OpenSH's own for this and `--gunfire`), `--time <s>` (the sea and effects clock: the moment a screenshot
shows, the window's start). Keys: `O` sea, `1`/`2` wind −/+1 m/s, `K` under way, `3`/`4`
speed −/+1 kn, `L` smoke, `V` fire, `Y` torpedo hit now, `T` pause the clock; the state
shows in the status bar. Without these flags and keys nothing changes (the default demo
and unit screenshots are byte-identical to before).
- *Frame*: the model stays at the origin heading north (−Z, the bow direction of the
  models); the ocean's world origin moves under it at the ship's speed, so waves and the
  world-anchored wake foam pass along the hull. Smoke gets zero source velocity and the
  relative wind `w − v`, which gives exactly the world-frame plume seen from the ship;
  hit effects drift aft at the ship's speed.
- *Waterline*: ship models are built with the waterline at y = 0 (`notes/formats/dat/unit-assembly.md`;
  a merchant's wake node sits at y = 0 too). The hull rides the waves cosmetically: heave =
  mean wave height over the waterplane (9 × 3 samples), pitch and roll = least-squares
  slopes along and across it (roll halved). No hydrodynamics.
- *Anchors*: funnels by node name — mount points `…dummy_funnel…`, else nodes whose last
  `_` word is `Cos`, `Cosh` or `cos` + digits (found by listing stock ship nodes); none
  found: above the hull centre. `opensh_assets::Model::funnels()` now gives the exact
  funnels from the unit's `obj_Funnel` controllers (node, outlet at the top of the funnel's
  geometry, smoke effect name); the viewer still uses the name rule. The fire burns a quarter length forward of the centre
  at the deck height found by a vertical ray cast through the model's triangles. A hit is a
  `WaterColumn` on the wave surface beside the hull (0.15 L aft of the centre) plus an
  `Explosion` 5 m above it.
- *Grids*: headless evaluates synchronously at `--time` (stills are reproducible to the
  byte); the window uses the shared `opensh_app::sea::SeaWorker` thread, started when the
  sea is first shown, and keeps redrawing while anything at sea is shown and the clock runs.
- *Cost* (RTX 4090, 1280×720, a 150 m merchant): wave grids 16–23 ms synchronous per still
  (worker thread in the window), `set_ocean` ≈ 2 ms per frame, ship motion and effects
  input < 0.1 ms; 300 window frames with sea, wake, smoke, fire and a hit ran in under
  3 s including start-up.
- *Known*: at winds of 2 m/s and less the ocean shows large foam blotches over much of the
  surface (renderer whitecap threshold; 3 m/s and above look right).
