# Build folders and disk space

Build folders grow by 4–7 GB each, and leftover clean copies grew to over 100 GB in total.
Clean up after yourself.

- Run cargo from `src/`. A relative `--target-dir` is read from the folder cargo runs in:
  from `src/`, `target/<task>` lands in `src/target/<task>`; or set an absolute path in
  `CARGO_TARGET_DIR`. Run from elsewhere (the repo root, `src/src`, `tools/`) it creates stray
  build folders (`src/src/target`, `tools/src/target`) that show up as untracked changes.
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
