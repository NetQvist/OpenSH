# Mistakes log

Record every mistake made while working on OpenSH: what happened, why, and how it was fixed.
When a pattern is clear, turn it into a rule in the relevant `instructions/*.md` file and
remove the entry here (note the migration in the commit message). Keep this file short.
Don't keep a history of migrated or removed entries here (no "migrated on …" remarks): git
has the history. With no open entries, the section just says _None._

## Format

```
### YYYY-MM-DD — short title
- What happened:
- Cause:
- Fix:
- Prevention / migrated to:
```

## Open entries

### 2026-12-13 — pitch changes never reached the mixer
- What happened: every looping voice kept the pitch it started with: the own boat's engine
  sounded the same from Ahead Slow to Flank (stuck near 0.5, the pitch at the first few rpm),
  other ships' engines likewise; only a restart (inside ↔ outside, diesels ↔ motors) moved it.
- Cause: the mixer's `SetPitch` set a ramp that nothing advanced (gain and fade ramps were
  advanced per block, the pitch ramp was not); the tests checked the start pitch and the
  sound map's curve, never a pitch change through the mixer.
- Fix: the pitch ramp advances per block; `Mixer::voice_pitch` and a mixer unit test; an
  end-to-end real-data test from the simulation to the mixer rate per telegraph order.
- Prevention / migrated to: test a control's effect at the output (the mixer's state), not
  only the value handed to it.
