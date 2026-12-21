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
    fires: &[FireSpot { position, size, intensity, big }],   // model space, ≤ 6 used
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
| Bubbles | Soft grainy columns rising (0.6–1.1 m/s) from five points along the submerged side or deck edge, life = depth / 0.8 m/s (1–40 s): many faint 1.5–3 m clusters of the bubble sprite, opacity 0.45, growing to three times their size as they rise (*our fit* to the target view from under water: columns of very fine pale bubbles a few metres wide, widening upwards; the data's sinking bubbles draw 2–4 m sprites growing threefold). |
| Burst | Spray puffs on the footprint rim and low foam mist: 8 m puffs, opacity 0.29, life 20 s, growing to 1.8× (the particle library's sinking foam). |
| Fire | Per fire above the water (on a sinking hull also one just under it, down to 3 m, which burns on at the waterline beside the hull: `FIRE_AT_WATERLINE`, *guess*: a fire on the water by an overturned half; was 6 m, which kept a settling hull's fires burning for minutes after they went under): one `ShipParticles::Fire` (each burning zone of the simulation is its own fire, so a ship burns from several spots) playing the data's zone fire effect, `#Fire_big` for a big or oil fire (`FireSpot::big`), `#Fire_small` else (the effects `Zones.cfg` links to the fire zones, registered by `opensh_fxdata::data_effects` and handed over with `Renderer::set_ship_fire_effects(ShipFireEffects)`; drawn by `effects::data_effect::emit_fire`). The model-space position seeds each fire so changes in intensity order leave the flames and lighting stable. The renderer excludes births before the first recorded damage to the ship. Later ignitions have no separate start time in the fire snapshot. Each bitmap emits at its rate in numbered slots, thinned by its rate curve over the generator's repeated life and by the fire's intensity; particles start where the zone was at their birth and move as the data's (speed, weight, wind). Flames (the additive bitmaps): `FLAME_SIZE` 3 × the data's size (*our fit*: fireballs about a deck house across), spread over the zone's footprint by up to `MAX_FLAME_SOURCES` 4 sources, radiance `FIRE_RADIANCE` 3 × colour × opacity, leaning with the flow; the flames' summed radiance (each additive bitmap's particles alive × opacity × `FIRE_RADIANCE`) brought down to at most `FLAME_CORE` 12 (*our fit*: summed tens deep they were one blown-out white tent of light on the water at dusk; capped they stay orange-yellow through the tone curve), each flame ±`FLAME_FLICKER` 35 % in size and brightness and the fire flickering slowly by as much (*our fit*: the data's flames are all one size). Smoke (the alpha bitmaps): `SMOKE_SIZE` 0.6 × the data's size (*our fit*: the packs' smoke read at full size was a 300 m flat black wall), each puff swinging on two seeded slow tones (`SMOKE_WANDER` 0.3 of its size), turning slowly, its own shade (0.6–1.4 × the data's colour), fading in over the first 4 % of life (at most 1 s), thinning by `SMOKE_THINNING` 0.7 over its life and out over its last quarter, shading the plume with extinction `SMOKE_EXTINCTION` 0.25, a faint underglow from the flames while young (`FLAME_UNDERGLOW` 0.08); a puff wider than `SMOKE_FADE_WIDTH` 25 m is as much fainter (*our fit*: OAE's big smoke lives 50 s and grows past 100 m, one opaque black ball); fires within `FIRE_SHARE_RADIUS` 80 m of each other share one column's worth of smoke (each keeps one over their number of its puffs, all fires of a frame at most `MAX_FIRE_COLUMNS` 4 columns' worth; *our fit*: a burning merchant's fires and the oil fires behind her, each with the data's full plume, summed into a black ball three ship lengths wide); once the fire is out nothing is born and what is in the air thins over `SMOKE_OUT_THINNING` 25 s. The smoke's colour is the data's colour keys × its texture's mean colour (the renderer's sprites keep only a texture's detail) × `SMOKE_TEXTURE_GAIN` 2 (*our fit*), 0.025 for a texture the set lacks (*guess*: the stock copy lacks them); a curve whose first key lies after its second (the packs' big smoke) starts at 0 (*our reading*). At most `MAX_FIRE_PER_BITMAP` 600 particles a bitmap: a stock big fire about 520 particles; nine (three ships with three fires each) about 4 700, built in under 1 ms. Without the particle library a procedural `SmokeKind::Fire` column stands in. A point light per fire (colour (1, 0.5, 0.2), intensity `5·size²·intensity·flicker`, `FIRE_LIGHT`, *our fit* between a bright streak on the water and a short, broken orange glitter) lights hulls (diffuse + GGX) and puts a glint on the sea; soot darkens the hull within 1.2 × size. Up to 64 lights, nearest the camera first, each reaching as far as it shows (`lighting.md`, "Point lights"). |
| Oil | A slick radius `(0.5·beam + 2.5·√t)·oil^(1/3)` m (≤ 500 m), drifting at 1.5 % of the wind, 1.4× long; full for `OIL_FRESH` 150 s after the loss (*data*: the particle library's oil spots are emitted for 90 s and live 60 s), then thinning out until `AFTERMATH` (*guess*); darkens the sea, removes its glint, reflection and foam. With the particle library loaded the data's oil spots (`#Oil_spot`, `ShipParticles::OilSpots`) lie flat on it: wide dark `splash_donut` sheets (stock 4 bitmaps, 12-180 m, 120 s life, 2 a second while fed, colour `0x00000f`; the packs `SizeScale` 2.5, `0x0a0a0a`), emitted from the ship's position in runs of the generator's 90 s while she is afloat and damaged and for `OIL_FRESH` after her loss, drifting with the slick; they darken the slick unevenly (no visible change from above at the stock colours: the slick is already near black). Oil ≥ 0.5 on a burning ship burns: flames over the slick, smoke and a light, only while one of her fires is still drawn above the water (a hull gone under feeds no flames there; the simulation's burning oil on the sea is drawn on its own, "Effects"). |
| Wet hull | Up to 8 world-space hull boxes in the frame uniform; inside one, surfaces below the deck line or below sea level + 1.2 m are wet (darker, glossier; the weather's wetness model). |
| Debris | `ShipVisual::debris(&DebrisSetup { kinds, count, wind, time, sea_level, releases })` → `DebrisPiece { kind, transform, afloat }`; `sea_level` is mean sea level in the render frame (−origin height: the origin can be a free camera's eye, and pieces once placed at render y = 0 hung in a row on the horizon at the camera's height). A piece is let go only while the ship's deck line is awash: the game notes (`SinkTracker`, from the snapshots) where the waterline crosses it. The deck line is watched at `DECK_SAMPLES` fine points along the ship's length; a ship has one debris slot per `DEBRIS_SPACING` 10 m of the length of the bounding box of the model piece that carries the `.zon`'s sinking-effects entry (`Model::sinking_piece`, `SinkModel::debris_box`; in all three sets that piece's box is the whole model's; at most `DEBRIS_MAX_PER_SHIP` 80), each reading the watched point at its place; a point that goes under while another is still dry (a ship going down by the bow or stern, or heavily trimmed) lets one piece go, at that moment and in the ship's pose then (`DebrisRelease`: slot, model z, age, pose). A ship whose whole deck line goes under at once (sinking level) lets none go, nor does a point already under when the ship was first seen. Only classes whose `.zon` has a `SinkingEffects` body (`opensh_fxdata::sinking::has_sinking_effects`, `SinkModel::sinking_entry`) shed debris. A hit throws none (no set's debris is thrown by a torpedo: the data's explosion-debris generators of GWX are not drawn) and nothing is thrown by a break. The piece starts inside that box: at the crossing point along its length, at a random spot across its width, at half its height, falls to the sea from there, and is a random kind of the library. Every piece is drawn at `DEBRIS_SCALE` 0.4 × 0.7–1.3 of its model (*our fit*: the data's eight debris kinds are boxes 1.7–3.9 m across at scale 1; the intended pieces are planks, crates and barrels of 0.3–3 m), floating `DEBRIS_FLOAT` 0.25 m low. Afloat: spreading at 0.03–0.15 m/s (`DEBRIS_SPREAD`) (decaying over 60 s), leeway 3 % of the wind, bobbing; waterlogged after 10–20 min (`DEBRIS_LIFE`) they sink at 5 cm/s and are dropped 3 m down; the last is gone `AFTERMATH` (1 380 s) after the loss. The spacing is one piece per 10 m of the box's length; the deck height at which the crossing is judged is the hull box's guessed freeboard (`FREEBOARD_SHARE`); the float and drift values are *guesses* (the data's debris controller has no properties). The caller draws its debris models there, lifted onto the waves (the game's world samples the shared wave field at each piece). No splash yet where a piece lands; the viewer's `--sink` passes no releases and so shows no debris. |

Hull halves: `is_broken()`, `half_poses()` → `HalfPoses { fore, aft }`,
`half_motion(half)` → `HalfMotion { pitch, roll, offset }`, `capsizing_half()` (seeded),
`part_pose(model_z)` for a part by where it is. The break-up is closed
form in `since_loss` and `seed` (constants in `sinking::breakup`, *tuning*), its times set
by the observed merchant (a C2, 140.5 m, `breakup::REFERENCE_LENGTH`) and scaled for every
other hull by √(length / 140.5) within 0.5..2 (`breakup::time_scale`, *our fit*: a hull a
quarter as long breaks up in half the time). For the observed merchant: the halves part along the hull (3 % of the length, over 10 s from 6 s), each
turning about its own centre; by 30 s they lie over 30° to opposite sides (over 12 s); one
half (the seeded `capsizing_half`) then rolls over to 175° between 15 and 27 s and shows its
red underside, trims 40° by its broken end between 22 and 34 s so that its other end stands
high out of the water, and goes under between 44 and 70 s; the
other trims 45° broken end down between 13 and 26 s and goes under between 18 and 34 s; by
70 s both are gone. The simulation steps the halves as buoyant bodies of their own and keeps
the ship's reference point level where she broke until both have gone
(`simulation/damage-ships.md`, "Sinking motion"); the drawn halves follow the closed form, not
those bodies. A broken ship splits into bow and stern halves only; burning pieces beside
them are wreckage thrown out by the blast trailing fire and smoke and, later, fire on the
water: OpenSH draws burning
wreckage from big explosions ("Effects", explosion fragments) and the burning oil a keel
break spills (`simulation/fires.md` "Fires", `game/rendering-effects.md` "Effects"). Ship models carry hidden
fore and aft hull meshes under the whole hull; broken, the caller
hides the whole hull, shows the halves and moves each part with the half it hangs under.

Data values used (particle library `data/Library/particles.dat`, materials in
`data/Library/Materials.dat`, decoded with `controllers::decode`): the sinking foam's size,
opacity, life and growth; bubble size and life; the zone fire effects `#Fire_small` and
`#Fire_big` with their smoke (every bitmap's rate, life, size, speed, weight, wind, curves,
colours and texture); the smoke and flame textures (the big ship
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
thins out where she went down (the game drops her only past that, at or below `DROP_DEPTH`,
500 m, the depth where the simulation's wreck comes to rest without a known floor, and with no fire left).

**Cost** (`stress_render_sinking_cost`, RTX 4090, 1920×1080, release): three burning,
sinking ships with oil, one broken: frame + readback 2.53 → 4.13 ms, CPU record 30 µs →
1.29 ms (2361 particles; almost all CPU time is particle generation and sorting).

**Viewer**: `--sink founder|bow|stern|capsize|break` with `--time` as the scrub (seconds
since the loss; negative: afloat and burning), `--fire`, `--oil 0..1`, `--sink-at`; the
posture is a stand-in for the simulation's sinking motion (`sink.rs`). Screenshots in
`tools/local/sink/` (break in two at 30 s, each mode at 40 s, a founder at dusk lit by its
fire, a tanker's slick from above, a plunge from below).

**Not yet**: wetness that stays after a part rises again (no per-instance history), steam
where fire meets water, the slick's own fire texture, smoke shadows, holes through the hull (the hits' scorch marks: `hull-marks.md`), a splash where a piece of debris lands, the camera following a
sinking ship under water (the game's external camera stays at the surface over another
unit, `game/rendering.md`), and the debris library's pieces sorted by ship type.

**Hazards and survivors.** Mines, net panels, lifeboats and men in the water are ordinary
scene instances (no renderer code of their own): the game uploads the data's models once
and adds an instance per object each frame (`game/sea-floor-and-hazards.md`, "Hazards"); survivors take the
ocean's height at their point (the game's `SeaGrids`), mines and nets are posed as the simulation
places them (a net panel turned so its model +X runs along the net's line). The men in the water
come with the debris (OAE and GWX): `opensh_fxdata::sinking::debris_swimmers` reads which
debris kinds put out a man (`debris.dat`'s `Over_Water_NN` nodes whose `WaterInteraction`
creates `Dummy_Survivor` or `Dummy_Survivor2`; a link to an id no node has, as GWX's
fifth small box, puts out nobody) and where round the piece, and the world draws each man
beside a piece of that kind once it is in the water (`DebrisPiece::afloat`), turned with
the piece, drifting with it (3 % of the wind) and on the waves, until the piece is gone (`World::push_debris_men`). Stock's
pieces link nobody.
