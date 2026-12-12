# Crew screen (barracks) per boat type (as observed)

| | |
|-|-|
| **Status** | Confirmed (observed) for the counts below; interpretation marked "(our note)" |
| **Provenance** | User screenshots of the running original game (stock), 2026-12-12, 1024×768, one per boat: Type IIA (1 Sep 1939), Type VIIB (1 Sep 1939), Type IXC (1 Jan 1943), Type XXI (career start, a Sep 1939 date). Kept locally outside the repo, not in git. Counted 2026-12-12 from enlarged crops (`opensh-inspect crop`). |

## Layout of the screen
Header (boat name and type, and bars for officers, petty officers and sailors as `crew/slots`), the
boat's cutaway in the middle, compartment boxes above (bridge, flak, deck casing) and below (from
stern to bow), and the "crewman in base" list with the Enlist and Dismiss buttons at the bottom.
Each box shows an efficiency bar on top; empty places are dark silhouettes.

Every working compartment has **one large portrait seat** at the top left (the compartment's
leader: an officer or petty officer; empty = a large silhouette) and small places in rows. The
command room instead has three portrait posts labelled **CE**, **NO** and **WP** plus small
places; the radio/sonar room has two small places labelled **SONAR** and **RADIO** and no leader
seat. Flak and deck casing boxes have small places only. A compartment the boat lacks has no box.

## Places per compartment

Leader seat + small places (total in brackets). "–" = no box on the screen.

| Compartment | IIA 1939 | VIIB 1939 | IXC 1943 | XXI |
|---|---|---|---|---|
| bridge | 1 + 4 (5) | 1 + 4 (5) | 1 + 4 (5) | 1 + 4 (5) |
| flak | – (icon, no box) | 1 | 2 | – (icon, no box) |
| deck casing | – | 3 | 3 | – |
| command room | 3 posts + 3 (6) | 3 + 3 (6) | 3 + 3 (6) | 3 + 3 (6) |
| sonar / radio | 2 | 2 | 2 | 2 |
| diesel engines | 1 + 6 (7) | 1 + 8 (9) | 1 + 8 (9) | 1 + 10 (11) |
| electric engines | 1 + 6 (7) | 1 + 8 (9) | 1 + 8 (9) | 1 + 10 (11) |
| bow torpedo | 1 + 10 (11) | 1 + 14 (15) | 1 + 14 (15) | 1 + 12 (13) |
| bow quarters | 1 + 14 (15) | 1 + 16 (17) | 1 + 16 (17) | 1 + 16 (17) |
| stern quarters | 1 + 6 (7) | 1 + 8 (9) | 1 + 12 (13) | 1 + 16 (17) |
| stern torpedo | – | 1 + 6 (7) | 1 + 8 (9) | – |
| damage control team | not shown | not shown | not shown | not shown |

Header slot totals: IIA officers 4, petty officers 9, sailors 14; VIIB 5 / 16 / 30; IXC 5 / 19 / 32;
XXI 6 / 24 / 34.

## Interpretation (our note)
- The VIIB bow torpedo room (1 + 14 = 15) matches the manual's 15 for the Type VII.
- The layout file's crew page (`notes/content/rules-crew.md`) holds the **largest arrangement**:
  its marker counts (e.g. diesel 10, stern quarters 16) match the XXI and the largest boxes, and
  its `0x67000110..` series are the leader seats. The game evidently hides and moves places per
  boat type; how it decides that is not in the layout.
- Flak places follow the boat's fit (1 in a VIIB of 1939, 2 in an IXC of 1943); the IIA and XXI
  show the flak icon without a box.
- Small Roman type variants (VIIC vs VIIB, IXB vs IXC, IID vs IIA) were not observed and may differ.
