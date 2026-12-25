# Traduire QuarterMaster et le jeu

*[English version](TRANSLATING.md)*

Un pack de langue (*language pack*) affiche Mud and Blood, le lanceur (*launcher*) de QuarterMaster et les écrans de QuarterMaster dans le jeu dans une même langue. Les packs se trouvent dans [`languages/`](languages/), un dossier par langue, nommé d'après le code de la langue : `zh-Hans`, `de`, `pt-BR`. Pour le français, c'est `fr`. Tout ce qui manque dans un pack s'affiche en anglais : vous pouvez donc l'utiliser et l'envoyer avant qu'il soit terminé.

Un pack contient des textes et des polices, rien qui s'exécute. Les succès Steam restent actifs quand une langue est utilisée, tant qu'aucun mod ne l'est.

## Commencer une traduction

1. Copiez le dossier `languages/example` et donnez à la copie le code de votre langue, par exemple `languages/fr`.
2. Remplissez `language.json` : le code (`code`), le nom de la langue dans la langue elle-même (`name` : `Français`), son nom en anglais (`english_name` : `French`), une version (`version`) et les auteurs (`authors`).
3. Traduisez `launcher.json` et `game.json`. Dans l'exemple, ces deux fichiers contiennent tous les textes en anglais :

   - `launcher.json` a une clé à gauche, qui indique où le texte est utilisé, et l'anglais à droite. Écrivez votre traduction à la place de l'anglais : `"common.cancel": "Cancel"` devient `"common.cancel": "Annuler"`.
   - `game.json` a l'anglais à gauche. Écrivez votre traduction entre les guillemets vides à droite.

Ne modifiez pas `languages/example` : c'est votre référence une fois que l'anglais a disparu de votre copie. Si vous utilisez un logiciel de traduction qui gère les fichiers JSON, prenez le `launcher.json` de l'exemple comme source et le vôtre comme cible.

| Fichier | Contenu |
| --- | --- |
| `language.json` | La description du pack. `note` est facultatif : une ligne destinée au joueur, par exemple pour dire ce qui est encore en anglais. |
| `game.json` | Les textes du jeu, et ceux de QuarterMaster dans le jeu : l'anglais, puis votre traduction. |
| `launcher.json` | Les textes du lanceur, classés par clé. |
| `mods/<mod id>.json` | Les textes d'un mod précis (`<mod id>` est l'identifiant du mod), écrits comme dans `game.json`. Un mod peut aussi [fournir les siens](https://gamiseus.github.io/wiki/replacing-art-and-sound/#other-languages-languages) (page en anglais). |
| `fonts/` | Jusqu'à deux fichiers `.ttf` ou `.otf`, pour les lettres absentes de la police du jeu. Chacun doit être accompagné de sa licence, avec le même nom et l'extension `.txt`. |

Un pack qui contient un autre fichier que ceux-là est refusé.

## Les textes du jeu (`game.json`)

```json
{
 "SETTINGS": "PARAMÈTRES",
 "{1#} men lost": "Hommes perdus : {1}",
 "{1} picked up by {2}": "{2} ramasse {1}"
}
```

- Le texte anglais doit rester exactement tel quel. C'est lui qui permet de retrouver le texte du jeu, en entier : une traduction du texte anglais `mine` ne touche jamais `a bounding mine`.
- `{1}`, `{2}` représentent ce que le jeu insère : un nom, une arme, un nombre. `{1#}` est toujours un nombre. Utilisez chacun d'eux dans votre texte, dans l'ordre qui convient à votre phrase. Dans la traduction, `{1#}` s'écrit simplement `{1}`.
- Ce que le jeu insère est traduit aussi, si cela a sa propre entrée.
- Une entrée n'a qu'une traduction, sans formes selon le nombre. Certains textes ont une entrée pour le singulier et une autre pour le pluriel (`{1#} more kill`, `{1#} more kills`). S'il n'y en a qu'une, formulez le texte pour qu'il convienne à tous les nombres, comme dans l'exemple ci-dessus.
- Le jeu affiche certains textes en majuscules. Ils n'ont pas besoin d'une deuxième entrée.
- Un long texte sans entrée à lui, comme une lettre à la famille, est assemblé à partir des entrées de ses lignes ou de ses phrases. Si une seule de ses phrases n'a pas d'entrée, tout le paragraphe reste en anglais.
- `\n` est un retour à la ligne. Placez-le là où la lecture est naturelle : les cadres du jeu ne s'agrandissent pas.
- Les guillemets droits à l'intérieur d'un texte doivent être précédés de `\` : `"magnum ammo": "munitions \"magnum\""`. Sans cela, tout le fichier est illisible. Les guillemets « » n'en ont pas besoin.
- Quand un mot a deux sens dans le jeu, vous pouvez donner une autre traduction pour un endroit précis, désigné par le nom du fichier du jeu qui l'affiche (ici `careerMenu`) :

```json
"FIRE": { "text": "FEU", "in": { "careerMenu": "PUISSANCE DE FEU" } }
```

Quand une mise à jour change un texte anglais, son ancienne traduction n'est plus utilisée et le nouveau texte s'affiche en anglais jusqu'à ce que vous le traduisiez.

## Les textes du lanceur (`launcher.json`)

Ne changez pas :

- Les clés, à gauche de chaque ligne.
- Les variables entre accolades, comme `{name}` ou `{count}`. Gardez-les toutes, à l'endroit qui convient à votre phrase, et n'en ajoutez aucune.
- Les balises `<b>`, `<code>` et `<kbd>`, autour des mêmes mots. Elles affichent du texte en gras, des noms de fichiers et des touches du clavier.
- Les noms de fichiers, de réglages et de code, comme `qm.toml`, `mnb.exe` ou `[sprites]`.

Certains messages changent selon un nombre. En anglais :

```json
"mods.installed_tab.selected": { "one": "{count} mod selected", "other": "{count} mods selected" }
```

En français :

```json
"mods.installed_tab.selected": { "one": "{count} mod sélectionné", "other": "{count} mods sélectionnés" }
```

Certaines langues ont besoin d'autres formes (`zero`, `two`, `few`, `many`) : ajoutez celles que la vôtre utilise, et gardez `other`. Les [règles de pluriel du CLDR](https://www.unicode.org/cldr/charts/latest/supplemental/language_plural_rules.html) (page en anglais) les donnent pour chaque langue. Vous pouvez aussi retirer les formes que votre langue n'utilise pas. Rien d'autre n'est à changer : aucun fichier ne contient de nombre de lignes ou de formes à mettre à jour.

> **Pour le français :** `one` et `other` suffisent. `one` sert pour 0 et pour 1 (« 0 mod sélectionné »), donc gardez `{count}` au lieu d'écrire « 1 » ou « un ». `many` ne sert que pour les millions ronds ; sans lui, c'est `other` qui s'affiche.

Les clés qui commencent par `qm.` sont les messages que QuarterMaster écrit pendant qu'il vérifie les mods et lance le jeu. Il y en a beaucoup, et un bon nombre ne sont vus que par les auteurs de mods. Traduisez ceux que vous voulez. Leurs variables sont numérotées : `{1}`, `{2}`, etc. Quand l'un de ces messages change en anglais, sa clé change aussi et l'ancienne traduction est abandonnée.

## Polices (`fonts/`)

La police du jeu contient les lettres latines, cyrilliques et grecques. Les langues qui en utilisent d'autres, comme le chinois, le japonais ou le coréen, ont besoin d'une police que vous avez le droit de partager ; beaucoup de polices sous licence SIL Open Font License le permettent. Cette police ne fournit que les lettres absentes de celle du jeu. Réduisez votre police aux caractères dont votre langue a besoin : une police chinoise complète dépasse 10 Mo.

L'arabe et l'hébreu ne fonctionnent pas dans le jeu : il ne sait pas écrire de droite à gauche.

## Essayer votre pack

Dans le lanceur, **Settings > Appearance > Language > Add from a file** (Paramètres > Apparence > Langue > Ajouter depuis un fichier) charge votre pack sous forme de `.zip` et l'active. L'ajouter de nouveau remplace la version précédente.

La commande `qm language check <dossier ou zip>` vérifie un pack de la même façon que le lanceur et le jeu. Elle indique chaque texte inutilisable et pourquoi, compte les textes encore en anglais et liste les 20 premiers de chaque fichier, avec le texte anglais. Un texte identique dans votre langue, comme `GitHub`, est compté aussi ; laissez-le tel quel. `qm.exe` est fourni avec QuarterMaster.

## Envoyer votre pack

Quand vous modifiez un pack déjà publié, augmentez `version` dans son `language.json` : sans cela, les joueurs qui l'ont déjà ne reçoivent pas la nouvelle version.

Ouvrez une *pull request* sur GitHub qui ajoute votre dossier à `languages/`. Si vous n'êtes pas à l'aise avec GitHub, ouvrez une *issue* (un ticket) et joignez-y le zip.

Une fois votre pack accepté, les joueurs peuvent choisir la langue à partir de la version suivante de QuarterMaster. Elle est téléchargée à ce moment-là.

## Ce qui reste en anglais

Les journaux (*logs*), les rapports de plantage (*crash reports*), l'écran de plantage et le fichier créé pour un rapport de bug (*bug report*), afin que ceux qui les lisent puissent les comprendre. Le [wiki de modding](https://gamiseus.github.io/wiki/) reste aussi en anglais.
