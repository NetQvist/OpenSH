# Campaign: statistics

## Statistics (real data, North Atlantic 35..65 N, 70..5 W, 1st of each month 12:00, seed 1)
From `tests/it/real_campaign.rs` (`real_campaign_monthly_north_atlantic`, `real_campaign_templates`).
A "convoy" is a random sea group with at least 5 non-escort ships and at least 1 escort.
The queries are asked without a patrol start, so instances on routes with chance back jumps
are those set out within their head start before the time asked (`layers.md`, "Random
layer"). To be re-measured: the layers' groups move at the mission layer's knot
(`layers.md`, "Movement"), so their routes end about 0.1 % sooner; the group counts may
move by a few.

| | Stock | OAE | GWX |
|-|------:|----:|----:|
| Convoy templates (world) | 64 | 225 | 255 |
| Template size, nominal (sum of `No`): ships + escorts | 14.6 + 5.5 | 13.7 + 6.2 | 14.4 + 5.8 |
| Template size, expected (x per-unit probability) | 13.7 + 4.8 | 10.8 + 5.3 | 11.1 + 5.0 |
| Median spawn interval of convoy templates | 12.2 d | 6.0 d | 5.4 d |
| Random sea groups in the box (range over months) | 237..506 | 380..594 | 341..495 |
| Scripted sea groups in the box | 102..177 | 216..326 | 208..295 |
| Convoys in the box (range over months) | 8..29 | 2..46 | 1..38 |
| Mean escorts per convoy 1940 / 1942 / 1944 | 3.3 / 4.4 / 4.7 | 3.9 / 6.0 / 9.0 | 4.5 / 6.5 / 9.9 |
| Mean ships per convoy (all years) | 14..16 | 14..17 | 17..22 |
| World snapshot 1942-06-01: groups / units | 1413 / 2030 | 6155 / 9369 | 6892 / 10 436 |

Compared with history:
- Convoy size: historical Atlantic convoys held 30-70 ships (HX 229 37, SC 122 50, ONS 5
  42, SL 125 42). The layers give 14-22, about a third to half of that, in every set
  (GWX the largest). Faithful to the data, OpenSH keeps them.
- Escorts: history has 2-4 for 1940 convoys (SC 7: two sloops, two corvettes), about 6-9
  for 1943 groups (B7: two destroyers, a frigate, four corvettes), and support groups on
  top later. Stock stays at 3-5 throughout; OAE and GWX rise from 3-4 (1939-40) to 9-10
  (1944), closer to the historical growth.
- Timing: stock places convoys from August 1939 (before the war; its templates start on
  1939-08-01), and the mod sets ramp up from September-November 1939. The stock 1942
  dip (8-11 convoys in the box) follows the stock templates' gaps; the mod sets show no
  dip.

Performance (release): a 500 km circle query takes about 0.6 ms (stock); a query over
the whole North Atlantic box 46-66 ms; a full monthly sweep 1939-1945 3-5 s per set.
Loading parses each layer in pieces of about 400 sections, because the shared INI reader
searches earlier sections linearly for every new one (one parse of the 63 000-section GWX
random layer takes over 4 s; in pieces under 0.3 s).
