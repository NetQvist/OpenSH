# Agent workflow (subagents and model choice)

Goal: get the most work out of the available usage. Use the cheapest model that can do a job
well, and keep the main session's context for coordination and judgement.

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
- Delegate independent work in parallel (one message, several agent calls), split so that no
  two agents edit the same file.
- Briefs must be self-contained: goal, exact input paths, the files the agent owns, and the
  project's hard rules that apply (naming, clean-room, read-only `assets/`, no verbatim
  copying of copyrighted text, provenance header, images saved as JPG). Agents don't read `CLAUDE.md` reliably on
  their own: repeat what matters.
- Data is read only by `cargo run` / `cargo test` from `src/`, never by scratch scripts or
  copied binaries (the guard hook cannot see what a script does).
- Commit finished agent work promptly so shared docs always have a committed copy to restore
  (an agent's failed edit script once truncated a shared doc).
- Agents report back briefly: files changed, open questions, inconsistencies.
- The main session verifies results (name check, spot checks against the source, overlap
  check for copied text) before reporting or committing. Agents don't commit.
- Do small lookups (a handful of tool calls) yourself; delegation has a fixed overhead.

## Disk space: clean up after yourself
Build folders grow by 4–7 GB each, and leftover clean copies grew to over 100 GB in total.
- Agents build in a target dir named for their task (`--target-dir target/<task>`) only when
  they must not block others. When done, the agent deletes it (`rm -rf src/target/<task>`)
  and any scratch output it no longer needs (probe renders, dumps, temporary tests). Keep
  only the screenshots and files named in its report.
- The coordinator deletes each clean copy (`tools/local/wt*`), its private index and entry
  lists right after the commit, and clears an agent's leftover target dir when the agent
  finishes. One shared check target (`tools/local/wt-target`) is kept for incremental
  builds; delete its `debug/incremental` when it passes about 30 GB.
- At a quiet point, check `src/target` and `tools/local` sizes (`du -sh src/target/*
  tools/local/*`) and remove what no running agent uses.
