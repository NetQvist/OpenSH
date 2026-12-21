# .dat — shared chunk container; 3D scenes

The container shared by `.dat .sim .zon .dsd .val .cam .anm`, and the 3D scene records of
`.dat` models. Split by topic from one note; status, provenance and file counts are in
`overview.md`. What is inside controller records: `../controllers/README.md`.

| File | Covers | Read when… |
|------|--------|------------|
| `overview.md` | Status/provenance, record framing, signature, file grammar, record catalogue, object ids and references, stock vs mods, open questions. | you read any container file or need the record list. |
| `records.md` | Each record type: 1000 header, 1 mesh, 2 material, 3 embedded texture, 13 extra texture map, 4 node, 8 name, 10 controller header, 6 controller data, 11 placement, 102 viewer camera, 1001 index; other `.dat` scenes. | you parse or interpret a specific record's fields. |
| `rendering.md` | Coordinate frame and units, node transform (Euler convention), mesh normals and winding, materials and textures. | you render a model or place nodes. |
| `unit-assembly.md` | Assembling a unit: hidden hull halves, the waterline, paint schemes, out-of-range material indices, mounted equipment, gun mounts, periscope masts, control surfaces, torpedo-tube doors, funnels, radar aerials, the packs' fittings (aerial, flag, deck crew, hatches) and OAE's pennants. | you assemble a whole ship or boat from its files, or animate its moving parts. |
| `emblems.md` | The conning towers' emblem slots (`cfg#E01`, the packs' textured `cfg#E02`). | you draw a tower's emblem. |
| `event-camera.md` | `Library/EventCamera.dat`: the event camera's waypoint scene (event nodes, `EventProps`, `BezierWP`, `FollowParent`), the frame and unit of the waypoints. | you work on the event camera shots. |
