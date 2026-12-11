# Crew and damage management

| | |
|-|-|
| **Status** | Confirmed (stock manual); in-game behaviour still to be observed |
| **Provenance** | Stock English game manual, pages 10, 14–15, 21–25, read 2026-12-11. Paraphrased, not copied. The single screenshot (p. 22) is tiny (about 320×240 px in the PDF); most of its labels are illegible, so its description is layout only. |

Station: **Crew and Damage Management**, key **F7** (p. 21; also in the stations panel list,
p. 14). Located in the command room (p. 15). Here the player assigns crew to locations and has
damaged systems repaired.

## Ranks (p. 21–22)
Crew structure, three groups of three ranks each (listed low → high in the manual):

| Group | Ranks |
|-------|-------|
| Sailors | Seaman; Able Seaman; Leading Seaman |
| Warrant Officers | Warrant Officer; Senior Warrant Officer; Chief Warrant Officer |
| Officers | Senior Midshipman; Lieutenant Jr.; Lieutenant Sr. |

## Per-crewman stats (p. 22)
| Stat | Display |
|------|---------|
| Morale | blue bar |
| Fatigue | yellow/red bar |
| Health | only shown when the man is wounded |

## Qualifications (p. 22)
Only warrant officers and officers can hold qualifications. The nine areas:

1. Torpedoes
2. Gunner
3. Flak
4. Watch
5. Command
6. Communication and Sensors
7. Engines
8. Damage Control
9. Medic

- Specialists placed in the matching compartment raise that compartment's crew efficiency.
- Warrant officers: **exactly one** qualification at most. Officers: **up to three**, the number
  depending on rank (the per-rank mapping is not given).
- Promotions, qualifications and decorations are awarded between patrols in a career; the
  career also allows replacing losses, adding and recruiting crew and pre-arranging the crew
  (p. 10; see `career.md`).

## Boat structure: compartments (p. 22)
The boat is divided into compartments. A typical boat has:

| Compartment (manual list) | Notes |
|---------------------------|-------|
| Bow torpedo room / Stern torpedo room | Type VII bow room: **15 crew slots** and its own tube loading time |
| Bow crew quarters / Stern crew quarters | rest and wound recovery (p. 23) |
| Radio and Sonar room | |
| Command room | |
| Diesel engine room / Electric engine room | diesel used surfaced, electric submerged (p. 23) |
| Tower deck | watch crew = lookouts (p. 23) |
| Deck gun | called the **"Deck Casing"** location on p. 24 |
| Flak gun | called the **"Flak Guns"** location on p. 25 |

- Every compartment is tied to one or more of the boat's systems and has a **fixed number of
  crew slots**. Only one slot count is stated (above).

## Crew roles and efficiency (p. 23)
- Crew in a compartment perform that compartment's role; e.g. moving the boat needs men in the
  engine room (diesel on the surface, electric under water); firing the flak guns needs men
  assigned to the flak guns.
- Each compartment needs a certain number of men to work, depending on its size and systems.
- The crew's influence on the compartment's systems is shown by an **efficiency meter**: a
  **green bar under each compartment**. Four states:

| State | Condition |
|-------|-----------|
| None | no crew, or too few to man it |
| Minimal | barely enough crew |
| Normal | the usual number of crew |
| High | extra crew, or very well qualified crew |

- Rule restated by the manual: the compartment's crew efficiency drives the performance of the
  systems in that compartment.

## Crew assignment (p. 23)
At mission start the assignment is preset; in a career the player arranges it before sailing.

| Method | Action | Effect |
|--------|--------|--------|
| 1. From crew quarters | double left-click a compartment **name** | enough men are taken from quarters to make that compartment work; nothing happens if the quarters are empty |
| 1. (reverse) | right-click a compartment name | its crew go to quarters (rest, recovery from wounds) |
| 2. Between two compartments | left-click the destination compartment's name (selects it), then right-click another compartment's name | moves that compartment's crew (all, or as many as needed) to the selected one |
| 2. (individual) | right-click an individual crewman | sends him to the selected compartment |
| 3. Moving individuals | left-drag a crewman | drop him into any compartment that has a free slot |

### Automatic assignments during a mission (p. 23)
1. Whenever the boat is surfaced, a watch crew must be kept at the tower deck (lookouts).
2. When the boat surfaces, a watch crew is put there automatically, provided there are men in
   the crew quarters.
3. When the player uses the guns, the watch crew automatically goes to quarters (to avoid
   needless casualties).
4. When the gun crew is sent below, the watch crew automatically returns to the tower deck.
5. When the boat dives, the engine-room crew automatically moves from the diesel compartment to
   the electric one.

Gun crews can also be ordered via the watch officer (see `deck-and-flak-guns.md`).

## Damage (p. 24)
### Non-repairable damage: hull integrity
- Affects the overall integrity of the hull; **cannot be repaired during a patrol**.
- As integrity drops, the boat's **safe depth decreases**; with heavy integrity loss deep diving
  is no longer possible. (No formula or numbers given.)

### Repairable damage: compartments, locations, systems
- Specific to compartments, locations and systems; the crew can repair them unless they are
  **destroyed**.
- A destroyed system stays lost until the boat returns to base, where it is replaced
  automatically.
- Dead crew must be replaced at base.

### Repair rules
- Crew present at a location repair any minor damage there (compartment/location and systems)
  on their own.
- For heavier damage, form a **repair team**; send it by left-clicking the damaged location on
  the **small submarine silhouette below it** (i.e. in the repair team panel; see screenshot).
- Severity levels of compartment/location damage:

| Severity | Possible consequences | What to do |
|----------|----------------------|------------|
| Moderate | some damage to systems and crew | local crew usually fix it without further action |
| Serious | major damage or destruction of systems, even crew casualties | best to assign a damage control team to the compartment |
| Critical | destroyed systems, casualties, very often flooding | act fast or the boat may be lost |

- **Loss rule:** if any compartment **inside the pressure hull** is destroyed, the boat is lost.
- Silent running stops repairs (see `officer-orders.md`).

## Screenshot: crew management screen (p. 22)
Layout (labels largely illegible):
- **Top left:** a framed "repair team" panel: a row of crewman figures (the team) with a
  portrait slot at the left, a text line under it, and below that a small side-view silhouette
  of the boat with a few highlighted (damaged) locations — the silhouette used to send the
  repair team.
- **Top right:** boat identifier text (number and type, here a Type VII variant) and below it a
  **hull integrity** readout in percent (100 % in the shot).
- **Centre band:** a large side view of the whole boat, bow to the right.
- **Below it, a row of eight compartment boxes**, left (stern) to right (bow), with headings
  readable as: stern torpedo, electric engine, diesel engine, stern quarters, command room,
  sonar/radio, bow quarters, bow torpedo. Each heading has a small round icon before the name.
  Each box holds crew slots: occupied slots show a man's figure or portrait, free slots an empty
  silhouette. Box sizes differ (the bow quarters and bow torpedo boxes are taller with more
  slots).
- **Under the row:** a large empty area in the middle-left (probably the crewman detail area —
  not stated) and, at the lower right, a small grid of six slots (probably the deck/tower/gun
  locations — not stated).
- Shared HUD along the bottom (officer portraits, message log, three dials).

## Open questions / inconsistencies
- The deck gun compartment is "Deck Gun" in the compartment list (p. 22) but "Deck Casing" in
  the deck gun instructions (p. 24).
- Officers' number of qualifications per rank (1, 2, 3?) is not specified.
- No numeric thresholds for the efficiency states, nor slot counts other than Type VII bow
  torpedo room = 15.
- Where exactly the efficiency bar and the tower deck / gun locations appear in the screenshot
  is not legible.
