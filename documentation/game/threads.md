# Game: threads

## Threads (ADR 0010)

- **Simulation thread** (`sim_thread.rs`) owns the `SimState`. It computes the ticks due
  from the wall time since an anchor (20 Hz × compression; re-anchored on every compression
  or pause change, so ticks never drift), runs them in batches of at most 2048 ticks, and
  publishes an `Arc<Snapshot>` plus the events since the last publish taken, the combat
  tables, the compression and the achieved rate. A unit's name, class and model are shared
  text (`Arc<str>`) that a `SnapshotCache` keeps between publishes, so a publish copies only
  the per-tick data. If it falls behind by more than one batch the backlog is dropped and
  the HUD shows the lower achieved rate ("running x…") instead of stalling (ADR 0010,
  "budget, not breakage"). Between batches it sleeps on the order channel (at least 4 ms),
  so an order applies at the next tick.
- **Hand-over** (`sim_thread::Mailbox`): one slot, not a queue. A batch publishes only
  when the frame took the last publish, so snapshots, combat tables and debriefings are
  built at most at the display rate; the batch's events wait on the thread until then. A
  pause, compression or attention change publishes at once (once per change): a publish
  still in the slot is merged into it (its events first, its gun reports kept, the rest
  replaced), so the frame gets every event exactly once and in order. The debriefing
  (`Published::mission`) is rebuilt only when `Debriefing::revision` changes (objectives,
  kills, the end, the crews); the game puts the time played up to its shown tick
  (`Game::debriefing`, `Debriefing::at`). A minimised window gets no redraws: the shell
  still drains every 100 ms (`window/shell/mod.rs`, `about_to_wait`), and if nothing drains
  the thread stops running ticks once 65,536 events wait (`MAX_WAITING_EVENTS`; it still
  answers orders, saves and quit), so memory stays at one publish plus those events.
- **Main thread** (`window/`): winit events, input → `Order`s and career requests
  (`SimControl::Patrol`, from the board's `BoardReader::request`) over the channel, takes
  the mailbox each frame and renders. Orders and requests given while paused apply when
  time runs again; a request is carried out after the tick its orders apply at
  (`PatrolStreamer::after_tick`), so it lands at a tick like any order.
- **Game rules on the thread**: the data set's compression limits are the game's
  (`profile::CompressionLimits`); where one changes the simulation, the thread gives an
  order (the GWX fatigue rule: `Command::HoldFatigue` when the compression crosses the
  data's `3DRender`). The simulation itself never reads the compression. The game's
  `compression_watch` reads the state between ticks (land near, the boat hunted).
- **Interpolation** (`interp.rs`): a display clock gives the simulation time shown each
  frame; poses are interpolated (positions linearly in `f64`, angles the short way round)
  between the two held snapshots around it. The clock advances by the frame's wall time ×
  the published rate (`effective`; 0 paused), 10 % faster or up to 50 % slower to stay a
  delay behind the snapshots' timeline (the upper envelope of `tick time − rate × arrival`,
  since snapshots can arrive late but never early): one mean publish interval plus the
  worst recent lateness (decaying over 30 s), at most 0.3 s. It never goes back or steps
  (except forward after a 0.5 s stall, or a new state), never passes the newest snapshot
  (no extrapolation). Poses, the sea, effects, propellers and sound all use it
  (`documentation/architecture.md`, "Display time").
- **Headless** runs (`headless.rs`, `session.rs`) step the same `opensh_sim::step` directly
  on the calling thread: deterministic for a given seed and script.

Time compression levels: ×1, 2, 4, 8, 16, 32, 64, 128, 256, 512, 1024 (the original's range,
`notes/manual/player-interface.md`). As in the original, values above ×32 can be set only
while the navigation map (F5) is open; leaving it drops a higher compression to ×32 (window
mode, `window/sim_link.rs`). The ×32 and ×1024 limits are the data set's `3DRender` and `Maximum`
where it has them ("Data profile").

**Event-driven slow-down** (ADR 0010): the simulation decides, the game applies. Each tick
can end with `SimEventKind::Attention` events (enemy contact, damage, explosions or torpedo
launches nearby, the player's torpedo hitting, a sinking, a depth order reached; reasons and
limits in `simulation/attention.md`, "Attention"), each with the highest compression it allows. The
simulation thread checks every tick of a batch with the data set's limits
(`profile::CompressionLimits::limit`: the data's `EnemyDetected`, `AirEnemyDetected` and
`CriticalDamage` for those situations, else the simulation's own); when the limit is below the current compression it drops to it at once, ends the batch and publishes
(the HUD and the window take the new compression from the publication). Raising it again is
the player's choice. Headless runs have no compression, so nothing changes there.
Attention events are not written to the event log (the matching report, e.g. the sighting,
already is).
