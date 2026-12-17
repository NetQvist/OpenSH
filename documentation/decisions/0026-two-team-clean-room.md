# 0026 — Two-team clean room: behaviour specifications from an analysis team

**Status:** Accepted (2026-12-17, by the user's decision). Amends 0005.

**Context:** OpenSH has so far learnt the original only from its data files, black-box
observation and a few public sources (0005, 0007, 0012, 0017, 0020, 0024). Much of the
original's behaviour (detection chances, damage rules, campaign rules) is hard to observe and
was guessed. The usual clean-room method for reimplementing a program uses two teams
separated by a wall: one team studies the original and writes a specification of what it
does; the other team, which never sees the original's program, builds from that
specification.

**Decision:** OpenSH adopts the two-team method.

1. **The analysis team** is outside the project. It studies the original game, its program
   files included, and writes **behaviour specifications** in plain language: what happens,
   under which conditions, with which numbers. A specification never contains code, names of
   the original's internal routines or fields, program structure, shader text or file-format
   layouts. Each item carries a confidence mark: **D** (a value quoted from a data file),
   **A** (analysis) or **A?** (analysis the analysis team is unsure of).
2. **The implementing team** is the OpenSH project: the user as implementer, every session
   and every agent. It never reads the original's program files, decompiled or disassembled
   output, or the analysis team's working material. It builds only from the specifications,
   the data files, the public sources already allowed, and observation.
3. **The wall.** The implementing side asks the analysis team only *what* the original does,
   never *how* it implements it. A specification item that contains code, internal names,
   program structure or a format layout is not used; its item number goes to the user so
   the analysis team can rewrite it. Format layouts stay learnt from the bytes of the data
   (`instructions/format-analysis.md`).
4. **Where the specifications are:** the folder `$OPENSH_TWOTEAM`, outside the repository
   (its `README.md` first). Read-only; never copied into the repository; OpenSH's notes and
   documents restate items in our own words with the citation of
   `instructions/provenance.md`.
5. **Rank:** a specification is a source below the data files and above observation for
   behaviour (`instructions/sources.md`). Where an observation and a specification item
   disagree, the item wins, but the observation is taken into account: it stays recorded, the
   disagreement goes to the analysis team as a question, and observation still decides where
   the specification is silent. **A?** items are built as the best reading and marked. For
   graphics, observation and our own rendering choices may override an item.
6. **Not observation.** A specification is never cited as observed; observation keeps its
   own rules and folders.

**Consequences:** the ban on reading the original's program stays absolute for everyone
working on OpenSH (`instructions/clean-room.md`). Guesses that a specification item answers
can be replaced, citing the item. Items that observation later confirms are recorded as
observations and replace the item as the source.
