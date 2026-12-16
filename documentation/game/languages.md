# Game: languages

The text, speech and keyboard languages: which a data set offers, the defaults, and where
each text comes from. Code: `opensh_formats::language` (codes), `opensh_formats::lines`
(OpenSH's own tables), `opensh_assets::language` (what a set offers, the loaders, all
through the VFS so a mod layer adds or replaces a language's files).

## Languages of a data set

The data numbers its languages in `data/Cfg/Localization.cfg`: entry 0 English, 1 German,
2 French (`[Speech]`, `[LipsSync]`, `[SingleMissions]`, `[NavalAcademy]`, ...). The settings
use the codes `en`, `de`, `fr` in that order.

| Kind | Offered when | stock | OAE | GWX |
|------|--------------|-------|-----|-----|
| Text | `data/Menu/<code>_menu.txt` is present | en, de | en | en, de, fr |
| Speech | the `[Speech]` folder of the language has files | en, de | de | en, de |
| Keyboard | `data/Cfg/Commands_<code>.cfg` is present | en, de | en | en, de, fr |

The options page's three selectors list only what the set offers (a set offering none of a
kind lists all three). A language stored in the settings that the set lacks shows as the
one used instead (English, else the first offered) and stays stored.

## Defaults

What the settings file (`settings.md`, `[Languages]`) does not name:

- **Text**: the data's own, `data/Cfg/Main.cfg [SETTINGS] TextsLanguage` (an index into the
  order above) when the set has that language's texts, else the first the set offers
  (English, language 0, in all three sets; stock has no `Main.cfg`, both packs say 0).
- **Speech**, separately: the data profile's `[LANGUAGES] DefaultVoice` (stock en, OAE de:
  its only speech, GWX de), else `Main.cfg [SETTINGS] VoicesLanguage` when the set has that
  speech, else the first offered.
- **Keyboard**: `Main.cfg [SETTINGS] KeybLanguage`, else `TextsLanguage` (`controls.md`).

Headless runs use the settings file only with `--config`, else the data's text language.

## What follows the text language

| Text | Files | Fallback |
|------|-------|----------|
| Menu strings, HUD texts, log lines, campaign world news, patrol orders, map reports | `data/Menu/<lang>_menu.txt` | an id the table lacks from `en_menu.txt` (GWX German lacks 2, French 8); a set without the language: English |
| OpenSH's own lines (ids from 90000) | layer `data/Menu/<lang>_opensh.txt`, built-in `strings/<lang>_opensh.txt` (English, German), layer `data/Menu/en_opensh.txt`, built-in English, by id | a line missing in the language: English. A set without the language's menu table: English own lines too (never mixed) |
| Headquarters radio messages | `data/Campaigns/Campaign/messages_<lang>.txt` | English |
| Single missions, academy missions | `data/SingleMissions/<Language>/`, `data/NavalAcademy/<course>/<Language>/` | English |
| Museum texts | the unit's `<folder>_<ge/fr/en>.log` | English |
| Recognition manual names | `data/Sea/<Language>Names.cfg` | English |

The menus reload their strings and own lines when the text language changes; the HUD is
loaded per language (a HUD kept from the last mission is reused only in the same language).
Mid-mission the text selector is greyed.

The help page's text (`ui/screens.md`, "Help page") follows the text language too:
`data/Menu/<lang>_help.txt`, else the English file (OAE has only English;
`opensh_assets::language::load_help`). The credits files (`credits.crd`, stock
`credits_ge.crd`, GWX `credits_fr.crd`) are byte for byte the same and not readable
(`notes/formats/crd.md`); the credits page rolls OpenSH's own credits (line 90480, English
and German). The naval academy manual logs (`NavalAcademyManual_<en|ge|fr>.log` in each course's folder,
`notes/formats/log.md`) follow the text language too (the French file in GWX only, else the
English one) and are read by the course page (`ui/screens.md`, "Academy"). The help file's
sections follow the same language rule; GWX's English file has nine, its German and French
files eight (`ui/screens.md`, "Help page").

## OpenSH's own German table

`src/crates/opensh-formats/strings/de_opensh.txt`: our own translation of
`en_opensh.txt`, same ids, marked as such in its header. Every English id has a German
entry with the same `%` fields (unit tests `every_english_own_line_has_a_german_one`, and
`german_own_lines_fall_back_to_english` for the English
fallback). A new English own line needs its German line in the same change.

## Fonts

All text faces of the three sets (fonts of 100 glyphs or more) have Ä Ö Ü ß ä ö ü (and
GWX's French accents); real-data test `real_language`. The faces lack the typographic
quotes some data strings use (German „ “ ‘ ’, GWX's ”, French ’): those borrow the plain
`"` and `'` glyphs (`opensh_ui::assets::BitmapFont`, ours); a no-break space advances like a
space.
