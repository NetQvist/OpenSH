# Mission lifetime (window)

The window (`opensh/src/window/`) has two scopes. **Window-wide** (`Shell`, `window/shell/`): the renderer
and its surface, the data (`Vfs`), the settings, the front end, the sound output
(`GameAudio`, with its loaded sounds and music playlists), the world data for the land
(`LandData`), the original HUD's loaded interface (kept between missions), the data
profile's limits and tuning, the performance overlay. **Per mission** (`Game`, held as
`Shell::game: Option<Game>`): everything else, created by `Game::new` at the start and
dropped on leaving: the simulation thread (stopped and joined on drop), the sea worker
thread, the interpolator, event log, radio and captain's log, maps and drawings, effects,
sinking and combat trackers, crews, interiors, the camera and station, time compression,
the event camera, the 3D world and land on the GPU. Nothing mission-scoped lives outside
`Game`, so nothing survives by accident. `Game` owns its parts by concern: `SimLink`
(`sim_link.rs`: simulation thread, interpolator, time compression, `--script`), `Scene3d`
(`scene.rs`: world, land, sky, sea, effects, ships, combat, crews, interiors, event camera;
the headless still drives the same scene, `game/rendering.md`, "One frame-assembly path"),
`HudLayer` (`hud_layer.rs`, `hud_ops.rs`: the HUD, its pages and logs) and `Input`
(`input.rs`, `keys.rs`: keys and pointer; a key press runs through the stage table
`KEY_STAGES`). `frame.rs` draws a frame, `stations.rs` switches stations, `lifecycle.rs`
starts, loads and releases a mission; the shell's saves, loading and menus are in
`shell/saves.rs`, `shell/loading.rs` and `shell/menu.rs`.

Every way out of a mission (Exit To Menu on the debriefing, also after the boat's loss;
another mission started from the menu; the career patrol over; a failed load; closing
the window) goes through `Shell::leave_game`: `Game::release` frees the mission's GPU
resources and clears every per-frame renderer input (sea, weather, night sky, effects,
ships, combat, propellers, hull water, terrain, interior, secondary view, UI, overlay;
the auto-exposure forgets its adaptation), hands back the HUD with its state reset
(`GameHud::release`: a fresh `Hud` binding, no event camera window), and the sound's
`GameAudio::stop_mission` stops every mission sound, forgets its units, beds, voice
queue, music situation and boat state, and plays the menu track. Escape over a running
game only pauses it (`Game::pause_for_menu`; sound `enter_menu`). The test
`window::tests::mission_reset_tests::real_mission_reset_a_menu_b_equals_a_fresh_b` plays one
mission hard, goes to the menu, starts another and compares it with a fresh start.
