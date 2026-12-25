# Tłumaczenie QuarterMastera i gry

*[English version](TRANSLATING.md)*

Pakiet językowy (*language pack*) tłumaczy na jeden język grę Mud and Blood, launcher QuarterMastera i ekrany QuarterMastera w grze. Pakiety znajdują się w [`languages/`](languages/), po jednym folderze na język, a nazwą folderu jest kod języka: `zh-Hans`, `de`, `pt-BR`. Dla polskiego jest to `pl`. Wszystko, czego w pakiecie brakuje, wyświetla się po angielsku, więc możesz go używać i wysłać go, zanim będzie skończony.

Pakiet zawiera tylko teksty i czcionki, nie ma w nim niczego, co się uruchamia. Osiągnięcia Steam pozostają włączone, gdy używasz pakietu językowego, o ile nie używasz modów.

## Jak zacząć

1. Skopiuj folder `languages/example` i nazwij kopię kodem swojego języka, na przykład `languages/pl`.
2. Uzupełnij `language.json`: kod (`code`), nazwę języka w tym języku (`name`: `Polski`), jego nazwę po angielsku (`english_name`: `Polish`), wersję (`version`) i autorów (`authors`).
3. Przetłumacz `launcher.json` i `game.json`. W przykładzie oba pliki zawierają wszystkie teksty po angielsku:

   - `launcher.json` ma po lewej klucz, który mówi, gdzie tekst jest używany, a po prawej tekst angielski. Wpisz tłumaczenie w miejsce angielskiego: `"common.cancel": "Cancel"` zmienia się w `"common.cancel": "Anuluj"`.
   - `game.json` ma tekst angielski po lewej. Wpisz tłumaczenie w pusty cudzysłów po prawej.

Nie zmieniaj folderu `languages/example`: przyda się do porównania, gdy w twojej kopii nie będzie już angielskiego. Jeśli korzystasz z programu do tłumaczenia, który obsługuje pliki JSON, ustaw `launcher.json` z przykładu jako źródło, a swój jako cel.

| Plik | Zawartość |
| --- | --- |
| `language.json` | Opis pakietu. Pole `note` jest opcjonalne: to jedna linijka dla gracza, na przykład o tym, co jest jeszcze po angielsku. |
| `game.json` | Teksty gry i teksty QuarterMastera w grze: angielski, a potem twoje tłumaczenie. |
| `launcher.json` | Teksty launchera, według kluczy. |
| `mods/<mod id>.json` | Teksty jednego moda (`<mod id>` to identyfikator moda), zapisane tak jak w `game.json`. Mod może też [zawierać własne tłumaczenia](https://gamiseus.github.io/wiki/replacing-art-and-sound/#other-languages-languages) (strona po angielsku). |
| `fonts/` | Do dwóch plików `.ttf` lub `.otf` z literami, których brakuje w czcionce gry. Obok każdego musi leżeć jego licencja, o tej samej nazwie i z rozszerzeniem `.txt`. |

Pakiet z jakimkolwiek innym plikiem zostanie odrzucony.

## Teksty gry (`game.json`)

```json
{
 "OPTIONS": "OPCJE",
 "{1#} men lost": "Stracono żołnierzy: {1}",
 "{1} picked up by {2}": "{2} podnosi: {1}"
}
```

- Tekst angielski musi pozostać dokładnie taki, jaki jest. To po nim odnajdywany jest tekst gry, zawsze w całości: tłumaczenie angielskiego tekstu `mine` nigdy nie wpływa na `a bounding mine`.
- `{1}`, `{2}` oznaczają to, co wstawia gra: imię, broń, liczbę. `{1#}` to zawsze liczba. Użyj każdego z nich w swoim tekście, w kolejności, jakiej wymaga zdanie. W tłumaczeniu zamiast `{1#}` pisze się po prostu `{1}`.
- To, co gra wstawia, też jest tłumaczone, jeśli ma własny wpis.
- Niektóre teksty gra wyświetla wielkimi literami. Nie potrzebują one drugiego wpisu.
- Długi tekst bez własnego wpisu, na przykład list do domu, jest składany z wpisów dla jego linijek lub zdań. Jeśli choć jedno zdanie nie ma wpisu, cały akapit pozostaje po angielsku.
- `\n` to podział wiersza. Dziel tekst tam, gdzie nie przeszkadza to w czytaniu: ramki w grze się nie powiększają.
- Proste cudzysłowy wewnątrz tekstu muszą mieć przed sobą `\`: `"magnum ammo": "amunicja \"magnum\""`. Bez tego nie da się odczytać całego pliku. Cudzysłowy „ ” tego nie wymagają.
- Gdy słowo ma w grze dwa znaczenia, możesz podać inne tłumaczenie dla jednego miejsca. Miejsce wskazuje się nazwą pliku gry, który wyświetla ten tekst (tutaj `careerMenu`):

```json
"FIRE": { "text": "OGIEŃ", "in": { "careerMenu": "SIŁA OGNIA" } }
```

Gdy aktualizacja zmieni tekst angielski, jego stare tłumaczenie przestaje być używane, a nowy tekst wyświetla się po angielsku, dopóki go nie przetłumaczysz.

> **Dla polskiego:** `game.json` nie ma form liczby mnogiej, a wstawiane słowa się nie odmieniają. Układaj zdania tak, żeby pasowały do każdej liczby i do mianownika, jak w przykładach powyżej: „Stracono żołnierzy: {1}”, a nie „{1} żołnierzy straconych”.

## Teksty launchera (`launcher.json`)

Nie zmieniaj:

- Kluczy po lewej stronie każdej linijki.
- Znaczników w nawiasach klamrowych, takich jak `{name}` czy `{count}`. Zachowaj je wszystkie, wstaw je tam, gdzie wymaga tego zdanie, i nie dodawaj nowych.
- Tagów `<b>`, `<code>` i `<kbd>` wokół tych samych słów. Wyświetlają one pogrubiony tekst, nazwy plików i klawisze.
- Nazw plików, ustawień i kodu, takich jak `qm.toml`, `mnb.exe` czy `[sprites]`.

Niektóre komunikaty zmieniają się w zależności od liczby. Po angielsku:

```json
"mods.installed_tab.selected": { "one": "{count} mod selected", "other": "{count} mods selected" }
```

Po polsku:

```json
"mods.installed_tab.selected": { "one": "Wybrano {count} mod", "few": "Wybrano {count} mody", "many": "Wybrano {count} modów", "other": "Wybrano {count} modów" }
```

Różne języki potrzebują różnych form (`zero`, `two`, `few`, `many`): dodaj te, których używa twój, i zachowaj `other`. Formy dla każdego języka podają [zasady liczby mnogiej CLDR](https://www.unicode.org/cldr/charts/latest/supplemental/language_plural_rules.html) (strona po angielsku). Możesz też usunąć formy, których twój język nie używa. Niczego więcej nie trzeba zmieniać: w żadnym pliku nie ma licznika linijek ani form.

> **Dla polskiego:** potrzebne są `one` (tylko 1), `few` (2–4, 22–24, 32–34…), `many` (0, 5–21, 25–31…) i `other` (ułamki). Launcher liczy tylko w liczbach całkowitych, więc `other` pojawia się jedynie wtedy, gdy brakuje innej formy: po prostu skopiuj do niej tekst z `many`.

Klucze zaczynające się od `qm.` to komunikaty, które QuarterMaster wypisuje podczas sprawdzania modów i działania gry. Jest ich dużo, a wiele z nich widzą tylko autorzy modów. Przetłumacz te, które chcesz. Ich znaczniki to numery, `{1}` i `{2}`. Gdy taki komunikat zmieni się po angielsku, zmienia się też jego klucz, a stare tłumaczenie przepada.

## Czcionki (`fonts/`)

Czcionka gry ma litery łacińskie, cyrylicę i litery greckie. Języki, które używają innych znaków, jak chiński, japoński czy koreański, potrzebują czcionki, którą wolno ci udostępniać; wiele czcionek na licencji SIL Open Font License na to pozwala. Z dodanej czcionki brane są tylko te znaki, których brakuje w czcionce gry. Ogranicz swoją czcionkę do znaków potrzebnych w twoim języku: pełna chińska czcionka ma ponad 10 MB.

Arabski i hebrajski nie działają w grze: nie potrafi ona pisać od prawej do lewej.

## Wypróbowanie pakietu

W launcherze opcja **Settings > Appearance > Language > Add from a file** (Ustawienia > Wygląd > Język > Dodaj z pliku) wczytuje twój pakiet jako `.zip` i od razu go włącza. Jeśli dodasz go ponownie, zastąpi poprzedni.

`qm language check <folder lub zip>` sprawdza pakiet tak samo, jak robią to launcher i gra. Wymienia każdy tekst, którego nie można użyć, wraz z powodem, liczy, ile tekstów jest jeszcze po angielsku, i wypisuje pierwsze 20 takich tekstów z każdego pliku razem z angielskim oryginałem. Tekst, który w twoim języku brzmi tak samo, na przykład `GitHub`, też jest liczony; zostaw go bez zmian. `qm.exe` jest dołączony do QuarterMastera.

## Wysyłanie pakietu

Gdy zmieniasz pakiet, który jest już opublikowany, podnieś `version` w jego `language.json`: tylko wtedy gracze, którzy już go mają, dostaną nowy.

Otwórz na GitHubie *pull request*, który dodaje twój folder do `languages/`. Jeśli nie znasz się na GitHubie, załóż *issue* (zgłoszenie) i dołącz plik zip.

Gdy pakiet zostanie przyjęty, gracze będą mogli wybrać ten język od następnego wydania QuarterMastera. Pobiera się on w chwili wyboru.

## Co pozostaje po angielsku

Logi, raporty o awariach (*crash reports*), ekran awarii i plik tworzony na potrzeby zgłoszenia błędu (*bug report*), żeby osoby, które je czytają, mogły je zrozumieć. [Wiki o moddingu](https://gamiseus.github.io/wiki/) też pozostaje po angielsku.
