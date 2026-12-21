# Game: threads

## Threads

- **Simulation thread** (`sim_thread.rs`) owns the `SimState`. It computes the ticks due
  from the wall time since an anchor (20 Hz × compression; re-anchored on every compression
  or pause change, so ticks never drift), runs them in batches of at most 2048 ticks and at
  most 16.7 ms of wall time (`BATCH_BUDGET`, *ours*: a frame at 60 frames a second; a batch
  out of time ends and the next starts at once, after the orders that came in), and
  publishes an `Arc<Snapshot>` plus the events since the last publish taken, the combat
  tables, the compression and the achieved rate. The snapshot holds the units in play only
  (units taken out of the scenario leave it; their burning oil is its own list), found by
  id through an index, so a publish follows the units in play, not every unit a patrol ever
  streamed in. A unit's name, class and model are shared text (`Arc<str>`) that a
  `SnapshotCache` keeps between publishes, so a publish copies only the per-tick data; the
  cache also shares the id index while the units in play stay the same and keeps the views
  of released units still in play (spent torpedoes, wrecks at rest), which no longer change
  but for their burning oil, and copies them instead of building them again
  (`simulation/performance.md`, "Long patrols"). If it falls behind by more than one batch the backlog is dropped and
  the HUD shows the lower achieved rate instead of stalling: the compression readout shows
  the achieved rate (simulated seconds per wall second, measured over half a second) when
  it falls more than a tenth short of the level asked, never a rate the simulation does not
  reach (`opensh_hud::game_hud::compression_shown`; the text overlay's clock line names both,
  "running x…"). Between batches it sleeps on the order channel until the next
  tick is due (at least 4 ms, which keeps batches and publishes few at high compression), so
  an order applies at the next tick. A batch that ended behind its pacing (the next tick
  already due, or a backlog dropped) does not sleep: the next batch starts at once, the
  orders taken from the channel without waiting (publishes still wait for the frame).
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
- **Replays** (`sim_thread::ReplayMode`, `replays.md`): the thread records every game's
  start and each tick's orders and requests (those passed to the step, its own fatigue holds
  included) and writes the replay when it stops; a playback gives the recorded orders and
  requests at their ticks instead of the channel's (dropped), checks the state hashes and
  holds still (paused) at the recording's end.
- **Multiplayer** (`ReplayMode::Net`, `net_game::lockstep`, `multiplayer.md`): the host's
  thread *leads*: it runs the lowest compression the players ask for (its attention rules
  lower it as in single play), at most 2 s × the compression of game time (2 s of wall
  time) ahead of the slowest client's acknowledged tick, records each tick's orders and sends them with the state
  hashes after every batch. A client's thread *follows*: it runs exactly the ticks the host
  allowed with the host's orders, sends its own orders to the host instead of applying them,
  ignores its pause, acknowledges its tick every 250 ms and compares the hashes (a
  difference asks for a resync: the state is replaced by the host's). A pump thread per
  machine (`net_game::pump`) carries the session's messages to the thread; the rebuild of a
  resync's save happens there (it reads data), never on the simulation thread.
- **Main thread** (`window/`): winit events, input → `Order`s and career requests
  (`SimControl::Patrol`, from the board's `BoardReader::request`) over the channel, takes
  the mailbox each frame and renders. Orders and requests given while paused apply when
  time runs again; a request is carried out after the tick its orders apply at
  (`PatrolStreamer::after_tick`), so it lands at a tick like any order.
- **Frame watchdog** (`crash.rs`, a windowed run): wakes once a second and writes a freeze
  report (and an emergency save through the simulation thread's capture) when one game
  frame has run for 15 s (`diagnostics.md`, "Crash and freeze reports").
- **Game rules on the thread**: the data set's compression limits are the game's
  (`profile::CompressionLimits`); where one changes the simulation, the thread gives an
  order (the data sets' fatigue rule: `Command::HoldFatigue` when the compression crosses the
  data's `3DRender`). The simulation itself never reads the compression. The game's
  `compression_watch` reads the state between ticks and holds a ceiling while a situation
  lasts (land near, the boat hunted, contacts, damage going on, a worn-out crew;
  `simulation/attention.md`, "Game-side triggers"): a compression asked above it is held at
  it.
- **Interpolation** (`interp.rs`): a display clock gives the simulation time shown each
  frame; poses are interpolated (positions linearly in `f64`, angles the short way round)
  between the two held snapshots around it. The clock advances by the frame's wall time ×
  the published rate (`effective`; 0 paused), 10 % faster or up to 50 % slower to stay a
  delay behind the snapshots' timeline (the upper envelope of `tick time − rate × arrival`,
  since snapshots can arrive late but never early): one mean publish interval plus the
  worst recent lateness (decaying over 30 s), at most 0.3 s. It never goes back or steps
  (except forward after a 0.5 s stall, or a new state), never passes the newest snapshot
  (no extrapolation). Poses, the sea, effects, propellers and sound all use it
  (`game/display-time.md`).
- **Headless** runs (`headless.rs`, `session.rs`) step the same `opensh_sim::step` directly
  on the calling thread: deterministic for a given seed and script.

## Data on the simulation thread

Once the mission runs, the thread that ticks it reads no data file: a read there stalls
every tick behind the disk and a parse. `opensh_vfs::stats::watch_thread` marks the
simulation thread for its whole run and a headless run's ticks (`step` and the patrol's
`after_tick`); a `Vfs::read` on a marked thread is counted and named (a warning per file,
`stats::watched_reads`, per thread `stats::thread_watched_reads`; `OPENSH_VFS_TRACE` gives
its call stack). The simulation itself holds no `Vfs`; only a campaign patrol reads during
ticks: the traffic it streams in, the air cover's aircraft, the pack boats, the other
boats' kills (a class's tonnage) all load their classes' files (`.cfg`, `.sim`, `.eqp`,
`.sns`, `.zon`, `.dat`: about 300 reads in six hours off the Western Approaches, stock).

They are read ahead (`campaign::prefetch::ClassPrefetch`): a worker of the patrol reads
every catalogued class's `.cfg` at the start, and after every streaming update the
streamer asks it for the classes the next update may spawn: the campaign's groups within
1.25 × the leave radius at the next update's time, the aircraft of the
day's squadrons of the air bases and carriers (any of them may fly a strike), the
last report scan's friendly boats and the player's class. The worker reads each class's
unit-folder files into a `Vfs` `Preread` (the model `.dat` only for a submarine class not
loaded yet, whose load reads the whole model) and parses its `.dat`, `.zon` and `.sim` as the units'
readers share them (`opensh_assets::shared::unit_scene`), keeping them alive. The patrol's
`Vfs` answers reads of the held files from memory. A streaming update first waits until
every class asked for is read (at ×1 the worker is done a minute early; at high
compression the wait is what the read would have cost the thread). Classes not asked for
in 60 updates (a game hour) are let go. A restored patrol asks at once
(`saves.rs`). Deterministic: the bytes and parsed files are the data's, so a spawn gets
the same unit whether its class was read ahead or (a miss, flagged) on the thread.
Held in that run: 31 classes, 0.7 MB of files plus every `.cfg` and the parsed unit files.
The deck cargo table (`Sea/CargoDef.cfg`) is read with the patrol's catalogue at the start
(`UnitCatalog::cargo_def`).
A spawned unit reads nothing itself: a boat or ship's top for the aircraft (`asw::AswState::tops`)
comes from its held light scene, and the searchlights' lamp records (`LampLibrary`, a scan of
the library) are read once with the gun library, the first time a unit is fitted, and kept
in the state (`SearchlightState::lamps`, not saved), not left to a cache that drops them.
Coast defences are read ahead the same way: the worker builds its own `LandCatalog` and
reads a land class's `data/Land` folder (`.eqp`, `.sim`, `.zon` and the model `.dat`, which a
site's strength reads as bytes), and the damage zones table (`Zones.cfg`) at the start, so
`land::add_sites` of a land group entering reads nothing.
The debug mode's hot reload (`game/debug.md`, "Hot reload of the data") reads the changed
tables on a helper thread of its own (`hot reload read`, `sim_thread::data_changed`); the
simulation thread only applies them at a tick boundary; the data walk and the tuning run on
the window's watcher thread (`hot_reload::Watcher`).
**Streaming ahead** (`campaign::ahead::PlacementsAhead`): a streaming update (once a game
minute) used to place the campaign's groups for the next update's time on the ticking
thread, to know which classes to read ahead (the groups within 1.25 × the leave radius), and
every tenth update headquarters' report scan placed every group in its reach (GWX, 1942:
about 8 ms an update and 55 ms a scan). Both now run on a worker of the patrol: after an
update the streamer hands it the next update's time, the area of the entering groups and,
when the scan is due then, its reach (5 km wider: more than the boat's way in a minute); the
worker places the groups (`Campaign::spawns_in`, kept in the campaign's placement memo),
asks the class read-ahead for their classes and places the scan's groups. The next update
waits for it first, then for the class reads, and finds the placements kept. Deterministic:
a placement is a pure function of the entry, the time and the seed (`campaign/layers.md`,
"Streaming"), so the worker only moves where it is made; a group outside the areas placed
ahead is placed on the thread as before. The update keeps what needs the state (the groups
leaving and entering, spawning their units, the air cover, the scan's reports).

`real_campaign_slow_ticks_read_no_files` runs three patrols on every configured set (stock, OAE,
GWX): six hours off the Western Approaches, six along the Brittany coast (land sites met on
the packs' sets; stock has no land group there) and two in the Strait of Dover off the Kent
coast batteries (land sites met on all three sets: 8 on stock, 55 on each pack), and checks
that nothing is read on the ticking thread and that stock meets sites off Dover.

## Time compression

**Outcomes are the same at every compression level and every frame rate.** The simulation
always runs the same fixed 1/20 s tick; compression only changes how many ticks the thread
runs per wall second (and so how large its batches are), and the frame rate only changes
how often the frame takes the mailbox. Neither the compression nor the frame time reaches
the simulation: every game rule that depends on them reaches it as an order at a tick. An
attack, a hunt or a crossing played at ×1 at 30 frames a second and at ×1024 at 144 ends in
the same state, tick for tick, with the same seed and the same orders at the same ticks.
The one deliberate exception is the data sets' fatigue rule: above the data's `3DRender`
(×32) crew fatigue neither builds nor recovers (`simulation/attention.md`, "Attention"),
which the thread gives as `Command::HoldFatigue`, recorded with the other orders. When
something needs attention the compression drops, which changes only the pacing.

How it is tested (`sim_thread/tests.rs`): the same game runs through the thread's own
batches on a fake clock at ×1, ×8, ×128, ×1024 and the transit level ×4096, with the frame
taking the mailbox at 60, 144, 30, 60 and 60 frames a second and the thread waking up to
2 ms late after its waits, so the batches run 1, 1, about 10, about 80 to 120 and some 330
to 490 ticks each. The full state hash (every field
a patrol save holds) after the same tick count is identical at every compression, and again
when the game is saved, written to save text, loaded and run on at three points on the way.
`outcomes_do_not_depend_on_compression_or_frame_rate` runs a synthetic scenario (a boat
under orders and a merchant on a route, 3 game minutes, no data; a load also gives the
saved state back exactly); `real_threads_outcomes_do_not_depend_on_compression` (ignored,
real data) runs the built-in escort scenario on every configured set for 4 game minutes,
loading as the game does (`saves::parse`, `saves::rebuild`). Both run with limits that
never drop the compression and without the fatigue rule, so each run keeps the compression
it asked for; an attention cap of the simulation's own is raised again at once, as a player
would.

Time compression levels: ×1, 2, 4, 8, 16, 32, 64, 128, 256, 512, 1024 (the stock range),
then the transit levels ×2048, 4096 and 8192 (`COMPRESSION_LEVELS`; *ours*). Values above
×32 can be set only while the navigation map (F5) is open; leaving it drops a higher
compression to ×32 (window mode, `window/sim_link.rs`). The ×32 and ×1024 limits are the
data set's `3DRender` and `Maximum` where it has them ("Data profile").

**Transit levels.** With the extra `transit_compression` (`simulation/fidelity.md`; on in
OpenSH+) the control goes on above the data's `Maximum` up to ×8192
(`CompressionLimits::top`, `TRANSIT_MAXIMUM`), on the navigation map only
(`CompressionLimits::map_only`), and only while nothing calls for attention: no ceiling of
the compression watch holds and the boat's sensors hold no contact
(`compression_watch::CompressionWatch::transit_ceiling`, `simulation/attention.md`,
"Game-side triggers"). Otherwise the simulation thread holds the levels at the data's
`Maximum`; every attention event and every ceiling cuts a transit level exactly as it cuts
the data's levels, and nothing raises it again by itself. The simulation never reads the
switch: the window offers the levels from the loaded game's setting (a save's or a battle's
own) and the thread takes them only when the game's state has the switch on
(`SimControl::Limits`), so a window cannot raise past the data's `Maximum` in a game
without it. Without the switch the thread holds every compression at the data's `Maximum`.
In a battle the host's thread applies its own rule as at every level (the lowest level
asked runs; every machine runs the lobby's agreed setting). Where the simulation cannot
keep up (a convoy in sight, `simulation/performance.md`, "Transit compression"), the
batches run what fits their budget and the HUD shows the achieved rate.

**Event-driven slow-down**: the simulation decides, the game applies. Each tick
can end with `SimEventKind::Attention` events (enemy contact, damage, explosions or torpedo
launches nearby, the player's torpedo hitting, a sinking, a depth order reached; reasons and
limits in `simulation/attention.md`, "Attention"), each with the highest compression it allows. The
simulation thread checks every tick of a batch with the data set's limits
(`profile::CompressionLimits::limit`: the data's `EnemyDetected`, `AirEnemyDetected` (a cut once per new contact) and
`CriticalDamage` for those situations, else the simulation's own); when the limit is below the current compression it drops to it at once, ends the batch and publishes
(the HUD and the window take the new compression from the publication). Raising it again is
the player's choice. Headless runs have no compression, so nothing changes there.
Attention events are not written to the event log (the matching report, e.g. the sighting,
already is).
