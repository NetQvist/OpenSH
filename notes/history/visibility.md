# Visual detection at sea (history)

| | |
|-|-|
| **Status** | Historical reference (few figures found); not knowledge about the original |
| **Provenance** | All accessed 2026-12-12 (ADR 0012). **[T]** "Interrogation of U-Boat Survivors, Cumulative Edition", chapter XI "U-Boat Strategy and Tactics" (British, wartime), `https://www.uboatarchive.net/KTB/KTBNotesTacticsCumulativeEdition.htm`. **[M]** US Navy *Lookout Manual* (NavPers 170069), `https://www.ibiblio.org/hyperwar/USN/ref/Lookouts/index.html`. **[P]** "Preliminary U-boat Information for U-boat Type VIIC" (1940), `https://uboatarchive.net/Manual/Manual.htm`. Text in our own words. |

- Convoys were usually first sighted by U-boats at about 10–15 nm (18–28 km) **[T]**;
  patrol lines spaced boats about 20 nm apart.
- Lookouts **[M]**: aircraft seen by eye at about 6000 yd, two to three times that with
  binoculars; daylight search in 5° steps of about 1 s each; full night vision after about
  30 min of dark adaptation (partial after 10 min); an attack periscope shows only a few
  inches in calm seas and is typically up about 10 s at a time.
- Heights **[P]**: Type VIIC tower top 4.7 m above the waterline (see
  `uboat-performance.md`), so a lookout's eye is about 5 m up.
- Surfaced U-boats attacked at night because their low silhouette was hard to see; no
  allowed source with a night sighting range was found.

## Compared with the data and the model

The visual model's constants are data (`Sim.cfg`, `Sensors.cfg`, `Contacts.cfg`) except the
nominal range (20 km, the data's long contact range) and the silhouette and eye heights
(guesses). A single 78 m merchant is seen from the bridge at about 11 km by clear day,
below the historical 18–28 km for a whole convoy (many ships, smoke). Bridge eye 5 m agrees
with the tower height. No change made.
