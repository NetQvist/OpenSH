# Open values

Constants the docs mark as guesses, stand-ins or "Likely" that a playtest could confirm or replace
(precedence: data, history, guess, see `simulation/README.md`). Priority: **A** = strongly shapes how the
game feels or is checked first by players, **B** = noticeable, **C** = detail. Doc columns
name the file and section where the value is documented; the code constant is marked there.

## Files

| File | Covers | Read when |
|------|--------|-----------|
| `motion.md` | Handling: speeds, thrust and drag, turning, diving, snorkel. | measuring or tuning how the boat handles. |
| `weapons.md` | Torpedoes, the TDC, boat and ship guns, flak. | measuring torpedoes, the TDC or gunnery. |
| `supplies.md` | Air, oxygen, fuel, food and what they cost. | measuring air, oxygen, fuel or food use. |
| `damage.md` | Flooding, fires, repairs, the crew. | measuring flooding, fire, repair or crew effects. |
| `sensors.md` | Detection, light, hydrophone and sonar, periscopes, weather, time compression, collisions, detail levels. | measuring detection, the periscope, light or weather. |
| `escorts-aircraft.md` | Escort behaviour, hunting and charges, the convoy screen, aircraft patrols and attacks. | measuring escorts or aircraft. |
| `rendering-world.md` | Rendering and world: culling, fog, sea and sky light, weather, light, relief, under water, water colour, materials. | tuning how the scene looks, or checking the sea or weather. |
| `rendering-sky.md` | The sky: the night sky, the data's sky and cloud layer, cloud banks, volumetric clouds, the northern lights. | checking the sky, the clouds or the northern lights. |
| `rendering-effects-crew.md` | Rendering: hull marks, sinking, hull spray and streams, effects from the data, cameras' jolts and fades, periscope. | tuning effects in play. |
| `crew.md` | Crew figures (reactions, faces, pace, walks, clips, mouths, gun stations) and the crew page (layout, bars, places, posts). | tuning the crew figures or the crew screen in play. |
| `audio-ui-campaign/README.md` | Speech, music, ambience, the interface and the campaign world. | checking speech, music, interface or campaign-world numbers. |
| `career.md` | The dockyard, barracks, awards, aces and transfers. | checking the career desk in play. |
| `guesses-audit.md` | Guesses the docs mark that the tables did not list, one row per topic. | looking for a guess that no table above lists. |
| `constants.md` | Values an asset file carries that the code still holds as a constant. | moving a constant into a data read. |
