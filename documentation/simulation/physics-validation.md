# Physics: validation (Type VIIC model, observed curves, what to measure)

**Type VIIC (stock) in the model** (tests `tests/it/physics.rs`, `physics/vertical.rs`,
`physics/handling.rs`): flank 17.0 kt surfaced, 7.6 kt submerged (steady within 2 %); 90 % of
flank from rest in 19 s without the crew's delay (140 m cargo ship: 198 s); all stop from
flank 7.9 / 4.6 / 1.5 kt at 30 / 60 / 150 s; turning circle at flank, hard over (40°), 274 m at 14.2 kt in the turn (3.1°/s,
heel 2.3°; history 270 m), at slow 229 m (history 230 m); reciprocal heading 66 s from
flank, 149 s from slow (history 70 s, 143 s); course change 90° at flank settles in 53 s;
planes settled at 2 / 4 / 6 kt: 0.06 / 0.46 / 0.95 m/s (these turning and planes figures
predate the refit); crash dive from 12 kt to periscope depth 23 s from the
order, within 1 m of `CrashDepth` (70 m) after 83 s, hull 12° down; from the surface the speed
falls at the order to the surfaced hull's motor speed and to the submerged flank as she
settles (from a clean surfaced start 10, 12 and 17 kt all reach periscope depth after
about 23 s; was 27 s before the near-surface refit, "Ballast" in `depth.md`).

**Observed curves** (observed in the original stock game,
`notes/observed/handling/orders.md`, `notes/observed/handling/diving.md`; tests `observed_*`, crew delays on, times from the
key; the gauges show whole units; after the refit to observed runs, whose figures take
precedence, several tolerances were widened): ahead flank from rest surfaced in a calm sea within 0.72 kt (tolerance
1.0) of the observed series to 203 s (1 kt at 3.2 s, 10 kt at 8.5 s, 15 kt at 18.1 s, 17 kt
from 41.5 s; the telegraph answered between 2.2 and 3.2 s); ahead flank from 1 kt in a seaway
never more than 1 kt slower to 243 s (the model up to 2 kt faster: no rule takes way in waves,
twoteam/behaviour_spec_two_team.md 1.12 (A), so the observed 15.1 kt mean in the head sea of
11.2 m/s is not reached; the model holds 16.8 kt; a question for the analysis team); rudder hard to port and back within 1.1° (the series shifted by the observed 4 s helm delay);
surfacing from periscope depth stopped within 2.3 m (tolerance 2.5); surfacing and ahead
full from 12 m within 2.0 m (2.5; back within 0.5 m of her trim by 40 s, test
`surfacing_back_at_trim_within_forty_seconds`, `notes/observed/handling/surfacing.md`);
crash dive from 10 kt a minute after it within 3.25 m (3.5; the tanks dry by then, was
1.5 m with them a quarter flooded); speed 7.6 kt from about 15 s, observed 6-7;
periscope depth from 58 m after it within 4.5 m (5; ours turns at 65 m about 4 s before the
observed boat, then rises at the same 1.2 m/s); a crash dive left alone settles at `CrashDepth` (stock VIIC 70.00 m,
deepest 70.02 m; test `crash_dive_levels_off_at_crash_depth`); dive from periscope
depth within 3.7 m (4.5); dive from 13 m at flank and hold at 139 m within 0.04 m;
surfacing from 145 m within 2.4 m (turns at 158-160 m, rises at 1.2 m/s). playtest of OpenSH (test `crash_dive_and_periscope_return_angles`): crash dive
from 17 kt surfaced, periscope depth after 22 s (window 16-24 s from the observed about
20 s; was 26.3 s, out, before the near-surface refit), 12° down, caught at 60 m (60.1 m: the
planes' delay), then 60 m to periscope depth in 64 s at 12.5° up, the angle eased to under
4° 2 m from the depth, 0.4 m above at most, no broach; the hull never changes faster than
2°/s. Real data (`real_submarine_dive_angles`, stock/OAE/GWX IIA, VIIC, IXC, XXI, from flank):
periscope depth after (stock) VIIC 30 s, IIA 36 s, IXC 38 s, XXI 33 s, 12-16.3° down and
12-17.3° up at most, caught at 60 m 63-76 m deep (the order given at 40 m reaches the planes
7.2 s later, then they swing from full dive at 3°/s), back to periscope depth in 85-102 s and
never more than 0.9 m above it, rising at 0.9-1.2 m/s at most. The XXI at 17 kt rises at
2.4-2.8 m/s and runs past the order: stock 5.5 m, GWX 4.8 m, OAE 7.3 m (to keel 6.2 m, her
surfaced draught). That is the specification's rule, not a fault of the model: the bow planes
stand at full rise until she rises at a sixteenth of the error a second
(twoteam/diving_spec_two_team.md 3.2 (A)) and then take 20 s to swing to full dive at the one
fixed rate of 3°/s (3.1 (A)), the stern planes' ordered angle eases only within 20 m of the
order (3.3 (A)), and nothing caps the path or the vertical speed (3.1, 9.4 (A)); with the
planes moving ten times faster the same boat stops 0.3 m past it. Rising from a settled 60 m
to periscope depth (every playable class, flank and standard): every boat but the XXI 0.1-0.9 m
past the order; the XXI at flank (17 kt) stock 7.5 m, OAE 6.4 m, GWX 7.4 m; at standard
(stock and GWX 13.6 kt, OAE 10 kt) 1.7, 0.2 and 0.8 m. Open: asked of the analysis team
whether the original's XXI rises that far; the test prints the fast rises and fails the others
beyond a metre. Crew and damage (tests `tests/it/wiring.rs`): from
10 m at rest, standard, 60 s: 47.7 m (constant-power motors and the steep path); control
room empty or planes wrecked: 15.6 m (no planes; the dive tank the pumps fill for the
ordered depth takes her down slowly, twoteam/diving_spec_two_team.md 3.5). 10 % of the
reserve flooded at 40 m: holds at standard, sinks to 55 m in 5 min at slow; surfacing from
40 m stopped with the emergency blow (an ordinary surfacing order blows nothing deeper than
about 20 m, 5.1, 5.2): dry 61 s, 30 % flooded 218 s.

**To measure black-box in the original** (each *tuning* constant in `model.rs` stands for
one of these):
1. Which max speed applies when cfg and `.sim` differ (stock IXD2: cfg 19.3 / 6.9, `.sim`
   18.3 / 7.3 kt): steady flank speed of the stock IXD2 surfaced and submerged.
2. Steady speed at every telegraph step, ahead and astern (confirms the fraction table and
   the step ↔ key mapping, emergency astern included).
3. Time from all stop to 90 % of flank, surfaced and submerged (VIIC; a large merchant).
   *VIIC surfaced from rest, calm sea, observed in the original stock
   game (15 kt, 90 %, at 18 s; 17 kt
   from about 40 s).*
4. Coasting: time from flank to 1 kt after all stop; stopping time with full astern.
   *All stop from flank and astern steady speeds: observed runs on the stock game at 1×,
   default realism, Type VIIC (`notes/observed/handling/handling-response.md`); the full-astern stop
   is open.*
5. Telegraph response delay (engine spool-up) after an order. *Observed in the original stock game (VIIC surfaced, flank).*
6. Rudder: hard-over angle, time from amidships to hard over. *Observed in the original stock game (40°,
   9.7°/s, 2.7 s to the first movement); observed runs: 4-5 s to the first
   movement, hard over about 8 s after the key, surfaced and submerged.*
7. Turning circle diameter and time for 360° at hard over at flank, standard and slow,
   surfaced and submerged (is the diameter speed-independent?); speed loss in the turn.
8. Overshoot and time of the helmsman for 10°, 90°, 180° course changes.
9. Normal dive: time from surfaced to periscope depth and to 50 m at standard; vertical
   speed at depth vs speed; max dive angle.
10. Crash dive: time to periscope depth and to crash depth from surfaced at 12 kt and at
    flank (manual dive time VIIC 27 s, II 25–35 s, IX 35–42 s, XXI 25 s). *VIIC from 10 kt
    observed in the original stock game (about 20 s to periscope depth); crash depth and other classes
    open.*
11. Surfacing time from 50 m and from periscope depth; emergency surface.
12. Depth reading when surfaced (does the gauge show `SurfaceDepth`?). *Observed in the original stock game: 6 m (4-7 m in a seaway) for the data's 5.8 m; but periscope depth is held at
    13 m on the gauge for the data's 12 m.* Settled: the gauge reads the keel
    (observed figures; "Depth datum").
13. Battery: hours at 4 kt and at flank submerged; recharge time on the surface.
14. Heel in a hard turn surfaced and submerged; pitch when diving, in a crash dive and
    coming up to periscope depth (largest angle, how it eases off near the depth).
15. Order acknowledgement: time from a telegraph, rudder, depth and crash-dive order to
    the crew's reply and to the first response of the telegraph, rudder and planes; with a
    tired or thinned crew.

Open: the per-boat handling laws are guesses except the flood time (fit to two observed
boats; "Per-boat handling"); merchants use the VIIC's turning calibration; speed
with a flat battery; the snorkel's own noise and wake (it is as loud as a surfaced
boat on diesels); depth keeping on the snorkel in a heavy sea; `MaxDepth` is a helmsman limit only
(hull crushing belongs to damage); the observed IXC and IIA keep more way on the surface
after a crash-dive order than the model (IXC 17 / 14 kt at 10 / 15 s, ours 13 / 9 kt:
the model takes the submerged drag once the deck is awash); the snorkel delay is a guess and the delays with a
thin crew are not observed (item 15); in the observed play of the original stock game
(`notes/observed/handling/diving.md`) the hull angle answers a depth order within
5 s while the depth rate waits about 10 s (ours: the hull follows the path, so both wait);
the observed crash dive slows earlier (1.0 m/s at 58 m, turning at 65 m after a periscope
order; ours steers for the data's 70 m); the observed boat loses way faster going under
(6 kt, then 7); the speed gauge may show the horizontal speed (8 kt level, 7 kt steep at
the submerged flank), which the model does not split.
