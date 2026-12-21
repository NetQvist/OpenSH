# Diagnostics

## Performance overlay and log

The game's performance overlay and log (`opensh/src/perf.rs`; keys, flags and what it shows
in `game/performance-overlay.md`, "Performance overlay"):

- **Stage timers**: `perf::scope(Stage::…)` guards at the stage boundaries of the window
  frame (`window/frame.rs` and `window/scene.rs`, one line per stage); a guard charges the time since the last boundary
  to the running stage, so nested stages are exclusive and the stages add up to the CPU
  frame. Thread-local clock on the main thread; off, a guard is one relaxed atomic load.
- **Simulation thread**: `perf::sim_clock` / `sim_ticks` / `sim_snapshot` add the tick and
  snapshot times to atomics (`sim_thread.rs`), read by the panel four times a second.
- **Frames**: a fixed-capacity ring buffer (`perf::Ring`, 2048 frames) of per-frame samples
  (interval, CPU time, stages, the renderer's wait / encode / present times), summarized
  as mean / 95th percentile / worst (`perf::summarize`).
- **Renderer**: `FrameStats` (draw counts, `acquire_micros`, `cpu_micros`,
  `present_micros`), GPU pass times from timestamp queries (`Renderer::set_gpu_timing`,
  `gpu_times`; `rendering/gpu.md`, "GPU timing"), `gpu_memory`.
- **Memory**: private bytes and the heap by subsystem from `opensh-memtrack` (see
  `memory.md`), the HUD's GPU images (`GameHud::texture_bytes`).
- **Drawing**: the panel is drawn on the CPU with `OverlayCanvas` (8×8 font), uploaded as
  one interface texture and shown with `Renderer::set_ui_top` over whatever interface the
  screen sets (menus, HUD, interim HUD); `--perf-log` writes the same per frame as CSV.

## Crash and freeze reports

A windowed run writes reports into the `crash` folder next to the settings file
(`opensh/src/crash.rs`; never into the data or a game install; headless runs keep the plain
panic output). `main.rs` installs them before the window opens.

- **Crash report** (`crash-<UTC time>.txt`): the panic hook (`crash::install`) writes the
  build (version, debug or release, target), the data profile and mod layers, the running
  game's fidelity, the thread, the panic's message and place, the emergency save's
  outcome, the last log lines and a backtrace; then the default hook prints the panic as
  before. Without a settings folder the report goes to the error output.
- **Log ring**: `crash::RingLayer`, a log layer beside the error output with the same
  filter, keeps the last 200 lines (cut at 400 characters; both *ours*) as
  `LEVEL target: message key=value`.
- **Context**: the data profile and layers are set when a game starts to run
  (`window/shell/menu.rs`, `game_started`; before that the `--profile` flag, else "chosen
  from the data"), the fidelity when the game is made from its scenario (a loaded save's
  own).
- **Freeze report** (`freeze-<UTC time>.txt`): each game frame beats the heartbeat
  (`crash::frame_begun` in `window/frame.rs`, until the frame ends); a watchdog thread
  (`crash::start_watchdog`, once a second) writes the report when one frame has run for 15 s
  (*ours*, `crash::FREEZE_AFTER`), once per frozen frame (`crash::Watch`). Time without
  frames (the menus waiting for input, a minimized window, a load) is no freeze.
- **Emergency save**: both reports, and a lost graphics device (`rendering/gpu.md`, "Errors
  and device loss"), first write `emergency.patrol` in the saves folder
  through the simulation thread's capture, the same path as the pause menu's Save
  (`saves::emergency_save`, at most 3 s wait, *ours*): the simulation and the campaign
  traffic, without the window's parts (maps, log, notepad, view), which the failing main
  thread may hold half changed. None when the simulation thread is the one that failed,
  has stopped, or no game can be saved; the report says which. The saver is set when a game
  starts to run and cleared when it ends (`leave_game`), with the fidelity: a report from
  the menus after a game says there was no game to save and names the fidelity "none".
