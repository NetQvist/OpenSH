# .log — museum unit info text (and Naval Academy lesson text)

| | |
|-|-|
| **Status** | Confirmed (every file parsed); Likely for the role (museum info panel, matching the museum observed in the observer's screenshots of the original, 2026-12-11, `notes/observed/ui/museum.md`) |
| **Provenance** | All 1195 `.log` files of stock/OAE/GWX read as bytes and parsed with the shared INI dialect (`cfg.md`); structure/statistics only - text content is not copied. Role from the file placement next to unit files and from the museum description in `notes/observed/ui/museum.md` and `notes/manual/game-modes-and-menus.md`. |
| **Files** | stock 150 / OAE 257 / GWX 788. By folder: `Sea` 98/185/517, `Air` 26/30/194, `Submarine` 16/37/62, `NavalAcademy` 10/5/15 (stock 150 = 140 museum + 10 academy). No `Land` logs. |
| **OpenSH parser** | `opensh-ui::screens::museum::museum_text` (the museum's Info: `[MUSEUM] Text`, lenient about a value continued on the next line, cp1252) and `info_text` (language file, else English); `opensh-sim::data` reads the boats' dive time; the academy manual logs: `opensh-ui::screens::academy::manual_pages` |

## Two kinds of .log
### 1. Museum info: `<Unit>/<Base>_<lang>.log`
Name pattern: `<Base>_en.log`, `<Base>_ge.log` (German), and in GWX `<Base>_fr.log` (French) and one `_de.log`. A few OAE/GWX
files lack the language suffix (3 files: names like `<Class> Type.log` or `NMSTR.log`). Counts of the language suffix:
stock en 75 / ge 75; OAE en 238, ge 13, fr 4; GWX en 268, fr 260, ge 258, de 1. Per unit folder the files line up with the
unit's other files: of the unit folders with a cfg, `_en.log` exists for 66/97 (stock), 227/300 (OAE), 261/335 (GWX);
`_ge.log` 66 / 12 / 250; `_fr.log` 0 / 4 / 253.

Layout - a single section with a single key:

```
[MUSEUM]
Text=<field>|<field>|...
```

| Element | Rule |
|---------|------|
| Section | `[MUSEUM]` in every museum log (files start with it; 30 files start with a blank line first). Name matching case-insensitive. |
| `Text` | One long line. Fields separated by `\|`; an **empty field** (`\|\|`) = blank line in the panel. A field is either a heading (`Torpedoes:`), a `Label: value` pair (`Displacement: 2,325 t`, `Length: 115 m`, `Max speed: 138kts`), or a list line (`4 x 40mm`). Units are part of the text (t, m, knots, kts, miles); numbers use `,` thousands separators. There is no further structure; values are display strings, not data to parse. |
| Label vocabulary (English, most frequent) | ships: `Displacement`, `Length`, `Beam`, `Draft`, `Mast`, `Speed`/`Max speed`, `Main Battery`, `Secondary Battery`, `Anti-Aircraft Battery`, `Torpedoes`, `ASW`, `Tonnage`; aircraft: `Type`, `Max speed`, `Combat Range`/`Range`, `Wingspan`, `Service Ceiling`, `Power`, `Crew`, `Guns`, `Ordnance`, `Ordnance in game`, `Special`; submarines: `Diving depth`, `Dive time`, `Bow tubes`, `Stern tubes`, `Officers`, `Petty officers`, `Sailors`, `Defence Guns`. German/French files use localized labels (e.g. French labels start `Type :` with a space before the colon). |
| Echoes of the unit cfg | The numeric values mirror `[Unit]` data (`Length`, `Width`/Beam, `Draft`, `Mast`, `Displacement`, `MaxSpeed`) but are independent text; no evidence in the data that one is derived from the other (not tested: values compared by eye only). |

Read by OpenSH (`opensh-sim::data`, 2026-12-12): the submarines' `Dive time: <n> sec` field
of `<Base>_en.log` (the first number after the label), used for the main-tank flood time
(`documentation/simulation/README.md`, "Per-boat handling"). Values per boat type
(`notes/content/units/boat-handling.md`): IIA 35, IID 25, VIIB 30, VIIC 27, IXB 35, IXC 37,
IXD2 42, XXI 25 s, the same in all three sets for the boats they share; mod-only boats
9-42 s. Being game data, the field is used even though its meaning (to which depth, from
which speed) is not stated; it orders the boats as the dives observed by an agent playing
the original stock game (2026-12-12) do, but does not equal them (a VIIC crash-diving from
10 kt is at periscope depth after about 20 s, museum 27 s; a IXC from flank after about
40 s, museum 37 s).

Distribution of `Text` in the data: stock 140 museum logs all have a non-empty `Text` (plus 10
academy logs). OAE has **207 placeholder logs** with only the `[MUSEUM]` header and no `Text` key
(9-14 bytes) and 45 logs with text, 252 museum logs, plus 5 academy logs = 257 (45 rechecked
2026-12-12); GWX 773 with text (and 15 academy logs) = 788.

Malformation: 5 files (e.g. a torpedo-bomber log, a destroyer log, academy lesson logs) have a `Text=` / `EntryText=` value that
is continued on the **next physical line** (a stray CRLF inside the value). A strict key=value parser sees a "bad line"; a lenient parser should append
a following non-section, non-`key=` line to the previous value (join with `\|`-equivalent line break).

Encoding: ASCII in 611 files, otherwise single-byte cp1252/Latin-1 (584 files with bytes >= 0x80: accented
letters in French/German text). Line endings: 833 CRLF, 362 LF-only (OAE 26, GWX 336; stock 0).

### 2. Naval Academy lesson text: `NavalAcademy/<Lesson>/NavalAcademyManual_<lang>.log`
Same dialect, different sections (6 files in the three sets, one per language per lesson):

| Section | Keys | Meaning |
|---------|------|---------|
| `[Log Entry N]` (N from 0, 26 in the Convoy Attack lesson) | `Type=0` (always 0 in 870 entries), `EntryText=<line>` (list-separator form `\|` in 311 of 870 entries) | one paragraph/heading of the lesson text, in order |
| `[PageImg]` | `Nb=8`, `Mat0..7=`, `Crop0..7=` (always empty in all 29 sections) | image slots of the lesson pages, unused in data |

Layout of a lesson (`opensh_ui::screens::academy::manual_pages`, from the bytes and the observed
panel): a short entry (at most 48 bytes) without a full stop is a heading, the entries after it
(up to the next heading) its paragraphs; `|` inside an entry is a line break (the shortcut lists:
"1 key Ahead Slow|2 key ..."). The longest page by this grouping is 16 to 17 lines
(navigation lesson, GWX), more than the panel's 13: pages are cut to the panel. One file is empty:
OAE's Naval Artillery lesson is 17 bytes, `[Log Entry 0]` and nothing else (all other lessons
of the three sets have entries); stock has English and German lessons only, GWX also French.

Referenced by `Cfg/Localization.cfg` `[NavalAcademyManual]` (`0=NavalAcademyManual_en.log`, `1=..._ge.log`, `2=..._fr.log`).
Not to be confused with `NavalAcademy/**/Media.cfg` (loading screen map).

## Stock vs OAE vs GWX
- Count 150 / 257 / 788; GWX adds French logs and logs for many more units; OAE adds many units but 207 of its 257 logs are empty placeholders.
- Path-matched: stock vs OAE 8 identical, 60 differ, 82 only in stock, 189 only OAE; stock vs GWX 18 identical, 130 differ, 2 only stock, 640 only GWX; OAE vs GWX 24 identical, 137 differ.
- Line endings: stock CRLF only; OAE/GWX mix LF-only logs in (362 files) - a parser must accept both.
- Same syntax; new label words appear in GWX (`Ordnance in game`, `Special`, `Defence Guns`, `Tonnage`).

## Open questions
- The museum's own column "Info" (observer's screenshots of the original, 2026-12-11, `notes/observed/ui/museum.md`) shows these fields; whether `\|` can also mean a page break is unknown.
- Which language file is chosen when only one exists (fallback to English?) - not determinable from data; compare with `Cfg/Localization.cfg`.
- Whether the engine picks `_fr.log` for a French setting (`Localization.cfg` lists only two languages in stock).
