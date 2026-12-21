# `.dat` tower emblem slots

Split from `unit-assembly.md`.

## Emblem slots
Read from the bytes of every conning tower model of the three sets (the material records and
the faces using them; `opensh-inspect` mesh CSV with its `material` column), 2026-12-15:
every tower carries a material named `cfg#E01` with no texture record, diffuse grey 149 and
no flags. Its faces are small quads on the tower's sides (stock `Turm7c_1`: two quads, one
each side, UVs spanning 0..1). The packs add a textured `cfg#E02` (`emblems_front_<tower>.tga`
on a front quad; GWX's picture is 256² fully transparent white) and `*_emblem` meshes. Stock's
Type XXI has its tower in the hull model and no `cfg#E` material; OAE's XXI has `cfg#E01`.
Reading (Likely): `cfg#E01` is where the player's emblem goes, like the other `cfg#<slot>`
equipment slots; nothing in the data names the picture it takes (`notes/content/units/library.md`,
"Emblems").
