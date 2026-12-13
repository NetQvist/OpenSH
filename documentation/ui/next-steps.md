# 2D interface: next steps for the game

## Next steps for the game
- Show the front end before the 3D game (`ScreenStack` + `GpuUi`) and start missions from
  `Action::StartMission`; persist `Settings`.
- Replace the overlay HUD with `hud::Hud` (above) and render the optics into `view_area`.
- Pass `role: ""` for role-less log lines (not `"--"`); fill `HudModel.crew` and stop
  redrawing without the crew pages (or call `draw_except(&["Page barracks"])` once instead
  of drawing twice); call `tick(dt)`; handle `take_page_commands`; fill `recognition` from
  `recognition::load_book`; use `map_view` instead of the game's own map toolbar.
