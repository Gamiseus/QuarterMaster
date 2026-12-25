# Translating QuarterMaster and the game
This guide is also in [Deutsch](TRANSLATING.de.md), [Español](TRANSLATING.es.md), [Français](TRANSLATING.fr.md), [Italiano](TRANSLATING.it.md), [Polski](TRANSLATING.pl.md), [Português (Brasil)](TRANSLATING.pt-BR.md), [Русский](TRANSLATING.ru.md), [Українська](TRANSLATING.uk.md), [日本語](TRANSLATING.ja.md), [한국어](TRANSLATING.ko.md) and [简体中文](TRANSLATING.zh-Hans.md).

A language pack puts Mud and Blood, QuarterMaster's launcher and QuarterMaster's screens in the game into one language. The packs are in [`languages/`](languages/), one folder each, named after the language's code: `zh-Hans`, `de`, `pt-BR`. Anything a pack leaves out shows in English, so you can use it and send it before it is finished.

A pack holds texts and fonts, nothing that runs. Steam achievements stay on while a language is in use and no mods are.

## Starting a language

1. Copy the folder `languages/example` and name the copy after your language's code.
2. Fill in `language.json`: the code, the language's name in the language itself (`Deutsch`), its name in English, a version and who made it.
3. Translate `launcher.json` and `game.json`. Both files of the example hold every text in English:

   - `launcher.json` has a key on the left, which says where the text is used, and the English on the right. Write your translation over the English: `"common.cancel": "Cancel"` becomes `"common.cancel": "Abbrechen"`.
   - `game.json` has the English on the left. Write your translation between the empty quotes on the right.

Keep `languages/example` as it is: it is your reference once the English in your copy is gone. Translation programs that work on JSON files take its `launcher.json` as the source and yours as the target.

| File | Holds |
| --- | --- |
| `language.json` | What the pack is. `note` is optional: a line for the player, such as what is still in English. |
| `game.json` | The game's texts, and QuarterMaster's in the game: the English, then your translation. |
| `launcher.json` | The launcher's texts, by key. |
| `mods/<mod id>.json` | Texts of one mod, written like `game.json`. A mod can also [bring its own](https://gamiseus.github.io/wiki/replacing-art-and-sound/#other-languages-languages). |
| `fonts/` | Up to two `.ttf` or `.otf` files, for letters the game's font lacks. Each needs its licence beside it, with the same name and `.txt`. |

A pack with any other file in it is refused.

## The game's texts

```json
{
 "OPTIONS": "OPTIONEN",
 "{1#} men lost": "{1} Mann verloren",
 "{1} picked up by {2}": "{2} hebt {1} auf"
}
```

- The English has to stay exactly as it is. It is how the game's text is found, whole: a translation of `mine` never touches `a bounding mine`.
- `{1}`, `{2}` stand for what the game fills in: a name, a weapon, a number. `{1#}` is always a number. Use each of them in your text, in the order your sentence needs.
- What is filled in is translated too when it has an entry of its own.
- An entry has one translation, with no forms for different numbers. Some texts have an entry for one and another for several (`{1#} more kill`, `{1#} more kills`). Where a text has a single entry, word yours so that it fits any number.
- The game shows some texts in capitals. You don't need a second entry for those.
- A long text without an entry of its own, such as a letter home, is put together from entries for its lines or its sentences. If one of its sentences has no entry, all of that paragraph stays in English.
- `\n` is a line break. Break your text where it reads well: the game's boxes don't grow.
- Quotation marks inside a text need a `\` before them: `"magnum ammo": "\"magnum\" ammo"`. Without it the whole file can't be read. Curly quotes (“ ”) need none.
- When a word means two things in the game, you can give another translation for one place, named after the game file that shows it:

```json
"FIRE": { "text": "FEUER", "in": { "careerMenu": "FEUERKRAFT" } }
```

When an update changes an English text, its old translation is no longer used and the new English shows until you translate it.

## The launcher's texts

Leave these as they are:

- The keys, on the left of each line.
- Placeholders in braces, such as `{name}` or `{count}`. Keep each one, wherever your sentence needs it, and add none.
- The marks `<b>`, `<code>` and `<kbd>`, around the same words. They show as bold text, file names and keys.
- Names of files, settings and code, such as `qm.toml`, `mnb.exe` or `[sprites]`.

Some messages change with a number:

```json
"mods.installed_tab.selected": { "one": "{count} mod selected", "other": "{count} mods selected" }
```

Your language may need other forms (`zero`, `two`, `few`, `many`): add the ones it uses, and keep `other`. The [CLDR plural rules](https://www.unicode.org/cldr/charts/latest/supplemental/language_plural_rules.html) list them for each language. You can also take out a form your language doesn't use. Nothing else changes with them: no file holds a count of lines or forms.

The keys that start with `qm.` are the messages QuarterMaster writes while it checks mods and runs the game. There are a lot of them, and many are only seen by mod authors. Translate the ones you want. Their placeholders are numbers, `{1}` and `{2}`. When one of these messages changes in English its key changes too, and the old translation is dropped.

## Fonts

The game's font has Latin, Cyrillic and Greek letters. Languages that use others, such as Chinese, Japanese or Korean, need a font you may share; many under the SIL Open Font License are. It gives only the letters the game's font lacks. Cut it down to the characters your language needs: a whole Chinese font is over 10 MB.

Arabic and Hebrew don't work in the game: it can't write from right to left.

## Trying it

In the launcher, **Settings > Appearance > Language > Add from a file** takes your pack as a `.zip` and switches to it. Adding it again replaces it.

`qm language check <folder or zip>` checks a pack as the launcher and the game do. It names each text that can't be used and why, counts what is still in English and lists the first 20 of each file, with the English. A text that is the same in your language, such as `GitHub`, is counted too; leave it. `qm.exe` comes with QuarterMaster.

## Sending it

When you change a pack that is out already, raise `version` in its `language.json`: players who have it get the new one only then.

Open a pull request on GitHub that adds your folder to `languages/`. If you don't use GitHub, open an issue and attach the zip.

Once your pack is in, players can pick the language from the next QuarterMaster release on. It is downloaded when they do.

## What stays in English

Logs, crash reports, the crash screen and the file made for a bug report, so whoever reads them can follow them. So does the [modding wiki](https://gamiseus.github.io/wiki/).
