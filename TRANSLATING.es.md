# Traducir QuarterMaster y el juego

*[English version](TRANSLATING.md)*

Un paquete de idioma (*language pack*) muestra en un mismo idioma Mud and Blood, el lanzador (*launcher*) de QuarterMaster y las pantallas de QuarterMaster dentro del juego. Los paquetes están en [`languages/`](languages/), una carpeta por idioma, con el código del idioma como nombre: `zh-Hans`, `de`, `pt-BR`. Para el español es `es`. Lo que falte en un paquete aparece en inglés, así que puedes usarlo y enviarlo antes de que esté terminado.

Un paquete contiene textos y fuentes, nada que se ejecute. Los logros de Steam siguen activos cuando se usa un paquete de idioma, siempre que no haya mods activados.

## Empezar un paquete de idioma

1. Copia la carpeta `languages/example` y ponle a la copia el código de tu idioma, por ejemplo `languages/es`.
2. Rellena `language.json`: el código (`code`), el nombre del idioma en el propio idioma (`name`: `Español`), su nombre en inglés (`english_name`: `Spanish`), una versión (`version`) y quién ha hecho el paquete (`authors`).
3. Traduce `launcher.json` y `game.json`. En el ejemplo, los dos archivos contienen todos los textos en inglés:

   - `launcher.json` tiene a la izquierda una clave, que indica dónde se usa el texto, y a la derecha el inglés. Escribe tu traducción en lugar del inglés: `"common.cancel": "Cancel"` pasa a ser `"common.cancel": "Cancelar"`.
   - `game.json` tiene el inglés a la izquierda. Escribe tu traducción entre las comillas vacías de la derecha.

No modifiques `languages/example`: será tu referencia cuando ya no quede inglés en tu copia. Si usas un programa de traducción que trabaja con archivos JSON, pon el `launcher.json` del ejemplo como origen y el tuyo como destino.

| Archivo | Contenido |
| --- | --- |
| `language.json` | Los datos del paquete. `note` es opcional: una línea para el jugador, por ejemplo para decir qué sigue en inglés. |
| `game.json` | Los textos del juego y los de QuarterMaster dentro del juego: el inglés y luego tu traducción. |
| `launcher.json` | Los textos del lanzador, por clave. |
| `mods/<mod id>.json` | Los textos de un mod concreto (`<mod id>` es el identificador del mod), escritos como en `game.json`. Un mod también puede [traer los suyos](https://gamiseus.github.io/wiki/replacing-art-and-sound/#other-languages-languages) (página en inglés). |
| `fonts/` | Hasta dos archivos `.ttf` o `.otf`, para las letras que le faltan a la fuente del juego. Cada uno necesita al lado su licencia, con el mismo nombre y la extensión `.txt`. |

Un paquete que contenga cualquier otro archivo se rechaza.

## Los textos del juego (`game.json`)

```json
{
 "OPTIONS": "OPCIONES",
 "{1#} men lost": "Hombres perdidos: {1}",
 "{1} picked up by {2}": "{2} recoge {1}"
}
```

- El inglés tiene que quedarse exactamente como está. Es lo que permite encontrar el texto del juego, y siempre entero: una traducción del texto inglés `mine` nunca afecta a `a bounding mine`.
- `{1}`, `{2}` representan lo que el juego inserta: un nombre, un arma, un número. `{1#}` siempre es un número. Úsalos todos en tu texto, en el orden que necesite tu frase. En la traducción, `{1#}` se escribe simplemente `{1}`.
- Lo que se inserta también se traduce si tiene su propia entrada.
- Una entrada tiene una sola traducción, sin formas para distintos números. Algunos textos tienen una entrada para el singular y otra para el plural (`{1#} more kill`, `{1#} more kills`). Si solo hay una, redacta el texto de modo que valga para cualquier número, como en el ejemplo de arriba.
- El juego muestra algunos textos en mayúsculas. No necesitas una segunda entrada para ellos.
- Un texto largo sin entrada propia, como una carta a casa, se compone con las entradas de sus líneas o de sus frases. Si una de sus frases no tiene entrada, todo ese párrafo se queda en inglés.
- `\n` es un salto de línea. Ponlo donde el texto se lea bien: los recuadros del juego no crecen.
- Las comillas rectas dentro de un texto llevan una `\` delante: `"magnum ammo": "munición \"magnum\""`. Sin ella no se puede leer el archivo entero. Las comillas « » y “ ” no la necesitan.
- Cuando una palabra tiene dos significados en el juego, puedes dar otra traducción para un lugar concreto, que se indica con el nombre del archivo del juego que la muestra (aquí, `careerMenu`):

```json
"FIRE": { "text": "FUEGO", "in": { "careerMenu": "POTENCIA DE FUEGO" } }
```

Cuando una actualización cambia un texto en inglés, su traducción antigua deja de usarse y el texto nuevo aparece en inglés hasta que lo traduzcas.

## Los textos del lanzador (`launcher.json`)

No cambies:

- Las claves, a la izquierda de cada línea.
- Los marcadores entre llaves, como `{name}` o `{count}`. Consérvalos todos, donde los necesite tu frase, y no añadas ninguno.
- Las etiquetas `<b>`, `<code>` y `<kbd>`, alrededor de las mismas palabras. Sirven para mostrar texto en negrita, nombres de archivo y teclas.
- Los nombres de archivos, ajustes y código, como `qm.toml`, `mnb.exe` o `[sprites]`.

Algunos mensajes cambian según un número. En inglés:

```json
"mods.installed_tab.selected": { "one": "{count} mod selected", "other": "{count} mods selected" }
```

En español:

```json
"mods.installed_tab.selected": { "one": "{count} mod seleccionado", "other": "{count} mods seleccionados" }
```

Algunos idiomas necesitan otras formas (`zero`, `two`, `few`, `many`): añade las que use el tuyo y conserva `other`. Las [reglas de plural del CLDR](https://www.unicode.org/cldr/charts/latest/supplemental/language_plural_rules.html) (página en inglés) las indican para cada idioma. También puedes quitar las formas que tu idioma no use. No hay que cambiar nada más: ningún archivo lleva la cuenta de líneas o formas.

> **Para el español:** bastan `one` y `other`, como en inglés. `one` solo se usa para 1; para 0 se usa `other` («0 mods seleccionados»). `many` solo sirve para millones exactos; si falta, se muestra `other`.

Las claves que empiezan por `qm.` son los mensajes que QuarterMaster escribe mientras comprueba los mods y ejecuta el juego. Hay muchos, y buena parte solo los ven los autores de mods. Traduce los que quieras. Sus marcadores van numerados: `{1}`, `{2}`, etc. Cuando uno de estos mensajes cambia en inglés, también cambia su clave y la traducción antigua se descarta.

## Fuentes (`fonts/`)

La fuente del juego tiene letras latinas, cirílicas y griegas. Los idiomas que usan otras, como el chino, el japonés o el coreano, necesitan una fuente que tengas permiso para compartir; muchas de las que tienen la licencia SIL Open Font License lo permiten. De esa fuente solo se toman las letras que le faltan a la del juego. Reduce tu fuente a los caracteres que necesite tu idioma: una fuente china completa ocupa más de 10 MB.

El árabe y el hebreo no funcionan en el juego: este no puede escribir de derecha a izquierda.

## Probar tu paquete

En el lanzador, **Settings > Appearance > Language > Add from a file** (Ajustes > Apariencia > Idioma > Añadir desde un archivo) carga tu paquete en formato `.zip` y lo activa. Si lo añades otra vez, sustituye al anterior.

`qm language check <carpeta o zip>` comprueba un paquete igual que lo hacen el lanzador y el juego. Indica cada texto que no se puede usar y por qué, cuenta los textos que siguen en inglés y muestra los 20 primeros de cada archivo, con el texto en inglés. Un texto que es igual en tu idioma, como `GitHub`, también se cuenta; déjalo como está. `qm.exe` viene con QuarterMaster.

## Enviar tu paquete

Cuando cambies un paquete que ya está publicado, sube el número de `version` en su `language.json`: solo así reciben el nuevo los jugadores que ya lo tienen.

Abre en GitHub una *pull request* que añada tu carpeta a `languages/`. Si no te manejas con GitHub, abre una *issue* (incidencia) y adjunta el zip.

Cuando tu paquete esté aceptado, los jugadores podrán elegir el idioma a partir de la siguiente versión de QuarterMaster. Se descarga en el momento en que lo eligen.

## Lo que se queda en inglés

Los registros (*logs*), los informes de fallos (*crash reports*), la pantalla de fallo y el archivo que se crea para informar de un error (*bug report*), para que quien los lea pueda entenderlos. La [wiki de modding](https://gamiseus.github.io/wiki/) también se queda en inglés.
