# Agent workflow (subagents, model choice, briefs)

Goal: get the most work out of the available usage. Use the cheapest model that can do a job
well, and keep the main session's context for coordination and judgement. Build folders and
disk clean-up: `build-folders.md`.

## Model choice
| Model | Use for |
|-------|---------|
| **Haiku** | Mechanical, well-specified jobs: file sweeps and listings, grep/search summaries, format conversion, renaming/reformatting notes, checking files against a checklist, simple data extraction from text or tables. |
| **Sonnet** | Most delegated work: reading and paraphrasing documents/manuals into notes, describing screenshots, inspecting data files and drafting format notes, simple well-scoped code (small parsers of simple formats, CLI wiring, tests), focused reviews. |
| **Opus** (main session's model) | When the job needs it: architecture and ADRs, **code with advanced structures** (core data models, parsers of complex binary formats, renderer/simulation architecture, concurrency, public APIs other crates build on), tricky format reverse-engineering from data, cross-cutting design, ambiguous judgement calls, final review of important changes. |

- **Opus subagents are allowed** (`model: "opus"`) for advanced tasks of the kinds above —
  e.g. a renderer, a complex binary-format reader, a data model — so several advanced pieces
  can proceed in parallel. Brief them like a peer (goal, owned files, relevant notes,
  structure already fixed) and keep the main session for coordination and review.
- **Structural choices are Opus's**: crate boundaries, module layout, public APIs and type
  signatures, data models, error types, concurrency and data-flow design. They are made in
  the main session or by an Opus agent; Sonnet/Haiku agents implement *inside* a given
  structure (bodies, tests, tooling) and report back if the structure doesn't fit rather
  than redesigning it.
- Set the model explicitly on every subagent call (`model: "haiku"` / `"sonnet"`); otherwise
  it inherits the main session's (most expensive) model.
- When unsure between two levels, try the cheaper one first; escalate if the result is weak.
- `fork` subagents always run on the main model, so prefer a fresh typed agent with a full
  brief unless the job really needs the whole conversation context.

## Delegation
- Do small lookups (a handful of tool calls) yourself; delegation has a fixed overhead.
- Delegate independent work in parallel (one message, several agent calls), split so that no
  two agents edit the same file.
- Agents edit only the files their task names. They never edit `src/Cargo.toml`, `lib.rs`
  module lists they don't own, `README.md` indexes or other agents' files: the coordinator
  integrates. They use only dependencies already in `[workspace.dependencies]`; if one truly
  needs another, it stops and reports. In a shared file they list the lines they changed.
- Agents never write to the data (`assets.md`), test only what they change
  (`test-runs.md`), build in `$OPENSH_BUILD/<task>` and clean it up (`build-folders.md`),
  and never commit, stage or stash (`git.md`).

## No visible windows, no sound (standard for every agent)
- Every run by an agent is **headless** by default (`--seconds`, `--ticks`, `--screenshot`:
  no window and no sound device). Any windowed run (the game, the viewer, the examples,
  `--bench`, `--perf-log`, `--exit-after-frames`) sets `OPENSH_QUIET=1` (or `--quiet`): an
  invisible, unfocused window, never full screen, no cursor grab, sound to the null output
  with the mixer still running (`documentation/game/running.md`, "Quiet mode"). Scripts in
  `tools/` that launch the game set it themselves.
- Exceptions only: the observer asks for a window to be opened for them, or a specific test
  genuinely needs a visible window or real sound output; the agent then says why in its
  report.

## Briefs
- Briefs must be self-contained: goal, exact input paths, the files the agent owns, and the
  project's hard rules that apply (naming, clean-room, read-only `assets/`, no verbatim
  copying of copyrighted text, provenance header, images saved as JPG). Agents don't read
  `CLAUDE.md` reliably on their own: repeat what matters. Briefs frame the work as remaking a
  game's engine.
- Every brief carries the line: "Run the game, viewer and examples headless; any windowed
  run sets `OPENSH_QUIET=1` (no visible window, no sound) unless the observer asked for a
  window; say why if a test truly needs one."
- Common briefs (local, gitignored, in `tools/local/analysis/`): `brief-code.md` for coding
  agents, `brief-common.md` for data-analysis agents. They may repeat the critical rules as
  one-liners and point to the instruction files for the rest; keep them in step with the
  instructions.
- Agents report back briefly: files changed, public API, test results (with counts), open
  questions, inconsistencies.

## The coordinator
- Work continuously: coordinate agents, verify their results, commit, launch the next round.
- Verify results (name check, spot checks against the source, overlap check for copied text)
  before reporting or committing; run the commit gate (`test-runs.md`) and commit each
  agent's verified work promptly in topic commits (`git.md`); push after a fully gated round.
- As each agent reports, delete its build folders and worktrees at once, and any old ones
  left from earlier work (`build-folders.md`).
- When out of work, measure and improve performance (`performance.md`).
