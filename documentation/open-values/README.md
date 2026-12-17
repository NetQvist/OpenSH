# Open values

Constants the docs mark as guesses, stand-ins or "Likely" that black-box observation of the
original could confirm or replace (`instructions/original-install.md`; observed timings are the
reference; precedence: data,
observation, history, guess, see `simulation/README.md`). Priority: **A** = strongly shapes how the
game feels or is checked first by players, **B** = noticeable, **C** = detail. Doc columns
name the file and section where the value is documented; the code constant is marked there.

## Files

| File | Covers | Read when |
|------|--------|-----------|
| `motion.md` | Handling: speeds, thrust and drag, turning, diving, snorkel. | measuring or tuning how the boat handles. |
| `weapons.md` | Torpedoes, the TDC, boat and ship guns, flak. | measuring torpedoes, the TDC or gunnery. |
| `supplies.md` | Air, oxygen, fuel, food and what they cost. | measuring air, oxygen, fuel or food use. |
| `damage.md` | Flooding, fires, repairs, the crew. | measuring flooding, fire, repair or crew effects. |
| `sensors.md` | Detection ranges, escorts, aircraft. | measuring detection, escorts or aircraft. |
| `rendering-world.md` | Rendering and world: culling, fog, sky, weather, light, relief, under water, water colour, clouds, materials. | tuning how the scene looks, or observing the sky, sea or weather. |
| `rendering-effects-crew.md` | Rendering: hull marks, sinking, hull spray and streams, effects from the data, crew figures, crew page, periscope. | tuning effects or the crew screen against the original. |
| `audio-ui-campaign.md` | Speech, music, ambience, the interface and the campaign world. | checking speech, music, interface or campaign-world numbers. |
| `career.md` | The dockyard, barracks, awards, aces and transfers. | checking the career desk against the original. |
| `guesses-audit.md` | Guesses the docs mark that the tables did not list, one row per topic. | looking for a guess that no table above lists. |
| `observation-topics.md` | The observer's open topics grouped as in the review, each linked to its entry or marked not listed. | planning what to observe next. |
| `constants.md` | Values an asset file carries that the code still holds as a constant. | moving a constant into a data read. |
