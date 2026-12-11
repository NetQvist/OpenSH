# Mission editor: mission parameters, weather and objectives

| | |
|-|-|
| **Status** | Confirmed (stock manual, text and dialog screenshots); in-game behaviour still to be observed |
| **Provenance** | Stock English mission-editor manual, PDF pages 7–9: text plus the Parameters dialog (p. 8) and Objectives dialog (p. 9) screenshots, read 2026-12-11; second pass with every image viewed and enlarged. Paraphrased, not copied. |

The manual calls mission parameters vital for a mission but unimportant for campaign data.

## Parameters dialog (Mission > Parameters, p. 8)

The dialog's title bar is empty in the screenshot. Buttons: **Accept**, **Cancel**. Field
order and example values as shown (example mission: a 1942 Mediterranean convoy battle):

| Field (label as shown) | Control | Unit / range shown on the label | Example value | Meaning (text) |
|------------------------|---------|---------------------------------|---------------|----------------|
| Title | single-line text | – | a convoy operation name | The text calls it "Mission name": not used in play, only to tell missions apart. |
| Mission Start | read-only display `YYYY:MM:DD HH:MM` | – | `1942:08:12 05:45` | Combines Start Date and Start Time (derived, not edited here). |
| Briefing | multi-line text with scroll bar | – | several lines: a place/date line, a "BRIEFING" heading with the situation and orders, a "PRIMARY OBJECTIVE" heading with a one-line goal | What the player(s) read. Formatting is free text; the headings are written by the author, not generated. |
| Mission Type | two radio buttons: **Single Player** / **Multi Player** | – | Single Player | Decides how many controllable submarines must/can be placed. The file must still be saved into the matching folder. |
| Start Date: Year, Month, Day | three numeric text boxes | – | 1942, 8, 12 | Limits which units may take part, by historical availability. |
| Start Time: Hour, Minute | two numeric text boxes | – | 5, 45 | Changes play drastically (e.g. day vs night). |
| *Weather* group box: | | | | Weather affects sensor efficiency, weapon reliability and combat in general. |
| Clouds | drop-down | – | Medium | Starting cloud cover. |
| Clouds Variation | drop-down | – | Small Changes | How far clouds may drift from the start. |
| Precipitations | drop-down | – | None | Starting precipitation. |
| Precipitations Variation | drop-down | – | Small Changes | |
| Fog | drop-down | – | None | Starting fog. |
| Fog Variation | drop-down | – | Small Changes | |
| Wind Speed | numeric text box | "m/s, max 15" | 5 | Starting wind speed. |
| Wind Variation | drop-down | – | Small Changes | |
| Wind Heading | numeric text box | "0-360" (degrees) | 50 | Wind direction. Whether this is the direction the wind blows from or towards is not stated. |
| Weather Changing Interval | numeric text box, suffix "Hours" | "min: 2h, max: 96h" | 8 | How soon the weather may change. |

Observations:

- Minimum for wind speed is not printed (presumably 0). Day/month/hour ranges are not
  printed either.
- Wind direction has **no** variation control; only wind speed has one (labelled "Wind
  Variation").
- Drop-down option lists are **not** visible: the screenshot shows only the selected values
  (Medium; None; Small Changes). Full lists remain unknown. "Small Changes" implies at least
  one other variation level (e.g. none/large), but that is a guess.
- The text describes the date/time fields as filtering units by availability; it does not
  say what happens to already placed units that fall outside the new dates.
- The dialog has no field for the mission's map area, player boat type or difficulty: those
  must come from placed units (human-controlled units are required by validation).

## Objectives (Mission > Objectives, p. 9)

### Importance types (text)

| Objective Type | Meaning |
|----------------|---------|
| Primary | Must be achieved for the mission to count as completed. |
| Secondary | Optional; only a sense of achievement. |
| Hidden | The player does not see it until it is revealed with triggers and events. |

Inference: "mission completed" = all primary objectives achieved; the manual does not say
whether one failed primary objective fails the mission.

### Objectives dialog (screenshot)

Left side: **Objectives List** with buttons **Add Objective** and **Delete Objective**
(example entry: a sentence-like name about merchant ships being priority targets). Right
side, for the selected objective; buttons **Accept**, **Cancel**:

| Field | Control | Example | State in example |
|-------|---------|---------|------------------|
| Objective | drop-down of objective kinds | Sink Tonnage | enabled |
| Objective Type | drop-down | Primary | enabled (so Primary/Secondary/Hidden is a drop-down, not radio buttons) |
| Unit Class | drop-down of unit classes | a light-cruiser class | **greyed** — not used by Sink Tonnage; leftover value |
| Map Zone | drop-down of map zones | empty | **greyed** |
| Tons | numeric text box | 20000 | enabled |
| Tonnage Type | drop-down | Merchant | enabled |
| Renown Awarded | numeric text box | 1000 | enabled (renown is the career scoring currency; given on achieving the objective — inference) |

Notes:

- There is **no name field** in the dialog, yet the list shows a descriptive name. The
  manual does not show where the name is entered (perhaps in-place in the list, or in a
  prompt on Add Objective). The name is what triggers and events reference, and it is
  presumably the text the player sees.
- Only one objective kind ("Sink Tonnage") is visible. The greyed **Unit Class** and **Map
  Zone** fields imply other kinds that use a unit class (e.g. sink/destroy a class) and a map
  zone (e.g. reach/patrol a zone). This is inference; the full kind list is not shown.
- Tonnage Type options other than "Merchant" are not shown; the trigger dialog's tonnage
  "Type" field shows "Any", which is probably an option of the same list (inference).
- Objective states appear elsewhere: the trigger dialog has an **Objective State** drop-down
  and events can **Show**, **Fail** or **Complete** an objective, so an objective has at
  least visibility (hidden/shown) and an outcome (pending/completed/failed). See
  `mission-editor-triggers-events.md`.
