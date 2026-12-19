# The packs' patch settings file (OAE and GWX)

| | |
|-|-|
| **Status** | Confirmed (keys and values read from both files) |
| **Provenance** | The packs' patch settings file at the data root of `assets/oae` and `assets/gwx`, inspected (1 file per pack; plain text, `;` comments, one section, keys `Val1`..`Val24`); each key's meaning, range and default from the mod authors' comments in the file, in our own words (allowed by ADR 0024: the packs' configuration, what it sets, never how the patch works). Stock has no such file. Supplied and identified by the observer, 2026-12-12. |
| **OpenSH parser** | `opensh_app::patch_settings::PatchSettings::find(vfs)` / `PatchSettings::parse(bytes)` (the file name only in `PATCH_SETTINGS_FILE`) (named fields, `None` for a missing key); used by `opensh::profile::load_tuning` before the profile keys. |

Cite as "the packs' patch settings file (data)". Values are numbers; `Range` and `Default` are the file's
own comments.

| Key | Meaning | Range | Default | OAE | GWX |
|-----|---------|-------|--------:|----:|----:|
| `Val1` | factor on the repair times | 10 - 300 | 60 | 60 | 60 |
| `Val2` | factor on the visibility at night (0.75 = 25 % less); OpenSH applies it to every observer, the player's lookouts and the enemy's alike (the observer's choice, 2026-12-12) | 0.2 - 1 | 0.5 | 0.5 | 0.5 |
| `Val3` | impact pistol failure rate until June 1940 | 0 - 0.99 | 0.25 | 0.20 | 0.25 |
| `Val4` | impact pistol, June 1940 to June 1942 | 0 - 0.99 | 0.10 | 0.10 | 0.10 |
| `Val5` | impact pistol, after June 1942 | 0 - 0.99 | 0.03 | 0.05 | 0.03 |
| `Val6` | magnetic pistol until June 1940 | 0 - 0.99 | 0.15 | 0.35 | 0.15 |
| `Val7` | magnetic pistol, June 1940 to June 1942 | 0 - 0.99 | 0.10 | 0.20 | 0.10 |
| `Val8` | magnetic pistol, after June 1942 | 0 - 0.99 | 0.02 | 0.10 | 0.02 |
| `Val9` | diesel damage: basic chance per second | | | 2e-4 | 2e-4 |
| `Val10` | chances below this threshold never damage | | | 1e-6 | 1e-6 |
| `Val11`..`Val13` | diesel damage factor with 0, 1, 2 damaged diesels | | | 1, 4, 8 | 1, 4, 8 |
| `Val14`..`Val16` | speed exponent with 0, 1, 2 damaged diesels | | | 200, 20, 10 | 200, 20, 10 |
| `Val17` | factor on the pressure-hull damage of a collision with a ship | 1 - 16 | 8 | 16 | 8 |
| `Val18` | speed (kn) above which the periscope view blurs | 1 - 20 | 4.5 | 5.0 | 4.5 |
| `Val19` | speed (kn) above which the periscopes are lowered automatically | 1 - 20 | 7.0 | 7.5 | 7.0 |
| `Val20` | wind speed above which snorkelling is limited to slow speed | 1 - 10 | 7.0 (OAE file) / 5.0 (GWX file) | 10 | 10 |
| `Val21` | wind speed above which snorkelling is impossible | 2 - 15 | 10 | 13 | 15 |
| `Val22` | most weather intervals with fog | 1 - 10 | 3 | 1 | 3 |
| `Val23` | most weather intervals with a storm | 1 - 15 | 5 | 3 | 5 |
| `Val24` | least boat depth (m) at which the internal torpedoes reload in a storm | 1 - 50 | 16 | 16 | 16 |

Notes:
- The failure rates hold for a torpedo set to a depth of 0.4 x the wind speed or deeper (the
  file's comment). "Until June" is read as "from the next July on": periods start at 0,
  1940-07-01 and 1942-07-01 (`FailurePeriods`).
- The diesel damage chance per second is `Val9 * factor * telegraph^exponent` for the number
  of damaged diesels, `telegraph` the machine telegraph value (read as the ordered engine setting's share of full, twoteam/behaviour_spec_two_team.md 1.14 (A)); chances below `Val10` never
  damage (the file's comment).
- Where the file writes a unit: `Val18`, `Val19` knots; `Val20`, `Val21` wind speed, `Val24`
  metres. The unit of the wind speed and of a weather interval is not stated.

Use in OpenSH: `Val1` (equipment repair factor: on equipment repairs only, never on compartment
structure or flooding work, the observer, 2026-12-12), `Val3`..`Val8` (failure periods) and `Val24`
(storm reload depth) feed `load_tuning` now, as do `Val9`..`Val16` (`Tuning::diesel_overload`, only where the profile's `[DAMAGE] DieselOverload` switches the rule on: both packs ship it off),
`Val17` (`Tuning::boat_collision_factor`) and `Val20`/`Val21` (`Tuning::snorkel_wind`); `Val22`/`Val23` (fog and storm
intervals) are read but used by no rule since 2026-12-18 (twoteam/behaviour_spec_two_team.md 5.1 (A?): the packs'
weather rules are fixed in their patches, the profile's `[WEATHER]` keys carry them); the other keys are read into `PatchSettings` for the systems
that need them (night visibility, periscope speeds). The profile files `oae.ini` and `gwx.ini` no longer hold these values.
