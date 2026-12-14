# Weather sound inside the hull and on the briefing page

| | |
|-|-|
| **Provenance** | The observer, 2026-12-13 (account in words, comparing OpenSH with play of the original); the background beds from the sound definition table (`.sdl`, `notes/formats/sdl.md`). |
| **Confidence** | Likely (the observer's account; "very faint" not measured). |
| **Code** | `opensh::window::frame::heard_inside`, `opensh::view::ViewMode::vantage`, `opensh_gamesound::sound_map::{listening, beds}`. |

## The observer's account (2026-12-13)
- "Wind and rain noise can be heard inside the control room; if so it should be very faint, now
  it's like you are outside." Inside the hull the weather is at most very faint.
- "The mission briefing screen also has the rain sound", "and radio room": neither the mission
  orders page nor the radio room should sound like the deck.

## Reading
- The sound table gives the inside of the hull its own background bed (`Ambient.Interior`,
  category 2 beside the ocean skyline, hydrophone and underwater beds). OpenSH plays it alone
  inside: no outside wind, rain or sea bed (*our reading*: no faint share added; open in
  `documentation/open-values.md`).
- Cause in OpenSH: the listening place followed the camera behind the room or page (the deck
  camera at the bridge), so the rooms (command room, its free camera, radio room) and the 2D
  pages (mission orders, captain's log, radio messages) were heard on deck.
