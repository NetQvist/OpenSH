# .txt — language strings, help text, campaign radio messages, mission briefs

| | |
|-|-|
| **Status** | Confirmed for structure (every file inspected); Likely for field meaning of the campaign messages |
| **Provenance** | All 28 `.txt` files (stock 6, OAE 4, GWX 18; one is a 10-byte stub) opened and statistically summarised; no text copied. Comment line in the message files names the columns. Related: `menu-ini/README.md` covers `*_menu.txt`/`*_help.txt` in depth. |
| **Files** | stock: `Menu/{de,en}_menu.txt`, `Menu/{de,en}_help.txt`, `Campaigns/Campaign/messages_{de,en}.txt`. OAE: `Menu/en_menu.txt`, `Menu/en_help.txt`, `Campaigns/Campaign/messages_en.txt`, `Air/<unit>/<unit>_en.txt` (stub). GWX adds `de/fr` menu and help, `messages_{de,en,fr}.txt`, 7 single-mission brief files (`SingleMissions/<lang>/<Mission>/<Name>.txt`) and two museum stubs `Sea/<unit>/<unit>_fr.txt`. |
| **OpenSH parser** | `[STRINGS]` files: the shared INI dialect (`cfg.md`); campaign radio messages: `opensh_campaign::radio::parse_messages` (Latin-1, sender stripped, `^`/`\|` line breaks, `...` lines dropped); help text: `opensh_formats::help`. Other kinds: not yet. |

## Five different kinds
| Kind | Files | Structure |
|------|-------|-----------|
| String table | `Menu/<lang>_menu.txt` | `[STRINGS]` then `MaxStrings=5000` (stock) and `<id>=<text>` lines with `;` comment lines naming the page. Stock en: 2001 numeric ids 0-4975 (no duplicates; gaps, e.g. 121-125), 35 comment lines. A line `N=` with an empty text is legal. In-string markup: `\|` and `;` splitting sub-strings inside a value (so `;` is **data**, not a comment, in these files; comments are whole lines starting with `;`), `%s %d %c %02d`-style format specifiers (about 280 occurrences in stock en), and colour codes in help text. Stock en 73 KB / 2365 lines, de 82 KB; GWX en/de/fr 87-96 KB, 2637-2678 lines. |
| Help text | `Menu/<lang>_help.txt` | first line: a `#<n>` header comment naming the separator character and giving the tab length in pixels (n = 120 stock, 210 OAE, 250 GWX), then free lines: `# HEADING`, a TAB between key name and description (`1<TAB>Ahead Slow`), and inline colour tags written `` `C0xAARRGGBB` ... `C0x0` `` (backtick-delimited). `#` starts a heading/comment line here. 116 lines stock, 280-330 in the mods. |
| Campaign radio messages | `Campaigns/Campaign/messages_<lang>.txt` | tab-separated table, first line is a `#`-prefixed header naming the 8 columns: begin date `YYYYMMDD`, begin time `HHMM`, end date, end time, message type (0 = send once, 1 = repeat until received), probability %, retransmission interval (minutes), message text. Text begins with an optional sender `@NAME@`, then `^` or `\|` for line breaks (the English files use `@From@^...`; GWX uses `@From@\|date\|text`). Quoted `""` inside text denotes a quote. Rows: stock en 59 / de 39, OAE en 1636+8 short rows (7 columns), GWX en 2587 / de ~1777 / fr ~1155. Message type is `1` almost always (1582 of 2587 GWX rows, 1005 are `0`). |
| Mission brief | `SingleMissions/<lang>/<Mission>/<Name>.txt` (GWX only) | plain free-text paragraphs: title line, then description lines. No key structure. |
| Museum stub | `<unit>_<lang>.txt` | 10-byte file containing only `[MUSEUM]` (the museum `.log` placeholder, see `log.md`; the extension is just different). |

## Help text in detail
From the bytes of the 6 help files (stock en/de, OAE en, GWX en/de/fr) and the layouts' `Page help`:
- Header: the first character is the section separator (`#` in all 6), the digits after it the
  tab length (the header's own comment says so). Every later line starting with `#` is a
  section title; no other `#` lines occur. Sections: stock 4, OAE 8, GWX 9 (en).
- Sections and buttons (Confirmed in the 3 layouts): `Page help`'s section buttons have item
  ids `0x22000001`..`0x22000004` (stock) / `..08` (packs) and labels 3951.. 3958; label `3950+n`
  and id low byte `n` agree for every button, and the label names the file's `n`-th section
  (stock en: NAVIGATION / NAVIGATION CONTROLS, ..., packs: FLOTILLA NEWS II / the 8th). GWX's
  9th section (FLOTILLA NEWS III) has no button. The page's `Help list` (static text, no
  flags) is where the section shows (Likely, by name).
- TABs: 0 to 4 per line; only OAE has runs of 2-4 (58 lines), placed so that the text after
  them lines up in a text editor, not at 2-4 times the tab length (which would leave the
  480-px list box). OpenSH reads a run as one stop (Likely).
- Colour tags: 16 stock, about 200-270 per pack file, always `` `C0xFFFFAAFF` `` before a
  sub-heading and `` `C0x0` `` after it; one GWX German line lacks the opening backtick.
  Colour order read as the layout's `0xRRGGBBAA` (Likely: alpha `FF` last).
- No `|` in any help file.

## Stock vs OAE vs GWX
- Menu strings: stock 2001 ids -> OAE 2557 lines -> GWX 2645 (en); more help text (116 -> 280 -> 330 lines); the help-file header number grows (120 -> 210 -> 250).
- Campaign messages: stock 59 rows (en) -> OAE 1644 -> GWX 2587; GWX adds a French file and a differently formatted sender field.
- `.txt` mission briefs and French strings exist only in GWX.

## Open questions
- Exact escape grammar of menu strings (`\|`, `^`, `%`, backtick codes) - see `menu-ini/README.md`.
- How campaign message sender/receiver fields (`@FROM@ ^TO^` in the stock header comment) are split at runtime.
- The `MaxStrings` limit semantic and whether ids above the file maximum are valid.
