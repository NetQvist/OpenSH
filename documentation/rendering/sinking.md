# Rendering: sinking ships

## Sinking ships

Module `sinking` (`opensh-render/src/sinking.rs`): a damaged or sinking ship as the renderer
sees it, and what follows from it each frame. Stateless like "Effects": the same
`ShipsFrame` gives the same frame. The hull meshes stay the caller's (it poses them with the
helpers below); the renderer adds the rest.

```rust
let ships = [ShipVisual {
    pose,                       // model → render, the simulation's posture (pitch/roll incl.)
    hull: HullBox { centre, length, beam, draught, freeboard },   // model space, waterplane centre
    velocity,                   // m/s, render frame
    loss: Some(ShipLoss::PlungeBow),   // None while afloat; Founder/PlungeBow/PlungeStern/Capsize/BreakInTwo
    since_loss: 42.0,           // s since the loss began
    damaged_for: 300.0,         // s since the first damage (oil and fires grow with it)
    break_z: -1.9,              // model z where the halves meet
    fires: &[FireSpot { position, size, intensity }],   // model space, ≤ 6 used
    oil: 0.3,                   // 0 none … 1 a tanker
    seed,
}];
renderer.set_ships(Some(&ShipsFrame { time: sim_seconds, wind, ships: &ships }));
```

What it draws:

| Part | How |
|------|-----|
| Waterline foam | The hull box cut by the sea plane at its pose gives a waterplane footprint (a superellipse: full amidships, pointed ends); the ocean shader draws a foam band along its edge and pale aerated water around it (sea patches in the wake uniform, 24 at most). Strength `0.6 + 0.4·e^(−t/120)` while sinking. The tails end at 4 widths (foam) and 9 (aerated water): any foam, however faint, lets the pattern's brightest bits through, which once covered the whole sea in white cracks. |
| Boil | Once the hull is under: a disc of aerated water above it, strength `e^(−depth/15)`. |
| Bubbles | Streams rising (0.6–1.1 m/s) from five points along the submerged side or deck edge, life = depth / 0.8 m/s (1–40 s); bubble sprite. |
| Burst | Spray puffs on the footprint rim and low foam mist: 8 m puffs, opacity 0.29, life 20 s, growing to 1.8× (the particle library's sinking foam). |
| Fire | Per fire above the water (on a sinking hull also one just under it, down to 3 m, which burns on at the waterline beside the hull: `FIRE_AT_WATERLINE`, *guess* after the observed C2's fire on the water by her overturned half; was 6 m, which kept a settling hull's fires burning for minutes after they went under): a `SmokeKind::Fire` column (flames and long smoke drifting with the wind) and a point light (colour (1, 0.62, 0.26), intensity `10·size²·intensity·flicker`, `FIRE_LIGHT`, *our fit* to the observed C2's fires: yellow-white cores, each laying a long bright streak on the calm sea; was 3.5 in a redder colour, a faint glint) that lights hulls (diffuse + GGX) and puts a glint on the sea; soot darkens the hull within 1.2 × size. Up to 8 lights, nearest the camera first. |
| Oil | A slick radius `(0.5·beam + 2.5·√t)·oil^(1/3)` m (≤ 500 m), drifting at 1.5 % of the wind, 1.4× long; full for `OIL_FRESH` 150 s after the loss (*data*: the particle library's oil spots are emitted for 90 s and live 60 s), then thinning out until `AFTERMATH` (*guess*); darkens the sea, removes its glint, reflection and foam. With the particle library loaded the data's oil spots (`#Oil_spot`, `ShipParticles::OilSpots`) lie flat on it: wide dark `splash_donut` sheets (stock 4 bitmaps, 12-180 m, 120 s life, 2 a second while fed, colour `0x00000f`; the packs `SizeScale` 2.5, `0x0a0a0a`), emitted from the ship's position in runs of the generator's 90 s while she is afloat and damaged and for `OIL_FRESH` after her loss, drifting with the slick; they darken the slick unevenly (no visible change from above at the stock colours: the slick is already near black). Oil ≥ 0.5 on a burning ship burns: flames over the slick, smoke and a light, only while one of her fires is still drawn above the water (a hull gone under feeds no flames there; the simulation's burning oil on the sea is drawn on its own, "Effects"). |
| Wet hull | Up to 8 world-space hull boxes in the frame uniform; inside one, surfaces below the deck line or below sea level + 1.2 m are wet (darker, glossier; the weather's wetness model). |
| Debris | `ShipVisual::debris(&DebrisSetup { kinds, count, wind, time, sea_level, hit_pose, loss_pose })` → `DebrisPiece { kind, transform }`; `sea_level` is mean sea level in the render frame (−origin height: the origin can be a free camera's eye, and pieces once placed at render y = 0 hung in a row on the horizon at the camera's height). A quarter of the pieces are thrown at the first damage from the deck of the middle third, a quarter by a break from the break (within 0.5 s): ballistic arcs at 50–80°, 9–21 m/s, tumbling, landing on the sea and settling flat within 2 s. The rest surface beside the hull over 120 s of the loss. Afloat: spreading at 0.2–0.6 m/s (decaying over 60 s), leeway 3 % of the wind, bobbing; waterlogged after 10–20 min (`DEBRIS_LIFE`) they sink at 5 cm/s and are dropped 3 m down; the last is gone `AFTERMATH` (1 380 s) after the loss. Pieces leave the ship where it was at their release: `hit_pose`/`loss_pose` (the game's `SinkTracker` notes the ship's pose in the first snapshot after the damage and after the loss began), else the pose now less the velocity times their age (a damaged ship steaming on or circling does not drag them along). All *guesses* (the data's debris controller has no properties). The caller draws its debris models there, lifted onto the waves (the game's world samples the shared wave field at each piece). |

Hull halves: `is_broken()`, `half_poses()` → `HalfPoses { fore, aft }`,
`half_motion(half)` → `HalfMotion { pitch, roll, offset }`, `capsizing_half()` (seeded),
`part_pose(model_z)` for a part by where it is. The break-up follows the C2 observed by an
in the original stock game (`notes/observed/combat/sinking.md`); closed
form in `since_loss` and `seed` (constants in `sinking::breakup`, *fitted to the
observation*): the halves part along the hull (3 % of the length, over 10 s from 6 s), each
turning about its own centre; by 30 s they lie over 30° to opposite sides (over 12 s); one
half (the seeded `capsizing_half`) then rolls over to 175° between 15 and 27 s and shows its
red underside, trims 40° by its broken end between 22 and 34 s so that its other end stands
high out of the water (observed at 34 and 40 s), and goes under between 44 and 70 s; the
other trims 45° broken end down between 13 and 26 s and goes under between 18 and 34 s; by
70 s both are gone (the sim body, level for 70 s, then goes down, `simulation/damage.md`
"Damage", keel). The observation's "three burning pieces"
are not a third section: a broken ship splits into bow and stern halves only (observed). Re-read against the shots, the third is wreckage thrown
out by the blast trailing fire and smoke and, later, fire on the water beside the sections
(at 60–77 s a fire at the waterline with its reflection, still burning after the halves
went, a black column over it at 80 s) *(our reading; a guess)*: OpenSH draws burning
wreckage from big explosions ("Effects", explosion fragments) and the burning oil a keel
break spills (`simulation/fires.md` "Fires", `game/rendering.md` "Effects"). Ship models carry hidden
fore and aft hull meshes under the whole hull (`notes/formats/dat/README.md`); broken, the caller
hides the whole hull, shows the halves and moves each part with the half it hangs under.

Data values used (particle library `data/Library/particles.dat`, materials in
`data/Library/Materials.dat`, decoded with `controllers::decode`): the sinking foam's size,
opacity, life and growth; bubble size and life; the smoke and flame textures (the big ship
fire's smoke, burning oil's flame, the sinking bubbles), resolved from
`BitmapParticles[].Material` to the material's texture. Not every data set has these
textures (the stock copy here lacks them); without one the procedural sprite stays. The
motion constants above are *stand-ins* (marked in the code).

**Game hook** (per frame, for every unit that is damaged or sinking): pose from the body
transform; `loss` from `UnitView::loss` (`Founder`, `PlungeBow`, `PlungeStern`, `Capsize`,
`Break`); `since_loss` from the tick the loss began; `damaged_for` from the first damage;
`break_z` where the model's halves meet; fires while integrity is below 0.5 (at the fire
anchor and aft); `oil` by cargo (tanker 1, others 0.3); then `renderer.set_ships`. Draw the
hull parts with `half_poses`/`part_pose` when broken, and the debris pieces. Call
`set_effect_sprite` once at load with the data textures. Keep handing over a sunk ship
until `AFTERMATH` after her loss, however deep her hull: her debris floats and her slick
thins out where she went down (the game drops her only past that, deeper than 100 m and
with no fire left).

**Cost** (`stress_render_sinking_cost`, RTX 4090, 1920×1080, release): three burning,
sinking ships with oil, one broken: frame + readback 2.53 → 4.13 ms, CPU record 30 µs →
1.29 ms (2361 particles; almost all CPU time is particle generation and sorting).

**Viewer**: `--sink founder|bow|stern|capsize|break` with `--time` as the scrub (seconds
since the loss; negative: afloat and burning), `--fire`, `--oil 0..1`, `--sink-at`; the
posture is a stand-in for the simulation's sinking motion (`sink.rs`). Screenshots in
`tools/local/sink/` (break in two at 30 s, each mode at 40 s, a founder at dusk lit by its
fire, a tanker's slick from above, a plunge from below).

**Not yet**: wetness that stays after a part rises again (no per-instance history), steam
where fire meets water, the slick's own fire texture, smoke shadows, holes through the hull (the hits' scorch marks: `hull-marks.md`), the camera following a
sinking ship under water (the game's external camera stays at the surface over another
unit, `game/rendering.md`), and the debris library's pieces sorted by ship type.

**Hazards and survivors.** Mines, net panels, lifeboats and men in the water are ordinary
scene instances (no renderer code of their own): the game uploads the data's models once
and adds an instance per object each frame (`game/sea-floor-and-hazards.md`, "Hazards"); survivors take the
ocean's height at their point (the game's `SeaGrids`), mines and nets are posed as the simulation
places them (a net panel turned so its model +X runs along the net's line). The men in the water
come with the debris (OAE and GWX): `opensh_app::sinking::debris_swimmers` reads which
debris kinds put out a man (`debris.dat`'s `Over_Water_NN` nodes whose `WaterInteraction`
creates `Dummy_Survivor` or `Dummy_Survivor2`; a link to an id no node has, as GWX's
fifth small box, puts out nobody) and where round the piece, and the world draws each man
beside a piece of that kind once it is in the water (`DebrisPiece::afloat`), turned with
the piece, drifting with it (3 % of the wind) and on the waves, until the piece is gone (`World::push_debris_men`). Stock's
pieces link nobody.
