# .ini — UI layout and rank-badge tables

| | |
|-|-|
| **Status** | Confirmed (syntax; all files parsed with the shared dialect, `cfg.md`); Likely for key meaning (see `menu-ini/README.md`) |
| **Provenance** | All 7 `.ini` files of stock/OAE/GWX read as bytes and parsed; key catalogue for the large menu file by statistics (stock: 2816 sections). Meaning of the menu keys is documented by another note, `menu-ini/README.md`; only syntax and the small file are covered here. |
| **Files** | stock 2 / OAE 3 / GWX 2. `Menu/menu_1024_768.ini` (all three sets; stock 1.1 MB) and `Crew/Body/Body01/Ranks.ini` (all three sets; OAE also `Crew/Body/Ranks.ini`). |
| **OpenSH parser** | not yet (shared `opensh-formats::ini`) |

## Layout
Same dialect as `.cfg` (`cfg.md`): CRLF, `;` comments (inline too: 16 881 inline comments in the menu
file), `[Section]`, `Key=value`, keys with spaces and indices (`Mat 0`, `Crop 3`). 4 of 7 files parse strictly; the others have
duplicate keys (OAE `Ranks.ini`, GWX menu file) or typo lines `MatFlags;0x1` / `MatFlags0x1` (OAE and GWX menu file).

### Menu/menu_1024_768.ini
Role: the whole 2D GUI definition, saved by a layout editor (`[Menu Editor]` section with editor window state, background
colour `Bakground color=0xRRGGBBAA`, `[Fonts]` with `Fonts=18` and `Font<N>=<tga path>`, `[Settings]` with
`SlidingSpeed` and `CmdStatesColors`, `[Main groups and pages]` with `GroupsNo=87` and `<n>=<hexid>;<comment>`).
Then one section per widget: `[G<group> I<item>]` (`G12 I34`; variants `G12a`, `G12b`... `G<f>` appear: 8 section-name patterns),
each with `Type` (1026-1041), `ItemId`/`ParentId` hex ids (parent in the high byte), `Pos=x,y,w,h` (1024x768 space),
`Materials=n`, `Mat <J>=<path>`/`Crop <J>=l,t,w,h` pairs, `Display`, `Color=0xRRGGBBAA`, `StatesColors=` (4 colours),
`MatFlags`/`TexFmt` (hex), text keys (`Font`, `TextFlags`, `Text=<string id>`, `TooltipText=<string id>`, `TextId<N>`),
list/scroll keys (`MaxNumItems`, `VisibleItems`, `NumItems`, `AllocationType`, `AllocationParameter`), `Drag`, `NeedFocus`, `SelOne`,
`IdGroup`, `LoadingMode`, `File=<other menu ini path>` (a reference to a file `menu_UBoats.ini` that is not shipped), etc.
Statistics (stock): about 1926 items in the plain-`G n I m` family with `pos` (1926/1926), `ItemId` (1926), 5990 `Mat` and 4971 `Crop` entries.
String ids point into `Menu/<lang>_menu.txt` (`txt.md`). Full semantics: `menu-ini/overview.md`.

### Crew/Body/Body01/Ranks.ini
`[RANKS]` (`RanksNo=11`, `TgaFile=<tga>`) then `[RANK N] ;<comment>` blocks with `DDim=w,h`, `DCrop=u,v`
(destination rectangle fractions), `SDim=w,h`, `SCrop0..2=u,v` (source rectangles in the badge texture; 1-3 crops per rank). Fractions of
a texture, 0-1. A rank decoration atlas description. OAE `Ranks.ini` has repeated keys inside a rank (alternate crop sets
for the tower/deck gun/flak gun, per the inline comments).

## Stock vs OAE vs GWX
- Menu file: 1.10 MB stock, larger in OAE/GWX (more widgets); all three differ from each other (stock vs OAE: differs; stock vs GWX: differs).
- OAE adds a second `Ranks.ini` (`Crew/Body/Ranks.ini`). Syntax unchanged; the mods introduce the only duplicate-key and typo lines.

## Open questions
- Exact semantics of widget `Type` codes, flags and ids - see `menu-ini/README.md`.
- Whether the two OAE `Ranks.ini` files are alternatives per body model.
