# Audio: open items

## Open items

- To check in play: whether the music shuffles and hands over the way `MusicPlayer` does (the config only gives
  three timing values); the situation rules beyond the config
  (`documentation/game/sound.md`, "Music").
- Exact meaning of `Play` and the mood letters (`Priority` and `Category` are settled:
  [mixing-rules.md](mixing-rules.md), "Mixing rules").
- The engine pitch and level curves, the hydrophone's cone and distance law, the outside and
  wake falls and the sinking sound (from 5 m under, its range from the ship's size, the
  sinking hull's depth curve) are fixed rules (see [event-mapping.md](event-mapping.md));
  what stays our choice is the aircraft's steady note, the hydrophone's muffling and the
  sinking sound's range for a model whose geometry cannot be read (half her hull length).
- Game wiring: the game must call `MusicPlayer::update` after `Audio::update`, feed the
  situation, and add the long ambience beds as streams if memory matters (short loops stay
  buffers).
- Crew speech: whether a third report waits (the data's timeouts) or is dropped; the
  interrupt rule is ours.
