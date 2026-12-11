# Mission editor: triggers and events

| | |
|-|-|
| **Status** | Confirmed (stock manual, text and dialog screenshots); in-game behaviour still to be observed |
| **Provenance** | Stock English mission-editor manual, PDF pages 9–11: text plus the Triggers dialog (p. 10) and Events dialog (p. 11) screenshots, read 2026-12-11; second pass with every image viewed and enlarged. Paraphrased, not copied. |

Triggers are conditions checked during play; events are actions that happen when a trigger
or a combination of triggers fires. Events can show objectives, deliver messages to the
player, and make scripted units appear. Both are named entries in a list, edited in dialogs
with Add/Delete buttons and Accept/Cancel. Neither dialog shows a name field (the names
appear in the lists; how they are entered is not shown).

## Triggers dialog (Mission > Triggers, p. 10)

Left: **Triggers List**, buttons **Add Trigger** / **Delete Trigger**. Example list entries:
"Threat Area" (selected) and "AirTrigger". Right: fields for the selected trigger. Fields not
used by the chosen type are greyed and may keep stale values.

| Field | Control | Example (selected trigger = Reach Zone) |
|-------|---------|------------------------------------------|
| Trigger Type | drop-down | Reach Zone |
| Objective Name | drop-down (objectives) | empty, greyed |
| Objective State | drop-down | empty, greyed |
| Instance Name | drop-down (unit/group instances) | a convoy name, greyed (stale) |
| Class Name | drop-down (unit classes) | a light-cruiser class, greyed (stale) |
| Map Zone | drop-down (map zones) | "Convoy Air Cover", enabled |
| Date: Year / Month / Day | three numeric boxes | empty, disabled |
| Time: Hour / Minute | two numeric boxes | empty, disabled |
| Units To Destroy | numeric box | empty, disabled |
| Tonnage | numeric box | empty, disabled |
| Type (next to Tonnage) | drop-down | "Any", greyed |

### Trigger types and the fields each uses

The six types are those the text lists; the field mapping is inferred from the field
labels and the Reach Zone example (only Reach Zone is pictured).

| Trigger Type | Fires when (text) | Fields used |
|--------------|-------------------|-------------|
| Reach Zone | The player's U-boat reaches a given map zone. The manual notes it fits multiplayer poorly (which player?). | Map Zone (confirmed by screenshot) |
| Time | A period of time has passed since mission start. | Date (Y/M/D), Time (H/M) — inferred |
| Unit destroyed | A specific unit in the mission is destroyed. | Instance Name — inferred |
| Class destroyed | A given number of entities of a given class are destroyed. | Class Name, Units To Destroy — inferred |
| Objective | The named objective is achieved. | Objective Name, Objective State — inferred |
| Tonnage | The player has sunk a given shipping tonnage. | Tonnage, Type — inferred |

**Time trigger — unresolved.** The text speaks of elapsed time since mission start, but the
only time inputs in the dialog are labelled Date (Year/Month/Day) and Time (Hour/Minute),
which look absolute. Both readings remain possible: an absolute in-game date/time at which
the trigger fires, or a duration entered in those boxes. The screenshot shows the boxes
empty (Reach Zone selected), so no example value helps.

**Objective trigger:** the text says it fires when the objective is achieved, but the
dialog has an **Objective State** selector, so the trigger probably tests for a chosen state
(e.g. completed or failed); the option list is not visible.

Other open points: whose kills count for Class destroyed (player only or anyone) is not
stated; Tonnage "Type" options other than "Any" are not shown.

## Events dialog (Mission > Events, p. 11)

Left: **Events List**, buttons **Add Event** / **Delete Event**. Example entries:
"AirGroup3" (selected), "AirGroup4", "AirGroup5", "Convoy Air Cover". Right, for the
selected event (buttons **Accept**, **Cancel** at the bottom):

| Field | Control | Example (AirGroup3) |
|-------|---------|---------------------|
| Event Type | drop-down | Update Instance |
| Objective Name | drop-down (objectives) | empty, greyed |
| Objective Commands | three check boxes: **Show**, **Fail**, **Complete** | all unchecked, greyed |
| Instance Name | drop-down (instances) | "LW3" (an air group, by the naming), enabled |
| Instance Commands | two check boxes: **Spawn**, **Delete** | Spawn checked, Delete unchecked |
| Message | multi-line text with scroll bar | empty, disabled |
| Message Repeats Until Received | check box | unchecked, greyed |
| Message is critical | check box | unchecked, greyed |
| Triggers | list box with buttons **Add Trigger** / **Delete Trigger** | one entry: "AirTrigger" |
| (unlabelled) | wide empty box below the trigger list | purpose not explained (perhaps a description or a status line) |

### Event types

Only **Update Instance** is visible. From the greyed field groups, the dialog evidently
serves (at least) three kinds of action — the corresponding type names are not shown:

| Action group | Fields | Purpose (text) |
|--------------|--------|----------------|
| Objective update | Objective Name + Show / Fail / Complete | Control the display of objectives (reveal hidden ones), and set their outcome. |
| Instance update ("Update Instance") | Instance Name + Spawn / Delete | Make scripted units appear (Spawn) or remove them (Delete). |
| Message | Message text + repeat-until-received + critical flags | Send a message to the player. |

Because the command fields are check boxes, one event could in principle set several
commands of its group at once (e.g. Show and Complete); whether that is meaningful is not
stated. "Repeats until received" and "critical" are not explained; they suggest radio
message delivery that can be missed (e.g. while submerged) and a priority flag — inference.

### What the example implies

- Instances can exist in the mission but stay **unspawned** until an event spawns them
  ("LW3" spawned by event AirGroup3 when "AirTrigger" fires). So units/groups need a flag
  like "appears only when spawned"; how that flag is set on a unit is not shown.
- Event names and map-zone names are free text and may coincide ("Convoy Air Cover" is both
  an event and a map zone).
- Several events (AirGroup3/4/5) appear to share one trigger to launch several groups at once
  (inference from names; only AirGroup3's trigger list is shown).

### How multiple triggers combine — unresolved

An event holds a **list** of triggers (Add/Delete Trigger), and the text says events happen
when "a trigger, or a combination of triggers" fires. Whether a list of several triggers
means all must have fired (AND) or any one (OR) is not stated, and the example list holds
only one trigger. There is no visible AND/OR selector in the dialog, which suggests a fixed
rule. Also unknown: whether an event can fire more than once, and whether triggers latch
once fired.
