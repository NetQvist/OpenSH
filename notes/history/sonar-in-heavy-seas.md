# Echo-ranging and listening in heavy seas (history)

| | |
|-|-|
| **Status** | Historical reference; qualitative evidence is good, a quantitative range-versus-sea-state relation was not found |
| **Provenance** | All accessed 2026-12-19, text paraphrased. **[UB]** uboat.net, "ASDIC / Sonar", `https://uboat.net/allies/technical/asdic.htm`. **[WH]** WarHistory.org, "ASDIC", `https://warhistory.org/2021/08/07/asdic/`. **[ON5]** Naval Historical Society of Australia, "The U-boat battle: convoy ONS 5", `https://navyhistory.au/u-boat-battle-convoy-ons5/` (the same account was returned by a search for the HMS Tay transducer claim, see Gaps). **[HAI]** jproc.ca, ASDIC, Radar and IFF systems aboard HMCS Haida, part 2, `http://www.jproc.ca/sari/asd_gen.html`, and the side story `http://jproc.ca/haida/sontec.html`. **[SAC]** "ASDIC in HMCS Sackville", `http://sandblings.blogspot.com/2021/01/asdic-in-hmcs-sackville.html`. **[SM]** US Navy sonar manual (1953, with wartime content), full text at `https://archive.org/stream/USNavyCourseAviationMaintenanceRatingsNAVEDTRA14022/US%20Navy%20Sonar%20Manual%20(1953)%20WW_djvu.txt` (characters 0-500000 read), also at `https://maritime.org/doc/sonar/chap2.php`. **[OEG]** OEG report 51, chapter 2, `https://ibiblio.org/hyperwar/USN/rep/ASW-51/ASW-2.html`. **[GHG]** Wikipedia, "Gruppenhorchgerät", `https://en.wikipedia.org/wiki/Gruppenhorchger%C3%A4t`. **[ASDW]** Wikipedia, "ASDIC", `https://en.wikipedia.org/wiki/ASDIC`. **[WX]** uboatarchive.net, notes on reading U-boat war diaries: weather, `https://uboatarchive.net/KTB/KTBNotesWeather.htm` (via `weather-and-sea.md`). **[HH]** Wikipedia, "Hedgehog (weapon)", `https://en.wikipedia.org/wiki/Hedgehog_(weapon)` (search snippet only). **[SB]** Straight Dope forum, "How deep must a submarine dive to avoid a force 12 storm?", `https://boards.straightdope.com/t/how-deep-must-a-submarine-dive-to-avoid-a-force-12-storm/641714` (anecdote, search snippet only). |

Several sources are popular histories or forum posts. Ranges below are rough; the effect of weather is
well attested in words and poorly in numbers. Beaufort and Douglas scales: `weather-and-sea.md`.
Escort search and attack routine: `asw.md`, `convoy-escort-practice.md`. Submarine seakeeping:
`submarine-hydrodynamics.md`.

## Calm-water ranges (reference)

- Range of the wartime sets stayed about 2,000 yd (1.8 km) from 1917 to the late 1940s; at best 3,000-4,000 yd,
  which was the absolute limit **[HAI]**. Another page gives an average of about 1,300 yd **[WH]**,
  another 1,500-1,800 yd "in most conditions" **[ON5]**, another 2,800-3,000 yd under ideal
  conditions for a corvette set **[SAC]**. By 1940 about 2,000 m **[WH]**.
- A US manual states that echo-ranging was rarely effective beyond 3,000 yd, while ships were
  heard by listening at 10,000 yd and more **[SM]**.
- Close end: contact was lost at about 300 yd **[UB]** or 100-150 yd **[ON5]**; a 1928 set had a 200 yd
  dead zone **[WH]**.
- The German passive group listening set heard a lone ship at about 4-6 km as the usual figure, with
  20 km and convoys at 100 km claimed in good conditions; its range also depended on sea conditions,
  but no figures were given **[GHG]**. Best use was below 20 m depth and under 3 kt, not on the surface or
  at periscope depth **[GHG]**.

## What heavy weather did

- Plain statements: ASDIC was "pretty useless" in really heavy weather and above 15 kt because of water
  noise **[ON5]**; it was "not very reliable" in rough water **[UB]**; rolling, pitching and
  heaving gave the same poor results as too much speed **[UB]**. Rough seas and the host ship's
  machinery are named as noise sources that let U-boats hide in a convoy's noise **[WH]**.
- Own speed: noise was low at moderate speed, above about 18 kt it hid contacts **[UB]**; one page says
  15 kt **[ON5]**. Early sets ineffective above about 15 kt **[WH]**. Flow past the dome makes its own
  noise **[HAI]**. Retractable dome destroyers raised the dome above about 20 kt to protect it; a housed
  dome cannot ping **[HAI]**. The 1953 manual says domes cause turbulence and sometimes cavitation even at
  moderate speed, and that small air bubbles can form on a transducer warmer than the water, cutting
  output and sensitivity **[SM]**.
- Surface reverberation: measured at 24 kc, 16 ft depth, reverberation at 100 yd was some 35 dB higher at
  high wind speed than at low; the rise came between about 6 and 20 mph wind and then levelled off;
  at 500 yd the difference fell to about 10 dB; beyond 1,000 yd it did not depend on wind **[SM]**. Surface
  reverberation falls as range^-3, a target echo as range^-4, so the surface masks the echo at short
  range **[SM]**. A horizontal beam suffered much more than a tilted one at 17 mph **[SM]**. This is
  measured on shallow targets near the set; it hurts the final approach more than the first contact.
- Dome out of water and bubble clouds under the dome ("quenching"): no page read uses the word or gives
  numbers. One search snippet says a dome could be retracted in rough seas, and one modern source says
  breaking waves make bubble clouds that scatter sound **[ASDW]**. Treat quenching as unverified here.
- Thermal layers: a temperature inversion can bend the beam to the bottom and surface, making the set
  useless **[HAI]**. Storms mix the upper layer and can remove it **[HAI]** **[ASDW]**; so heavy weather
  can remove the layer problem while adding noise (a trade, no figure).
- Operators: watches of 2 h or 4 h, some pings heard in sleep, crews drained after weeks at sea
  **[HAI]**; no source ties this to sea state.
- Rolling: fixed corvette oscillators sat about 6 degrees below horizontal **[SAC]**; later sets were
  stabilised against roll and pitch (a 1953 manual states the need) **[SM]**.
- Fixed domes on small ships were often sheared off by logs or ice off Newfoundland **[HAI]**.
- Heavy winter weather in the North Atlantic probably cut U-boat success in November-December 1940 **[OEG]**.

## Escorts in heavy weather (practice)

- Convoy ONS 5: gales scattered ships and cut speed to 2-3 kt; escorts ran short of fuel (see
  `weather-and-sea.md`). One account says HMS Tay's transducer jammed on its bearings in heavy
  weather, leaving her unable to hear submerged boats; this came from a search summary and was not seen
  on the page read, so it is not confirmed.
- Depth charges and guns: in very heavy seas destroyers could not use them effectively and both
  sides often rode the weather out **[WX]**. The forward-firing mortar was developed because the target
  vanished from the set inside minimum range; spray and swell in heavy weather also covered the
  launcher (search snippet only) **[HH]**.
- Radar and HF/DF instead: no page read compares them with ASDIC by sea state. Surfaced boats at night
  were hard for ASDIC anyway **[OEG]**, which is why the first U-boat answer was night surface attack.

## The U-boat's side

- Heavy seas: deck gun unusable, torpedoes could not hold depth, refuelling hard, watch crews worn
  down **[WX]**. Weather could keep a boat from sighting a convoy **[WX]**.
- Periscope depth in a seaway: one anecdote has depth control near the surface alternating between
  broaching and fully under, so the boat went deeper, where the storm was barely felt but the sonar
  crew heard surface noise **[SB]**. Anecdote, post-war and not a U-boat source.
- No source read documents a hunt broken off or a contact lost for weather alone, nor U-boats diving to
  get out of a gale (the war-diary note says only that both sides paused) **[WX]**.

## Gaps

- No OEG, NDRC or Admiralty page read gives echo-ranging range by sea state or wind; several DTIC
  pages (NDRC Division 6 summary reports) returned an access error. OEG 51 chapter 2 has no sea-state data **[OEG]**.
- No source gave depth-charge accuracy in a seaway, search speeds in heavy weather, or sweep patterns by
  weather.
- "Quenching", dome emerging and aeration under the dome: not documented in the pages read.
- Source quality: several figures come from popular sites and a 1953 manual with wartime material.

## Figures for the engine

OpenSH sonar sea term: share of calm strength 0.41 / 0.20 (stock), 0.72 / 0.48 (OAE), 0.50 / 0.26
(GWX) at 10 / 15 m/s wind. In Beaufort terms 10 m/s is about 19 kt (force 5, waves about 2-2.5 m) and
15 m/s about 29 kt (force 7, 4-5.5 m) per `weather-and-sea.md`.

| Relation | Source | Confidence |
|----------|--------|-----------|
| Calm range 1,300-2,000 yd typical, 3,000-4,000 yd best case | **[HAI]** **[WH]** **[ON5]** **[SAC]** | medium (sources differ) |
| Set "pretty useless" in really heavy weather, usable in moderate; no force number | **[ON5]** **[UB]** | low-medium (qualitative) |
| Short-range reverberation +35 dB between about 6 and 20 mph wind (2.7-9 m/s), then flat; +10 dB at 500 yd; none beyond 1,000 yd | **[SM]** | medium for the physics, shallow target only |
| Own speed limit about 15-18 kt, with weather making it worse | **[UB]** **[ON5]** | medium |

Comparison. The history supports a falling, saturating curve with strong effect by force 5-7 and a
near-useless set above that; it does not give a share of range or strength at any wind, so the
exact figures cannot be judged. Reverberation levels off above about 9 m/s, so most of the loss in
this source is already present at 10 m/s, which fits the stock and GWX values (0.41 and 0.50 at
10 m/s) better than the OAE one (0.72). By the author's own reasoning, not a source: a strength share
is not a range share. For a noise-limited target (echo falling as range^-4) the range share is the
fourth root of a power share (0.41 gives about 0.80; 0.20 about 0.67), for a reverberation-limited
approach (the ratio falling as range^-1) it equals the ratio share. The 0.20-0.26 values at 15 m/s
are consistent with "useless in the heaviest weather" if strength means the echo-to-noise ratio, and
look too harsh only if it is a pure power loss on a noise-limited range. OAE's 0.48 at 15 m/s is the
mildest; nothing here contradicts it, and nothing supports it over the others.
