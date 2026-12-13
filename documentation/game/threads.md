# Game: threads

## Threads (ADR 0010)

- **Simulation thread** (`sim_thread.rs`) owns the `SimState`. It computes the ticks due
  from the wall time since an anchor (20 Hz × compression; re-anchored on every compression
  or pause change, so ticks never drift), runs them in batches of at most 2048 ticks, and
  publishes an `Arc<Snapshot>` plus the batch's events, the compression and the achieved
  rate. A unit's name, class and model are shared text (`Arc<str>`) that a
  `SnapshotCache` keeps between publishes, so a publish copies only the per-tick data. If it falls behind by more than one batch the backlog is dropped and the HUD shows
  the lower achieved rate ("running x…") instead of stalling (ADR 0010, "budget, not
  breakage"). Between batches it sleeps on the order channel (at least 4 ms, which caps
  the publish rate at high compression), so an order applies at the next tick.
- **Main thread** (`window/`): winit events, input → `Order`s over the channel, drains
  the published snapshots each frame and renders. Orders given while paused apply when
  time runs again.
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
