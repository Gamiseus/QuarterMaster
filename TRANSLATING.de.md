# QuarterMaster und das Spiel übersetzen

*[English version](TRANSLATING.md)*

Ein Sprachpaket (*language pack*) übersetzt Mud and Blood, den Launcher von QuarterMaster und die Bildschirme von QuarterMaster im Spiel in eine andere Sprache. Die Pakete liegen in [`languages/`](languages/), ein Ordner pro Sprache, benannt nach dem Sprachcode: `zh-Hans`, `de`, `pt-BR`. Für Deutsch ist das `de`. Was in einem Paket fehlt, erscheint auf Englisch. Du kannst es also schon benutzen und einschicken, bevor es fertig ist.

Ein Paket enthält Texte und Schriftarten, nichts Ausführbares. Steam-Errungenschaften bleiben aktiv, wenn eine Sprache benutzt wird, solange keine Mods aktiv sind.

## Eine neue Übersetzung anfangen

1. Kopiere den Ordner `languages/example` und benenne die Kopie nach dem Code deiner Sprache, zum Beispiel `languages/de`.
2. Fülle `language.json` aus: den Code (`code`), den Namen der Sprache in der Sprache selbst (`name`: `Deutsch`), ihren englischen Namen (`english_name`: `German`), eine Version (`version`) und wer das Paket gemacht hat (`authors`).
3. Übersetze `launcher.json` und `game.json`. Im Beispiel enthalten beide Dateien alle Texte auf Englisch:

   - In `launcher.json` steht links ein Schlüssel, der sagt, wo der Text vorkommt, und rechts das Englische. Schreib deine Übersetzung an die Stelle des Englischen: Aus `"common.cancel": "Cancel"` wird `"common.cancel": "Abbrechen"`.
   - In `game.json` steht das Englische links. Schreib deine Übersetzung rechts zwischen die leeren Anführungszeichen.

Lass `languages/example` unverändert: Dort kannst du nachsehen, wenn das Englische in deiner Kopie verschwunden ist. Wenn du ein Übersetzungsprogramm benutzt, das mit JSON-Dateien umgehen kann, nimm die `launcher.json` aus dem Beispiel als Quelle und deine als Ziel.

| Datei | Inhalt |
| --- | --- |
| `language.json` | Die Angaben zum Paket. `note` ist optional: eine Zeile für die Spieler, etwa was noch auf Englisch ist. |
| `game.json` | Die Texte des Spiels und die von QuarterMaster im Spiel: das Englische, dann deine Übersetzung. |
| `launcher.json` | Die Texte des Launchers, nach Schlüsseln. |
| `mods/<mod id>.json` | Die Texte einer einzelnen Mod (`<mod id>` ist die ID der Mod), geschrieben wie `game.json`. Eine Mod kann auch [ihre eigenen mitbringen](https://gamiseus.github.io/wiki/replacing-art-and-sound/#other-languages-languages) (Seite auf Englisch). |
| `fonts/` | Bis zu zwei `.ttf`- oder `.otf`-Dateien für Buchstaben, die der Schriftart des Spiels fehlen. Neben jeder muss ihre Lizenz liegen, mit demselben Namen und der Endung `.txt`. |

Ein Paket, das irgendeine andere Datei enthält, wird abgelehnt.

## Die Texte des Spiels (`game.json`)

```json
{
 "OPTIONS": "OPTIONEN",
 "{1#} men lost": "{1} Mann verloren",
 "{1} picked up by {2}": "{2} hebt {1} auf"
}
```

- Das Englische muss genau so bleiben, wie es ist. Daran wird der Text des Spiels erkannt, und zwar als Ganzes: Eine Übersetzung des englischen Textes `mine` ändert nie etwas an `a bounding mine`.
- `{1}`, `{2}` stehen für das, was das Spiel einsetzt: einen Namen, eine Waffe, eine Zahl. `{1#}` ist immer eine Zahl. Verwende jeden dieser Platzhalter in deinem Text, in der Reihenfolge, die dein Satz braucht. In der Übersetzung schreibst du statt `{1#}` einfach `{1}`.
- Was eingesetzt wird, wird ebenfalls übersetzt, wenn es einen eigenen Eintrag hat.
- Ein Eintrag hat nur eine Übersetzung, ohne Formen für verschiedene Zahlen. Manche Texte haben je einen Eintrag für Einzahl und Mehrzahl (`{1#} more kill`, `{1#} more kills`). Gibt es nur einen, formuliere so, dass der Text zu jeder Zahl passt.
- Manche Texte zeigt das Spiel in Großbuchstaben. Dafür brauchst du keinen zweiten Eintrag.
- Ein langer Text ohne eigenen Eintrag, etwa ein Brief nach Hause, wird aus den Einträgen für seine Zeilen oder Sätze zusammengesetzt. Hat einer seiner Sätze keinen Eintrag, bleibt der ganze Absatz auf Englisch.
- `\n` ist ein Zeilenumbruch. Setze ihn dort, wo sich der Text gut liest: Die Textfelder des Spiels wachsen nicht mit.
- Gerade Anführungszeichen in einem Text brauchen einen `\` davor: `"magnum ammo": "\"Magnum\"-Munition"`. Sonst lässt sich die ganze Datei nicht lesen. Typografische („ “) brauchen keinen.
- Wenn ein Wort im Spiel zwei Bedeutungen hat, kannst du für eine bestimmte Stelle eine andere Übersetzung angeben. Benannt wird die Stelle nach der Spieldatei, die den Text anzeigt (hier `careerMenu`):

```json
"FIRE": { "text": "FEUER", "in": { "careerMenu": "FEUERKRAFT" } }
```

Wenn ein Update einen englischen Text ändert, wird seine alte Übersetzung nicht mehr verwendet, und der neue Text erscheint auf Englisch, bis du ihn übersetzt.

## Die Texte des Launchers (`launcher.json`)

Lass Folgendes unverändert:

- Die Schlüssel links in jeder Zeile.
- Platzhalter in geschweiften Klammern wie `{name}` oder `{count}`. Behalte jeden, setze ihn dorthin, wo dein Satz ihn braucht, und füge keine hinzu.
- Die Tags `<b>`, `<code>` und `<kbd>` um dieselben Wörter wie im Englischen. Sie stehen für fetten Text, Dateinamen und Tasten.
- Namen von Dateien, Einstellungen und Code wie `qm.toml`, `mnb.exe` oder `[sprites]`.

Manche Meldungen ändern sich je nach Zahl. Auf Englisch:

```json
"mods.installed_tab.selected": { "one": "{count} mod selected", "other": "{count} mods selected" }
```

Auf Deutsch:

```json
"mods.installed_tab.selected": { "one": "{count} Mod ausgewählt", "other": "{count} Mods ausgewählt" }
```

Manche Sprachen brauchen weitere Formen (`zero`, `two`, `few`, `many`): Ergänze die Formen, die deine Sprache verwendet, und behalte `other`. Die [Pluralregeln des CLDR](https://www.unicode.org/cldr/charts/latest/supplemental/language_plural_rules.html) (Seite auf Englisch) führen sie für jede Sprache auf. Formen, die deine Sprache nicht verwendet, kannst du auch entfernen. Sonst musst du dafür nichts ändern: In keiner Datei steht eine Anzahl von Zeilen oder Formen.

> **Für Deutsch:** `one` und `other` genügen, genau wie im Englischen. `one` gilt nur für 1, für 0 wird `other` verwendet („0 Mods ausgewählt“).

Die Schlüssel, die mit `qm.` beginnen, sind Meldungen, die QuarterMaster schreibt, während es Mods prüft und während das Spiel läuft. Es sind viele, und einen großen Teil davon sehen nur Mod-Autoren. Übersetze die, die du möchtest. Ihre Platzhalter sind nummeriert: `{1}`, `{2}` usw. Wenn sich eine dieser Meldungen im Englischen ändert, ändert sich auch ihr Schlüssel, und die alte Übersetzung entfällt.

## Schriftarten (`fonts/`)

Die Schriftart des Spiels enthält lateinische, kyrillische und griechische Buchstaben. Sprachen mit anderen Schriftzeichen, etwa Chinesisch, Japanisch oder Koreanisch, brauchen eine Schriftart, die du weitergeben darfst; bei vielen unter der SIL Open Font License ist das der Fall. Aus ihr kommen nur die Zeichen, die der Schriftart des Spiels fehlen. Reduziere sie auf die Zeichen, die deine Sprache braucht: Eine vollständige chinesische Schriftart ist über 10 MB groß.

Arabisch und Hebräisch funktionieren im Spiel nicht: Das Spiel kann keinen Text von rechts nach links darstellen.

## Ausprobieren

Im Launcher lädt **Settings > Appearance > Language > Add from a file** (Einstellungen > Darstellung > Sprache > Aus Datei hinzufügen) dein Paket als `.zip` und schaltet darauf um. Wenn du es noch einmal hinzufügst, ersetzt es das vorherige.

`qm language check <Ordner oder zip>` prüft ein Paket so, wie es der Launcher und das Spiel tun. Der Befehl nennt jeden Text, der nicht verwendet werden kann, und den Grund dafür. Außerdem zählt er die Texte, die noch auf Englisch sind, und listet aus jeder Datei die ersten 20 davon mit dem englischen Text auf. Ein Text, der in deiner Sprache gleich lautet, wie `GitHub`, wird mitgezählt; lass ihn einfach so. `qm.exe` wird mit QuarterMaster geliefert.

## Einschicken

Wenn du ein Paket änderst, das schon veröffentlicht ist, erhöhe `version` in seiner `language.json`: Nur dann bekommen Spieler, die es schon haben, das neue.

Öffne auf GitHub einen *Pull Request*, der deinen Ordner zu `languages/` hinzufügt. Wenn du damit nicht vertraut bist, erstelle ein *Issue* (Ticket) und hänge die ZIP-Datei an.

Sobald dein Paket aufgenommen ist, können Spieler die Sprache ab dem nächsten Release von QuarterMaster auswählen. Heruntergeladen wird sie erst dann, wenn jemand sie auswählt.

## Was auf Englisch bleibt

Protokolle (*logs*), Absturzberichte (*crash reports*), der Absturzbildschirm und die Datei für einen Fehlerbericht (*bug report*), damit alle, die sie lesen, sie auch verstehen. Auch das [Modding-Wiki](https://gamiseus.github.io/wiki/) bleibt auf Englisch.
