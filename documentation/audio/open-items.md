# Audio: open items

## Open items

- To check in play: whether the music shuffles and cross-fades the way `MusicPlayer` does (the config only gives
  three timing values); the situation rules beyond the config
  (`documentation/game/sound.md`, "Music").
- Exact meaning of `Play`, `Priority`, `Category` 1/5/6, mood letters.
- Hull-creak intervals deeper than the first level and the volumes are guesses (see "Hull creaks by depth" in
  [event-mapping.md](event-mapping.md)). The
  engine pitch and level curves, the hydrophone's cone and distance law, the outside and
  wake falls and the wreck's end are now fixed rules (there too); what stays our choice is the
  aircraft's steady note, the hydrophone's muffling and the wreck's end values.
- Game wiring: the game must call `MusicPlayer::update` after `Audio::update`, feed the
  situation, and add the long ambience beds as streams if memory matters (short loops stay
  buffers).
- Crew speech: whether a third report waits (the data's timeouts) or is dropped; the
  interrupt rule is ours.
