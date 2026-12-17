# 0025 — Multiplayer: host-led lockstep over direct TCP

**Status:** Accepted. Builds on 0010 (threads), 0016 (simulation core: orders, determinism)
and the replays (`game/replays.md`). Ends the deferral of multiplayer in `roadmap.md`.

**Context:** The original offers co-operative wolfpack play: up to eight captains against
AI convoys and task forces, one machine hosting, the rest joining, everyone in one battle
(`notes/observed/ui/multiplayer.md`). Its sessions were found by a local-network broadcast; we
connect by address instead. The simulation is deterministic and every input reaches it as a
tick-stamped order; a replay is already a start (a patrol save body) plus the orders of each
tick, checked by state hashes. A battle has hundreds of units with large per-unit state
(sensors, crews, damage), so streaming the state would cost far more than streaming orders.

**Decision:**
1. **Model: lockstep on orders, led by the host.** Every machine runs the whole simulation.
   The host's simulation thread is the clock: it applies every player's orders at its ticks
   and sends, after each batch, the tick it reached with the orders applied up to it
   (`Ticks`). A client's thread runs up to that tick and no further, applying the same orders
   at the same ticks (a live replay playback). Clients never step on their own.
2. **Transport: one TCP connection per client** (`TCP_NODELAY`), length-prefixed binary
   frames, `std::net` only, threads instead of an async runtime. Orders are a few bytes per
   tick, so no UDP channel is needed; one may be added later for chat-free pings.
   Connections are made to an address and port (default 47624 is *our choice*); there is
   no discovery broadcast and no online service.
3. **Crate `opensh-net`** (layer 0, std only): the frame codec, the message set, the
   session (host: accept, lobby, kick, lock, broadcast; client: connect, hello, receive) on
   background threads with channels to the game. It knows no simulation: orders travel as
   the replay's order text (`opensh_sim::order_text`), the start as save text.
4. **Joining:** a client's hello carries the protocol version, the build, the data profile,
   the mod layers and the data fingerprint (`replay::data_fingerprint`); the host refuses any
   difference (lockstep needs the same program and the same files), a wrong password, a full
   session or one already started.
5. **Start:** the host builds the battle (a multiplayer mission with the occupied seats, or a
   generated one), captures its first tick as a patrol save body (as a replay's start) and
   sends it with the mission text and each player's unit. Clients rebuild it as a loaded
   save. The session locks at the start.
6. **Seats:** a multiplayer mission's commander submarines (`[Unit 1]`…`[Unit 8]`,
   `Commander=1`) are seats in file order; seat *n* goes to the *n*-th player, an empty seat
   is not spawned. Every seated boat is a player boat: the simulation runs the player-only
   systems (crew, the detailed sensors, attention) for each of them, and a snapshot is
   captured for one of them (the machine's own).
7. **Orders from clients** go to the host, which checks that they command the sender's own
   boat and gives them to its thread like its own; they apply at the host's next tick.
8. **Time compression** is shared: each player asks for one; the host runs the lowest asked
   and the simulation's attention limits as in single play. Attention events on any seated
   boat (a launch, a contact, an attack) limit the shared rate for everyone, not only the
   host's boat. The host's pause pauses all.
   The host runs at most two wall seconds of game time ahead of the slowest client's
   acknowledged tick, so a slow machine slows the battle instead of falling behind.
9. **Desync:** the host sends its state hash every 600 ticks; a client that differs asks for
   a resync and the host sends a save body of a later tick, which the client loads in place.
   A client gone silent for 30 s is dropped; its boat stays in the battle, under no orders.
10. **Results** come from each machine's own simulation (it is the same state): the kills
    and tonnage per seated boat (`opensh_sim::credit`).

**Consequences:** the simulation must treat every player-flagged unit as a player boat
(no first-player shortcuts), and the sim's per-player systems must not depend on which
machine runs them. Mixed builds or operating systems are refused at the hello, since math
library results may differ; the hashes catch what slips through. Chat, ready states,
boat and crew choice live in the lobby messages; the session room and the results use the
data's own multiplayer pages.
