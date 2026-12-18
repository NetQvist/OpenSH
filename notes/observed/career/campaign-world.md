# The campaign world around a patrol (the observer's account)

| | |
|-|-|
| **Status** | The observer's description of the original (no screenshots); interpretation marked "(our note)" |
| **Provenance** | The observer, 2026-12-13, describing play of the original in all three sets (stock, OAE, GWX), relayed by the coordinator. No figures beyond those quoted. The observer, 2026-12-14, answering the campaign questions for stock unless a pack is named (last section), with every file value quoted checked against the data of stock, OAE and GWX. |

The agents' observations of the original (the observation set, checked 2026-12-14) hold no
campaign patrol yet: no air attack counts, radio messages, contact reports, other boats,
resupply or patrol ends (its list's open items are the map, motion, looks and damage
control). Until they do, this account and the packs' audited documents
(`notes/content/mods/`) are the only behaviour sources for the campaign world (our note).

Implemented in `opensh-campaign::world`, `opensh_sim::land` and the game's campaign patrol
(`documentation/campaign/living-world.md`, "The living world"). Where this account settles a value, it
replaces our guess; the rest stays in `documentation/open-values.md`.

## Wolfpacks and contact reports
- Other U-boats sail the same ocean.
- Headquarters radios convoy sightings and contact reports.
- AI boats sometimes join an attack.
- GWX does more with this than stock (our note: stock's layers hold no German submarine, so
  stock's reports come from headquarters only; `documentation/campaign/README.md`).

## Traffic at a patrol start
- At a patrol start the sea already holds traffic that set out earlier: convoys and single
  ships mid-route, up to about three weeks' worth (the observer's gap list, 2026-12-14,
  relayed by the coordinator; no figures). Implemented as `documentation/campaign/layers.md`,
  "Head start" (our note).

## Land units
- Harbours and coasts have shore batteries and flak that open up on a surfaced boat in range.
- Harbours also hold parked vehicles and other ground units that can be shot.

## Air traffic
- Patrol aircraft come from airfields and carriers; more of them, and more dangerous, as the
  war goes on.
- They attack a surfaced boat with bombs, depth charges and guns.

## Resupply
- **Milk cow (U-tanker):** none in stock. In OAE and GWX: meet a U-tanker and choose
  "Continue mission" at the dock prompt: 1–4 torpedoes, some hull repair, up to 30 % fuel;
  only in reasonable weather, and again only after about two weeks.
- **Friendly and neutral ports:** entering a friendly base or a supply port brings up the dock
  prompt: refit (torpedoes, fuel, repairs) and continue the patrol, or end it there. GWX adds
  secret supply points such as the Spanish ports.

## Objectives
- The patrol's assigned grid, with about a day expected in it.
- Radio orders can add tasks during the patrol, for example to intercept a reported convoy.

## End of patrol
- Docking at a home or friendly base, or choosing return to base from the menu.
- Then the debriefing counts tonnage, renown and whether the orders were followed.
- (our note) The earlier build ended a patrol by itself when the boat came surfaced within
  8 km of its base after being twice as far away, and docked only within about 1.5 km at
  2 kn or less for a minute. The specification has ending always the player's choice, with
  any friendly naval base within about 25 km offering "Dock at" and no approach or speed
  limit (twoteam/behaviour_spec_two_team.md 4.4 (A)); the build now follows it (the
  specification wins for behaviour; the dock prompt itself, observed, stays the end page).
  The observed harbour docking for supplies is kept as it was. The analysis team confirms the end page opens only from the pause page's Exit Patrol while
  surfaced and does not exclude the home base (answers round 8, 4.4).

## Searchlights (the observer, 2026-12-13)
- A searchlight's reach is fixed and the same in all three sets: about 2 km, for ships and
  shore batteries alike. (The `restr_dist = 200` under `Debug` in every turret block,
  searchlights included, is a debug value, not the light's range.)
- Off by day. At night it comes on when a contact its side has spotted is inside about
  2 km, aims at the nearest spotted contact inside 2 km and sweeps back and forth around it:
  about ±45° while the contact is only a vague sighting, about ±22° once it is firmly
  identified. It goes dark when nothing is left inside 2 km.
- (our note) Not observation: the analysis team reads these sweeps as a boat first only
  remembered (±45°) and then held by hydrophone or radar alone (±22°), the eyes never
  holding it at night; a ship whose own lookouts hold the boat gives a steady beam
  (twoteam/behaviour_spec_two_team.md 11.1 (A)). The sweeps observed fit that rule.
- Order: spotting first, then the beam swings on. The light shows the boat she has been
  seen; it does not help them see her: night spotting stays the normal lookouts
  (`Sim.cfg` `[Visual]`).

## Shore batteries against the hull (the observer, 2026-12-13)
- Stock shore batteries do hurt the hull: several heavy hits on a surfaced stock boat take
  visible bites, and a long exposure off Dover can sink her. A handful of heavy hits leaves
  the hull at about 0.9, as in the packs.

## Leaving a mission at sea: abandon or surrender (the observer, 2026-12-13)
- There is no surrender button, key or end-of-patrol choice, and no capture scene.
- A surrender happens only when the player leaves a mission at sea through the in-game menu
  (Esc, then quit / abandon) while the enemy has the boat detected (escorts on her track,
  aircraft that have seen her).
- The game asks "Abandon mission?" (menu string 102) with a warning line in front of it:
  - no enemy aware of the boat: "You will abandon mission." (545); the debriefing's
    headline is "U-Boat abandoning mission." (546);
  - the enemy has detected her: "You will surrender your U-Boat." (566); the headline is
    "U-Boat surrenders." (568).
- Nothing more happens: no white flag, no crew on deck, no prisoner screen; the mission just
  ends on the debriefing.
- The other headlines: "U-Boat returning to base." (547) for a normal end of patrol,
  "U-Boat lost." (569) with the cause when she is sunk.
- Unknown: whether a surrender has a lasting career effect beyond ending that patrol.
- (our note) The packs reuse 566 for their scuttling line ("Scuttling charges set! ..."), so
  a pack's surrender warning reads as their data has it; 102, 545, 546, 568 are the same
  in all three sets.

## Campaign answers (the observer, 2026-12-14)

For stock unless a pack is named. Items the observer called estimates are marked *estimate*
(they rank below data). File values he quoted were checked against `data/Cfg` and the menu
string table of all three sets (stock, OAE, GWX: `AirStrike.cfg`, `Contacts.cfg`, `Sim.cfg`,
`Basic.cfg`, `Flotilla.cfg`, `en_menu.txt`, `Campaigns/Campaign/messages_en.txt`, the land
layer's naval bases; one file each per set).

### What stock does not have
- No intercept orders, no wolfpack gathering, assembly or attack messages, no grid-change
  request, no reports of other boats sinking ships. (Our note: stock's menu table lacks
  the grid-change answers 2919–2925 and the pack lines 4863–4892; it has no line for
  another boat's sinking. The packs' lines exist in both packs.)

### Aircraft
- `AirStrike.cfg`: Maximum Aircraft Range 2500 km; Default Air Strike Probability 10;
  increases 30 (radio), 50 (friendly, contact report), 50 (detection); Atenuation Factor
  10 per session; Logic Steps Between Air Sessions 10 (× 90 s = 15 min); Night Modifier
  0.5; base ratings 0.2 / 0.35 / 0.5 / 0.7 / 1. **Verified**: stock's file holds exactly
  these. (OAE: 1500 km, 30, 20 / 10 / 40, 10, 100 steps, night 0.3, 0.1 / 0.2 / 0.35 / 0.7
  / 1.0; GWX: 2000 km, 35, 25 / 50 / 40, 10, 20 steps, night 0.2, 0.2 / 0.6 / 1.4 / 2.4 /
  3.0.)
- The file's comment describes the session: bases in range, each base's coverage of a
  10 km circle round the boat × current probability × night × competence × a
  close-to-airbase factor; more aircraft for a large target. **Verified** (the comment's
  steps 1–3.4).
- A contact report brings friendly aircraft, not enemy ones.
- Fog and rain: no modifier in the file (**verified**: no fog or weather key in any set's
  file); in fog aircraft often do not find the boat (sighting, not launching).
- *Estimates* from play: the Bay of Biscay rare in 1939–41 (0–2 a day), about 3–6 a day
  in 1943; the mid-Atlantic almost none in 1940–42; Britain, the Channel and Gibraltar
  busy from the start; aircraft arrive about 20–60 minutes after a trigger plus their
  flight time.

### Contact reports and radio
- After the player's report headquarters answers "Contact report received. Good work!"
  (string 4196) within a few minutes (*estimate*); the player's own message is 4195.
  *Specification used (2026-12-18):* twoteam/behaviour_spec_two_team.md 4.15 (A, round 7)
  has the reply never sooner than 10 game minutes, median about 35 minutes past that mark,
  forced at six hours; OpenSH follows it. The estimate stays recorded here; the disagreement
  (whether the observed minutes were real time at raised time compression) is on the
  analysis team's question list ("r7misc"). Answered (twoteam/answers_round9_misc.md r7misc
  B 4.15 (A), round 9): the checks count game time at every compression (sooner in real
  time only), the first possible at 11 whole minutes; nothing else answers a report sooner,
  so a reply 4 game minutes after a report cannot come from this rule. OpenSH's first
  possible reply moves from 637 s to 728 s of game time; the observer's estimate stays
  recorded (likely real time at raised compression).
  **Verified**: stock 4195 "Contact Reported. %s %s , %s , Course %s, Speed %d KTS!",
  4196 as quoted; the packs reword 4196 ("Contact report logged and plotted. ... Attack if
  possible. Good hunting.").
- `Contacts.cfg`: Display Range To Important Radio Contacts 1500 km, decay 172800 s;
  Opportunity 300 km, decay 32400 s; Single / Small / Medium / Large min sizes 1 / 3 / 7 /
  13. **Verified** for stock (OAE 500 km / 28800 s, 200 km / 21600 s, 1 / 4 / 8 / 16;
  GWX 750 km / 28800 s, 250 km / 21600 s, 1 / 4 / 8 / 16).
- Single ships are reported. Texts 4202 (convoy) and 4203 (task force). **Verified**:
  4202 "Convoy sighted.|Estimated speed %d knots.|Estimated course %d degrees.", 4203 the
  same for a task force, in all three sets.
- Contact reports while submerged: unsure (we keep refusing them until a recording shows
  otherwise).

### Resupply and docking
- Messages 4607–4611 and 4615; the escort 4612 / 4613. **Verified** (all sets: "We should
  move beside to supply boat!", "Transferring supplies!", "Re-supply operation on going!",
  "... interrupted!", "... completed!", "We're docking, sir!"; "The escort is ready,
  sir!", "We must follow the escort, sir!").
- No distances in the files (**verified**: the naval base unit cfg is a 1 × 1 m point, and
  the flotilla departure points sit on their bases' land-layer units in all three sets, most
  within a few metres, a few up to 8.6 km off). *Estimates*: a supply ship or tanker alongside within about
  300 m at 2 kn or less; a port inside the harbour area, well within 3 km.
- Moving away or enemies arriving interrupts ("interrupted", 4610).
- A tanker gives fuel to full, torpedoes back to the loadout (the same types), deck and
  flak ammunition; no repairs, no crew. Weather does not stop it (*estimate*).

### Shore defences
- `Sim.cfg` `[AI Cannons]` max range 6000 m, error 3°, wait 12 s; `[AI AA guns]` 1000 m,
  5°, 7 s, scaled by crew rating. **Verified** for stock (OAE 20 000 m, 4°, 6 s and
  2500 m, 5°, 4 s; GWX 31 000 m, 3°, 6 s and 3500 m, 5°, 6 s). Our land defences read
  these per set (`documentation/simulation/land-defences.md`).
- *Estimates*: by day they open up to about 6 km once they have seen the boat; at night
  only once spotted (about 1–2 km, or within searchlight range, 2000 m). (Our note: the
  sites see by the AI visual set; at night a hull's silhouette out to the visual model's
  3 km, a value fitted to an observation, which ranks above the estimate.)

### Ending patrols and careers
- A patrol can end at any friendly base open at that date (*estimate*); the boat and
  flotilla stay; the next patrol leaves from the flotilla's base.
- Leaving while hunted is a surrender (566 / 568); its career effect is unknown.
- `Flotilla.cfg` bases with dates, e.g. the 1st Flotilla at Wilhelmshaven to 1940/7, at
  Brest from 1940/8. **Verified** (stock: Wilhelmshaven 1939/6–1940/7, Brest
  1940/8–1944/9).
- The campaign's messages broadcast new bases, e.g. 19400828 Brest. **Verified** (stock
  `messages_en.txt`: 1940-08-28 12:00 "A new submarine base is available for operations in
  Brest.", from BdU; the land layer's Brest naval base enters on 19400828).
- No personal "flotilla moved" message; the player may return to the old or the new base.
- Transfers (the observer, 2026-12-14, correcting the earlier "no waiting period"; points
  are estimates from play): stock does use the waiting period of `Basic.cfg` `[TIME]`
  (`NbPatrolsInFlotilla=3`, `NbMonthsInFlotilla=6`; OAE and GWX 1 and 0, **Verified** all
  sets). A transfer is allowed after that many patrols in the present flotilla or that
  many months since joining it, whichever comes first; a month about 31 days (6 months
  about 186 days). Both counts restart on every transfer and on joining a new flotilla.
  No transfers after the war's end (about 10 May 1945). Renown is checked separately
  ("Not enough renown!", 48); every other refusal is "Transfer not possible!" (721;
  not founded yet, no boat of his type, waiting period not met); no random refusal. A
  disbanded flotilla moves the captain at once regardless of the counts (57).
  **Verified** the strings (all sets; no waiting-period string in the tables).
  (our note) The specification differs from this in four places and the build now follows
  it (twoteam/behaviour_spec_two_team.md 4.11 (A)): no renown test and no boat-type test (the
  earlier build refused with 48 and 721; the observer's refusals were about a first patrol or
  the waiting period); the war-end cut is three weeks before 9 May 1945 ("The war ended!",
  1949; the observed "about 10 May" was a transfer tried after it); the waiting period answers
  "Request denied" (92) and a career with no finished patrol "You must complete a patrol"
  (1776); the top rank and the Swords always transfer; an approved transfer adds
  `TransferFlotilla` days. Question for the analysis team in the questions file (transfers).
  `TransferFlotilla` and `NbDaysInBase`: meanings unknown to the observer;
  `NbDaysInBase` likely the time in base between patrols, like the boats'
  `DaysSpentInBase=28`.
- **The packs** (the observer, 2026-12-14, estimate from play): OAE and GWX open the
  transfer at once, even before the first patrol in the flotilla: with
  `NbMonthsInFlotilla=0` the time condition is met on the day of joining, so their
  `NbPatrolsInFlotilla=1` never comes into play. Renown, "Transfer not possible!" and
  the war's end still apply. `TransferFlotilla` (OAE 5, stock and GWX 1) is unknown and
  not linked to the waiting period. **Matches** the rule as implemented.

## Specification used where it disagrees (2026-12-18, wolfpacks and radio contacts)
The observations of the packs above (an order and a pack line after a contact report, "Pack has assembled" a few minutes later in an OAE patrol; the pack's boats appearing at the report) were the basis of the earlier build. twoteam/answers_round4_misc.md (B 4.14, A) reads the pack as a shadowing episode of the player's reports (an opening roll by sea area and date, 2 to 24 reports, a will-fail roll by date, a call-off roll per report) that places every waiting boat at once or none, with no loss on the way; OpenSH follows it (`world::pack_episode`). The observed assembly after two messages is within the draw (a pack of two reports) but the specification gives no dark-and-no-fog wait, which the earlier build had from the packs' documents; the observation stays recorded here. The radio contact plot (one entry renewed in place, decay by kind at each update, the range filtering only incoming reports; CR 2.2, 8.4, 10.1) follows the same answers. Questions in `tools/local/twoteam/questions-for-analysis-team.md`, "r4misc".

Round 5 (twoteam/answers_round5_misc.md B 4.14): a pack of two reports is a rare draw (the report count is drawn evenly from 2 to 24, about 1 in 25 before 1943 after the fail mark and the first call-off roll; the usual wait is about a dozen reports), so the observed OAE pack, assembled a few minutes after the second message, is not the usual case; the few minutes between the second message and the assembly line against the reply delay are not reconciled (A?). The observation stays recorded; the specification is used. The waiting boats are not boats near the contact but the reserve units parked at one fixed spot off the map (OAE 36, GWX 12 listed units; the first twelve are listed, each pack takes up to four, last listed first), distance playing no part.
