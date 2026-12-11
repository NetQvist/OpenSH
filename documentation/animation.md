# Animation

Keyframe animation of model nodes from the original data's controller tracks. Data side:
`notes/formats/anm.md` (tracks, quaternions, pivots, which controller plays which clip) and
`notes/formats/controllers.md` (`ExtAnimCtl`, `MngExtAnim`). Code: `opensh-assets::anim`
(data model, sampling, binding, poses), `opensh-render::import::ModelInstances` (part →
instance map), `opensh-viewer/src/anim.rs` (playback). Frame conversion only in
`opensh-assets::frame` (ADR 0011); time and determinism per ADR 0013.

Status: **v1** — node transform clips play (gun traverse and elevation, crew-figure transforms
where their nodes are in the model). Vertex-morph tracks are parsed and kept but **not played**
(their packed per-vertex data is not decoded yet). Clips are not yet driven by simulation values
(that comes with the simulation; the mapping is in place: `Driver::time_for`).

## Data model (`opensh_assets::anim`)

| Type | Meaning |
|------|---------|
| `Clip { name, source, tracks, morphs, unresolved }` | One `AnimationObject` of a `.anm` or `.dat` file. `duration()` = last key time over all tracks (keys start at 0 in all data). Immutable, shared as `Arc<Clip>`. |
| `NodeTrack { node, flags, pre, post, rest_translation, rest_rotation, positions, rotations }` | One driven node. Keys `Key<Vec3>` / `Key<Quat>` sorted by time (`f32` seconds as stored), already in the engine frame. `pre`/`post` are the pivot terms from the transform track. |
| `MorphClipTrack { node, keys, frame_count, vertex_count }` | Vertex-morph track; kept for later playback. |
| `ClipBinding { clip, root, targets, adjust, driver }` | A clip bound to a `Model`: per track the model node it drives (`None` if not found), a left correction that keeps the model's stored rest transform exact (identity where the pivot rule holds), and the `ExtAnimCtl` value range. |
| `Driver { min, max }` | `ExtAnimCtl` `MinValue..MaxValue`: `time_for(value, clip)` maps the controlling value (elevation, bearing) linearly onto the clip (Likely). |
| `Pose` | Local and model-space transforms of every model node: `new`/`reset` (rest), `apply(binding, t)`, `compose`, `world()`, `part_transforms(model)`. |
| `Wrap::{Loop, Clamp}` | What the caller does past the end; the data has no readable loop flag. |

`Model` (in `opensh-assets::model`) now keeps the hierarchy: `nodes: Vec<ModelNode { name,
parent, local }>` (parents before children; roots' `local` is model space), `Part::node`,
`MountPoint::node`, and `animations: Vec<ClipBinding>`. Mounted equipment hangs on its mount
point's node (`ModelBuilder::mount_file/mount_node` take the mount point index), so it follows
an animated parent.

## Sampling

- Position keys: linear. Rotation keys: spherical-linear on the short arc (glam `slerp`). Before
  the first key the first value holds, after the last the last one; no keys → the transform
  track's rest value. No tangents or step flags exist in the data.
- Local transform of a driven node: `pre · T(position(t)) · R(rotation(t)) · post`
  (`NodeTrack::local_at`), in the engine frame. At the rest values this is the node's stored
  transform (stock 39/39).
- `Clip::sample(t) -> Vec<Mat4>`: per track, the local transform at `t` seconds.
- Hierarchy: `Pose::compose` multiplies parent world × local in node order; parts read the world
  transform of their node.
- Time is `f64` seconds into the clip; sampling is a pure function of (clip, t), so results are
  reproducible (ADR 0013). A simulation will turn its integer ticks into clip time.

## Loading and binding

- `AssetCache::clips(vfs, path)` decodes a file's clips once (`clips_from_scene`);
  `AssetCache::anm_clip(vfs, name)` finds a clip by name over all `.anm` files (index built on
  first use).
- While building a model, every node with an `ExtAnimCtl` queues its `AnimName` with the
  controller's range; clips of a whole file (`add_file`, `mount_file`) that no `ExtAnimCtl`
  names are queued over the file's roots. `ModelBuilder::finish` resolves each name in the
  controller's own file, then in the `.anm` files, and binds it with `ClipBinding::new`:
  track node names match model node names by the angle-bracket rule (`anim::binding_key`:
  `<Body>105` binds as `Body`), first match in the subtree of the controller's node. Clips
  that drive no node of the model (crew `.anm` clips: the characters are not mounted) are
  dropped with a debug log.
- What animates in the data (details: `anm.md`, "What drives which clip"): gun traverse and
  elevation (stock: the 20 mm flak mounts on 7 of 64 units, with the 1941 loadout also the
  Type VIIC's 88 mm deck gun), gun-crew figures and crew-position clips (not bound: their
  models are not part of units), mod door and deck-gun clips. Rudders, propellers, radars and
  flags have no clips; they belong to code-driven controllers (`AxisRotation`, `obj_Turret`, …).

## Rendering an animated model

`SceneImporter::add_model` returns `ModelInstances { world, parts: Vec<Range<usize>> }`: the
scene instances (one per submesh) of each part. Each frame: `pose.reset`, `pose.apply` for the
playing bindings, `pose.compose`, then `ModelInstances::update(pose.part_transforms(&model),
&mut uploaded.instances)` rewrites only instance matrices; meshes and materials stay uploaded
(`update_desc` does the same on a `SceneDesc` before upload). Scene bounds are not updated
(the rest bounds are close enough for framing; shadow casters use the per-frame instances).

## Viewer

`P` play/pause (loops), `,`/`.` previous/next clip (clips with the same name on several mounts
play together); the status bar shows clip, time and state, the window redraws continuously
while playing (real frame time). `--anim <name>` selects a clip (the window starts playing it),
`--anim-time <s>` poses that time (the first clip without `--anim`; the window starts paused).
Headless example (Type VIIC 1941, deck gun turned a quarter of the way round):

```
cargo run --release -p opensh-viewer -- --data ../assets/stock --unit data/Submarine/NSS_Uboat7c/NSS_Uboat7c.dat --date 19410601 --anim 88mm_UDeck_Gun_High_oriz --anim-time 0.5 --screenshot ../tools/local/render/anim.png
```

## Tests

- Unit (`opensh-assets`): `frame::rotation_key` against node Euler angles; linear and held
  positions, short-arc slerp, pivots, duration/wrap/driver mapping, binding keys, hierarchy
  following an animated parent, rest-pose correction. `opensh-render` import: part → instance
  ranges and `update_desc`.
- Real data (`real_anim`, `#[ignore]`): every clip of stock/OAE/GWX loads and samples finite
  (427 / 576 / 504 clips), pivot rule and first keys vs rest, every unit's bindings pose
  finitely and start at rest, the VIIC deck gun turns 180° about the vertical at half its
  traverse clip. Counts: `anm.md`, "OpenSH reader check".

## Not yet

- Morph playback (decode the packed frames, then per-vertex blending on the GPU or CPU).
- Kind-0 scalar tracks on lights (bound by no `AnimationObject`).
- Driving clips from simulation values (`Driver`), crew characters and their state machines,
  `MngExtAnim` semantics, blending between clips.
