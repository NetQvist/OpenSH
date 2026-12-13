# 0017 — User-reviewed gameplay videos allowed as observation

**Status:** Accepted (2026-12-12). Amends 0005.

**Context:** Measuring the original black-box is slow for the user. Old recordings of the
original being played show its behaviour, screens and look, the same kind of evidence as
our own black-box observation, but made by others on installs we don't control. 0005
forbids all third-party material about the original.

**Decision:** Gameplay videos of the original are allowed as observation material when the
user has reviewed the video and approved it, and states which installation it shows
(stock, a mod pack, or unknown). Rules:

- Use only what is on screen: the picture and on-screen text (HUD, message log, menus,
  gauges, clock). Ignore commentary, captions, descriptions and comments, and anything a
  video shows about mods, tools, files, formats or internals.
- Provenance in notes: "third-party gameplay video N (user-approved YYYY-MM-DD, install:
  <as stated>), timestamp mm:ss". Video files stay outside the repository; their names and
  paths may contain the original's name, so they are never written into tracked files.
  Frames and crops are kept only in the gitignored `tools/local/observations/`.
- Confidence at most **Likely** unless confirmed by our own observation or the data. The
  precedence for values is unchanged: the original's data first, then our own black-box
  observation, then these videos, then history, then guesses (`documentation/simulation/README.md`).
- Never use a video to work out a data format or what a data field means (formats come
  from the bytes, `instructions/format-analysis.md`).

**Consequences:** Notes go in `notes/observed/` like other observations, marked as video
evidence. Timings are taken from frame timestamps only where the time compression shown on
screen is 1× (or the game clock is read directly).
