# German U-boat combat flotillas (history)

| | |
|-|-|
| **Status** | Historical reference (one source); not knowledge about the original |
| **Provenance** | uboat.net flotilla pages, accessed 2026-12-11 (ADR 0012): index `https://uboat.net/flotillas/` and `1flo.htm`, `2flo.htm`, `7flo.htm`, `9flo.htm`, `10flo.htm`, `11flo.htm`, `12flo.htm`, `29flo.htm`, `33flo.htm`. Read by a fetch subagent; paraphrased. Commanders not recorded. |

All nine are combat (front) flotillas. Dates are month.year as the source gives them; where
the page header and its history text disagree, the history text is used and the conflict
noted.

| Flotilla | Existed | Bases (from - to) | Types operated (source) | Boats | Role (paraphrase) |
|----------|---------|-------------------|-------------------------|------:|-------------------|
| 1st | 1935-09 - 1944-09 | Kiel 09.35-05.41; Brest 06.41-09.44 | to 1941 IIB, IIC, IID; later VIIB, VIIC, VIIC/41, VIID, XB | 140 | Atlantic; moved to Brest in June 1941 |
| 2nd | 1936-09 - 1944-08 | Wilhelmshaven 09.36-05.40 (first weeks Kiel); Wilhelmshaven/Lorient 06.40-05.41; Lorient 06.41-08.44 | to 1941 IA, VIIA, VIIC, IX, IXC, IXC/40, XB; later IX, IXB, IXC | 91 | Atlantic; last boats left Lorient for Norway in August 1944 |
| 7th | 1938-06 - 1945-05 | Kiel 06.38-09.40; Kiel/St. Nazaire 09.40-05.41; St. Nazaire 06.41-05.45 | VIIB, VIIC, VIIC/41, UA | 111 | Atlantic; most boats left for Norway in Aug/Sep 1944; the last left St. Nazaire in May 1945 |
| 9th | autumn 1941 - 1944-09 | Brest 10.41-09.44 | VIIC, VIIC/41, VIID | 84 | Atlantic from Brest; first boat arrived March 1942 |
| 10th | 1942-01 - 1944-08 (base table to 10.44) | Lorient 01.42-10.44 | IXC, IXC/40, XB, XIV | 80 | Long-range boats from Lorient |
| 11th | 1942-05 - 1945-05 | Bergen 05.42-05.45 | VIIC, VIIC/41, XXI, XXIII | 190 | North Sea and Arctic convoy routes; absorbed boats from France in Sept 1944 |
| 12th | 1942-10 - 1944-08 | Bordeaux 10.42-08.44 | VIIF, IXD, XB, XIV | 46 | Long-range: South Atlantic and Indian Ocean |
| 29th | 1941-12 - 1944-09 | La Spezia 12.41-08.43; Toulon 08.43-09.44 (also Pola, Marseille, Salamis) | VIIB, VIIC | 52 | Mediterranean only; last boats scuttled at Salamis in Sept 1944 |
| 33rd | 1944-09 - 1945-05 | Flensburg 09.44-05.45 (some boats in Penang and Djakarta) | VIIC, IXC, IXC/40, IXD, XB | 76 | Late-war long-range boats back from France; some in East Asia |

## Compared with the data

Set beside the stock `Flotilla.cfg` tables in `../content/rules/flotillas.md`:

- **Same set of flotillas, except the 9th:** the stock data has the 1st, 2nd, 7th, 10th, 11th,
  29th, 12th and 33rd; the 9th is not among them.
- **Bases agree in place, dates differ.** The data moves the 1st to Brest in 1940-08 (history
  06.41) and starts it at Wilhelmshaven (history: Kiel); the 2nd to Lorient in 1940-09
  (history 06.40-06.41, a transition); the 7th to St. Nazaire in 1940-09 (history 09.40) and
  to Bergen in 1944-08 (history: St. Nazaire until 05.45, most boats to Norway in 1944). The
  10th and 11th start in 1941-01 in the data, a year before history (01.42, 05.42). The 12th
  (Bordeaux 10.42-08.44) matches exactly. The 29th's La Spezia starts in 1941-09 (history
  12.41) and Toulon in 1943-09 (history 08.43).
- **The 33rd**: data gives Flensburg 1944-09 to 1945-06 (history 05.45) with theatre string
  "Mediterranean Sea"; historically it was a long-range flotilla with boats in East Asia.
  OAE/GWX move it to the Black Sea (`notes/content/rules/flotillas.md`). The mods also add Penang and
  Jakarta as bases, which matches the source's East-Asia note.
- **Boat types**: the data's start boats (VIIB/VIIC/VIIC/41 for the 1st, 7th, 11th, 29th;
  IXB/IXC for the 2nd, 10th, 12th) fall within the types the source lists, except the 1st's
  1939 IIA (history: II types before 1941, but IIB/IIC/IID, not IIA) and the 12th's IXB/IXC
  (history: VIIF, IXD, XB, XIV).
