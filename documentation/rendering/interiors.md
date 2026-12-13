# Rendering: interiors

## Interiors

Code: `opensh-assets/src/interior.rs` (loading a room, dials, pendulums, eyes; unit tests),
`opensh-render/src/interior.rs` (`InteriorView`, `InteriorCamera`, `InteriorFrame`), the
interior branch of `encode_frame` and `forward.wgsl` (emissive, room fog, darker indoor
reflections). Data: `notes/formats/interior.md`. A room is its own scene with its own
camera; the game shows it instead of the outdoor scene.

```rust
// Once per room (boat type and room from the player's boat and station):
let room = Interior::load(&vfs, &mut cache, "7", Room::Command)?;
let (mut view, scene) = InteriorView::new(room);
let uploaded = renderer.upload_scene(&scene)?;
let mut instances = uploaded.instances.clone();
let mut cam = InteriorCamera::new(view.interior().default_eye().unwrap_or(0));
// Every frame:
cam.look(-dx * sens, -dy * sens, &view.interior().eyes[cam.eye]);   // mouse look
cam.zoom_by(wheel_factor);
let p = view.prepare(&InteriorInput { state: &gauges, hull: HullAttitude { roll, pitch },
    camera: &cam, night, dt, light_level: 1.0 }, &mut instances);
renderer.set_interior(Some(&p.frame()));
renderer.render(&FrameDesc { camera: p.camera, lighting: p.lighting,
    instances: &instances, delta_time: Some(dt) }, ...);
// Leaving the interior: renderer.set_interior(None) and the outdoor frame again.
```

- `InteriorState`: depth, speed, revolutions, rudder, planes, course, telegraphs (the data's
  steps 0..10), battery, air, CO2, fuel, water under the keel, clock, tube switches; `by_type`
  and `by_name` set any other dial (torpedo computer). `Dial::display_for` maps a value as
  the data says (clamped, or wrapped for full-turn dials).
- Hull: the room turns about the eye with roll (positive heels to starboard) and pitch
  (positive bow up); `InteriorCamera::hull_follow` (0.3) is how much the head follows, so
  the room sways on screen. Hanging items swing as damped pendulums towards gravity.
- Eyes: `Interior::eyes` with the library camera's field of view (75° read as horizontal at
  4:3, about 60° vertical), yaw and pitch limits and links; `switch_to(eye)` moves between
  them (`eye_by_camera(3)` is the forward command room view). Near plane 0.05 m.
- Light: ambient = the room's day or night colour × intensity × `InteriorLook::ambient`
  (2.2; the baked light maps carry the lamps); the lamps' positions are point lights
  (nearest 8, `InteriorLook::lamp`); lamp glass and glows are emissive, tinted by the room
  colour; room fog linear from the data's near to far distance, at most 35 %.
- Light maps need the mesh's light-map UVs (the renderer otherwise samples them with uv0,
  which smears the atlas over the part). `ModelBuilder` gives a mesh without the map's UV
  channel a variant of each light-mapped material: no light map, the base colour scaled by
  the map's mean level where the file's other meshes place it (`notes/formats/interior.md`,
  "Materials"; regression test `real_interior_light_map_uvs`).
  `PreparedInterior::exposure_compensation_ev` (−1 EV) is the auto-exposure compensation to
  use indoors (the viewer applies it).
- Night: the stock night colour is red; the whole room turns red (auto-exposure keeps it
  readable).

Cost (RTX 4090, 1024×768, 4× MSAA): stock type-7 command room 233 draw calls, 262k triangles,
about 2–10 ms per frame with readback, CPU record 0.3–1 ms, `prepare` under 0.05 ms; the mods'
merged command rooms 730 draw calls, 550k–620k triangles, 2 ms per frame. Loading a room
0.3–1.6 s (the textures), upload 0.1–0.5 s.

Viewer: `--interior <type> [--room cr|ct|rr] [--night] [--eye <index or name>]
[--look-yaw deg] [--look-pitch deg] [--zoom f] [--roll deg] [--hull-pitch deg] [--depth m]
--screenshot <file>` (headless only).

Crew: `InteriorView::with_crew(room, crew)` (a `CrewSet` from
`CrewKit::crew_for(vfs, cache, &room.model, &roster, |s| s.station.interior())`) puts a
figure at every station socket of the room; after the upload `view.bind_crew(&uploaded)`.
`set_crew_cues(cues)` gives what the crew reacts to (`CrewCues`: the boat's state, orders,
shocks, who speaks, the living men per compartment); `prepare` mans the seats the crew page
fills (men walk between seats and to and from the middle of the room, `CrewSet::walk`), gives
each figure the eye (`Camera on`, and where the eyes look), advances the crew's state graphs
by `dt` and hides the figures away from their seats and those
whose socket the current eye's camera lists in the room's `HideObj` (the player's own place);
`take_crew_phrases()` hands over the lines the graphs said (`PlayPhrase`: the cheer);
`flush_crew(renderer)` after `prepare` writes the posed bodies and faces. Instancing:
`opensh-render::import::CrewInstances` adds each figure's parts as instances and gives every
figure its own body mesh and face mesh (`SceneImporter::add_mesh_unshared`, meshes only);
each frame `update` writes the figure's transforms and points the body and head instances at
those meshes (no new `DrawInstance` fields; hidden figures are scaled to nothing), `flush`
rewrites them when the pose (baked frame, cross-fade weight) or the face changed
(`Renderer::write_mesh`: same vertex count, `queue.write_buffer`, bounds updated; vertex
buffers carry `COPY_DST`). Figures of the same look share the other meshes and textures (the
`CrewKit` caches) (`documentation/rendering/animation.md`, "Crew figures"). Viewer:
`--interior 7 --crew [--crew-time s] [--crew-cue alarm|shake|order|speak|fire]`.
Outdoors the game draws the player boat's bridge watch and gun crews the same way
(`opensh/src/world/crew.rs`, `Crews::draw_player` after the world's draw list in the window
and the headless still); viewer `--unit <boat> --crew`.

Not yet: the halo glow sprites (`RayTracedHalo`), flicker on damage (`Interior::flicker_level`
gives the level; pass it as `light_level`), cracked glass (`TextureChanger`), clickable
instruments, the free cameras' movement, the camera sway.
