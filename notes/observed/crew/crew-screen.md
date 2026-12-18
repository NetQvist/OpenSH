# Crew screen (barracks) per boat type (as observed)

| | |
|-|-|
| **Status** | Confirmed (observed) for the counts below; interpretation marked "(our note)" |
| **Provenance** | User screenshots of the running original game (stock), 2026-12-12, 1024×768, one per boat: Type IIA (1 Sep 1939), Type VIIB (1 Sep 1939), Type IXC (1 Jan 1943), Type XXI (career start, a Sep 1939 date). Kept locally outside the repo, not in git. Counted 2026-12-12 from enlarged crops (`opensh-inspect crop`). The last section: the observer's crew screens of all eight stock boats at sea, 2026-12-15. |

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

## Men per compartment at career start (an agent playing the original stock game)
The same four barracks pages counted man by man (officers / petty officers / sailors; the
petty officers in brown, the sailors in grey; leader seats count), observed by an agent
playing the original stock game (2026-12-12; the IIA also on the career run's barracks page
of that day); counted 2026-12-13 from enlarged crops. Empty rooms are left out.

| Compartment | IIA 1939 | VIIB 1939 | IXC 1943 | XXI |
|---|---|---|---|---|
| bridge | 1 / 1 / 3 | 1 / 1 / 3 | 1 / 1 / 3 | 1 / 1 / 3 |
| sonar / radio | 0 / 1 / 1 | 0 / 0 / 2 | 0 / 2 / 0 | 0 / 1 / 1 |
| command room | 3 / 0 / 3 | 3 / 0 / 3 | 3 / 0 / 3 | 3 / 0 / 3 |
| diesel engines | 0 / 2 / 3 | 0 / 4 / 4 | 1 / 4 / 4 (officer in the leader seat) | 0 / 4 / 4 |
| bow torpedo | 0 / 2 / 3 | 0 / 4 / 6 | 0 / 6 / 8 | 0 / 4 / 6 |
| bow quarters | – | 0 / 1 / 4 | 0 / 3 / 9 (two petty officers with gunner and flak badges) | 0 / 1 / 10 |
| stern quarters | – | – | – | 0 / 3 / 0 |
| stern torpedo | (no room) | 0 / 2 / 4 | 0 / 2 / 4 | (no room) |
| header | 4/4, 6/9, 13/14 | 4/5, 12/16, 26/30 | 5/5, 18/19, 31/32 | 4/6, 14/24, 27/34 |

Electric engines, flak and deck casing are empty on all four; the sums agree with the
headers. Our note, against the rosters (`notes/content/rules/crew.md`, "Roster placement"):
the 1939 boats are their types' tier-1 rosters and the 1943 IXC the tier-3 roster, man for
man, with the tier-1 men filed under the electric room shown in the bow torpedo room, the
gun crews in the bow quarters, the XXI's stern-torpedo men (quarters slots) in the stern
quarters and the IIA's (stern torpedo slots) not aboard.

**Crewmen in base** (the OFFICERS tab, the one shown on all four): three rows each. IIA,
IXC, XXI: three "Lieutenant Jr." valued 400, two qualification badges each; VIIB: one
"Lieutenant Sr." valued 500 with three badges and two "Lieutenant Jr." 400 with two. No
radioman badge among them. The petty officers' and sailors' tabs were not opened.

Specification used where it differs (round 5): twoteam/crew_spec_two_team.md 3.2 (A) lets training give an officer up to three qualifications in all, whatever his rank (a petty officer one, only while his list is empty), and promotion changes only the rank, keeping the list. OpenSH keeps the observed counts above for the recruits' starting lists and the specification's limit for what training can add.

**Badges on the figures** (the same pages, read 2026-12-14): each petty officer's figure
carries one small qualification badge at its feet, bottom right (a star on the bridge, a gear
in the engine rooms, the torpedo badge in the torpedo rooms; in the IXC's bow quarters the two
gun crew petty officers' gunner and flak badges); the sailors' figures none; the portrait
seats show no badge. Our note: the badge matches the man's compartment where he holds that
qualification (the gun crews' quarters have no matching one).

## Interpretation (our note)
- The VIIB bow torpedo room (1 + 14 = 15) matches the manual's 15 for the Type VII.
- The layout file's crew page (`notes/content/rules/crew.md`) holds the **largest arrangement**:
  its marker counts (e.g. diesel 10, stern quarters 16) match the XXI and the largest boxes, and
  its `0x67000110..` series are the leader seats. The game evidently hides and moves places per
  boat type; how it decides that is not in the layout.
- Flak places follow the boat's fit (1 in a VIIB of 1939, 2 in an IXC of 1943); the IIA and XXI
  show the flak icon without a box.
- Small Roman type variants (VIIC vs VIIB, IXB vs IXC, IID vs IIA) were not observed and may differ.

## Type VIIC crew page at sea (an agent playing the original stock game)
One screenshot of the F7 crew and damage page of a Type VIIC (stock, 1024×768), observed by
an agent playing the original stock game; counted from the image (2026-12-13).

- Top row: the damage-control team box (title, bar, a leader seat and 10 small places, all
  empty) over a dark panel with "assigned to" and the boat silhouette on a white ground; the
  flak box (icon, title, bar, one small place, 40 px wide); the bridge (leader portrait and
  four small places, one man with a star badge); the deck casing (icon, title, bar, three
  small places, 80 px wide). The flak and casing places stand 20 px apart, the first 8 px
  from the box's left edge; both boxes 52 px high under their bars.
- Bars: bridge full; the empty flak box's bar about three-quarters, the empty casing's about
  a third; the empty electric engines' and stern quarters' bars empty.
- Lower row, stern to bow: stern torpedo, electric engines, diesel engines, stern quarters
  in four equal boxes (about 112 px) from the left edge to the command room, then command
  room (CE, NO, WP portraits and three places), sonar/radio, bow quarters, bow torpedo
  (taller boxes, three rows). Each box a dark translucent panel.
- Not shown at sea: the crew count table (`TOTAL CREW`, `Min Max Crt`). Below the row two
  dark panels; the right one with six small icons.

(our note) The layout file parks the flak, deck casing and stern torpedo boxes at zero width
(their bars at zero size): the engine sizes them per boat, as the layout's largest
arrangement suggested (Interpretation above).

## The observer's answers (the observer, 2026-12-13)
- **Gun crews:** each station's efficiency has a "None" state (no crew or too few). The
  first estimate (two men for the deck gun) is superseded by the officer's bonus below.
- **Damage-control team:** the Type VIIC screenshot above is the reference: a leader seat
  and 10 places (11).
- **Burying the dead:** possible at sea, surfaced only. The crew page asks "Bury dead crew?"
  (string 400) as a confirmation; submerged it refuses "Cannot bury crew while submerged!"
  (405). Unburied dead keep their places until port.

## The top stations: double click, the officer's bonus (the observer, 2026-12-13)
Screenshots of a stock Type VIIC at the surface (keel depth 5 m, 0 kts; our note: about the
VIIC's surfaced draught, so not evidence that the page mans the deck stations dived), three
taken seconds apart, the observer double-clicking the top titles:
- Before: the deck casing manned (three: the man with the gun badge and two more), the
  bridge only its officer (star), the flak empty.
- Double click on "bridge" (the title turns orange under the pointer): the bridge fills
  every place, officer and four men (one with the star badge), from the bow quarters; the
  casing's three go to the bow quarters. The panel below the compartment row shows the
  title and its description in two parts: "bridge", a blank line, "When surfaced, the
  watch crew represents the u-boats eyes. ..." (string 180; strings 180-191 are the twelve
  descriptions in the titles' order 245-256).
- Double click on "flak": one man to the flak's single place; the bridge's four men to the
  bow quarters (the officer stays); the casing stays empty. The panel shows "flak" and
  string 190.
- Bars (measured on the screenshots as a share of the bar): casing full 1.0, empty 0.36;
  bridge with only its officer 0.27, full 1.0; flak empty 0.76, one man 1.0.
- **The officer's bonus** (the observer, 2026-12-13): the bridge officer (the star seat) gives a
  bonus to all three top stations, flak, bridge and deck casing; that is why the empty flak
  shows about three-quarters and the empty casing a stub. **Confirmed in play** (the observer,
  2026-12-13): the bridge officer plus one man of the deck gun's own works the gun; the
  officer alone (the flak empty, its bar about three-quarters) does not make the flak
  fireable; a gun needs at least one man at its own places.
  This agrees with the specification (twoteam/crew_spec_two_team.md 3.5 (A), round-3
  answer): each flak mount has its own level from its own men only, without the bridge
  officer, while the page's flak bar counts the whole station with the officer; an unmanned
  mount is at None (A? that this stops it firing). For the deck gun the specification found
  no separate level (A?), so the observation decides there.
- (our note) Fitted against the data's thresholds (`[COMPARTMENT]`, one place 0.5/0.7/1.1,
  three 1.6/2.3/4.65, five 2.7/3.5/7.3): the bars give effects 0.84 (flak), 1.67 (casing)
  and 2.0 (the officer on the bridge): the officer's own effect, 2 (a `QualEffect` of 2),
  counts in full on the bridge and at 0.84 of 1 (flak) and of 2 (casing) at the guns. With
  it one sailor passes the casing's 1.6 (0.84 x 2 + 1 = 2.7); without the officer one sailor
  (1.0) does not, two do; one sailor passes the flak's 0.5 without him. Which factor makes
  0.84 is not in the data (Unknown).

## Officers off their posts (the observer, 2026-12-13, screenshots)
- The CE, NO and WP moved from their command-room posts (CE to the diesel engines, NO to the
  bow quarters, WP to the bow torpedo room: each shown in that box's leader seat); their
  post seats show empty silhouettes.
- The bottom bar's six officer portraits (CE, NO, WP, sonar, radio, watch officer): the
  three moved officers' portraits turn to dark silhouettes (the layout's first button
  picture, `OfficerB`, a silhouette: the disabled state); sonar, radio and watch stay.
- A speed order is refused: the message log shows "No officer at helms station!" (string
  4970, no speaker; the newest line orange, the older white) and the telegraph stays at
  0 kts. Sibling strings: 4971 "No officer at charts!", 4972 "No weapon officer at
  station!", 4973 "No radioman at station!", 4974 "No crew at sound station!", 4975 "No
  watch officer on bridge!" (GWX's 4970: "The required station is unmanned!").
- The log also shows "WE: Gun loading!" (658), "WE: Not enough crew on Forward Deck room,
  sir!" (647 with 645 "Forward Deck"; the casing empty) and "WE: Flak Gun not active, sir!"
  (655 with 646 "Flak Gun"; the flak empty). **Confirmed in play** (the observer, 2026-12-13):
  fire orders to a gun without its crew are refused with these lines and nothing fires.

## The eight stock boats at sea (the observer, 2026-12-15, screenshots)
One crew screen (F7) per class at 1024 × 768 in single missions: IIA, IID, VIIB, VIIC, IXB,
IXC (1941), IXD2 (1943), XXI (1945). Kept locally outside the repo. Measured from the pictures
(px, top-down).
- **Tower and guns.** Every boat shows its conning tower and its guns drawn over the
  cutaway, the XXI included (its cutaway picture has no tower). They match the pictures the
  towers' `data/Menu/cfg/game/conning_barracks_<i>.cfg` place for the boat's fit (tower and
  gun positions of the year's `[SUBMARINE_AMMO<n>]` row in `Basic.cfg`; *our reading*: the
  layout's empty bitmap arrays `0x67000417`.. after the cutaway carry them, Likely).
- **Flak places** (boxes of small places beside the bridge): IIA 0 (the flak title alone,
  no box), IID 1, VIIB 1, VIIC 1, IXB 3, IXC 2, IXD2 4, XXI 2. *Our reading* (a guess that
  fits all eight): an `A01`/`A02` gun position of the fit counts one place, an `S0<k>` (twin
  or quad) two. The deck casing has 3 places with a deck gun (`M01`), none without.
- **Lower row** (title string, left x, width; all boxes top 343, the short ones 103 px high,
  the tall 154):

| Type | stern torp. 253 | electric 249 | diesel 248 | stern qrs. 252 | command 247 | sonar 246 | bow qrs. 251 | bow torp. 250 |
|---|---|---|---|---|---|---|---|---|
| II | – | 181/97 | 280/97 | 379/97 | 478/124 | 604/80 | 686/169 | 857/133 |
| VII | 56/113 | 171/111 | 284/113 | 399/113 | 514/124 | 640/80 | 722/133 | 857/133 |
| IX | 55/113 | 170/109 | 281/111 | 394/147 | 543/114 | 659/61 | 722/133 | 857/133 |
| XXI | – | 58/133 | 193/133 | 328/184 | 514/124 | 640/80 | 722/133 | 857/133 |

  The XXI row is the layout's own; the Type II boxes are all short (two rows of places).
  Small places sit in a grid: the first row from 47 px right of the box's left edge (after
  the leader seat), later rows from 7 px, 19 px apart, rows at 8, 56 and 108 px below the
  top; a row that reaches the box's right edge wraps.
- **Looks.** The boxes' dark fill reads (96, 98, 104) over a (190) background, 0.533 of
  the background beneath; the damage team's silhouette panel is a white, opaque picture
  (both: `notes/observed/ui/ui-blending.md`). The team's title has a yellow badge at its
  left (canvas about 55-77, 9-31; partly under the page title on the Type VIIC); no hammer
  right of the silhouette on any of the eight screens.
- **Six squares** at the bottom right, alike on all eight: three across at x 731, 771, 811
  and rows at y 521 and 561, 32 px each, in the lower right panel. Top left (a tower and a
  deck) in a light frame, the two beside it greyed out, the bottom three (a boat at the
  waterline, the last with a dotted line rising from it) in a light frame. They are the
  layout's `0x67000300..305` (`CrewIcon.tga`, four looks per square: grey, light frame, red
  frame, yellow frame; tooltip strings 423 Damage Control, 424 Submerged Attack, 425
  Submerged Cruise Mode, 426 Surface Attack, 427 Surface Cruise Mode, 428 Surface
  Anti-Air Cruise Mode; stock only, the mods' layouts dropped them). *Our reading*: the
  boats were surfaced, so the two submerged arrangements show the disabled look. Not
  clicked; what they do is not observed. Absent on the career's barracks page (an agent
  playing the original stock game, 2026-12-12).

## The six arrangement squares: what they do (the observer, 2026-12-15)
Status: Likely (the observer's account, corrected the same day for the surface squares).
- A click rearranges the whole crew at once: men leave the rooms that matter least for the
  situation for the rooms that need them, the best-suited men first; the portraits jump
  between boxes. Nothing else changes: fatigue runs at the same rate, no speech, no sound;
  the realism settings make no difference.
- Availability by state: Damage Control at any time; the two submerged squares only
  submerged, the three surface squares only surfaced. A greyed square does nothing and
  gives no message. A boat without a stern room or deck gun skips those places.
- Per square (rooms filled / rooms emptied):

| Square | Fills | Takes from |
|---|---|---|
| Damage Control | control room, damage team, sound room; diesels surfaced or motors submerged; the bridge when surfaced | quarters, torpedo rooms, guns |
| Submerged Attack | control room, sound room, motor room, both torpedo rooms, damage team | diesels, bridge, guns |
| Submerged Cruise | only control room, sound room and motor room stay manned; the rest to the bunks | torpedo rooms, damage team, diesels, deck |
| Surface Attack | control room, sound room, bow torpedo room, deck gun, diesels | bridge, motor room, stern torpedo room |
| Surface Cruise | the bridge; more men resting | guns |
| Surface Anti-Air Cruise | the flak | bridge |

- Corrected the same day: no square mans the bridge and a gun together (Surface Attack and
  Anti-Air take men off the bridge for the deck gun or the flak; Surface Cruise mans the
  bridge and pulls the gun crews). A square skips a room only when it is practically
  destroyed or full of water (about 99 %), quietly; a badly hurt or half-flooded room still
  gets men.
- By hand the original allows the bridge, deck gun and flak manned at once. A drag is
  refused for a destroyed room (text 416 "Compartment destroyed!"), a gun out of reach
  ("Location not accessible!"), a room nearly full of water, and a full room. A
  double-click on the bridge's name mans it by sending the gun crews up (the guns empty).

- The six names are menu texts 423–428, worded alike in the three sets; the buttons are in
  the crew page's block of the stock page layout (`data/Menu/menu_1024_768.ini`).

## Specification used where it disagrees (2026-12-18)
The stock Type IIA's career start has five men in its bow torpedo room (about 4.7 against `Interval1` 5.1, level None). twoteam/crew_spec_two_team.md 7.1 (A) gives a room below `Interval1` no reload at all until men are added or a qualified officer takes the seat, and the implementation now follows it (the earlier Minimal-pace fallback, which let the IIA reload from the start, is removed). No reload of that room has been observed to contradict it; whether the original IIA's first reload waits for a man more is for the observer to check in play.
