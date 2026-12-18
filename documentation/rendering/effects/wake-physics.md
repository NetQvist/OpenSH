# Rendering: effects, the physics of a ship's wake

Part of [effects](README.md). What real wakes look like and why, from public physics,
oceanography, naval-architecture and computer-graphics sources, with the figures our wake
model ([wakes.md](wakes.md), [wake-foam-trail.md](wake-foam-trail.md),
[wake-wash-and-cost.md](wake-wash-and-cost.md), `rendering/ocean/lingering-foam.md`,
`rendering/hulls-in-water.md`) can be checked against. It is reference material, not a
description of the engine; the last section maps it to the engine's parts. The data's wake
strips still decide what they carry (start widths, strip times, opacity speeds); the physics
here fills and checks what the data leaves open.

Worked numbers use two hulls: a boat of about 67 m and 6.2 m beam, 4.7 m draught, and a
freighter of about 130 m. `U` is speed in m/s, `g` = 9.81 m/s², `L` the waterline length,
`B` the beam, `Fr = U/√(gL)` the length Froude number.

| | 5 kn | 10 kn | 17 kn |
|---|---|---|---|
| Transverse wavelength `λ = 2πU²/g` | 4.2 m | 16.9 m | 49 m |
| Boat `Fr` (67 m) | 0.10 | 0.20 | 0.34 |
| Freighter `Fr` (130 m) | 0.07 | 0.14 | 0.24 |

## 1. The Kelvin wave pattern

- **Two wave systems in a fixed wedge.** A point moving straight at constant speed in deep
  water leaves *transverse* waves (crests across the track, wavelength `λ = 2πU²/g`, phase
  speed equal to the ship's) and *divergent* waves (crests slanting out from the track). Both
  lie inside a wedge of half angle `arcsin(1/3) = 19.47°` whatever the speed; along the edge
  (the *cusp line*) the crests meet at `35.26°` to the track and the divergent waves there are
  `2/3 λ` long (Reed and Milgram, "Ship wakes and their radar images", *Annu. Rev. Fluid Mech.*
  34, 2002, https://zenodo.org/records/1234971; Rabaud and Moisy, "Ship wakes: Kelvin or
  Mach angle?", *Phys. Rev. Lett.* 110, 214503, 2013, https://arxiv.org/abs/1304.2653). The
  wedge's apex sits a little ahead of the bow (Reed and Milgram 2002, citing Newman 1970).
- **Amplitude with distance.** Inside the wedge the waves fall off as `r^(−1/2)`; on the cusp
  line they fall off only as `r^(−1/3)`, so the cusp stays the brightest, longest-lived line
  of the pattern (Havelock 1908, as summarised by Reed and Milgram 2002, eqs. for the
  stationary-phase and cusp-line amplitudes). The shorter, steeper divergent waves dominate
  the look from the air; the transverse waves show mainly in long, low light or radar.
- **Which waves a hull makes.** A hull feeds little energy into waves much longer than
  itself. Below about `Fr` 0.3 (`λ` under about half the length) the transverse waves are
  short and low and the divergent waves near the hull carry the pattern; towards `Fr` 0.4–0.5
  (`λ ≈ L`) the bow and stern systems add or cancel (the resistance "humps"), and the
  transverse waves grow large. Rabaud and Moisy's finite-size model has no energy below
  `k = 2π/L` (Rabaud and Moisy 2013).
- **Narrowing at high Froude number.** Measured in 37 aerial images, the angle of the
  brightest wake arm is the Kelvin `18.6° ± 1.8°` up to `Fr ≈ 0.5`, then falls roughly as
  `1/Fr`, to about 7° for the fastest boats. Their model gives, for `Fr ≥ Fr_c = √(3/4π) ≈
  0.49`, `α = arctan(√(2πFr² − 1) / (4πFr² − 1))`, tending to `α ≈ 1/(2√(2π) Fr)` above
  `Fr` 1 (Rabaud and Moisy 2013, eqs. 3 and 4). Darmon, Benzaquen and Raphaël ("Kelvin wake
  pattern at large Froude numbers", *J. Fluid Mech.* 738, 2014,
  https://arxiv.org/abs/1309.6751) show the outer edge of the disturbance stays at 19.47°
  while the amplitude peak moves inward: the bright arms narrow, faint waves remain out to
  the Kelvin line. Pethiyagoda, McCue and Moroney ("What is the apparent angle of a Kelvin
  ship wave pattern?", *J. Fluid Mech.* 758, 2014, https://arxiv.org/abs/1405.2500) add that
  nonlinearity widens the apparent angle again for steep waves. For our hulls only fast,
  short craft cross `Fr` 0.49: a 100 m escort at 35 kn (`Fr` 0.57) gives 18.2°, barely
  narrower.
- **Curved paths.** A turning ship's pattern is the sum of the ring waves it sent out from
  each earlier position (Stoker, *Water Waves*, 1957, the moving pressure point on an
  arbitrary path). Computed for a source moving on a circle, the familiar pattern is
  "distorted onto the circular path", the divergent waves compressed inside the circle and
  stretched outside it, the transverse waves fanning out (Pethiyagoda, Moroney, Macfarlane
  and McCue, "Spectrogram analysis of surface elevation signals due to accelerating ships",
  *Phys. Rev. Fluids*, 2021, https://arxiv.org/abs/2107.09195, section IV and Fig. 5).
  A yawed hull (drift angle, section 5) also makes an asymmetric pattern: angle, wavelengths
  and amplitudes differ between its windward and leeward sides (Twenty-First Symposium on
  Naval Hydrodynamics, 1997, https://nap.nationalacademies.org/read/5870/chapter/23).

## 2. The near field: bow, shoulder and stern waves

- **Bow wave height.** For a wedge bow of draught `D` and half entrance angle `α`, the crest
  height is `Z_b ≈ (U²/g) · 2.2/(1 + F_D) · tan α / cos α`, `F_D = U/√(gD)`; the water's rise
  at the stem tends to a constant times `D`, and the crest's height and distance from the stem
  grow like `F_D` at high speed (Noblesse, Delhommeau, Guilbaud, Hendrix and Yang, "Simple
  analytical relations for ship bow waves", *J. Fluid Mech.* 600, 2008; summarised in
  Noblesse and Delhommeau, Journées de l'Hydrodynamique 12, 2010,
  https://actesjh.ec-nantes.fr/images/12JH/Annexe/noblesse_jh12.pdf). No steady wave can
  exceed `U²/2g`, and an unsteady (breaking, churning) bow wave sits at about that bound,
  whatever the bow. The bow wave is steady and overturning (a smooth sheet that plunges)
  when `4.4 tan α / cos α ≤ 1 + F_D`; a bow finer than about 25° included angle does so at
  any speed; a fuller bow below that speed churns unsteadily (same sources, relation 2).
  For the boat (half angle assumed 12°) that gives about 0.7 m at 10 kn and 1.6 m at 17 kn,
  always the overturning kind; for a freighter (half angle assumed 20°, `D` 7.5 m) about
  1.9 m at 12 kn, right at the `U²/2g` bound and at the edge of that criterion: unsteady and churning
  below about 12 kn.
- **Shoulder waves.** Where the waterlines stop narrowing (the forward shoulder) and where
  they start closing in (the aft shoulder) the pressure changes again and a second and third
  divergent crest start, each a small Kelvin system of its own; their interference with the
  bow system makes the resistance humps (Reed and Milgram 2002, section on Kelvin-wave
  prediction; measured wave contours on a transom-stern combatant model at `Fr` 0.28 in their
  Figs. 9–11, crests of up to `0.02 L`).
- **Stern wave and rooster tail.** A cruiser or rounded stern lets the flow close and lifts
  a stern crest; a transom stern runs wet at low speed and dry at high speed, when the flow
  leaves its edge cleanly and throws a turbulent *rooster tail* astern with breaking,
  air-filled crests (Hand et al., "Numerical simulation of transom-stern waves", 2010,
  https://arxiv.org/abs/1010.4017). Right behind any stern the viscous and propeller wakes
  spread fast in a foamy white region "generally outlined by what appears to be a
  spilling-type breaking" wave (Reed and Milgram 2002). The white water at the bow and stern
  comes from these breaking waves, and the width of the calm wake that follows matches the
  width over which they break (same source).
- **Slender hulls at our speeds.** At `Fr` 0.1–0.34 the boat and at 0.07–0.24 the freighter
  are well inside the Kelvin regime: a fixed 19.47° wedge, short divergent waves (4–50 m) and
  a near field dominated by the bow crest and the stern's breaking wash. The boat at flank
  (`Fr` 0.34) is near its prismatic hump and makes proportionally large waves for its size
  (a low, mostly submerged hull drives its bow wave up over the casing).

## 3. The turbulent and foam wake

- **Zones.** Reed and Milgram (2002) split the wake into the *white water* from the breaking
  bow and stern waves, which "extends aft of the ship for two or three ship lengths"; a
  "violently bubbly and turbulent zone" right behind the stern, about two beams long; and the
  *centreline wake*, a track of damped short waves "typically two to three times the ship
  beam" wide that starts after that zone and runs on for many lengths, tens of kilometres in
  light to moderate wind.
- **Width growth.** For self-propelled ships (little net momentum) classical theory gives a
  width `∝ x^(1/5)` and velocities `∝ x^(−4/5)` with distance `x` astern (Birkhoff and
  Zarantonello 1957); Milgram, Peltzer and Griffin measured the widths of the altered-surface
  zones of several naval vessels and found them "very nearly parallel" to `x^(1/5)` (Milgram
  et al. 1993, as shown in Reed and Milgram 2002, Fig. 12). Field measurements in the Black
  Sea and a reservoir found the early width growing as `t^0.4` with the depth constant
  (Kapustin, Ermakov and Lazareva, EGU General Assembly abstract EGU2010-387, 2010,
  https://meetingorganizer.copernicus.org/EGU2010/EGU2010-387.pdf; in full in *Izvestiya
  Atmos. Oceanic Phys.* 46, 2010, https://doi.org/10.1134/S0001433810040110); Golbraikh,
  Eidelman and Soloviev note measured divergence departs from the `1/5` law ("On the helical
  behavior of turbulence in the ship wake", 2010, https://arxiv.org/abs/1001.3352). So:
  start at 2–3 beams, grow as `x^0.2` to `x^0.4`. Three lengths astern that is 1.25–1.55 ×
  the start, about 3–4 beams; reaching 8–10 beams takes some 20 lengths at `x^0.4` and far
  more at `x^0.2`. Seen far off, the bubble and thermal wakes of big ships are wider:
  acoustic studies put them at 40–80 m, satellite thermal wakes at a median 158 m
  (10–250 m in earlier studies; Nylund, Arneborg, Tengberg, Mallast and Hassellöv, "In situ
  observations of turbulent ship wakes and their spatiotemporal extent", *Ocean Sci.* 17,
  2021, https://os.copernicus.org/articles/17/1285/2021/).
- **Propellers.** The screws add swirl and ingested air in the centre of the wake. Their
  swirl decays as about `x^(−0.65)`; twin jets merge after about a kilometre; then the
  transverse velocity falls as `x^(−2)` (simulated 142 m combatant at 13 m/s; Somero,
  Basovich and Paterson, "Structure and persistence of ship wakes and the role of
  Langmuir-type circulations", 2018, https://arxiv.org/abs/1807.00441). The turbulence
  falls by an order of magnitude within about 3 km, and the wake meanders only slowly: model
  wakes show unstable antisymmetric modes and large, slow lateral meanders far astern (Shen,
  Zhang and Yue, "Free-surface turbulent wake behind towed ship models", *J. Fluid Mech.*
  469, 2002, https://doi.org/10.1017/S0022112002001684), not a wiggle within a few lengths.
- **How long the white lasts.** A breaking crest's foam patch, once fed no more, decays
  quasi-exponentially in 0.2–10.4 s, an area-weighted 1.4–4.8 s in the open sea, longer
  with more surfactant (Callaghan, Deane, Stokes and Ward, "Observed variation in the decay
  time of oceanic whitecap foam", *J. Geophys. Res.* 117, C09015, 2012,
  https://doi.org/10.1029/2012JC008147). A ship's white wake lasts far longer (two to three
  lengths, above) because the bubble plume below keeps feeding the surface: bubbles of 2.5–
  4 mm rise at 0.25–0.29 m/s (Anguelova and Huq, "Effects of salinity on surface lifetime of
  large individual bubbles", *J. Mar. Sci. Eng.* 5, 41, 2017,
  https://doi.org/10.3390/jmse5030041), so the big ones are gone from a few metres down in
  10–20 s; bubbles of 0.1–0.2 mm rise at only 0.5–2 cm/s (Stokes's law `v = g d²/18ν`,
  `ν ≈ 1.05·10⁻⁶ m²/s`; Clift, Grace and Weber, *Bubbles, Drops and Particles*, 1978) and
  stay for minutes, a pale green-white haze below the surface rather than white foam. In
  time: two to three lengths is about 15–25 s for the boat at 17 kn and 25–40 s at 10 kn,
  about 50–75 s for the freighter at 10 kn.
- **The bubble wake below.** Measured acoustically, bubble wakes last a median 10 min
  (about 10–31 min for the long ones; Nylund et al. 2021); sidescan trials saw them widen,
  then dissipate over 10–15 min (Trevorrow, DRDC sea-trial report,
  https://apps.dtic.mil/sti/pdfs/AD1005153.pdf); a multibeam sonar followed a 50 m
  twin-screw ship's wake for its whole 30 min life (Weber, Lyons and Bradley, "Multibeam sonar
  observations of hydrodynamic forcing functions and bubble persistence in a ship wake", *J.
  Acoust. Soc. Am.* 116, 2004,
  https://scholars.unh.edu/ccom/321). This is sub-surface; it does not keep the surface
  white.
- **The calm "dark" wake.** Behind the white water the centreline wake is a band of smooth,
  almost glassy water: near the ship the turbulence and the wake's current damp the short
  waves; farther astern the flow has swept the sea's natural surface films (plankton
  exudates) into a band thick enough to damp short gravity-capillary waves (Reed and
  Milgram 2002; Peltzer et al. 1992). These bands persist on the order of an hour in light
  wind, "tens of kilometres"; aerial photographs have shown the smooth band up to 100 km
  astern (Munk et al. 1987, cited there); radar shows it as a dark line 7.7 km and 24 km
  long in two classic images. In wind or waves, Langmuir-type circulations driven by the sea's
  Stokes drift can gather the films into one dark centreline (head seas) or two parallel
  streaks about 50–70 m apart (following seas), the system 3–4 beams wide at 5–8 km, and keep
  it for tens of kilometres; with the swell across the track they do not form (Somero et al.
  2018). In rough seas no far wake shows at all (Reed and Milgram 2002). The slick is
  smoother than the sea round it, so by day it mirrors the sky more evenly and cuts the sun
  glitter: brighter or darker than the sea depending on the view.

## 4. A submarine's wake

- **Surfaced.** A surfaced boat is a low, mostly submerged hull: the bow wave climbs the
  casing, and the near field is the bow crest, the shoulder waves along the saddle tanks and
  the stern's wash (sections 2–3, with the boat's `Fr` up to 0.34).
- **Submerged hull.** A body at depth `h` makes waves of wavenumber `k` reduced by about
  `e^(−kh)` (the decay of a wave's motion with depth). For the boat's hull axis at about
  11 m at periscope depth and 6 kn (`k = g/U² ≈ 1.0 /m`) that is about `10⁻⁵`: no visible
  Kelvin pattern. For a ball, the analytic solution shows no Kelvin wedge below a depth
  Froude number `U/√(gh) ≈ 0.3` and the waves dominating only once `2πU²/g` exceeds the
  depth (`U/√(gh) ≈ 0.45`); at high speed a speed-independent *Bernoulli hump* of height of
  order `a³/h²` (sphere radius `a`) stands over the body with a shallower trough behind
  (Arzhannikov and Kotelnikov, "Excitation of ship waves by a submerged object: new
  solution to the classical problem", *Phys. Rev. E* 94, 023103, 2016,
  https://arxiv.org/abs/1604.05188; the depth-Froude dependence of submarine wave heights
  also in Hendrix, DTIC ADA181575, 1987). A wartime boat at periscope depth (depth Froude
  number about 0.3 at 6 kn) is below both limits: its hull leaves no wake of its own on the
  surface, only its masts do. Only awash or within a few metres (the tower cutting the
  water) does the hull make waves and foam.
- **Periscope feather.** A surface-piercing cylinder piles water up on its face to about the
  stagnation height `U²/2g` (Bernoulli; run-up and the depression behind measured by Chaplin
  and Teigen, "Steady flow past a vertical surface-piercing circular cylinder", *J. Fluids
  Struct.* 18, 2003, https://doi.org/10.1016/j.jfluidstructs.2003.07.009, agreeing with
  Hay's earlier measurements): 0.12 m at 3 kn, 0.5 m at 6 kn, 0.9 m at 8 kn, with a
  sheet of spray above about 1 m/s and air drawn into a cavity behind the tube (Ageorges,
  Peixinho and Perret, "Flow and air-entrainment around partially submerged vertical
  cylinders", *Phys. Rev. Fluids* 4, 064801, 2019, https://arxiv.org/abs/1905.08015). A thin
  head leaves a smaller feather (historical account, https://archive.navalsubleague.org/?p=3960).
  By Rabaud and Moisy's finite-size rule a 0.2 m tube at 3 m/s has a diameter Froude number
  of about 2, so its wave arms are a narrow V of about 5° half angle (our application of
  their 2013 model), its white a short streak a few metres long.
- **How fast it all goes.** Feather foam is whitecap-like and gone within seconds once the
  mast is down (Callaghan et al. 2012); a surfaced boat's white wake fades over 2–3 lengths
  and its calm band lasts minutes to an hour by the wind (section 3).

## 5. Turning

- **Drift angle and pivot point.** In a steady turn the hull is yawed into the turn by the
  drift angle `β` between its heading and the path of its centre (bow in); the point with no
  sideways motion, the pivot point, lies about a third to a sixth of the length from the bow
  (IMO MSC/Circ.1053, "Explanatory notes to the standards for ship manoeuvrability", 2002,
  https://www.traficom.fi/files/media/regulation/22701-MSC_1-Circ_1053_-_tulkinta_ship_manoeuvrability.pdf,
  sections 1.2.2.1 and annex 4; https://www.marineinsight.com/marine-navigation/pivot-point-of-a-vessel/).
  Every point aft of the pivot swings outward; on a turn of radius `R` a point `x_s` aft of
  the pivot runs on a circle of radius about `√(R² + x_s²)`: the stern's track lies outside
  the centre's. Merchant ships turn in about 3–4 lengths diameter
  (https://www.marineinsight.com/marine-navigation/understanding-turning-circle-of-a-ship/);
  with `R = 1.75 L` and the pivot `L/6` ahead of amidships, the drift at amidships is about
  5° and at the stern (`x_s = 2L/3`) about 21° (our geometry from those figures).
- **The width a turning hull sweeps.** The band the after body sweeps runs from the hull's
  inner side near the pivot to the stern's outer quarter: wider than a beam by about
  `x_s²/(2R)` on the outside of the turn only (our geometry). For the boat on `R` = 117 m
  that is about 8.5 m, 1.4 beams; for a gentle turn of `R` = 10 L about 1.5 m. The inner edge
  does not move outward; the wake does not widen on the inside.
- **The rudder-over transient.** When the rudder goes over, the rudder force first pushes
  the stern out and the whole ship moves a little *away* from the turn (the *kick*, "the
  distance the vessel moves bodily away from the direction of the turn", US Navy, *Skill in
  the Surf*, appendix A,
  https://history.navy.mil/research/library/online-reading-room/title-list-alphabetically/s/skill-in-the-surf-a-landing-boat-manual/appendix-a.html),
  then yaws in and settles into the steady turn, losing speed as it goes. The stern,
  swinging out, pushes a broad slab of water sideways: the wide smooth patch left at the
  start of a hard turn. Reversing the rudder reverses the kick, so a zig-zag leaves a wider
  patch at each reversal.
- **Why a one-way turn lays no S.** Water does not remember the ship's later motion: each
  parcel of foam stays where the stern left it (drifting only with the current and the
  wind) and widens only by its own turbulence. The stern's path in a one-way turn bends one
  way all along (after the small kick at its start), so the trail it leaves bends one way
  too. A trail that wiggles into an S while the rudder stays one way is drawn wrong: either
  its points move after they were laid, or its curve fit overshoots between them, or a
  widening term changes side.
- **The turning wake's shape.** In a steady turn: the foam band follows the stern's circle,
  wider than in straight running by the sweep above and on the outside only; the Kelvin
  pattern is bent onto the circle, its outer divergent waves stretched and inner ones
  crowded (section 1); the calm band is broad and smooth where the stern swept the water
  aside.

## 6. Real-time techniques in published work

- **Analytic Kelvin wakes** evaluated per pixel by stationary phase (Lamb, Lighthill; Reed
  and Milgram 2002, eqs. 1–3, with the cusp-line form) or from thin-ship theory (Michell),
  precomputed into textures and mapped along the hull, with Stoker's moving-point model for
  curved paths and empirical near-field profiles (Chan, "Implementation of physically based
  wake simulation for planing and semi-planing yachts using Niagara VFX", University of
  Liège master's thesis, 2025, https://matheo.uliege.be/handle/2268.2/25042). Commercial
  middleware draws Kelvin wakes and propeller backwash in one pass with spray particles
  (NVIDIA Triton, https://developer.nvidia.com/triton-ocean-sdk).
- **Wave particles**: each disturbance sends out particles carrying a wave front that are
  splatted into a height field, unconditionally stable, hundreds of objects in real time
  (Yuksel, House and Keyser, "Wave particles", *ACM Trans. Graph.* 26(3), 2007,
  https://cemyuksel.com/research/waveparticles/).
- **Height-field wave solvers** beside an FFT sea: Tessendorf's iWave and eWave. A pirate
  game ran an eWave grid for wakes and explosions (inject displacement, step in frequency
  space with the dispersion relation, two forward and four inverse FFTs, 0.6–0.8 ms on a
  2019 GPU), damped at the domain's edges, with foam injected where the waves crest and
  carried with "the same math as wind waves": inject "turbulent energy", dissipate by blur
  and fade, modulate a foam texture by it (Mihelich and Tcheblokov, "Wakes, explosions and
  lighting: interactive water simulation in Atlas", GDC 2019,
  https://gpuopen.com/gdc-presentations/2019/gdc-2019-agtd6-interactive-water-simulation-in-atlas.pdf).
  Water Surface Wavelets carry wave amplitude per position, direction and wavelength, so
  short waves reflect off moving hulls (Jeschke et al., *ACM Trans. Graph.* 37(4), 2018,
  https://pub.ista.ac.at/group_wojtan/projects/2018_Jeschke_WaterSurfaceWavelets/WaterSurfaceWavelets.pdf);
  Wave Curves attach Lagrangian wave packets to splines for wakes (Skřivan et al., 2020,
  https://pub.ista.ac.at/group_wojtan/projects/2020_Skrivan_WaveCurves/wave_curves_2020.pdf).
- **Foam as a world-space field**: a foam map round the camera, fed by sources and faded at
  a rate per step (Crest, "Ocean simulation": foam fade rate, a foam simulation at 30 steps a
  second, foam inputs from geometry,
  https://crest.readthedocs.io/en/4.11/user/ocean-simulation.html); local wake foam as
  decals in Unity HDRP
  (https://docs.unity3d.com/Packages/com.unity.render-pipelines.high-definition@17.0/manual/introduction-to-foam.html).
- **Stable trails.** Common to the stable approaches: the trail is a list of world-anchored
  points (or texels) each written once, when the stern passes, and only aged afterwards
  (fade, widen, drift by the water's own velocity); nothing re-fits old points to the
  ship's current state. Particles and foam maps get this for free; a polyline trail needs
  its spline built only through fixed points, with tangents that do not change once both
  neighbours exist.

## What this means for OpenSH

How the engine follows the physics above, by visible gain. The data's strips always win
where they carry a value (start widths, strip times, opacity speeds, foam frames); every
constant of our own is listed in `open-values/guesses-audit.md` ("Wake model from physics").

1. **Trail width and stability** (`wake::trail_half_width`, `wake-foam-trail.md`, "Trail").
   A laid point's half width depends only on its own age and the speed it was laid at:
   the data's start width growing as `(1 + x/L)^0.2` of the run its water has lain astern,
   at most two beams each side (or the data's start width where wider), so about 1.3 times
   three lengths astern, within 2.5 beams over the first five lengths of a straight run
   (`trail_widens_and_fades`) and three in a steady turn with the sweep
   (`a_turning_trail_stays_where_it_was_laid_and_widens_smoothly`). Every point is laid
   where the stern was and stays there; a one-way turn lays a curve that bends one way only
   past its first half length (same test). The original's band was observed not to widen
   over its white strip; this follows the physics instead (the growth over a strip time is
   a few tenths of the start width).
2. **The turn's sweep from geometry** (`wake::swept_width`, `wake-foam-trail.md`, "Trail
   curve", 2). The swept width `Δ = R − √(R² − x_s²)` (about `x_s² κ / 2`, `x_s = 2L/3`) is
   added inside the stern's path, which itself runs `Δ` outside the pivot's: seen from the
   hull's own track the band is `Δ` wider on the outside of the turn only, its inner edge
   where a straight band's is (`a_turn_sweeps_the_band_outward_from_the_hulls_track`). Each
   side keeps the largest sweep over the after body's length of younger path: the kick's
   patch, both sides swept where the rudder is reversed (`reversing_the_rudder_lays_a_hook`).
   The fitted shifts and the `sin β` sweep it replaced are gone. The simulation's Type
   VIIC agrees with the geometry: hard over at standard and at flank it settles on a circle
   of 127–133 m for its centre with a drift of 7–7.5° there and 21° at the stern (stock and
   GWX alike), the 21° of section 5, building up over about 15 s after the rudder's 4 s,
   with no outward kick of the whole hull.
3. **The calm band outlives the foam** (`wake::CalmBand`, `ocean/lingering-foam.md`, "The
   calm band"): an enhancement beyond the original drawn with the lingering foam setting.
   The slick runs on past the foam's end for minutes (1/e in 300 s in light wind, gone by
   ten minutes, the trail the presentation keeps), sooner in stronger wind, none in a rough
   sea; seen from above the water only.
4. **White length in ship lengths** (`wake::strip_time`, `hull_strip_time`). Without the
   data's strip the white lasts `2.5 L / U` of the speed each point was laid at (2–180 s);
   with it the data's time stays (`white_lasts_lengths_of_run_without_the_data`).
5. **Submerged wakes** (`wake::submerged_share`). The pale aerated band of a submerged hull
   without strips is full within 3 m of the surface and gone by 6 m: at periscope depth
   only the masts' feathers mark the boat
   (`a_submerged_hull_leaves_a_band_only_near_the_surface`).
6. **Kelvin detail** (`ocean.wgsl` `kelvin_slope`, `kelvin_frame`; `wakes.md`, "Kelvin
   waves"). The bright arms fall off as `r^(−1/3)`, the rest of the wedge as `r^(−1/2)`;
   the divergent waves on the cusp are 2/3 of the transverse wavelength by the
   stationary-phase roots themselves; above `Fr` 0.49 the arms move in to Rabaud and
   Moisy's angle (`wake::kelvin_arm`, `the_kelvin_arms_narrow_above_froude_0_49`); in a turn
   the pattern is laid along the circle through the bow of the trail's curvature at the
   stern, crowding the inner waves and stretching the outer ones
   (`gpu_a_turning_hulls_kelvin_waves_bend_with_it_and_stay_behind_the_bow`). The periscope
   feather's own narrow V is not drawn: a feather's Kelvin waves (0.4 m beam) are far below
   a pixel.
7. **Feather height** (`wake::hull_wash`, `wake-wash-and-cost.md`, "Mast feathers"). A
   feather's spray rises to `U²/2g` (`a_feathers_spray_rises_to_the_speed_head`); its white
   is the data's 5 s strip (without one 2.5 of its lengths of run, at least 2 s), and it
   ends with the head going under.
8. **Bow wave regime** (`HullWater::bow_churn`, `hulls-in-water.md`, "Bow wave regime").
   Noblesse's criterion picks a smooth overturning crest (the boat: never churns) or a
   churned one (a freighter's full bow below about 12 kn) that is white over more of the
   heap and stands at `U²/2g`
   (`a_full_bow_churns_at_low_speed_and_a_fine_one_never`,
   `gpu_a_churning_bow_wave_whitens_the_stem`).
