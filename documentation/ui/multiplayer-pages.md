# Multiplayer pages (`screens::frontend::net`)

`screens::frontend::net` drives the data's `Net …` pages with plain models and no knowledge of the network or the
simulation. The game keeps `FrontEndData::net` (`NetData`: one model per page), calls
`net::refresh(stack, ui)` after changing it (the page on top is entered again and shows the
model; typed text stays) and `net::open(stack, ui, NetPage::…)` to bring up a page the
network decides on (`Join` and `Room` first close the net pages above the join page);
`net::close` closes the net page on top. Every choice comes back as `Action::Net(NetAction)`:
`SetName`, `Create`, `Join { address, password }`, `ApplySettings(settings)` (host with
them), `Ready(bool)`, `Start`, `Kick(row)`, `PickBoat(row)`, `PickCrew(grade)`,
`Chat(line)`, `Leave`, `ConfirmCancelServer`, `ResultsDone`, `ContinueAsObserver`,
`ReturnToBase`, `ChatClosed`. Messages are `NetNotice`s worded by the data's strings
(`NetNotice::text`: Server closed, You were kicked, Wrong password, Too many players …);
OpenSH's own lines 90500–90505 only for the join page and the empty mission list.

The pages, with the same item ids, names and strings in stock, OAE and GWX:

| Page | Screen | What it does |
|------|--------|--------------|
| `Page Net Main` | `NetName` | MULTIPLAYER opens it. The `Player Name` group asks for the name first (box `Name`, `TextMaxLen=16`, focused; OK or Enter; Cancel and back return to the main menu); a name shorter than `NetNameModel::min_len` (at least 1) gets the data's "Invalid player name" in a message box. Then the group hides and LAN GAME shows; the online service's button stays hidden. |
| `Page Net Lobby` | `NetJoin` | The join page ("Available games"). No discovery: the sort row (`Sort by`, GameMode, Difficulty, Ping) gives way to the label "Host address", an address box (a copy of the name page's box at the first sort button's place, to the list's right edge, `TextMaxLen` 64, *ours*) and a status line (a copy of the label at the second sort button's height: the join notice, else a hint). The server list shows `NetJoinModel::recent` under "Hosts joined before"; a row fills the box. Join game or Enter sends `Join` (no blanks; the status says "Connecting to …"); Create game sends `Create` and opens the settings. |
| `Page Net Login` | `NetPassword` | Over the lobby's backdrop, opened by the game after a password refusal: OK or Enter joins the same address again with the password. |
| `Page Net SessionSettings` | `NetSessionSettings` | Server name, password, players (clamped to 1 … `max_players`), difficulty, game mode, in-game chat and the three Yes/No switches (U-boat choice, crew choice, unlimited torpedoes), edited in `SessionSettingsModel::draft`; a selector's values are its own `TextID<n>` strings and are read back by string id. Default restores `defaults`; OK opens the mission list (Normal) or the generated battle's page. |
| `Page Net GameSettings` | `NetMissions` | The missions of `SessionSettingsModel::missions` (the game lists `data/MultiMissions/<language>/`); the chosen one's description in the scroll text and its title on the line under it; the twin list over the mission list is hidden. With no missions (OAE) the description says to choose Generated. OK hosts (`ApplySettings`) and opens the room; back returns to the settings. |
| `Page Net Mission Settings` | `NetGenerated` | The eleven selectors (`GeneratedField`: year, month, time of day, sea, precipitation, target type and size, escort size and experience, air cover, range) with the data's values; `GeneratedChoices` keeps each pick and its text ("1941", "June", …). OK hosts and opens the room. |
| `Page Net Session` | `NetSession` | The session room. The players list becomes a table: five column lists over it (captain, U-boat, crew, ready, ping; cut at 0, 36, 62, 80, 90 % of its width, *ours*) under headings copied from the empty header line (data strings); a row click selects the row in every column. The rules panel (`Game Settings`) words `SessionRoomModel::settings` with the data's labels (difficulty, mode, players, chat, the switches, then the mission's title or the generated battle's summary line 3073 and the range) plus `rules`; on every machine, the host's and each joined player's, the session controller fills the mission's title and the generated battle's picks and texts from the session's settings (the texts from this page's selectors in the machine's own language, `../game/multiplayer.md`, The lobby). Chat window (newest lines in view) and box (Enter sends `Chat`; a bar becomes `/`). The U-boat list and the crew selector are greyed unless the session allows choosing. A joined player has Ready (lit while ready); the host has the `Master Actions` group (Kick the selected row; Start, which with someone not ready makes the status line say "Please wait for all players ready!"). The status line shows the notice, else the host's or the player's hint. Back: the host is asked "You are hosting this server. Cancel server?" (Yes: `ConfirmCancelServer`), a joined player leaves (`Leave`). |
| `Page Net Results` | `NetResults` | "WOLFPACK RESULTS": one row per sinking under the eight heading buttons (a column list under each, from its left edge to the next one's); a captain without a kill shows "No sinking". A heading click sorts by its column (numbers largest first; again: the other way). RANKING switches to the ranking; back sends `ResultsDone`. |
| `Page Net Clasament` | `NetRanking` | Per captain: U-boat, total merchant tonnage, total warship tonnage, total renown, same table rules; DETAILED RESULTS switches back. |
| `Page Net Chat` | `NetChat` | In battle, full screen: the lines and the box (`TextMaxLen=63`, focused). While `NetChatModel::blocked` (submerged) nothing is sent and "Cannot send messages while underwater!" shows under the lines. Escape closes the page at once from the focused box (`Screen::escape_goes_back`) and, like Back, sends `ChatClosed`; Enter sends. |
| `Page Net Final` | `NetFinal` | After the boat's loss: Continue as an observer or Return to base; back does nothing. |
| `Group Net Status` | `NetStatus` | A sheet with one text: `NetData::status` (Synchronizing, Changing Files, the mission being generated, Leaving Server …). |

Not used: `Page Net Spectator` (no items: the observer uses the ordinary views) and the
online service's pages (`Page Net COM Main`, `Page Net COM Lobby`, `Group Net Com Status`).
Items OpenSH adds take ids free in all three sets (`net::join_ids`, `net::room_ids`,
`net::results_ids`) and are brought in front of the page's background. The password boxes
(`Page Net Login`, `Page Net SessionSettings`) draw one `*` per character
(`UiState::set_masked`; the text stays plain in the state): the data's items carry no mask
flag (the same keys and `TextFlags` as the other edit boxes in all three sets), so which boxes
mask is our choice. Unit tests on a synthetic layout:
`screens::frontend::net::tests`; on real data, one still per page and set in
`tools/local/net/<set>-NN-<page>.jpg` (the room twice: the host's, and a joined player's on a
generated battle with its summary in the rules panel):
`cargo test -p opensh-ui --release --test it real_ui_net -- --ignored --nocapture`.
