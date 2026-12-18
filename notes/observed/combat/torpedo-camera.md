# A running torpedo and the torpedo camera (2026-12-12)

| | |
|-|-|
| **Status** | Confirmed for what the screenshots show; interpretations Likely (marked "(our note)") |
| **Provenance** | observed by an agent playing the original stock game (2026-12-12); stock data, set-up below. |

Observed by an agent playing the original stock game (2026-12-12): single missions with a
Type VIIC surfaced and stopped, a merchant 300–500 m ahead, realism 29 %, 1024×768, time
compression ×1. Eleven screenshots (local only): the weapons screen, two torpedo cards,
three steam-torpedo camera shots, two electric-torpedo shots, two external views with the
camera window and a hit. Times are seconds after the shot. Interpretations are marked
"(our note)". See also `sinking.md` (the first torpedo camera picture and the hit
sequence).

## Torpedoes aboard
- The weapons screen shows two kinds, drawn in two colours: silvery (tubes 1 and 2, the
  external reserves, the aft tube) and yellowish (tubes 3 and 4, the aft reserve).
- A click on a torpedo opens its card: the silvery one is the steam type (speeds 44, 40 and
  30 kn, ranges 5, 7.5 and 12.5 km), the yellowish one the electric type (30 kn, 3 km).
  Both fire.
- In the UZO a tube is picked by clicking its lamp, Q opens it, Enter fires.

## The camera window
- Opens at the bottom left when a torpedo is fired, in the UZO and in the external view
  alike, with an "X" button at its top right (not clicked).
- One torpedo icon per torpedo in the water at the top left; they go out one by one.
- The external view's next-unit key (`>`) switches between the own boat and the merchant
  only: the torpedo is not one of the units it cycles.

## Steam torpedo
- 2.8 s: under water, looking up at the boat's hull as the torpedo leaves: a burst of white
  bubbles and a long white trail rising to the surface.
- 4.9 s: from ahead and above (under water): grey body, blue-green warhead, a small
  propeller at the tail, a thick white bubble trail.
- 9.0 s: from the side, farther off: a slim grey body with a long, wide white trail; the
  water around dark blue-grey.
- From above the sea it shows as a thin white line on the water.
- A stopped ship 500 m away was hit 31.6 s after the shot (about 31 kn: the slowest of the
  three speeds).

## Electric torpedo
- Olive green body, the same warhead and tail propeller.
- A trail too, but shorter and fainter than the steam torpedo's: a small white puff at
  5 s, a thin streak at 13 s (one run each; the camera angle may account for part of it).

## The hit
- At 31.6 s the window showed the torpedo's last moments by the merchant's stern, then,
  seconds later, a water column and white smoke beside the hull, seen from above the sea.

## OpenSH (our note)
- `documentation/game/event-camera.md`, "Event camera": the window first holds the launch
  shot (fixed ahead of and below the tube mouth, looking back at the boat) until 2.25 s, as
  the launch pictures below show, then follows the torpedo from ahead and above looking
  back along it, and from 7 s from the side (the cut a guess), stays under the surface while
  the torpedo runs, and watches the hit from above the sea for 5 s (guess). Read from the
  follow pictures: the warhead is nearest the camera and the bubble stream and the boat lie
  behind the torpedo, so the camera is ahead of it looking back (the turn's account below
  says "from behind and above"). The electric torpedo's track strength was raised
  to a faint but visible trail. Every torpedo now leaves that faint bubble track (the data's
  bubble emitter is the same for all types); a steam torpedo's "thin white line" is the
  data's surface strip on top of it (`notes/content/units/weapon-models.md`).
- Open: the window's enlarged or full-screen form (the manual's V key), the icons' spacing
  with several torpedoes, the camera's moves between the observed shots.

## The turn after leaving the tube (2026-12-13)

Observed by an agent playing the original stock game (2026-12-13). One mission: calm sea
at noon, a friendly merchant stopped 800 m dead ahead and broadside on, the Type VIIC
surfaced and stopped heading at it. Ahead standard, the UZO on the merchant, the target
locked (the card filled in at once: about 794 m, 90° starboard angle on the bow, 0 kn), tube
I opened, then hard to port for 30 s while she gathered way, the locked view staying on the
merchant as she swung away under it. At 30 s (card: about 649 m, 93° starboard) tube I fired,
then the attack map every second. Screenshots local only.

- **Gyro angle** at the shot: the two dials read about 74–75° (the hundreds-and-tens dial
  near 75, the units dial between 4 and 5): the torpedo had that far to turn from the
  boat's heading.
- **On the attack map** (the boat at the end of its own track, which bends round in a hook;
  the torpedo a small olive-yellow dash): at 0 s the dash lies just off the bow, slanted like
  the boat; at 1 and 2 s a little further ahead and steeper; at about 3 s it points straight at
  the merchant and from then on runs straight away from the boat. The turn is quick and short:
  done within about 3 s, on a small arc close to the boat, well under 100 m on the map's
  scale bar. No track is drawn behind the torpedo on the map.
- **Torpedo camera**: at 0 s the own hull close by in a burst of white water; at 1 s the
  torpedo's nose with the hull behind; from 2 s the torpedo from behind and above, a white
  stream of bubbles from its tail, the hull falling back into the murk. It follows the
  torpedo, so it does not show the turn against a fixed background.
- The navigation map at close zoom showed the boat's long straight track and nothing of the
  torpedo.
- (Our note.) At the 30-knot setting (about 15.4 m/s) a 75° turn (1.3 rad) in at most 3 s is
  a turn radius of at most about 35 m; OpenSH's gyro turn radius
  (`opensh_sim::weapons::TURN_RADIUS`) was set to that. Since round 5 the specification is
  used instead (twoteam/behaviour_spec_two_team.md 2.8 (A): a fixed 95 m for every type;
  precedence in `instructions/sources.md`); this observation disagrees (a 95 m arc takes
  about 8 s for 75° at 30 kn) and is asked of the analysis team (questions file, r5weap).

## The attack map, the lock and the gyro counter in the same run (2026-12-13)

Observed by an agent playing the original stock game (2026-12-13), the turning run above;
measured from its screenshots (1024 x 768). Screenshots local only.

- **Attack map look**: the whole page plain teal chart paper (about 100/146/159), no grid,
  no range rings or bearing lines, no labels on the map; the own boat a small dark grey
  cigar (about 39/47/50) at the end of its thin green track (about 47/114/65); the torpedo
  an olive dash (about 79/83/13) with no track; at the lower left a scale bar with
  "100 m" over it at the opening zoom. No solution line, no hit mark, no run-time labels.
- **Tube list** at the top left: each tube by its numeral and the torpedo in the form
  "T I (G7a)".
- **UZO lock**: a small green triangle pointing up, its tip on the horizon line at the
  reticle's centre, while locked; after the shot an orange triangle pointing down, its tip on
  the same point from above; on the card the cross (Reject) is orange before the lock and the tick (Accept)
  orange from the lock on, still orange after the shot (`uzo_locked`, `uzo_fired`,
  `target_card_at_lock_and_fire`).
- **Gyro counter after the shot**: digits stay on the counter (about `068`), not a blank.

## Opening a tube and firing (2026-12-13)

Observed by an agent playing the original stock game (2026-12-13): the stock Type VIIC
surfaced and stopped (the mission above), a bow tube and then the stern tube opened with `Q` and fired, the main view and
the torpedo camera inset recorded every 0.25–0.5 s. Screenshots local only.

- **Messages.** `Q` gives "WE: Opening tube N!"; the shot "WE: Firing tube N, sir!" and
  "Torpedo in the water".
- **Main view from a distance.** The camera a boat's length off saw no door move and no
  bubbles at the bow or the stern, before or after the shot: at that range the doors and
  the launch are too small to see.
- **The torpedo camera** (the inset, a little ahead of and below the mouth, looking back):
  - 0 s: a small bright white patch at the tube mouth;
  - 0.25 s: it has grown into a puff;
  - 0.5 s: a burst of white bubbles spreading from it;
  - 0.75 s: the torpedo's blue-green nose pushes out of the bubbles, going slightly up and
    towards the camera;
  - 1–1.25 s: the whole torpedo out, a stream of bubbles from its tail back to the mouth;
  - 1.5–2 s: the torpedo has passed the camera; a long white bubble trail stands from the
    mouth up and away, slowly rising and spreading.
- **Close beside the stem** (the free camera under water a few metres off the stem,
  looking at its side; the boat surfaced and stopped): at 0 s and 7 s after `Q` and 0.5 s
  and 1 s after the shot the side of the stem looked the same (no door, hole or bubbles on
  that side) while the inset showed the torpedo leaving: at 1 s a narrow bright white jet
  of bubbles from the mouth along the torpedo's tail, the torpedo slanting up out of it.
- **Stern tube.** The same sequence at the stern seen from aft and below: the patch and the
  puff by 0.5 s, the torpedo out going up and to one side at 0.75–1.25 s, its bubble trail
  then bending as the torpedo turns onto its course.

### The doors (the observer, 2026-12-13, screenshots)

The observer's screenshots of the stock VIIC (4 → 2 kn, 5 m, then 7 kn at 15 m), seen from
below and beside the bow on the port side:
- **Shut**: a flush rectangular outline in the hull side below the waterline, forward of
  the bow-plane guard.
- **"Opening tube 1!"**: the rectangular shutter moves aft and ends up recessed behind the
  plating aft of the opening, uncovering the tube's mouth. Inside, the round cap is seen
  first with its domed nose filling the opening, then swung open, showing the dark bore
  with the cap's hinge fittings at the forward edge.
- **Shut, close up** (the observer, 2026-12-13, screenshots; stock VIIC at 4–5 m, 4 kn, the
  camera under water below the bow, bow-on from below and from the side): the shut shutters
  are flush, only a slightly darker rectangular panel in the hull's texture; no step, lip,
  recess or raised edge, the hull's outline smooth.
- **Salvo**: with the tube selection set to the four-tube salvo I–IV (spread 5°), one `Q`
  opened all four bow tubes at once: "WE: Opening tube 1!" to "… tube 4!" in tube order in
  the same game minute; seen bow-on under water, all four openings (two a side, one above
  the other) open together. The attack map then showed the salvo's four tracks 5° apart.
  Opening was accepted at 15 m.
- **Too deep**: at 107 m the log read "WE: Too deep to launch torpedoes, sir!" (the
  screenshot does not show whether a shot or a door order produced it). The observer: both
  firing and opening the doors are refused below the boat's launch depth (its `.cfg`
  `TorpLaunchMaxDepth`, keel depth as the gauge reads: II 16 m, VII and IX 20 m, XXI 50 m);
  a torpedo's running depth is a separate setting. The text is `en_menu.txt` id 4527; id
  4510 "We are too deep to launch, sir!" is the text of the weapons officer's voiced clip
  and was not seen in the log (unassigned).
- **Opening, firing and shutting** (the observer, 2026-12-13): "firing torpedoes doesn't open
  the torpedo door before firing, once fired they should close also. This is why you can open
  them manually ahead of time for a faster firing. If it's not open then the game should open
  them, then fire, then close." So a shot from a shut tube waits for its door to open; a tube
  opened in advance fires at once; after the shot the door shuts by itself.
- **Doors and reloads** (the observer, 2026-12-13): "torpedo reloads cannot be started or done
  without closing the outer door either. So we will only allow opening the door for a loaded
  torpedo right now, once fired we automatically close them and then they cannot be opened
  until reloaded." The texts for a refused door order are in `en_menu.txt`: 648 "Tube %d
  empty, sir!", 649 "Tube %d loading, sir!" (and 664 "Tube %d unloading, sir!"); which of
  them the original shows for a door order was not seen.

### OpenSH (our note)

Which side: the unit `.sim` lists the VIIC's bow tubes as `FRU`, `FLU`, `FRD`, `FLD` and
the first door's node lies to starboard (+x) in the model. Answered (the observer,
2026-12-13): tube I is the bow starboard upper tube. The VIIC's `.sim` tube order maps to
the door nodes `…Door01_FRU` (I, starboard upper), `FLU` (II, port upper), `FRD` (III,
starboard lower), `FLD` (IV, port lower), `B` (V, stern); `R` is starboard (the same side
as the `rudder_R` node), `L` port. Our doors follow the `.sim` order
(`src/crates/opensh-assets/src/doors.rs`); a model without a `.sim` list orders its doors
bow first, upper before lower, starboard before port, to match.

The data's door motion (`notes/formats/dat/unit-assembly.md`, "Torpedo-tube doors") read against these:
the bow shutter swings inward about a hinge at its forward edge by 16–20°, so its after
edge sinks into the hull and the recess opens: from below and beside the bow, as in the
screenshots, the plate seems to go in and aft; the cap then turns open about 90°. Our
stills (`tools/local/game/doors/`, local) show the shut outline, the dark recess with the
cap's dome inside and the four bow tubes open together on a salvo order. The launch's
bubbles and the torpedo's path out of the tube are *our fit* to the torpedo-camera
pictures (`documentation/rendering/moving-parts.md`, "Torpedo launches").

## A launch and a running torpedo under water (the observer, 2026-12-15)

Three screenshots by the observer, 2026-12-15, playing the original game with the GWX data
set (local only, not tracked): a Type VII dived, seen under water from beside and a little
below the bow in a dark, dusky scene (so shape, density and grain matter, not brightness),
and a running torpedo seen from beside and below. The observer: "note how a torpedo launch
looks compared to ours".

- **Torpedo half out of the tube**: at the tube mouth a dense, soft, grey-white cloud of
  very fine bubbles about 2–3 m across, bright and nearly opaque in its core, grainy and
  speckled and thinning at its edge; separate clear ring-shaped bubbles (thin bright
  outlines, roughly 5–15 cm) scattered round it and rising. Single ring bubbles also rise
  off the casing and the deck fittings along the dived boat, well away from the tube.
- **Torpedo about two lengths ahead**: the cloud has stayed at the bow and narrows into a
  tapering stream of fine bubbles that reaches to the torpedo's tail; no large single
  bubbles in the stream.
- **Running**: from the screws a continuous soft, grainy, pale grey-white trail of fine
  bubbles, about the torpedo's diameter wide at the tail and widening to three or four
  diameters over about ten torpedo lengths, lumpy (cloud-like clumps), fading gradually
  and rising slowly behind. No hard discs, no large single sprites.

(our note) The cloud reads as the data's eject generator (`@torpedo_eject`, 300–600 fine
bubble sprites in the first half second, `notes/formats/controllers/dat-trail-particles.md`,
"Torpedo bubbles"), the stream and the trail as the torpedo's own trail generator, and the
ring bubbles on the casing as the boat model's `@Secondary_bubbles_…` generators (single
bubbles 0.1 m wide).
