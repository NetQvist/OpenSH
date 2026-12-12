# Officer orders

| | |
|-|-|
| **Status** | Confirmed (stock manual); in-game behaviour still to be observed |
| **Provenance** | Stock English game manual, printed pages 26–37 (officer section pp. 28–37), text layer and rendered page images, read 2026-12-11. Paraphrased, not copied. Icon descriptions are our reading of small printed icons and are approximate. |

Pages 26–27 and the top of p. 28 belong to the station/view descriptions (radar station,
hydrophone station, radio messages, captain's log, external camera); those are documented in
`sensors-and-radio.md` and `player-interface.md`, not here. Page 28 ends the external-view
camera list (raise/lower camera, cycle units) — see `player-interface.md` / `controls.md`.

## Officer interaction (p. 28)

- The more complex functions of the boat are reached only by talking to the officers; the
  manual explicitly encourages using them.
- **Left-click** an officer — either his icon in the **Officers Panel** or his body in the 3D
  view — to talk to him / open his order menu.
- **Right-click** the same spots to take his post and do the job yourself.
- Basic controls (speed, heading, diving) are available through the officer interface even
  without an officer assigned; assigning an officer to the post unlocks extra options (stated
  for the Chief Engineer, p. 28; implied for the others, whose intros say the player *can* do
  the work manually but the officer helps).

### Menu structure as printed

Every officer's orders are printed as a two-level list: a **category** (square icon + italic
heading) followed by its **orders** (square icon + bold name + one-line description). A few
categories have no sub-orders: the category itself is the order (marked "direct" below). We
assume the in-game menu mirrors this (category icon → order icons); the manual does not show a
screenshot of the actual on-screen menu, so the exact layout is unconfirmed.

All icons are small, square, black-framed monochrome pictograms.

## Chief Engineer (pp. 28–30)

Oversees the boat's governing systems. Basic speed/direction/diving controls work through this
interface anyway; an assigned officer adds "vital extra options" (p. 28).

### Propulsion (category icon: three-bladed propeller)

| Order | Icon (approx.) | Effect / preconditions | Page |
|-------|----------------|------------------------|------|
| Standard Mode | propeller | Both engines (port and starboard) drive the boat. On the surface or while snorkelling the diesels provide propulsion; on submerging the crew switches to the electric motors automatically. | 28 |
| Recharge Mode | box with diagonal hatching (battery) | **Only on the surface or while snorkelling.** One engine propels, the other recharges the batteries. | 28 |
| Snorkel Up | snorkel mast, raised | Raises the snorkel. Usable at **10 m or shallower** ("10 m or above"). | 28 |
| Snorkel Down | snorkel mast, lowered | Lowers the snorkel. | 28 |
| Rig for Silent Running | figure with sound/circle motif | Sets speed to **Ahead Slow**; while active **Ahead Slow is the maximum** speed. All noisy activities stop — examples given: **torpedo loading** and **repairs**. | 29 |
| Secure from Silent Running | similar motif | Cancels silent running and all its restrictions. | 29 |

Hint (p. 29): the snorkel lets diesels run for propulsion while submerged and lets batteries be
recharged underwater; the usual operating depth was 10 m; historically available to boats from
**summer 1943** (implies snorkel availability is date-dependent — not stated as a game rule).

Note: silent running is printed directly after the snorkel orders on p. 29 with no new
category heading, so it appears to belong to the **Propulsion** category.

### Maneuvers (category icon: looks like a propeller/rotor — uncertain)

All four knuckles share one rule: the boat goes to **Ahead Flank**; if **surfaced** it dives to
**25 m**, otherwise it **keeps its current depth**.

| Order | Icon (approx.) | Effect | Page |
|-------|----------------|--------|------|
| Knuckle Left | arrow hooking left | Evasive: one sharp **90° turn to port**. | 29 |
| Double Knuckle Left | arrow with two left bends | Evasive: **two sharp 90° turns to port** in quick succession. | 29 |
| Knuckle Right | arrow hooking right | One sharp **90° turn to starboard**. | 29 |
| Double Knuckle Right | arrow with two right bends | Two sharp **90° turns to starboard** in quick succession. | 29 |
| Deploy Decoys | boat silhouette with small dots behind | Launches a decoy **astern** of the boat. | 29 |

Hint (p. 29): the historical decoy was a chemical device in a metal can fired from a special
launcher; it gave the hunter's sonar a false target for roughly **5–25 minutes**, letting the
boat slip away. (Game duration of the decoy is not stated.)

Inconsistency: heading says "Deploy Decoys" (plural), but the description launches "a decoy"
(one per order, presumably).

### Emergency Orders (category icon: life ring) (p. 30)

| Order | Icon (approx.) | Effect |
|-------|----------------|--------|
| Crash Dive | boat diving under waves | Fastest possible dive to **70 m** at **Ahead Flank**. |
| Blow Ballast | boat rising with bubbles | Fastest possible surfacing by emptying the ballast tanks with **compressed air**. |

Hint: Blow Ballast uses large quantities of compressed air; meant for extreme situations only.

### Reports (category icon: spiral notepad) (p. 30)

| Order | Icon (approx.) | Effect |
|-------|----------------|--------|
| Fuel Level | jerry can | Shows current fuel level. Hint: higher speed → faster fuel consumption. |
| Battery Level | battery with lightning bolt | Shows battery level. Batteries recharge when **surfaced and in Recharge mode**. |
| Compressed Air Level | tank labelled "air" | Shows compressed-air level; **replenished automatically on the surface**. |
| CO2 Level | text "CO2" | Shows CO2 level inside the boat; on the surface "the oxygen" is replenished automatically. |

Note: the CO2 entry mixes CO2 level and oxygen replenishment — we read it as "surfacing
refreshes the air, lowering CO2". Also note the battery text names only *surface* + Recharge
mode, while Recharge mode itself (p. 28) is also allowed while snorkelling.

## Navigator (pp. 30–31)

Helps with long-range navigation; the player can plot courses manually, but the Navigator adds
information for long-term decisions.

| Category | Order | Icon (approx.) | Effect | Page |
|----------|-------|----------------|--------|------|
| Plot Course (direct) | – | map with a route line | Enables course plotting on the **navigation map**. | 30 |
| Search Pattern (icon: rectangular spiral) | Pattern 1 | rectangular spiral | Plots a **spiral** search course. | 31 |
| | Pattern 2 | zigzag lines | Plots a **zigzag** search course. | 31 |
| | Pattern 3 | X shape | Plots an **X-shaped** search course. | 31 |
| Reports (icon: spiral notepad) | Maximum Range at Current Speed | route + stopwatch | Max distance reachable with the **remaining fuel at the current speed**. | 31 |
| | Time to Course End | route + clock | Time needed to reach the end of the plotted course. | 31 |
| | Range to Course End | route + ruler | Distance to the end of the plotted course. | 31 |
| | Depth Under Keel | boat above sea bed | Reports depth under the keel using the boat's **echo sounder** (an "Echolot" device). | 31 |
| | Weather | cloud/sun/lightning | Short weather report. | 31 |
| Return to Course (see note) | – | route with waypoints and boat | Returns the boat to the **previously plotted course, if one exists**. | 31 |

Hints (p. 31):
- Search patterns are recommended for patrolling an area or finding a target in a given zone.
- Depth under keel is measured with an **active** device that pings; the pings **can give away
  the boat's position**.

Layout uncertainty: Weather and Return to Course are printed with order-sized icons and bold
names *after* the Reports block, with no new category heading. Weather is clearly a report;
Return to Course may be a sixth Reports entry or its own top-level item — the manual does not
say. (The first-pass note treated it as top-level.)

## Weapon Officer (p. 32)

Assists with torpedo attacks; everything can be done manually, but he makes life easier for a
beginner.

| Category | Order | Icon (approx.) | Effect |
|----------|-------|----------------|--------|
| Torpedo Attack (icon: periscope-like shape) | Ship Identification | identification card/book | Identifies the **selected** target. |
| | Solution | protractor / angle drawing | Computes a torpedo firing solution for the **selected** target. |
| | Fire Torpedo | torpedo leaving a tube | Launches a torpedo using the **current available** solution. |
| Choose Target (icon: crosshair circle) | Nearest Ship | ship bow silhouette | Selects the nearest ship **in range** for a torpedo attack. |
| | Nearest Merchant | merchant ship silhouette | Nearest merchant in range. |
| | Nearest Warship | warship silhouette | Nearest warship in range. |
| | Recommended Target | crosshair over ship | Officer recommends the best target in range. |
| Solution on Map (direct) | – | drafting dividers/compass | Shows the current torpedo solution on the **attack map**. |
| Weapons Management (direct) | – | appears identical to the Torpedo Attack icon | Opens the **torpedo, deck and flak ammo management** screen. |

Note: the Weapons Management icon in the Weapon Officer section looks the same as the Torpedo
Attack icon, whereas the Watch Officer's Weapons Management icon (p. 36) is different (two
stacked rounds). Possibly a print/layout error; verify in game.

## Sound Operator (p. 33)

Reports any contacts detected by sound. The manual strongly advises keeping him at his station
**at all times**.

| Category | Order | Icon (approx.) | Effect |
|----------|-------|----------------|--------|
| Report (icon: spiral notepad) | Repeat Last Report | notepad with curved arrow | Repeats his last report. |
| | Report on Nearest Contact | notepad with sound circles | Reports the nearest **hydrophone or sonar** contact. |
| Hydrophone (icon: three small circles) | Normal Sweep | sweeping arcs | Uses the normal sweep procedure. |
| | Follow Nearest Sound Contact | disc/target | Follows **only** the nearest sound contact. |
| Sonar (icon: emitter with arcs) | Estimate Range to Contact | arcs with a line | Estimated range to a **selected sonar** contact. |
| | Precise Range to Contact | arcs with a line | Precise range to a selected sonar contact. |

Cross-reference: the manual hydrophone station (p. 26) says each further sonar ping gives a
more accurate range — consistent with estimate vs. precise range. Whether these orders emit
pings (and thus reveal the boat) is not stated.

## Radio Operator (pp. 34–35)

Sends and receives radio communications; radio and radar can be operated manually, but a
Radio Operator should ideally stay at his post throughout.

| Category | Order | Icon (approx.) | Effect | Page |
|----------|-------|----------------|--------|------|
| Report (icon: spiral notepad) | Report Nearest Radio Contact | radio set with spiral | Repeats the **last radio contact received** (name says "nearest", text says "last"). | 34 |
| | Send Contact Report | paper with spiral/antenna | Sends a contact report to base. | 34 |
| | Send Patrol Report | paper with downward arrow | Sends a patrol report to base. | 34 |
| | Orders | **blank in rendering** | Requests new orders for the current patrol. | 34 |
| | Escort to Base | **blank in rendering** | Requests a **surface-vessel escort** from a nearby naval base; **only available when close to a friendly base**. | 34 |
| Radar (icon: radar dish) | One Sweep | arcs | One **360°** radar sweep. | 34 |
| | Continuous Sweep | arcs | Radar used continuously. | 34 |
| | Turn Off | switch/connector | Turns the radar off. | 34 |
| Gramophone (icon: gramophone horn) | Play | (unclear shape) | Starts the music. | 35 |
| | Previous | double triangle pointing back | Previous melody. | 35 |
| | Stop | square | Stops the gramophone. | 35 |
| | Next | double triangle pointing forward | Skips the current melody. | 35 |

**Text layer vs. rendering:** on p. 34 the entries *Orders* and *Escort to Base* exist only in
the PDF text layer; in the printed page that spot is an empty grey box (no icons, no text). They
may have been cut late or be hidden for a reason; their in-game existence must be checked.

Consequences of the reports (from the radio messages station, p. 27, see
`sensors-and-radio.md`): contact reports give HQ precise enemy positions and can trigger air or
naval attacks by friendly forces; patrol reports (torpedoes, fuel, boat and crew state) may get
the boat reassigned to a new patrol grid or recalled; requesting orders may send it to another
grid; the escort request works near a friendly base. Radar use gives away the boat's presence
(p. 26 hint).

## Watch Officer (pp. 35–37)

Controls the deck crew while **surfaced**. The player can do all deck work manually, but with
the Watch Officer at station the gun crews can be **controlled remotely** and their performance
against surface and air targets is **greatly improved**.

### Choose Target (icon: crosshair circle) (p. 35)

| Order | Icon (approx.) | Effect |
|-------|----------------|--------|
| Nearest Ship | ship bow silhouette | Selects nearest ship available for a **deck gun** attack. |
| Nearest Merchant | merchant silhouette | Nearest merchant for a deck gun attack. |
| Nearest Warship | warship silhouette | Nearest warship for a deck gun attack. |
| Recommended Target | crosshair over ship | Recommends the best target for a deck gun attack. |

(Same icons as the Weapon Officer's Choose Target; there the selection is "in range" for a
torpedo attack, here "available" for the deck gun.)

### Crew on Deck (icon: figures at a gun) (pp. 35–36)

| Order | Icon (approx.) | Effect |
|-------|----------------|--------|
| Man the Deck Gun | crew at deck gun | Orders crew to operate the deck gun. |
| Man the Flak Gun | crew at flak gun | Orders crew to operate the **flak guns** (plural). |
| Man the Deck and Flak Gun | both guns | Crew operates deck and flak guns. |
| Watch Crew | binoculars | Sends the watch crew to the bridge. |

### Weapons Management (direct; icon: two stacked rounds) (p. 36)

Opens the screen for managing torpedo, deck-gun and flak ammunition (the same one as the
Weapon Officer's order).

### Deck Gun (icon: gun barrel in side view) (p. 36)

| Order | Icon (approx.) | Effect |
|-------|----------------|--------|
| Fire at Will | concentric target | Crew engages any target. |
| Hold Fire | raised hand | Crew does not engage. |
| Short Range | arcs | Engage only up to **1,000 m**. |
| Medium Range | arcs | Engage only up to **3,000 m**. |
| Long Range | arcs (lighter) | Engage up to the **maximum range of 8,000 m**. |
| Aim for Hull | ship with marker on hull | Aim at the hull. |
| Aim for Command Deck | ship with marker on superstructure | Aim at the command deck. |
| Aim for Weapons | ship with marker on weapons | Aim at the weapon platforms. |
| Aim for Waterline | ship with marker at waterline | Aim at the waterline. |

### Flak Gun (icon: flak gun on mount) (p. 37)

| Order | Icon (approx.) | Effect |
|-------|----------------|--------|
| Fire at Will | concentric target | Flak crew engages any target. |
| Hold Fire | raised hand | Flak crew does not engage. |
| Short Range | arcs | Only up to **500 m**. |
| Medium Range | arcs | Only up to **1,000 m**. |
| Long Range | arcs (lighter) | Up to the **maximum range of 2,000 m**. |
| Targeting Fighters | aircraft + marker | Fighters with priority. |
| Targeting Bombers | aircraft + marker | Bombers with priority. |
| Targeting at Will | aircraft + marker | Any enemy aircraft. |
| Targeting Closing Targets | aircraft + marker | Approaching (closing) aircraft with priority. |
| Engage any Targets | aircraft + marker | All enemy aircraft. |

Ambiguity: "Targeting at Will" (any aircraft) and "Engage any Targets" (all aircraft) are
described almost identically; the difference (perhaps priority-free vs. engage everything at
once) is not explained.

### Other Watch Officer items (p. 37)

| Item | Icon (approx.) | Effect |
|------|----------------|--------|
| Contacts (direct) | eye/cloud-like shape | Reports the **closest visual** contact. |
| Damage reports (direct) | **blank in rendering** | Reports on the deck weapons systems. |

**Text layer vs. rendering:** *Damage reports* is present only in the text layer; on the
printed p. 37 there is an empty grey box below Contacts (same pattern as the Radio Operator's
*Orders* / *Escort to Base*).

Range consistency: the deck gun's Long Range text says "restricts … to long range", the flak's
says "allows … maximum range"; both mean "up to the weapon's maximum". Range ladders:
deck gun 1,000 / 3,000 / 8,000 m; flak 500 / 1,000 / 2,000 m.

## Open questions for in-game observation

- Does the in-game menu really follow category → order, and are categories without orders
  (Plot Course, Solution on Map, Weapons Management, Contacts) immediate actions?
- Are *Orders*, *Escort to Base* (Radio) and *Damage reports* (Watch) present in game?
- Is Return to Course a Navigator report entry or a top-level item?
- Which officers are required for which orders (the manual only says the officer must be "at
  station" for extra options and better gun performance)?
- Decoy duration and count; whether sonar range orders ping actively.
