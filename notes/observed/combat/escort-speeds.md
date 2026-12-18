# Hunting escorts' speeds

| | |
|-|-|
| **Status** | Likely (reports) |
| **Provenance** | user observation (2026-12-13): the observer's reports from play on the stock game (no screenshots or timings); one older third-party video's message log (weak, ADR 0017); stock data. |

## The observer's reports (2026-12-13)

- "I feel like destroyers don't increase their speed at all properly to hunt you." (about
  OpenSH: a hunting destroyer should speed up.)
- "Destroyers hunting are not locked to convoy speed." An escort that leaves the screen to
  hunt takes its own speeds; it is not held to the convoy's speed or its station.
- "They would hunt until satisfied and then return to the convoy." A detached escort keeps
  at its hunt until it ends on its own terms (the contact lost long enough, or the boat
  believed destroyed), not at a distance from the convoy; then it goes back to its station.

## Supporting evidence

- The third-party video's sonar reports (`../reference/video1-message-log.md`, weak) class
  warships closing a dived boat as "Moving Fast" and "Moving Very Fast"; the data's speed
  classes for warships (`Contacts.cfg [ContactSpeeds] Warship`, stock 0.1, 8, 19, 35 kn)
  put "Moving Fast" at 19-35 kn. Escorts in the original run in at high speed.
- The data's own-speed terms of the sets (`Sim.cfg [Hydrophone]` and `[Sonar] Speed factor`,
  stock 15 and 20 kn; `Sensors.cfg` hydrophone speed factor 0.5) deafen a fast escort, so a
  hunter must slow down near the datum to listen and ping.

## What OpenSH did and does

- Before: the escort AI ordered 10 kt running to a datum (the stock Hunt-class destroyer is
  rated 29 kn), 5 kt near it and 15 kt on attack runs, all the way from any distance; the
  ship physics was not the limit. A destroyer of the academy's convoy course sent to a
  datum 4 km off made 8 kn after a minute and gave up after 4.5 minutes, 2.8 km short
  of the datum; back on patrol it crept up on its station at 4 kt over the convoy's speed.
  A convoy escort was also called back once 6 to 12 km (by date) from its station.
- Now (`documentation/simulation/escorts.md`, "Hunting speeds"): the escort runs to a
  distant datum and in from afar on an attack at Ahead Full of its own telegraph (27.3 kn,
  0.9 of rated within 47 s), slows to a listening speed taken from the data's own-speed
  terms near the datum (stock 5.1 kn), attacks at 15 kt; it hunts until its search time at
  the datum runs out or its boat is gone, with no leash to the convoy, and goes back to its
  station at 95 % of flank.

Conformance round (twoteam/ai_escorts_spec_two_team.md 3.8, 2.9, 3.4 (A), 2026-12-18): the
specification is used over the observer's rule of thumb (`instructions/sources.md`); the
observation stays as recorded above and goes to the analysis team. An attack now lasts at
most an hour, a search 20 minutes, and every hunt ends once its contact goes the data's
lost-contact time undetected, for every crew and year (no persistence by skill). Test
`escorts_give_up_a_lost_hunt_by_data_date_and_crew` (the boat lost 2.5 km off by day): before,
stock veteran 23.0 min in every year, a green crew 9.1 min, an elite crew with the packs'
30 min 83.4 min (fitted to "10–30 min, elite crews for hours"); now the attack ends at the
lost-contact time: 15.1 min in stock for every date and crew, 30.1 min with the packs' value. The hedgehog's "slows sharply" (before 5 kt for
15 s, our guess) is now the order 0.5 m/s less the present speed, astern, while the salvo is
out (4.5 (A)).

Round 9 (twoteam/answers_round9_tactics.md confA1 AI 3.5, 3.8, 4.5 (A)): the hour and the
20 minutes cap one plan, not the hunt; a plan that ends while the boat is remembered is
followed by a new one, and the hunt ends only once the contact goes the lost-contact time
undetected (stock 15 min, the packs 30 min). The analysis team's reading of the observer's
"elite crews for hours" is repeated regains, each restarting the clock; no crew term is
built, so the observation stays a question for the analysis team. The hedgehog brake now
lasts only while the salvo leaves the launcher (our flight law: about 3 s for the stock
launcher's figures), full astern, so the escort loses a few knots instead of nearly stopping
(before: braking for as long as a bomb of the salvo was in the water). Not re-measured here:
the escort runs of `real_asw` (left to the test run). The enemy's sensors also keep a catch
only 3 s now (answers_round9_sensors.md confA1 AI 2.8 / 2.9 (A); before eyes and radar 60 s,
the hydrophone 150 s), the hunt remembering the boat after that; how long an escort keeps
turning on a boat that dived out of sight is not observed.

## Still to observe

- Speeds of a hunting escort in the original by phase (the speed class in the sonar
  reports, or the map): running to a datum, searching, attacking, returning.
- How long an escort with a lost contact searches before going back, and its speed then.
