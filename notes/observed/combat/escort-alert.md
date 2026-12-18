# Escorts at a mission's start: no pinging until alerted

| | |
|-|-|
| **Status** | Likely (one report) |
| **Provenance** | user observation (2026-12-13): the observer's report from play on the stock game (no screenshots); stock data. |

## What the original does

- At the start of the academy's convoy course (the stock Naval Academy's convoy attack:
  a small convoy with a Hunt-class destroyer and an armed trawler, the boat at periscope
  depth about 1.2 km from the destroyer, 3 kn), the escorts do **not** ping the boat and it
  is not detected at once.
- The escorts ping (the sonar man's "Enemy is pinging us") only once something has alerted
  them; until then the screen does not search with its active sonar.

## What OpenSH did and does

- Before the fix the convoy screen swept with its sonar from the first tick, so the boat was
  "pinged" 0.1 s into the course (the report, the ping sound, the crew's alarm, the tense
  music), although no sensor held it.
- Now a convoy's screen pings only once the convoy is alerted (one of its escorts hunts, or a
  torpedo hit within the data's lost-contact time); the alerting events and the alert's
  length are our choice (`documentation/simulation/escorts.md`, "Screen alert";
  `documentation/open-values.md`).
- Round 9 (twoteam/answers_round9_sensors.md sonarsurface AI 2.2 (A)): a ship pings only a
  boat she has a contact of (one of her sensors holds the boat, or she remembers her or took
  her from another unit), so a screen escort whose sonar alone would give the boat a reading
  does not ping until something has detected her. This agrees with the observation above.

## Still to observe

- Which events alert a convoy's escorts (a merchant's sighting, a periscope seen, a torpedo
  hit, a sound contact) and how long they keep pinging afterwards.
- From which range a stopped or creeping boat at periscope depth is heard by a screening
  escort.
