# Escorts at night: star shells, searchlight, the contact dialog

| | |
|-|-|
| **Status** | Likely (three tries; sizes measured from screenshots) |
| **Provenance** | observed by an agent playing the original stock game (2026-12-12); stock data, set-up below. |

Observed by an agent playing the original stock game (2026-12-12). One mission made for it:
15 January 1941, 22:00, calm, moonless, open North Atlantic; a surfaced Type VIIC at one
third (9–10 kn) towards three merchants 4 km north with two destroyers as escorts (2.5 and
5.5 km north). Bridge view, 1024 x 768, compression 1x, a shot about every 6 s; three tries.
Screenshots local only. The timings are in `documentation/simulation/escorts.md` ("Escorts at night"); this
note keeps the look. The timings stay recorded here and there: the observer decided (2026-12-17)
that the two-team specification wins over our values fitted to observed detection timings
(twoteam/ai_escorts_spec_two_team.md 2.3–2.5 (A)), while observations are still taken into
account. The hull night-light floor fitted to these tries (sighted at about 2.3 km within a
minute) was dropped from the enemy's detection; by the rule the destroyers see the boat
bow-on near 800 m after about 145 s on average (estimate), a disagreement put to the
analysis team. Their round-3 answer (twoteam/answers_round3_detect.md, observed night escorts
(A for the rule, A? for the reconciliation)) keeps the rule and expects the boat on diesels to
be heard first; built exactly so, OpenSH's escorts at the sky clock's 0.14 sighted the boat at
1.4–1.7 km after 183, 297 and 418 s (three seeds, 2026-12-18, `real_asw_night_surfaced_boat`),
not heard first because the escorts' hydrophone records reach only 10 m and more down (data);
put back to the analysis team. The same decision covers the hydrophone account of 2026-12-12
(`documentation/simulation/sensors-periscopes-acoustic.md`). Sizes measured from the screenshots (our measurements).

- **The dark**: without a light the sea is almost black, a faint dark blue band at the
  horizon and stars; only the horizon line can be made out.
- **Star shell, rising**: a small greenish-white dot (a few pixels with a faint glow) rising
  in the dark sky above the horizon.
- **Star shell, burning**: a soft white glow with a halo, not a sharp point and not blown
  out: about 130–140 px across, its middle about 80/255 grey; no smoke and no flash. It
  hangs in the sky, sinking slowly, for about half a minute (in view from about 64 s to
  130 s or later across two shells), then the next one follows.
- **Under a star shell** the sea under it and the escorts' hulls show grey-blue and the
  horizon is plain; after the loss the results screen's background showed a pool of light
  on the water under a shell at the top left.
- **Searchlight**: on the escort at about 150 s, about 2 km off: a bright white disc about
  130 px across with a beam pointing across the water to one side, the escort's grey hull
  and superstructure visible round it.
- **Gunfire at night**: short muzzle flashes and white splashes at the horizon, as by day.
- **Messages**: "WE: We're under attack, sir!", then damage lines ("CE: Forward Deck
  damaged, sir!", "CE: Hull damaged, sir!", "CE: We're taking damage, sir!", later "CE: We
  have flooding, sir!").
- **The contact dialog** ("WARSHIP SPOTTED!" with three answers and "Set as default
  action") came back after it was answered and stayed over the picture for the rest of the
  run, see-through, with the game running behind it; keys did not reach the game while it
  was open; ticking "Set as default action" did not stop it.
- **Mission results** after the loss: "U-Boat destroyed.", over the night scene round the
  wreck (camera circling, star shell and searchlight in view).

Still open: the scene from the external camera; the interval between shells; the
searchlight seen beam-on and from the side.

The same decision covers the rule of thumb for periscope sightings and the escorts' night
searchlights (finaltest, 2026-12-18, the detection rule on the stock data): an escort sees a
periscope at 1200 m at 2 kn after about 17 s, sees 20 s looks at 1200 m and a still scope at
2 km, and a cargo ship sees as well as an escort (`tests/it/periscope.rs`; observed: short
looks and merchants' lookouts usually miss it); by night (light 0.14) a destroyer lights a
stopped surfaced boat at 400 m after 35 s (stock), 27 s (OAE), 168 s (GWX) and does not see
her at 1000 m in 10 minutes (`real_gunfire_escort_searchlights`; with the earlier fitted night
rule she was lit at 1500 m after 27–46 s). The observations stay recorded in
`documentation/simulation/sensors-periscopes-acoustic.md` and here.

Round 4 (twoteam/answers_round4_detect.md, AI 2.6 (A; A? for the reconciliation), 2.14 (A for
the rules, A? for the figures)): the specification is used, the observations above stay as
they are. The stock enemy hydrophones and sonars (height band −300 to −10 m, heights above
the sea) never hear the surfaced boat; the light on her now comes from the stock light table
(clear sky's lowest key: ambient 0.072, sun-light term up to 0.065 by bearing, so 0.072–0.137;
the moon no light). `real_asw_night_surfaced_boat` (stock, 2026-12-18, three seeds): at 0.072
not seen in 10 min, 453 s at 1428 m, 418 s at 1374 m; at 0.137 297 s at 1407 m, 183 s at
1714 m, 418 s at 1374 m (before, at the sky clock's 0.14: 183, 297, 418 s at 1.4–1.7 km;
observed: about 2.3 km within a minute). The analysis team leaves the observed minute to
radar (stock escorts link it from mid-1941; this January 1941 destroyer has none) or extra
light on the boat. The periscope now shows only its masts above the water, √(area ÷ `Enemy
surface factor`), no feather (`tests/it/periscope.rs`, the synthetic boat's 0.3 m × 1 m head,
2026-12-18): at 1200 m never seen (before: 17.2 s; observed rule of thumb 20–90 s), at 300 m
7–193 s over 16 seeds (median 43 s), at 600 m median 111 s, at 1000 m 5 of 16 within 20 min;
20 s looks seen at 300 m for 5 of 8 seeds, at 1200 m never (before: seen at 1200 m);
at night (light 0.1) or in sea state 6 not even at 300 m (before: at night seen at 400 m);
merchants see as escorts do (observed: much worse). The searchlight test sets the night's light by hand
(0.14, no clock): stock still lit at 400 m after 34.5 s.

Round 9 (twoteam/answers_round9_sensors.md gfxflood r7 AI 2.4 (A)): a fire lights its
surroundings only where its effect carries a light in the data; as read by the analysis team
stock's and GWX's fire effects carry none, so a burning ship in stock no longer lights
herself or her neighbours for the enemy's eyes (before: our fire light 40 m from her centre
in every set). Synthetic test with an OAE-like big fire light (2.7 m up, 300 m range): a
tanker at night is gained from 20 km burning against none within 20 km dark in 3 min (the
test's cap; before, without the data's light, any set). Star shells now burn 250–350 m above
their point (before 300 m). Whether burning ships are seen farther at night in stock is not
observed; it goes to the observation list.

Round 5 (twoteam/answers_round5_detect.md AI 2.6, 2.14 (A; A? for the reconciliations)): the
specification is used, the observations above stay as they are. The sun's term is a smooth
half-cosine (stock's clear night 0.073 towards the sun's bearing, 0.105 abeam, 0.136 behind
the observer; before 0.072–0.137 with 0.072 abeam), the light table is the mission's
`SeaType`'s (campaign patrols the Atlantic table), there is no light or area of the boat's
own (wake, bow wave, minimum hull), and fires and star shells add their own light. The
analysis team reconciles the observed minute with several escorts drawing at once (three that
each need about 3 minutes sight her within a minute about one time in three), radar from
mid-1941 or extra light on the boat; one escort's eyes alone do not fit it. Not re-measured in
this change: `real_asw_night_surfaced_boat` (stock) is left to the test run. The periscope's
seen area is now every raised mast's whole model box over the height its tip stands out (the
analysis team's figures for stock daylight at 1200 m: 0.3 m² never seen, 1 m² about 90 s,
2 m² about 40 s, 3 m² about 30 s, so the observed 20–90 s fits a fully raised periscope or two
masts; a single periscope at night at 400 m does not fit, A?); the synthetic boat of
`tests/it/periscope.rs` (no model: 0.3 m box, 1 m out, beam-on) keeps its 0.3 m², so its
figures above do not change.
