# Multiplayer: the observer's account

| | |
|-|-|
| **Status** | Likely (an account, no figures); the network behaviour is the observer's impression |
| **Provenance** | user observation (2026-12-17): the observer's account from play of the original (no screenshots); the mission folders checked in the data sets. |

## What it is

Co-operative wolfpack play: up to eight captains, each in a submarine, against AI convoys
and task forces. One machine hosts, the others join, and all share one battle. The online
path (a log-in service, at most four players) is long gone; the working path is the local
network game, which players use across the internet over a virtual local network.

## Finding a game

- MULTIPLAYER on the main menu asks for the player's name, then offers the local network
  game or the online service.
- The local lobby ("Available games") lists up to ten sessions, sortable by settings,
  difficulty or ping, with Create game and Join game. Sessions are found by a broadcast on
  the local network; no address is typed.

## The host's settings (Session Settings page)

- Server name, password, number of players (1 to 8 on the local network; the online
  service allowed 4).
- Difficulty: EASY, NORMAL, HARD, REALISTIC.
- Game mode: Normal (a scripted multiplayer mission) or Generated.
- In-game chat: Restricted or Free.
- Allow submarine selection, allow crew selection, unlimited torpedoes: Yes or No each.

## The session room

- Player list, a chat box, a submarine list, a crew grade (recruit, regular, veteran) and a
  panel with the rules.
- Everyone presses Ready; the host's button is Start, and the host can kick players.
- A host who leaves is asked whether to cancel the server; the others are told the server
  closed.
- About half a minute before the start the session seems to lock and take no new players.

## Where the battles come from

- Normal mode lists the folders of `data/MultiMissions/<language>/`; the language folder
  comes from the `[MultiMissions]` key of `data/Cfg/Localization.cfg`, English as the
  fallback.
- In the data sets (checked): stock has four missions (English and German folders); GWX
  has 41 (the stock four plus its own); OAE's English folder is empty, so OAE offers
  Generated battles only unless other missions are supplied.
- A multiplayer mission is an ordinary mission file with seats for the players: after the
  AI groups come `[Unit 1]` to `[Unit 8]`, eight submarines with `Commander=1`, each with
  its own start position and first waypoint (checked in the stock files). With submarine
  selection allowed, each player can change the class of their seat's boat.
- Generated mode builds the battle from: start year and month (the battle falls within six
  months of it), time of day (5–9, 9–18, 18–22, 22–9), sea state and precipitation, target
  type and size, escort size and experience, air cover, range to the enemy.

## During the battle

- Loading shows "Synchronizing" and "Changing Files": the host seems to send the mission
  and settings files to the clients so all load the same battle.
- One shared world: every boat, ship, torpedo and shell has its own network identity, kept
  up to date by a steady stream of small updates; a reliable and a fast channel seem to be
  used (the observer's impression).
- Time compression appears shared (current and maximum are exchanged); who sets it was not
  seen.
- Chat is full-screen during the battle, but not while submerged ("Cannot send messages
  while underwater!").
- After the player's boat is lost, or when done: continue as an observer (the ordinary
  views) or return to base.

## Results

- "WOLFPACK RESULTS": each captain with boat, ships sunk, ship type, tonnage, renown,
  allegiance and time.
- A RANKING page totals merchant tonnage, warship tonnage and renown per captain.
- The session seems to wait for every machine's results before it closes.

## OpenSH (our note)

OpenSH connects by address instead of the broadcast, runs one deterministic simulation on
every machine in lockstep on the players' orders (ADR 0025), and keeps the pages, seats,
modes, shared compression, ready/start handshake, observers and the submerged chat block.
