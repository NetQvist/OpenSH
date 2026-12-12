# Analysing data formats

How to learn the original's file formats clean-room (`clean-room.md`). Results go in
`notes/formats/<ext>.md` (one file per format, from the template `_template.md`), indexed in
`notes/formats/README.md`.

## Method
- Evidence only from the bytes of the data files in `assets/` (stock, OAE, GWX) and from
  black-box observation. **Never** use recalled or searched knowledge about these formats;
  if you "already know" a layout, ignore it and derive it from the data, or leave it out.
- Form a hypothesis on a few files, then **verify it against every file** of that type (and
  in all three data sets). Record how many files were checked and how many matched.
- Compare stock with both mod packs: mods often push formats beyond stock values and reveal
  optional fields. A rule read off stock data needs its count in both mod sets before code
  relies on it (e.g. "slot nodes have no mesh" held for stock but not for every GWX hull).
- Document each field: offset/size/type, meaning, confidence (Confirmed / Likely / Unknown,
  defined in `provenance.md`) and the evidence (e.g. "equals file size − 8 in 293/293 files").
- Cross-check meaning with related data: paired files (same base name, other extension),
  text configs referring to binary files, names inside the data, manual/observation notes.
- Check assembled results against the data that defines them (equipment against the `.eqp`),
  by test, not by eye.
- Shared structures (e.g. a container used by several extensions) are documented once, in
  the note of the main extension; the others link to it and describe only their payload.
- Unknown is fine: list it under "Open questions" rather than guessing.
- Read a state bitmap's cells (lamps, switches, indicators) before mapping states to them;
  a "Likely" mapping of art needs a look at the art.

## Tooling
- `assets/` is read-only (`assets.md`). Read it with inline Python (`python - <<'EOF' … EOF` or
  `python -c`) or `xxd`/`od`/`head`; the guard hook blocks saved scripts that take protected
  paths, and anything that writes there. *(Open conflict, owner to decide: `guard-hook.md`,
  "Reading the data", allows reading the data only through `cargo run` / `cargo test`.)*
- Write outputs to `tools/local/analysis/<topic>/` (durable, gitignored; the session
  scratchpad can disappear mid-task), never into the repo.
- Python packages for analysis (e.g. PyMuPDF for rendering/JPG) live in the gitignored venv
  `tools/local/venv/`; never give it protected paths (extract data with the system Python
  first).
- Reusable inspection code belongs in the Rust tools (`opensh-inspect`, ADR 0006), not in
  ad-hoc scripts in the repo (`tools.md`).

## Notes content
- No copied content: describe structures and statistics; short strings like chunk tags,
  key names and file names are fine (asset names containing the abbreviation: `naming.md`).
- Don't record personal names found in data (author/tool strings): say "a person's name".
- Provenance with data sets and file counts: `provenance.md`.
