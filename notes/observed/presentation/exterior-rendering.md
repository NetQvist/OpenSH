# External view as a rendering reference

| | |
|-|-|
| **Status** | Confirmed (observed) for what is visible; interpretation marked "(our note)" |
| **Provenance** | User screenshots of the running original game, 2026-12-11, 1920×1440, analysed 2026-12-11. Screenshots: `tools/local/observations/2026-12-11/exterior-view/` (local only, not in git). |

Eight screenshots, referenced by timestamp. All show a German boat leaving or sitting in a
harbour basin/dry dock with cranes (a base scene, not open sea), in the free/external camera
("EXTERNAL VIEW" label top-left). Time on the HUD clock 13:48 (daylight). Compared with
`notes/manual/player-interface.md` (external camera). Open-ocean rendering is therefore only
seen indirectly; the sea close-ups are inside the harbour basin. For open-sea reference see
also the museum shots in `../ui/museum.md` (overcast open water, horizon, wake).

## Shot list
| Time | Content |
|------|---------|
| 19-25-40 | Camera high above the water looking down; boat submerged (9 m), wake band, seagulls, concrete quay blocks at the edges. |
| 19-25-44 | Camera low on the quay looking down the basin toward cranes and brick buildings; boat not visible. |
| 19-25-50 | Camera just above the water, looking along the surface toward the light: strong glare. |
| 19-25-53 | Camera underwater beside the boat at 8 m; surface seen from below. |
| 19-26-00 | Boat surfaced and moving in the basin, crew on the bridge, wake and bow spray. |
| 19-26-04 | Pause menu ("GAME PAUSED"), scene darkened. |
| 19-26-06 | Pause menu, Save dialog open. |
| 19-26-11 | "Game saved successfully!" paper dialog with OK. |

## Camera
- 19-25-40: elevated top-down-ish view, ~30-50 m above the surface (our note: estimate from
  boat size), the boat is under it. The camera follows/looks at the boat: an orange
  ring/arrow marker is drawn on the water ahead of the boat position (see HUD).
- 19-25-44: camera ~15-25 m up on the quay edge looking horizontally with ~60-70 degree
  horizontal FOV; strong perspective on the cranes (wide-angle look).
- 19-25-50: camera ~1-3 m above the surface.
- 19-25-53: camera below the surface at about boat depth, looking up at the hull's side.
- 19-26-00: camera ~10 m above water, behind and to the side of the boat, looking along the
  boat toward the basin mouth.
- The manual says the camera is free, from +50 m to -300 m; the high, low-surface and
  underwater positions here are consistent with that (confirms). Camera passes through
  the water surface (shots 19-25-50 to 19-25-53) with a clear above/below change.

## Sea surface
- **Colour**: dark blue-green/teal, desaturated; near-black teal in shadowed or deep areas,
  mid blue-grey at distance. Lighter, greyer/whiter toward the glare direction. Basin water
  (19-25-44, 19-26-00) is darker and slightly choppier than the museum open sea.
- **Waves**: multi-scale: broad low swell undulations (tens of metres) overlaid by fine
  ripples/chop (decimetre scale); ripples visible even at distance as fine noise (19-25-44).
  Normal-mapped look, no obvious geometric displacement, but silhouettes at the quay edges
  show small waviness (19-25-50: ragged edge where water meets the concrete block, with
  small wave crests lapping against it). Wave motion is animated (our note: from sequence of
  static frames we cannot tell the speed).
- **Specular / reflections**: at grazing angle toward the light (19-25-50) a broad bright
  grey-white sheen with soft streaky highlights follows the ripple normals; elsewhere the
  water is dark. Sky tint is visible in the sheen (pale grey-blue). No sharp planar reflection
  of objects (cranes, buildings, quay blocks) is visible in the water; the quay block in
  19-25-50 shows a dark smeared reflection/shadow-like band on the water beside it but no
  crisp mirror image (our note: looks like a blurred or screen-space tint, not a
  true planar reflection). Fresnel effect: steeper views (19-25-40) are darker and more
  transparent-looking than shallow views (19-25-50).
- **Transparency**: at 19-25-40 the submerged boat is visible only as a lighter diffuse
  streak; no hull detail. (our note: water is mostly opaque, hull fades by a few metres.)
- **Foam / bow wave / wake**: 
  - Surfaced boat (19-26-00): bright white-grey foam wash along both sides of the hull and
    behind the stern, 2-3 boat widths wide at the stern, with a thin breaking foam arc at
    the bow; foam is a textured, soft-edged semi-transparent mottled layer (flat sprite/decal
    on the surface) and fades into a long streak astern. A white splash cloud at the bow
    (billboard-like puff). In 19-26-04 (dimmed) the bow splash is a white fluffy cloud.
  - Submerged boat (19-25-40): long diffuse pale wake band over the boat with a bright
    centre streak, widening aft; looks like a texture strip aligned with the boat track.
  - Museum shots (see `../ui/museum.md`) show similar bow/stern foam on surface ships.
- **Spray / bubbles**: underwater (19-25-53) many small round bubbles rising near the
  conning tower and behind the stern (billboard dots, 2-5 px), plus a pale cyan cloud of
  turbulence/air behind the screw at right.
- **Shore interaction**: faint ripple lines/lapping along the quay walls (19-25-50, 19-26-00),
  no foam line.
- **Underwater look** (19-25-53): ambient grey-teal fog, lighter toward the surface; the
  surface seen from below as a silvery-grey layer with wave-shaped light bands and
  horizontal streaks; god-ray-like pale streak near the top right. Visibility ~30-50 m
  (the boat's far end fades). The concrete quay wall is visible underwater lower-left as a
  flat dark-grey vertical face fading into blue-grey. The seabed is not visible.

## Sky, fog, horizon
- Sky (19-25-44, 19-26-00): pale blue-grey, fairly uniform, lighter near the horizon, no
  distinct clouds or sun disc visible; a very soft haze gradient. Horizon is low and hazy with
  distant flat land strip (19-25-44) and a thin water strip. (our note: an overcast or hazy
  day; sun direction implied by the glare in 19-25-50 and the lit sides of the boat.)
- Atmospheric haze is mild: buildings 100-200 m away keep nearly full saturation; far land
  turns bluish-grey.
- No visible rain, mist volumes or sea fog.

## Lighting and shadows
- Daylight, warm-neutral directional light with a bright sheen on the water and on the
  boat's wet side. No sharp cast shadows are visible from the cranes or buildings onto
  the quay (19-25-44, 19-26-00); the quay has a dark patch (19-25-44 bottom right) that
  could be a baked or blob shadow/stain. The boat's own shadow on the water is not visible.
- The sea in 19-25-50 shows a darker band beside the quay block that looks like a shadow
  or reflection. Cannot be confirmed.
- Paused view: the whole 3D scene is dimmed and cooled (blue-grey tint, brightness about
  -40 %) behind the menu (19-26-04).

## Models and level of detail
- **Boat (Type VII-like hull; our note: type not stated)**:
  - Surfaced (19-26-00): detailed conning tower with 3 crewmen standing on the bridge (small
    humanoid models), railing, periscope/mast and aerial wires running bow to tower to stern,
    wooden deck planking texture with rust-brown colour, a wide flak gun platform behind the
    tower (not clearly resolved), a red-and-white round marker on the deck (disc or lifebuoy
    shape), free-flooding slots (dark dashes) along the hull side, grey-green hull with
    weathering. Bow has a mast with a white tip.
  - Close underwater (19-25-53): hull plating panels, rivet/seam lines (very subtle
    normal/detail), rust streaks along the top edge, row of dark dash-shaped slots on the
    upper hull, bridge with an open railing, stern with screw guard, rudder and hydroplane
    visible. Antenna wire from tower to bow. Detail is high for the era; textures are
    mid-resolution (blurry at a metre-scale zoom). Light patterns (caustics-like mottling)
    appear on the hull from the surface.
  - No visible hull numbers, tower emblem or national markings are legible on the tower in
    these shots (19-25-53 shows a small red mark on the tower top, too small to read).
- **Cranes and buildings**: low-poly models with hand-painted textures: yellow lattice crane
  jibs with cable and hook lines, blue steel crane bodies with rivets and a legible small
  stencil ("CR-29t", 19-26-00), red-brick blocks with window grids, white-rendered halls,
  chimney tower. Textures are crisp but simple; geometry blocky (flat roofs, boxy walls).
  Small human figures (tiny sprites/low-poly) stand on the quay (19-25-44 right).
- **Quay/dock walls**: grey concrete boxes with a noisy dark texture and stepped edges;
  geometry is crude (large chunky blocks, visible seam gaps).
- **Seagulls** (19-25-40): two white gulls with spread wings, small flat models, not
  animated visibly at this resolution.
- No decals for oil, no floating debris visible.

## Particle effects seen
- Bow splash puff, stern foam, wake strip (above).
- Underwater bubbles (billboards).
- Seagulls (not particles but ambient life).
- No funnel smoke here (U-boat); museum ships show smoke puffs.

## HUD overlaid in external view
- **Top-left label** "EXTERNAL VIEW" in a dark translucent box with white condensed text.
  Present in 19-25-40 only; it is absent in the later shots (it fades after a few seconds,
  our note).
- **Left edge**: a narrow vertical strip of station icons (about 20 px wide, y 0-900),
  greyscale icons for stations (too small to read individually).
- **Bottom bar** (about 245 px tall, y 1195-1440), dark with olive/green tint:
  - Left: 6 crew portrait tiles (officer in cap, second officer, three crew incl. one with
    headset, one grey silhouette placeholder).
  - Centre: message log, white text with timestamp and initials (e.g. "WE:", "SO:", "CE:"),
    newest line in orange; scroll arrows at left. A green submarine silhouette (damage/status
    display) at the top right of this panel.
  - Right: three round gauge dials with brass look: engine telegraph (German labels, dial
    needle on half/ahead), compass with cardinal letters, and a depth gauge ("Tiefenmesser")
    with white second hand; below each a small green button and readouts "7 Kts", "0 Port",
    "9 m" (changing to 8 m and 5 m between shots, so the numeric depth readout follows the
    boat). Far right: time-compression plus/minus buttons, a "P" button and the clock "13:48".
- **World markers**: an orange dashed ring with a small arrow on the water (19-25-40,
  19-25-50), the position of the player boat, shown when the boat is submerged and not
  visible (our note: a locator).
- Mouse cursor: cream paper-arrow.
- Pause screen (19-26-04): left vertical black panel (about 480 px wide, x 90-570) with a
  green underwater light-shaft image at the top, menu items **Options, Save, Continue,
  Exit Patrol, Save and exit** (highlighted orange on hover), an illustration of a sinking
  ship and torpedo at the bottom; "GAME PAUSED" text in outlined type at the centre of the
  3D view. Save dialog (19-26-06): "Edit" text field, a list box with up/down arrows and the
  word SAVE. Confirmation (19-26-11): yellowed paper note "Game saved successfully!" with OK.

## Comparison with the manual
- **Confirms**: free camera reachable, can go above and below sea level, can look at the
  boat from outside, HUD (engine telegraph, compass, depth gauge, officers, message log,
  time controls) as described for the main interface. The manual's 50 m / 300 m limits are
  consistent with the observed positions.
- **New**: the exact look of the external HUD (label, bottom bar layout, gauge styles),
  that depth is displayed in whole metres in the bottom-right gauge readout, the
  pause/save screens.
- **Differs**: none found; the manual does not describe rendering.

## Install state
- No version number, mod pack branding or third-party overlay (FPS counter, launcher) is
  visible. Everything shown (HUD, pause menu) is the standard front end. The boat model is
  detailed; (our note) the harbour scene looks cruder than the boat and may be stock data.
- Savegame confirmation indicates a save was made, so the install is writable and has a
  profile; save name field was empty (19-26-06).

## Open questions
- Is the sea reflection a true environment map or a screen-space effect? Needs shots over
  open water at different sun angles.
- Does the sun cast moving shadows (boat shadow on water), and is there a cloud layer in
  open sea? Only a hazy flat sky seen here.
- How the water surface blends with the quay (stencil or depth fade).
- What wake/foam textures look like at different speeds (only 7 knots here).
- Real draw distance and fog start/end; the horizon here is blocked by buildings.
- Night, rain and storm looks, and periscope-depth surface views, not shown.

## Spray at the stem and stern of moving ships (2026-12-15)

The observer, 2026-12-15, playing the original game with the GWX data set (the naval
academy's convoy attack mission; screenshots local, not tracked): the boat at speed throws a
continuous soft plume of many small white particles at the stem, lit evenly, short-lived,
more with speed, the slams in a sea only adding to it; behind the stern a low bright white
mound, from far above a bright dot. Slow merchants seen from far above show a small bright
white spot at the stem and a larger one at the stern, still visible where the foam trail has
faded. Funnel smoke a dense black column on some ships, a small pale puff on others.

OpenSH after (`tools/local/wake4/spray-after/`, local; GWX and stock, slice scenario, flank and
standard, calm): the bow and stern generators of each class drawn continuously for every
hull (`documentation/rendering/effects/particles.md`, "Hull spray"); the boat's stem plume
2–3 m high and 3–4 m out, the stern mound low and white; the GWX boat's exhaust a pale haze
off the after casing; the merchant at 2 km from above a bright spot at its stem. Remaining
differences: the merchant's bow plume from close by stands taller than the boat's.

Second pass (same folder): first ours stood as a puffy mass on the fore deck 10–15 m aft of
the stem (the particles left in the water as the hull ran on), the stern a grey bank 20 m
long (the exhaust drawn as dense as the data's count) over a grey churn. The data marks the
bow and stern bitmaps `LocalMovement` true and the exhaust's false: drawn moving with the
hull (falling behind by half its run, our fit), the bright core sits at the stem and the
stern mound is compact and white; the exhaust at 0.3 of its opacity a faint haze. Remaining:
in clear weather (stock, the viewer) the bow's veil shows as a sheet 10–15 m along the casing
at flank, standing about 2–3 m over the sea (the data's 1.5–2 m sprites), higher than the
observed low veil; in overcast GWX light only the core at the stem shows.

Third pass (merchants and warships; `tools/local/wake4/spray-after/`, local; GWX, a 7–10 kn
KLS merchant and a Flower corvette): before, the merchant's bow threw a dense white cloud about
15 m wide and 8 m high to one side of the stem and from above a cloud wrapped its fore body.
The causes, from the data (the KLS bow pair: `SpeedDirection` ±0.6, `Velocity` 0.9, `Life` 4,
`Size` 0.35 growing 2.5 ×, `Wind.LocalWind` (0, 0.3, −0.75), `WindCoef` 1): its local wind read
in the particles' 10 m unit lifted the spray 3 m/s and streamed it 7.5 m/s aft for 4 s, and the
world's 3 m/s wind carried all of it one way over its long life. Read in m/s, with the world's
wind on the hull-borne spray only by the share it falls behind, the pair throws mirrored low
mounds at the stem; from above a compact spot at the stem and stern; the corvette a low mound
at the stem and the stern. Remaining: the merchant's mounds stand 3–4 m (the data's sprites
grow to 7–9 m wide, the sea hiding their lower half), higher than the observed low spot; the
boat's bow spray is now a low veil along the stem's waterline (the earlier bright ball was the
port generator's 0.4 up read as 4 m/s).

The observer, 2026-12-16, playing the original game with the GWX data set (two screenshots
local under `tools/local/wake4/ref/`, not tracked, numbered 27 and 28): close on the boat's
bow at speed (28) a bright dense white burst at the stem right at the waterline, flaring out
to both sides; from it a band of grainy white spray runs aft along both sides of the fore
body at the waterline, about 1–1.5 m high at the stem and falling, reaching 3–4 m out from
the hull as fine lace thinning to single drops, to about a third of the hull's length; thin
spray again along the saddle tank's waterline; a small white splash and grey exhaust at the
stern. Low and wide on the water, not a tall plume; nothing ahead of the stem (27, from
ahead: the wake starts at the hull) and nothing on the deck. This corrects the earlier
reading of the boat's bow spray as a plume 2–3 m high: the data's flat sideways bow
generators fit it.

Fifth pass (`tools/local/wake4/spray-after/p5_*`, local; the navigation mission of the naval
academy, stock, flank, and the viewer, GWX and stock): the observer's window showed the
bow's and stern's spray as long solid plumes 8–12 m long lying out to one side of the hull
only, the same side at both ends. The cause: the world's wind × `WindCoef` 1 (half of it, the
share the spray fell behind) carried the hull-borne white water over its 1.5–2 s life; the
mission's wind is 5 m/s, and a headless run at `--wind 10` showed the same plumes. With
0.025 of the wind on white water that moves with the hull, the spray leaves both sides
alike. The bow's band: the sheet's drops at shares of its throw and counted from the
waterline's edge, falling behind by 0.8 of the run, at 0.5 of the data's size: a bright
flare at the stem and a band of spray along both sides of the fore body, 3–4 m out, to
about the torpedo loading hatch; the merchant's mound about 2 m, the corvette's low.
Remaining: ours is fainter and finer than ref 28 at the stem's burst (the data's colour keys
start at 0.1 opacity), the band ends short of a third of the hull, no spray along the
saddle tanks (no generator there in the data).

## Water streaming from the casing (2026-12-16)

The observer, 2026-12-16, playing the original game with the OAE data set (the observer's
recollection; three screenshots local under `tools/local/wake4/ref/`, not tracked, numbered
22–24):

- Just after surfacing, seen close off the bow at deck level (22): water pours from the
  slots along the casing in many thin white streams down the hull's side into the sea.
- From the stern quarter (23): one narrow white stream under each slot; the streams stand
  in groups along the after body, fainter streaks run over the saddle tank.
- At the bow (24): the low row of slots streams into a white band at the waterline while
  the rows above stay dry: every row of holes, at any height, takes part as its own part
  of the hull comes out.
- The streams follow each part of the hull, not one "surfaced" moment: running surfaced in
  a sea, the bow streams after each plunge into a wave, the after holes stay dry; going
  down into the waves starts it too. In a calm sea only surfacing shows it.

OpenSH (`tools/local/wake4/drain-before/`, `drain-after/`, local; OAE, the slice scenario,
the Type VIIC surfacing from 15 m at standard, the deck clear at about 120 s; the second
pass's stills `drain-after/p2_*` at 0, 2, 5, 10, 20 and 40 s after, from off the bow, the
bow quarter at deck level (as 22), the stern quarter (as 23) and the beam, at 09:00 so the
sun lights the side; a seaway at 8 and 13 m/s, flank): the stream set's generators started
per node (`documentation/rendering/hulls-in-water.md`, "Streams from the hull"). The
tower's drains pour as soon as it is out. The casing's slot rows lie 0.5–1 m under when
the deck (our 0.3 × beam above the reference point) clears: the boat still rises to her
trim (the simulation's recorded surfacing, not a misread `Depth`, 0 on these nodes) and
they come out over the next 5–15 s; the waves lapping the low rows start them again and
again (running nodes over 2 s steps: 20–40 from 118 to 124 s, 95–124 at 126–128 s, 35–55
to 134 s, then 0–20, still 19 at 170 s). Close up each slot pours one narrow white fall
down to the sea, in rows (as 22/23). Running at flank in a seaway the fore rows stream as
the bow lifts out of a wave (20–90 nodes); a calm sea at flank shows none. GWX's boat
streams the same way; stock shows none (its boats carry no stream set). Third pass
(`drain-after/p3_*`, the busiest moment, 7 s after the deck clears, stern and bow quarter
at 30 and 60 m, beside 23 and 22): from 60 m the after body shows a row of separate thin
falls under its slots once the falls are no longer widened for the particles they stand
for; the opaque flat disc at the stem was the boat's bow-wave spray generator drawn
without its texture (its material sits in a pack's effect library, not the material
library) and is now a soft splash. Differences: ours are short (about a metre, the hull
still low) and fewer at once than the stern quarter of 23, a few clumps of splash at the
waterline by the tower and on the fore casing; the low bow row's white band at the
waterline (24) not matched.
