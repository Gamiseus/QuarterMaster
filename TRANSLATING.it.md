# Tradurre QuarterMaster e il gioco

*[English version](TRANSLATING.md)*

Un pacchetto lingua (*language pack*) traduce in un'altra lingua Mud and Blood, il launcher di QuarterMaster e le schermate di QuarterMaster nel gioco. I pacchetti si trovano in [`languages/`](languages/), una cartella per lingua, che ha come nome il codice della lingua: `zh-Hans`, `de`, `pt-BR`. Per l'italiano è `it`. Tutto ciò che manca in un pacchetto appare in inglese, quindi puoi usarlo e inviarlo prima che sia finito.

Un pacchetto contiene testi e font, niente di eseguibile. Gli achievement di Steam restano attivi quando si usa una lingua, purché non ci siano mod attive.

## Iniziare una nuova traduzione

1. Copia la cartella `languages/example` e dai alla copia come nome il codice della tua lingua, per esempio `languages/it`.
2. Compila `language.json`: il codice (`code`), il nome della lingua nella lingua stessa (`name`: `Italiano`), il suo nome in inglese (`english_name`: `Italian`), una versione (`version`) e chi ha creato il pacchetto (`authors`).
3. Traduci `launcher.json` e `game.json`. Nell'esempio, entrambi i file contengono tutti i testi in inglese:

   - `launcher.json` ha a sinistra una chiave, che dice dove viene usato il testo, e a destra l'inglese. Scrivi la tua traduzione al posto dell'inglese: `"common.cancel": "Cancel"` diventa `"common.cancel": "Annulla"`.
   - `game.json` ha l'inglese a sinistra. Scrivi la tua traduzione tra le virgolette vuote a destra.

Non modificare `languages/example`: è il tuo riferimento quando nella tua copia l'inglese non c'è più. Se usi un programma di traduzione che lavora con i file JSON, prendi il `launcher.json` dell'esempio come origine e il tuo come destinazione.

| File | Contenuto |
| --- | --- |
| `language.json` | I dati del pacchetto. `note` è facoltativo: una riga per il giocatore, per esempio per dire che cosa è ancora in inglese. |
| `game.json` | I testi del gioco e quelli di QuarterMaster nel gioco: l'inglese, poi la tua traduzione. |
| `launcher.json` | I testi del launcher, per chiave. |
| `mods/<mod id>.json` | I testi di una singola mod (`<mod id>` è l'identificativo della mod), scritti come in `game.json`. Una mod può anche [includere i propri](https://gamiseus.github.io/wiki/replacing-art-and-sound/#other-languages-languages) (pagina in inglese). |
| `fonts/` | Fino a due file `.ttf` o `.otf`, per le lettere che mancano nel font del gioco. Ognuno deve avere accanto la propria licenza, con lo stesso nome e l'estensione `.txt`. |

Un pacchetto che contiene qualsiasi altro file viene rifiutato.

## I testi del gioco (`game.json`)

```json
{
 "OPTIONS": "OPZIONI",
 "{1#} men lost": "Uomini persi: {1}",
 "{1} picked up by {2}": "{2} raccoglie {1}"
}
```

- L'inglese deve restare esattamente com'è. È così che viene trovato il testo del gioco, sempre per intero: una traduzione del testo inglese `mine` non tocca mai `a bounding mine`.
- `{1}`, `{2}` stanno per ciò che il gioco inserisce: un nome, un'arma, un numero. `{1#}` è sempre un numero. Usali tutti nel tuo testo, nell'ordine che serve alla frase. Nella traduzione, `{1#}` si scrive semplicemente `{1}`.
- Anche ciò che viene inserito è tradotto, se ha una voce propria.
- Una voce ha una sola traduzione, senza forme per numeri diversi. Alcuni testi hanno una voce per il singolare e una per il plurale (`{1#} more kill`, `{1#} more kills`). Se ce n'è una sola, scrivi il testo in modo che vada bene con qualsiasi numero, come nell'esempio qui sopra.
- Il gioco mostra alcuni testi in maiuscolo. Per quelli non serve una seconda voce.
- Un testo lungo senza una voce propria, come una lettera a casa, viene composto con le voci delle sue righe o delle sue frasi. Se una delle frasi non ha una voce, tutto il paragrafo resta in inglese.
- `\n` è un'interruzione di riga. Mettila dove il testo si legge bene: i riquadri del gioco non si allargano.
- Le virgolette dritte dentro un testo vogliono una `\` davanti: `"magnum ammo": "munizioni \"magnum\""`. Senza, l'intero file non si può leggere. Le virgolette « » e “ ” non ne hanno bisogno.
- Quando una parola ha due significati nel gioco, puoi dare un'altra traduzione per un punto preciso, indicato con il nome del file del gioco che la mostra (qui `careerMenu`):

```json
"FIRE": { "text": "FUOCO", "in": { "careerMenu": "POTENZA DI FUOCO" } }
```

Quando un aggiornamento cambia un testo inglese, la vecchia traduzione non viene più usata e il nuovo testo appare in inglese finché non lo traduci.

## I testi del launcher (`launcher.json`)

Non cambiare:

- Le chiavi, a sinistra in ogni riga.
- I segnaposto tra parentesi graffe, come `{name}` o `{count}`. Mantienili tutti, dove servono alla frase, e non aggiungerne altri.
- I tag `<b>`, `<code>` e `<kbd>`, attorno alle stesse parole del testo inglese. Mostrano testo in grassetto, nomi di file e tasti.
- I nomi di file, impostazioni e codice, come `qm.toml`, `mnb.exe` o `[sprites]`.

Alcuni messaggi cambiano in base a un numero. In inglese:

```json
"mods.installed_tab.selected": { "one": "{count} mod selected", "other": "{count} mods selected" }
```

In italiano:

```json
"mods.installed_tab.selected": { "one": "{count} mod selezionata", "other": "{count} mod selezionate" }
```

Alcune lingue hanno bisogno di altre forme (`zero`, `two`, `few`, `many`): aggiungi quelle che usa la tua e mantieni `other`. Le [regole del plurale del CLDR](https://www.unicode.org/cldr/charts/latest/supplemental/language_plural_rules.html) (pagina in inglese) le elencano per ogni lingua. Puoi anche togliere le forme che la tua lingua non usa. Non c'è altro da cambiare: nessun file contiene un conteggio di righe o forme.

> **Per l'italiano:** bastano `one` e `other`, come in inglese. `one` vale solo per 1; per 0 si usa `other` («0 mod selezionate»). `many` serve solo per i milioni esatti; se manca, viene mostrato `other`.

Le chiavi che iniziano con `qm.` sono i messaggi che QuarterMaster scrive mentre controlla le mod e mentre il gioco è in esecuzione. Sono tanti, e molti li vede solo chi crea mod. Traduci quelli che vuoi. I loro segnaposto sono numerati: `{1}`, `{2}` ecc. Quando uno di questi messaggi cambia in inglese, cambia anche la sua chiave e la vecchia traduzione viene scartata.

## Font (`fonts/`)

Il font del gioco ha lettere latine, cirilliche e greche. Le lingue che ne usano altre, come cinese, giapponese o coreano, hanno bisogno di un font che hai il permesso di condividere; molti di quelli con licenza SIL Open Font License lo consentono. Da questo font vengono prese solo le lettere che mancano in quello del gioco. Riducilo ai caratteri che servono alla tua lingua: un font cinese completo supera i 10 MB.

L'arabo e l'ebraico non funzionano nel gioco, che non può scrivere da destra a sinistra.

## Provare il pacchetto

Nel launcher, **Settings > Appearance > Language > Add from a file** (Impostazioni > Aspetto > Lingua > Aggiungi da un file) carica il tuo pacchetto in formato `.zip` e lo attiva. Se lo aggiungi di nuovo, sostituisce quello precedente.

`qm language check <cartella o zip>` controlla un pacchetto come fanno il launcher e il gioco. Indica ogni testo che non può essere usato e il motivo, conta i testi ancora in inglese ed elenca i primi 20 di ogni file, con l'originale inglese. Viene contato anche un testo che nella tua lingua è uguale, come `GitHub`; lascialo com'è. `qm.exe` è incluso in QuarterMaster.

## Inviare il pacchetto

Quando modifichi un pacchetto già pubblicato, aumenta `version` nel suo `language.json`: solo così chi ha già il pacchetto riceve la nuova versione.

Apri su GitHub una *pull request* che aggiunge la tua cartella a `languages/`. Se non hai dimestichezza con GitHub, apri un'*issue* (segnalazione) e allega lo zip.

Una volta accettato il tuo pacchetto, i giocatori possono scegliere la lingua a partire dalla versione successiva di QuarterMaster. Viene scaricata nel momento in cui la scelgono.

## Che cosa resta in inglese

I log, i rapporti sui crash (*crash reports*), la schermata di crash e il file creato per segnalare un bug (*bug report*), così chi li legge può capirli. Anche il [wiki sul modding](https://gamiseus.github.io/wiki/) resta in inglese.
