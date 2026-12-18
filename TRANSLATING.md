# Translating QuarterMaster

The launcher's text is in `launcher-ui/src/locales/`. `en.json` holds the English text. Each other language gets one file beside it, named after its language code. Anything a language file leaves out or leaves empty shows in English, so a translation can be sent before it is finished.

## Starting a language

1. Copy `launcher-ui/src/locales/example.json` to a file named after the language's code: `de.json`, `fr.json`, `pt-BR.json`, `zh-Hans.json`. A code is two or three lower-case letters, optionally followed by a region or a script.
2. Fill in the values. `example.json` has every key with an empty value. `en.json` has the same keys with the English text to translate from.

The launcher starts in the language Windows is set to when a file for it exists. Players can also pick a language under Settings > Appearance > Language. That setting only appears once a second language is in the launcher.

## What to leave as it is

- The keys, on the left of each line.
- Placeholders in braces, such as `{name}` or `{count}`. Keep each one in your text, wherever your sentence needs it. Don't add placeholders the English text doesn't have.
- The marks `<b>`, `<code>` and `<kbd>`. Keep them around the same words. They show as bold text, file names and keys.
- Names of files, settings and code, such as `qm.toml`, `mnb.exe`, `winmm.dll` or `[sprites]`.

Some messages change with a number. In the file they look like this:

```json
"mods.installed_tab.selected": { "one": "{count} mod selected", "other": "{count} mods selected" }
```

English needs two forms, `one` and `other`. Your language may need others (`zero`, `two`, `few`, `many`): add the ones it uses, and keep `other`. The [CLDR plural rules](https://www.unicode.org/cldr/charts/latest/supplemental/language_plural_rules.html) list the forms for each language. `{count}` is the number.

## Trying it

You need Node.js 20 or newer. From the `launcher-ui` folder:

```powershell
npm install
npm run dev:mock
```

Then open `http://localhost:5173/?lang=de`, with your own code in place of `de`. The launcher runs in the browser with sample mods and saves, so you can go through every screen and see how your text fits. `npm run test -- locales` checks that your file's keys, placeholders and marks match the English ones.

When English gains new text, `example.json` gets the new keys too. Compare it with your file to find what to add.

## QuarterMaster's own messages

The keys that start with `qm.`, such as `qm.1a2b3c4d`, are the messages QuarterMaster writes while it checks mods, builds the load order or runs in the game: errors, warnings and notes. There are a lot of them, and many are only seen by mod authors. Translate the ones you want, and leave the rest empty to show them in English.

In these messages the placeholders are numbers: `{1}`, `{2}` and so on, in the order they appear in the English text. They stand for names of mods, files and settings, numbers, or a shorter message that is translated on its own. You can move them around in your sentence, as with the other placeholders.

When one of these messages changes in English, its key changes too, and the old translation is dropped from your file the next time the files are updated.

## Sending it

Open a pull request on GitHub that adds your file. If you don't use GitHub, open an issue and attach the file to it.

## What stays in English

Logs, crash reports and the report file made for a bug report stay in English, so whoever reads them can follow them. Errors from the game's own code stay in English, and so does the [modding wiki](https://gamiseus.github.io/wiki/). The text QuarterMaster shows inside the game is English for now.
