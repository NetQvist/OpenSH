# 0023 — The game's sound and speech in a library crate (`opensh-gamesound`)

**Status:** Accepted. Extends 0006 (workspace layout); the further splits of the game crate
it considered are deferred (below).

**Context:** The game crate (`opensh`) held about 57,000 lines, among them three groups of
library code that only turn simulation state into sound, text or pictures: the game's sound
and speech (about 8,400 lines), the navigation and attack maps (about 6,500) and the
presentation of snapshots as renderer inputs (effects, combat, sinking, launch, hazards,
world, interpolation; about 8,500). The rule in `instructions/code-conventions.md` says
such code belongs in a library crate. A split was also expected to shorten rebuilds.

**Decision:**
1. New crate `opensh-gamesound` (layer 3; depends on `opensh-audio`, `opensh-sim`,
   `opensh-assets`, `opensh-formats`, `opensh-vfs`, `opensh-core`, never on `opensh`): the
   modules `audio` (`GameAudio`), `sound_map`, `unit_sounds`, `speech`, `music`, `events`
   (the event log) and `messages` (the data's officer strings), with their tests. Game code
   uses their paths directly (`opensh_gamesound::audio::GameAudio`); no re-exports.
2. The cross-imports that tied them to the game were cut:
   - the listener is built by the game (`ViewFrame::ears`, `View::snapshot_ears` in
     `opensh/src/view.rs`); the sound side knows only where the camera is
     (`sound_map::Vantage`: station, deck, outside), not the game's view modes;
   - `GameAudio::tick` takes the `Ears`; `observe_guns` takes the gun reports, not the
     game's combat view;
   - shared types moved down into `opensh-sim`: `pose::{UnitPose, pose_rotation,
     pose_point}` (the shown pose of a unit) and `orders::{HARD_RUDDER_DEG,
     PERISCOPE_DEPTH, periscope_depth}` (what the standard orders stand for); the
     "shallow waters" string id joined `messages::id`.
3. The chart and presentation crates and the small moves into `opensh-app` /
   `opensh-assets` are **not done**: the measured build-time gain of this first move is
   nil for incremental builds (below), which was the condition for going on. They stay
   desirable for structure alone; revisit when the game crate's own compile time grows or
   when parallel work in it collides.

**Measurements** (`cargo build -p opensh`, dev profile, warm target folder, sccache for
dependencies; a function body edited, then reverted; three edit/revert pairs each, so six
rebuilds; other builds were running on the machine, so treat differences under about
0.5 s as noise):

| Edit in | Before (game crate rebuilt) | After |
|---|---|---|
| a sound file (`speech/phrases.rs`) | 2.8–4.3 s, median 3.0 s (`opensh`) | 3.1–4.8 s, median 3.2 s (`opensh-gamesound` + `opensh`) |
| a window file (`window/frame.rs`) | 3.9–4.4 s, median 4.1 s | 4.1–4.4 s, median 4.2 s |

A clean build (dependencies from sccache, our crates compiled) took 43, 50 and 70 s before
and 48 and 64 s after: the spread is load from other builds, larger than any difference. In
the build timings the game crate's own compile took 15.5 and 19.5 s before and 17.0 s after
(24 s in the loaded run), and `opensh-gamesound` (4–5.5 s) ran beside `opensh-campaign`,
off the critical path; a clean-build gain of a few seconds is possible but not shown. The
game crate alone from scratch (its incremental cache removed): 15.1 s before, 14.1 s after.

**Consequences:** One more crate in the layer table (`documentation/architecture.md`). Edits
to the sound code now rebuild two crates, which costs about as much as before; edits in the
window cost the same. A sound change can no longer reach into cameras, the HUD or the
window, and the game's remaining modules depend on the sound crate only through its public
API.
