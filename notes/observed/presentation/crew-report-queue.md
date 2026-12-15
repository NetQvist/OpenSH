# Crew reports that wait: per-officer lists, priority and timeout

| | |
|-|-|
| **Provenance** | The observer, 2026-12-15 (account in words of play of the original stock game); checked against the data: `data/Cfg/Message_CH`, `_NA`, `_WE`, `_RA`, `_SO`, `_WA` `.cfg` of all three sets (`notes/content/rules/misc.md`). |
| **Confidence** | Likely (the observer's account). The data check is Confirmed (bytes of stock, OAE and GWX; `real_report_queue_reads_every_message_file`). |
| **Code** | `opensh_audio::speaker::SpeechQueue`, `opensh_audio::speech::MessageTable`, `opensh_gamesound::speech::Report::priority`, `audio.rs` (`set_game_time`). |

## The observer's account (2026-12-15)
1. A crew report that can't be said yet waits, but not forever.
2. Each officer has his own waiting list, built from his message file.
3. Each report has a `Priority` (lower = more urgent, goes first) and a `Timeout` in game
   minutes; a report still waiting past it is dropped silently.
4. A chosen report's voice pieces play in order without being cut up.
5. The age is measured in real game minutes (the game's clock, so time compression ages
   reports as fast as the game runs).

This replaces the earlier reading of the account of 2026-12-14 ("no queue",
`ambience-music-speech.md` item 5) and of `Timeout` as seconds.

## What the data says
All six files are present in every set; every entry has `MsgId`, `Priority` and `Timeout`.

| Set | Entries | Timeouts (game minutes) | Priorities |
|-----|---------|-------------------------|------------|
| stock | 34 | 20; 5 for three weapons-officer tube messages | 1–10 |
| OAE | 32 | 20; 30 for five weapons-officer messages; 5 for three | 1–10 |
| GWX | 32 | as OAE | 1–10 |

The packs differ from stock in 14 entries each (priority or timeout): all 12 of the weapons
officer's, one of the navigator's and one of the watch officer's; their chief engineer's
file lacks stock's entries 4 and 5 (heavy flooding, flooding). OpenSH reads the values; none are copied into the code.

## Reading in OpenSH
One waiting list per officer, in priority then age order; the timeout × 60 game seconds on
the simulation's clock; an utterance's voice lines played whole and in order. Our choices
where neither the data nor the account gives a value: at most 4 reports per officer (the
least urgent, then the oldest, dropped on overflow); a report already waiting with the same
first voice line merged into it (newer words, the more urgent priority, the earlier place,
age from the newer); our own defaults for lines no message lists (`documentation/audio.md`,
"Crew speech"); the lists not saved. Interruption of chatter by a priority 1 alarm call is
kept (an interrupted utterance is dropped whole, never split).
