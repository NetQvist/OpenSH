# `.dat` rendering: frame, units, node transforms, meshes and materials

Split by topic from the .dat note; status, provenance, file counts and open questions: [overview.md](overview.md).

## Rendering a model

Everything a renderer needs, verified by assembling and rendering whole stock models
(submarines with conning towers and deck guns mounted from `.eqp`, battleship, carrier,
corvette, aircraft, interior panels) and comparing with the user's museum screenshots.

### Frame and units (Confirmed)
- **+X = starboard (right), +Y = up, +Z = forward (bow / aircraft nose).** Viewed from behind
  with Y up, X points right and Z away from the viewer: a **left-handed** frame.
  Evidence: part names with left/right tokens (rudder, propeller, wing, wheel, guns) sit at
  −X for "L/left" and +X for "R/right" (e.g. all stock submarine rudders/propellers);
  bow planes, torpedo-door nodes `…F…` and deck guns are at +Z, propellers at −Z; the escort
  carrier's island is at +X and appears on the starboard side in the museum screenshot
  (19-22-53, bow to the right, island on the near side), so +X is starboard with no mirroring.
- **1 unit = 10 m.** Stock `Sea`+`Submarine` units: the main mesh's Z extent × 10 equals the
  unit `.cfg` `Length` within 5 % in 52/57 units (median ratio 1.001); `Mast` (highest vertex
  × 10) within 5 % in 33/49 (median 1.010); `Width` median 1.006. Examples: KGV battleship
  24.7 units vs 244 m, escort carrier 15.2 vs 152 m, Flower corvette 6.03 vs 60.6 m, Type VIIC
  hull 6.74 vs 67.1 m (manual) / 67.4 m (cfg). Kit houses (~1.3 units) and depots (~6 units)
  in harbour files fit the same scale.
- **Waterline at y = 0** for ships and boats (draft ≈ −min y × 10, median ratio 1.04).
  Interiors are modelled far above the origin (e.g. a control room around y ≈ 300).
- **Propeller nodes** (Likely; 103 nodes of the stock boats and ships, OpenSH
  `tests/it/real_propellers.rs`): the node's origin is the screw's hub and its local Z the
  shaft line; the node's mesh includes the shaft, so its bounds centre lies up to ~3 m
  forward of the hub. Twin-screw boats' shafts are toed out about 3° (node Z ≈ ±0.052 in
  X). Some ships' propeller nodes face aft (local Z pointing astern) and hang under a
  bracket node `…sup_propellerL/R` that has no screw geometry of its own. Names vary in
  case and spacing: `…_propeller_L`, `…_PROPELLER R`, `…_PROPELLER  R   ` (inner and
  trailing spaces).

### Node transform (Confirmed)
Each node maps its local coordinates to its parent's: `p_parent = R · p_local + t`, with
`t` = node offset 26 and `R` from the angles `(rx, ry, rz)` at offset 38:

```
R = Rz(−rz) · Ry(−ry) · Rx(−rx)          (column vectors; X applied first)
Rx(a) = [[1,0,0],[0,cos a,−sin a],[0,sin a,cos a]]
Ry(a) = [[cos a,0,sin a],[0,1,0],[−sin a,0,cos a]]
Rz(a) = [[cos a,−sin a,0],[sin a,cos a,0],[0,0,1]]
```
Equivalently, with row vectors: `p' = p · Rx(rx) · Ry(ry) · Rz(rz)` using the matrices above.
World = product along the parent chain (root first). Meshes are stored in the node's local
frame. Sign check: `ry = +π/2` turns the bow (+Z) to −X (port); the twin propeller nodes of
the Type VII (`ry = ∓0.052` on the port/starboard propeller) then have their shafts converging
towards the centreline going forward.

Evidence: all 48 combinations of axis order (6) and per-axis sign (8) were tried. Test:
planar meshes that lie on top of each other (gauge glasses and their click quads, decals) must
end up coplanar. Over the three sets the chosen convention makes the most such pairs coplanar
(stock 148, OAE 182, GWX 147 pairs beyond those that agree under every convention; next best
99 / 135 / 97); 146 pairs are coplanar only under it versus 0 only under the runner-up
(order Y-X-Z). Type-11 heading storage (above) independently puts Y in the middle. Rendered
turrets, guns, masts, cranes, carrier aircraft, conning towers and shipyard worker figures
stand upright and point the right way.

### Mesh, normals, winding (Confirmed / Likely)
- Positions are indexed per face; UVs are indexed separately (`t0..t2`), so build
  render vertices from the (position index, UV index) pair (plus the `TMAP` index for a
  second UV set).
- Outward normal of a face = normalize((v2 − v0) × (v1 − v0)). In the left-handed frame
  above, seen with X right, Y up and Z away from the viewer, front faces therefore run
  **counter-clockwise on screen (y up)**. Converting to a right-handed frame by negating one
  axis flips this (front faces then clockwise) — or reverse the index order on load.
- Vertex normals: angle-weighted average over faces sharing the vertex index (stock); use
  `NORM` when present (mods).

### Materials and textures (Likely)
- Face byte `m` indexes the node's material list. Base colour = texture (if any), else the
  diffuse RGB at material offset 9. Texture lookup: see the material section.
- Decode TGA honouring the origin bit; UV (0,0) = top-left of the displayed image, repeat
  addressing (except texture-flag bit 5, likely clamp).
- Treat the texture alpha as a cut-out mask only when texture-flag bit 1 is set and bit 15 is
  clear; otherwise draw opaque (alpha with bit 15 is a gloss mask). Blending for flag
  nibble 5/9 materials is not yet worked out.

Verification renders (throw-away tools, not in the repository): a Type VIIC (1941 tower and
deck gun mounted), the KGV battleship, the Flower corvette and a dive bomber, textured and
smooth-shaded; the VIIC matches the museum view (bow left, deck gun forward of the tower).
