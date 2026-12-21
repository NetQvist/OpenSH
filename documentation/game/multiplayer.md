# Multiplayer

Co-operative wolfpack battles between machines that connect directly by address. The network crate is `opensh-net`
(messages, frames over TCP, the host's session, the client's connection); the game's part is
`crates/opensh/src/net_game/` and `src/window/shell/net.rs`. The pages are the data's
(`documentation/ui/multiplayer-pages.md`).

## Model

One machine hosts, the others join it by address; there is no discovery. Every machine runs
the whole simulation; only the players' orders, the time compression and the state hashes
travel (lockstep on orders, the host leading). Nothing of the simulation is sent but the
start and a resync's save.

| Part | File | Content |
|------|------|---------|
| Lobby values | `net_game/lobby.rs` | The hello's checks, the boats to pick, the settings between the pages and the session, the room's rows, the chat rule |
| Battle | `net_game/battle.rs` | The data's multiplayer missions; building the battle (seats, realism, crews, weather, start save); rebuilding it on every machine |
| Lockstep | `net_game/lockstep.rs` | Leading and following on the simulation thread (`sim_thread`, `ReplayMode::Net`) |
| Pump | `net_game/pump.rs` | One thread per machine between the session and the simulation thread |
| Results | `net_game/results.rs` | WOLFPACK RESULTS and RANKING from the state |
| Headless | `net_game/headless.rs` | Battles without the window (`--host`, `--join`), the tests' machines |
| Window | `net_game/controller.rs` (the battle part: `controller/in_battle.rs`), `window/shell/net.rs` | The pages' actions, the lobby's news, the battle's load, chat, the boat's loss, the results |

## Joining

The player names themselves, then joins by address (`host[:port]`, IPv6 in brackets; the
port defaults to 47624, *our choice*, `opensh_net::DEFAULT_PORT`) or creates a game. Create
game listens on all interfaces on `--port` (default the same). Joining runs on a worker
thread (the connection and the wait of up to 5 s for the host's answer, *our choice*:
`controller::JOIN_TIMEOUT`): the window keeps drawing, the join page says "Connecting to ..."
and the answer arrives at a later frame as the controller's news (the room, the password
question, or the refusal). A host that takes the connection and never answers ends the wait
after those 5 s with the data's "Cannot join to session".

The hello carries the protocol version (`opensh_net::PROTOCOL_VERSION`, 2: the session
settings carry the game rules), the build (the package version, the target, and
`no-land` when the world's sea floor is left out: `--no-land` changes the simulation), the
data profile and its layers, and the data's fingerprint (`replay::data_fingerprint`). The
host refuses any difference ("Wrong game version"), a wrong password, a full or a started
session; the join page shows why. A client whose host closes or kicks it, or whose
connection breaks, is back on the join page with the reason.

## The lobby

The host's settings pages choose the battle: Normal plays a multiplayer mission of the
language's folder, Generated a battle from the generator's choices
(`opensh_campaign::generated`). The missions are the folders under the
`[MultiMissions]` entry of `data/Cfg/Localization.cfg` for the text language (its
position in `opensh_formats::language::CODES`), else the first entry (English), else
`data/MultiMissions/English`; one mission per folder, its seats the commander submarines
(`opensh_sim::mission::seats`). A set without multiplayer missions offers the generated
battle only.

The session room lists the players (host first, in join order), their boat, crew grade,
readiness and round trip. With "Allow U-Boat Selection" a player picks a class from the
data's boat list (`Basic.cfg`, each unit class once); with "Allow Crew Selection" a crew
grade. The host enforces both: a choice the settings do not allow is ignored at the start.
Start works only when every client is ready ("Please wait for all players ready!").
A client's own Ready, boat and crew show in its room at once (the host's lobby message
confirms them); a new room starts without the last one's status line.

Every machine's room shows the battle's line from the session's settings
(`controller::mission_line`): a multiplayer mission's title in the machine's own text
language, looked up by the session's folder name (the name itself where the machine's list
lacks the mission or its title is empty, never an empty line); a generated battle's summary
(the data's line 3073, the range) worded from the host's choices with the rows of the data's
"Page Net Mission Settings" selectors in the machine's language (`lobby::generated_rows`,
`lobby::generated_ui`, read once per controller), on the host and on every client alike.

### Game rules

Every setting that changes the battle's outcome is the host's and travels in the session
settings of every welcome and lobby message (`opensh_net::SessionSettings`): the difficulty
(the realism preset) and the game rules (`opensh_net::GameRules`): the fidelity profile, the
escort doctrine, the switches set apart from the profile (OpenSH's extras and the data set's
pack options) and the tunable overrides, by name (`simulation/fidelity.md`,
`simulation/tuning.md`, "Tunables"). A window host's rules are its settings' `[Fidelity]`
(`game/settings.md`, "Game rules"; `net_game::lobby::settings_rules`) with no tunable
overrides; changed in the options while it hosts, the lobby takes them at once
(`NetGame::set_rules`, every client told). A headless host's are its flags' (`--fidelity`,
`--escorts`, `--switch`, `--tune`; `lobby::args_rules`). The session room's rules panel lists
them after the session's settings: the profile, the escorts, each switch set and the tunable
overrides (`lobby::rules_lines`, OpenSH's own lines in the text language). A rule this build
does not know (another build's switch, a value out of a tunable's bounds) refuses the start
(`lobby::outcome_of`). The clients never apply their own settings' rules: the start save
carries the host's (below).

## The start

Start locks the session and counts down 3 s (*our choice*: `LOCK_SECONDS`; the clients see
"Synchronizing"). The host then builds the battle on a worker thread (the room shows the data's "Synchronizing",
or "Generating" for a generated battle, and the window keeps drawing; the controller takes
the built battle at a later frame, sends the start and loads it; a client's rebuild of the
host's start runs on a worker too, the room showing "Changing Files"):

1. The mission text: the chosen mission, or the generated battle for the number of players
   (its first player's class, else the first class of the boat list the generator takes),
   composed as the session's game rules say (`generated::Composition::of`: the search, or the
   preset under the extra `generated_mission_preset`; `../campaign/generated.md`).
2. The seats: player *n* (lobby order, host first) takes seat *n* with their class
   (`seats::apply_seats`).
3. The scenario loaded seated with the session's seed: every commander submarine a crewed
   player boat.
4. The difficulty's realism preset (the data's preset table, `menu::realism_model`) and the
   game rules: the fidelity setting and the tunable overrides (`battle::start_rules`).
5. Each player's crew grade where chosen (recruit, regular, veteran: rating 1 to 3,
   `crew::load_boat_crew`).
6. The start weather as a single mission draws it, with the sensors' visibility.
7. The first tick captured as a patrol save body.

No wait for the start lasts for ever (*ours*): the host's build gives up after 120 s
(`controller::START_WAIT`, the headless lobby's `LOBBY_WAIT`), closes the session for all and
shows why on its join page; a client's rebuild gives up after the same time, and a client
that has seen the lock and no start within 240 s (`CLIENT_START_WAIT`, so the host's own
build gives up first and says so) is back on the join page with "Connection with server
lost". A worker that answers later has no one to take its answer.

The start message carries the seated mission text, the save, its tick and the seats
(player and unit). Every machine, the host too, rebuilds the scenario from the text
(`saves::Source::Multiplayer`) and restores the save into it, so all start from the same
state. Each machine's own boat is its seat's unit: the snapshots are taken for it
(`Snapshot::capture_for`), and its orders are its own boat's only.

Unlimited torpedoes is a session setting with no realism option behind it: the host sets
`WeaponsState::unlimited_torpedoes` before the start save is captured (`BattleSpec`), so every
machine restores it from the save. A player boat's fired torpedo goes back into its room's
store, so the reloads never run out (reload times unchanged); see
`documentation/simulation/weapons/torpedo-room.md`.

## Lockstep

The simulation thread runs with `ReplayMode::Net` (`threads.md`):

- **Lead** (the host): runs at the lowest compression any player asks for, at most
  2 s × 20 ticks × compression ahead of the slowest client's acknowledged tick (*our
  choice*: `LEAD_WINDOW_S`). Its own orders and the clients' (checked: a client may order
  only its own boat) are applied at the tick they reach the thread and recorded. After each
  batch, and when the compression or the pause changes, it sends the ticks run with their
  orders, the state hashes of the ticks that are multiples of 600 (`replay::HASH_EVERY`) and
  the compression.
- **Follow** (a client): runs exactly the ticks the host allowed, with the host's orders for
  each, as fast as it can; its own orders go to the host and come back at their tick. It
  acknowledges its tick every 250 ms (*our choice*: `ACK_EVERY`). On loopback the lead
  window never holds the host back at any compression up to ×256 (the tests); what slows a battle
  is the host's attention rules, as in single play, applied to every seated boat: an event on
  any player's boat limits the shared rate for all. Its pause and compression
  keys ask the host; the host's pause pauses all. The menus do not pause a battle.
- **Check**: a client compares its state hash with the host's at every hashed tick. At the
  first difference it asks for a resync and holds; the host captures its state at its
  current tick and sends the save; the client's pump rebuilds it (it reads data) in step,
  without what a loaded game re-makes (`net_game::battle::rebuild_resync`,
  `documentation/saves.md`, "Re-made at load"), and the thread takes the new state.
- **Waits end** (`lockstep::Barrier`, *ours*): the host held at its lead window by a client
  whose acknowledgement has not moved for 30 s (`BARRIER_WAIT`, the session's keep-alive,
  after which a silent client is dropped) runs on without waiting for it until it moves
  again, and its message log says so (OpenSH's own line 91990: "A player has sent nothing
  for 30 s: the battle goes on without waiting for them."). A client that has had no tick
  from a running host, or no answer to its resync, for 60 s (`FOLLOW_WAIT`, twice the host's
  wait, so a host held by another client runs on first) takes the session as lost: its
  battle stops at the last tick allowed and the message log says "Connection with server
  lost". Each such end counts in `NetStatus::timeouts`.

A player who leaves is told to everyone; their boat stays, under no orders, and the others
run on in step. When the host leaves, the session closes for all ("The server has quit.
Game over!"): every client runs the ticks the host allowed and its battle ends there
(`NetStatus::ended`), the clients equal at that tick.

## Robustness

What a peer sends can never hang, crash or reach outside the battle (`opensh-net`
`codec`, `game/fixes-saves-multiplayer.md`, "Multiplayer"):

- A frame's length word over 64 MiB (`codec::MAX_FRAME`) is refused by both readers; a
  string's length word past the message's end, a cut message, a bad tag or trailing bytes
  are a decode error that drops the connection.
- Every count in a message is checked against the bytes its items need at the least
  (a result line 41 bytes, a player 13, a seat 5, ...) before anything is allocated, and a
  list reserves room for at most 64 items (*ours*) before its items arrive.
- A chat line is cut to 1,024 bytes of UTF-8 at a character boundary
  (`opensh_net::MAX_CHAT_BYTES`, *ours*: many times the chat box's 63 characters) when it is
  sent and when it is read, so a line of any length (64 KB and more) is relayed cut.
- No peer names a file another machine writes: the session's mission is a folder name each
  machine only looks up in its own list of the data's multiplayer missions (a name that reads
  as a path picks nothing), the start carries the mission and the save as bytes, never as
  a path, and no message carries a file name: what a machine writes, it names itself (the
  lockstep records no replay).
- Joining runs on a worker thread; no wait in the lobby or the battle blocks the window
  (above).

## In battle

- Chat: `\` (*our choice*: the data binds no key; `\` is free in every set's key table)
  opens the chat page over the running battle; incoming lines go to the message log, each
  cut to 1,024 bytes (Robustness, above).
  Restricted chat (*our reading*): chat in the lobby and after the battle only; Free: in
  battle too. No string, tooltip or help line of the stock, OAE or GWX data says what
  Restricted limits (the only texts are the selector's Free / Restricted, 3063 / 3064, and
  its label In Game Chat, 3066, in every language), so the reading stays ours. Escape closes
  the page at once from the focused box (Enter sends). While the own boat is submerged the page says "Cannot send messages while
  underwater!".
- The own boat lost: the final page instead of the debriefing: continue as an observer, or
  return to base.
- A battle cannot be saved, and it records no replay.
- Guns with several barrels: on every machine each round's flash and drawn round leave the
  next barrel of the mount in turn, each from its own muzzle along its own bore
  (`world::guns::GunRig::muzzle`, presentation only). The turn counts the rounds a machine
  has drawn, so after a resync (which skips ticks on that machine) its barrels may be a
  round apart from the others'; the simulation's rounds are the same on all.

## Results

When a machine leaves the battle (Exit, return to base, the session gone) it builds WOLFPACK
RESULTS from its own state: per player, each kill (ship, type, tonnage, renown, allegiance
from the data's lines, the mission clock's time of the kill, `HH:MM`, the form of the
message log: the battle's start date and time plus the elapsed time) or "No sinking"; then RANKING (merchant and
warship tonnage and renown per captain, renown first). Back closes them to the join page.
Every machine builds the same tables (the states are equal).

## Headless

`--host [PORT] [--mp-mission NAME | --mp-generated] [--mp-players N] --seconds S` hosts a
battle, waits for N − 1 players (default 2 players), starts at once, runs S seconds of game
time and prints the end state's hashes; `--join ADDRESS --seconds S` joins and follows.
Both take `--script` for their own boat and `--compression`; `--mp-name` names the player.
The printed line (`multiplayer: tick … state hash … full hash …, N hashes checked, N out of
step, N resyncs`) is the same on every machine of a battle in step. The tests' machines
(`headless::Machine`) also chat (`Machine::chat`) and leave mid-battle (`Machine::leave`:
a client says Leave, the host closes the session for all).

## Tests

- Unit tests of the lobby values, the seats, order checking, the lead window, the results
  (the kill time on the mission clock, past midnight too); the game rules through the
  session and back, refused when unknown, and the rules panel's lines
  (`lobby.rs` `the_rules_go_through_the_session_and_back`); the rules in the start save a
  client restores (`battle.rs` `the_rules_reach_the_start_save_of_every_machine`); the lobby
  message's codec round-tripping every outcome-changing setting (`opensh-net` `codec.rs`
  `the_lobby_carries_every_outcome_changing_setting`).
- Robustness: `opensh-net` `codec.rs` `a_long_chat_line_is_cut_both_ways`,
  `a_bad_length_word_is_refused`, `a_count_is_checked_before_anything_is_allocated`,
  `bad_bytes_never_panic`; `lockstep.rs`
  `a_wait_for_the_others_times_out_once_and_ends_when_they_move`; `controller.rs`
  `the_waits_for_the_start_end_with_a_message`, `every_machine_has_a_mission_line`;
  `lobby.rs` `every_machine_words_the_generated_battle_from_the_session`; `battle.rs`
  `a_peers_mission_name_only_picks_from_this_machines_list`.
- `tests/it/real_multiplayer.rs` (ignored; stock data): a host and a client over loopback
  play a mission with two seats for 120 s at ×8, orders from both sides (a torpedo from the
  client); the hashes and the whole state are equal at the end and the client's turn shows
  on both machines. The client's torpedo launch drops the host to ×1 (the data's attention
  limit for a launch, as in single play) until both players ask for ×8 again; the battle's
  wall time stays within a quarter of what the compressions the host ran ask for. A
  disturbed client resyncs and ends in step. A generated battle by the preset at long range
  (`generated_mission_preset` on: the seats 25 km off; no escorts, no air cover: nothing asks
  for attention) runs at ×64 and ×256 without the host dropping
  below the asked compression, in step with no mismatch or resync; the pace reached is printed,
  not asserted, as it moves with the machine's load (alone on loopback: ×64.0 and ×252.0).
  Four machines play a generated battle by the search with every outcome-changing setting
  the host's (Realistic, unlimited torpedoes, OpenSH+ with the Hard escorts, a switch set
  apart, a tunable override) for a minute at ×8: one client is knocked out of step and
  resyncs, another sends a chat line of 100 KB that reaches every machine cut, and all four
  end with the same whole state and results. Four machines on the first stock mission with
  four seats stay in step. Of three machines, a client leaving mid-battle leaves the other
  two in step (both told, its boat kept); the host leaving ends both clients' battles at the
  same tick and state, with the session's end in their news.
- `tests/it/real_multiplayer_flow.rs` (ignored; stock data): the window's flow without a
  window. Two front ends on the data's pages, each with its `NetGame`, wired as
  `window/shell/net.rs` wires them (the pages' clicks give their `NetAction`s to the
  controller, its `Out`s open, refresh and close the pages): a wrong password refused on
  the join page, the room filling on both sides, the ready flag, lobby chat both ways, a
  client leaving, a host that never answers (joining returns at once and the page keeps
  saying it connects), the host cancelling ("Server closed" on the client's join page), a new
  session without the last one's notices, a kick; then a battle: Start before ready refused,
  the countdown, both sides loading with their seat boats ("Changing Files" on the client),
  the lockstep running, in-battle chat (Free), nothing sent while submerged, the client
  returning to base (the host told), the results and ranking pages on both sides. The
  silent host's join ends after `JOIN_TIMEOUT` with "Cannot join to session"; the client's
  room shows the host's mission line. `real_multiplayer_flow_generated_line_in_every_set`:
  the data's selector rows word every field of a generated battle in English and German in
  every set.

## Keys and the loading screen

The data's keyboard command files have two multiplayer commands, `Net_Final_page` (page
`0x54000000`) and `Net_Spectator_page` (`0x55000000`); no set binds a key to either and the
data has no chat command. Both are handled commands of the keymap (`KeyOp::NetFinalPage`,
`KeyOp::NetSpectatorPage`; the remapping page binds a key to them). In a battle
`Net_Final_page` opens the final page (Continue as an observer / Return to base) over the
running game; `Net_Spectator_page` does nothing, its page has no items and the observer
uses the ordinary views. Outside a battle both do nothing. Chat keeps OpenSH's own
Backslash (`net_game::controller::CHAT_KEY`).

The loading screen of a battle shows a line under the bar from the data's menu strings:
3247 "Synchronizing" (the default: the machines wait for each other's start), 3248
"Changing Files" (a client rebuilding the start save) or 3249 "Generating" (the host
building a generated battle). The controller gives Generating before the host's load of a
generated battle and Changing Files before a client's load; the shell takes the last `Out::Notice(Generating |
ChangingFiles)` of the batch that carries the `Out::Load`.

## Not built yet

- The window itself (its key, its loading and the game's end around the controller) is
  checked by building; the controller and the pages are tested without a window
  (`real_multiplayer_flow.rs`).
