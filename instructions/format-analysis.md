# Analysing data formats

How to learn the original's file formats clean-room (`clean-room.md`). Results go in
`notes/formats/<ext>.md` (template `_template.md`), indexed in `notes/formats/README.md`.

## Method
- Evidence only from the bytes of the data files in `assets/` (stock, OAE, GWX) and from
  black-box observation. **Never** use recalled or searched knowledge about these formats;
  if you "already know" a layout, ignore it and derive it from the data, or leave it out.
- Form a hypothesis on a few files, then **verify it against every file** of that type (and
  in all three data sets). Record how many files were checked and how many matched.
- Document each field: offset/size/type, meaning, confidence (Confirmed = holds for all
  files and its meaning is evident; Likely = holds but meaning inferred; Unknown) and the
  evidence (e.g. "equals file size − 8 in 293/293 files").
- Cross-check meaning with related data: paired files (same base name, other extension),
  text configs referring to binary files, names inside the data, manual/observation notes.
- Shared structures (e.g. a container used by several extensions) are documented once, in
  the note of the main extension; the others link to it and describe only their payload.
- Unknown is fine: list it under "Open questions" rather than guessing.
- A rule read off stock data needs its count in both mod sets before code relies on it
  (e.g. "slot nodes have no mesh" held for stock but not for every GWX hull). Check
  assembled results against the data that defines them (equipment against the `.eqp`), by
  test, not by eye.
- Read a state bitmap's cells (lamps, switches, indicators) before mapping states to them;
  a "Likely" mapping of art needs a look at the art.

## Tooling
- `assets/` is read-only. Read it with inline Python (`python - <<'EOF' … EOF` or
  `python -c`) or `xxd`/`od`/`head`; the guard hook blocks saved scripts that take protected
  paths, and anything that writes there. Write outputs to `tools/local/analysis/<topic>/`
  (durable, gitignored; the session scratchpad can disappear mid-task), never into the repo.
- Python packages for analysis (e.g. PyMuPDF for rendering/JPG) live in the gitignored venv
  `tools/local/venv/`; never give it protected paths (extract data with the system Python
  first). Agents share the brief `tools/local/analysis/brief-common.md`.
- Reusable inspection code belongs in the Rust `opensh-inspector` later (ADR 0006), not in
  ad-hoc scripts in the repo.

## Notes content
- No copied content: describe structures and statistics; short strings like chunk tags,
  key names and file names are fine (with `name-check: allow-abbrev` where a real asset
  name contains the abbreviation, or describe it generically).
- Don't record personal names found in data (author/tool strings): say "a person's name".
- Every note states the data sets and file counts it was verified against.
