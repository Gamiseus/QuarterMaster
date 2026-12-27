# Como traduzir o QuarterMaster e o jogo

*[English version](TRANSLATING.md)*

Um pacote de idioma (*language pack*) mostra em um mesmo idioma o Mud and Blood, o launcher do QuarterMaster e as telas do QuarterMaster dentro do jogo. Os pacotes ficam em [`languages/`](languages/), uma pasta por idioma, com o código do idioma como nome: `zh-Hans`, `de`, `pt-BR`. Para o português do Brasil, é `pt-BR`. O que faltar em um pacote aparece em inglês, então você pode usá-lo e enviá-lo antes de terminar.

Um pacote contém textos e fontes, nada que seja executado. As conquistas do Steam continuam ativas quando um pacote de idioma está em uso, desde que nenhum mod esteja ativo.

## Começando um pacote de idioma

1. Copie a pasta `languages/example` e dê à cópia o código do seu idioma, por exemplo `languages/pt-BR`.
2. Preencha o `language.json`: o código (`code`), o nome do idioma no próprio idioma (`name`: `Português (Brasil)`), o nome em inglês (`english_name`: `Portuguese (Brazil)`), uma versão (`version`) e quem fez o pacote (`authors`).
3. Traduza o `launcher.json` e o `game.json`. No exemplo, os dois arquivos trazem todos os textos em inglês:

   - O `launcher.json` tem à esquerda uma chave, que diz onde o texto é usado, e à direita o inglês. Escreva sua tradução no lugar do inglês: `"common.cancel": "Cancel"` vira `"common.cancel": "Cancelar"`.
   - O `game.json` tem o inglês à esquerda. Escreva sua tradução entre as aspas vazias à direita.

Não altere a pasta `languages/example`: ela será sua referência quando o inglês não estiver mais na sua cópia. Se você usa um programa de tradução que trabalha com arquivos JSON, use o `launcher.json` do exemplo como origem e o seu como destino.

| Arquivo | Conteúdo |
| --- | --- |
| `language.json` | Os dados do pacote. `note` é opcional: uma linha para o jogador, por exemplo sobre o que ainda está em inglês. |
| `game.json` | Os textos do jogo e os do QuarterMaster dentro do jogo: o inglês e depois sua tradução. |
| `launcher.json` | Os textos do launcher, por chave. |
| `mods/<mod id>.json` | Os textos de um mod específico (`<mod id>` é o identificador do mod), escritos como no `game.json`. Um mod também pode [trazer os próprios textos](https://gamiseus.github.io/wiki/replacing-art-and-sound/#other-languages-languages) (página em inglês). |
| `fonts/` | Até dois arquivos `.ttf` ou `.otf`, para as letras que faltam na fonte do jogo. Cada um precisa ter ao lado a sua licença, com o mesmo nome e a extensão `.txt`. |

Um pacote com qualquer outro arquivo é recusado.

## Os textos do jogo (`game.json`)

```json
{
 "OPTIONS": "OPÇÕES",
 "{1#} men lost": "Homens perdidos: {1}",
 "{1} picked up by {2}": "{2} pegou {1}"
}
```

- O inglês tem que ficar exatamente como está. É por ele que o texto do jogo é encontrado, sempre inteiro: uma tradução do texto inglês `mine` nunca afeta `a bounding mine`.
- `{1}`, `{2}` representam o que o jogo insere: um nome, uma arma, um número. `{1#}` é sempre um número. Use todos eles no seu texto, na ordem que a frase pedir. Na tradução, `{1#}` é escrito simplesmente como `{1}`.
- O que é inserido também é traduzido, se tiver sua própria entrada.
- Uma entrada tem uma só tradução, sem formas para números diferentes. Alguns textos têm uma entrada para o singular e outra para o plural (`{1#} more kill`, `{1#} more kills`). Se houver só uma, escreva o texto de modo que sirva para qualquer número, como no exemplo acima.
- O jogo mostra alguns textos em maiúsculas. Você não precisa de uma segunda entrada para eles.
- Um texto longo sem entrada própria, como uma carta para casa, é montado com as entradas das suas linhas ou das suas frases. Se uma das frases não tiver entrada, o parágrafo inteiro fica em inglês.
- `\n` é uma quebra de linha. Coloque-a onde a leitura ficar natural: as caixas do jogo não aumentam.
- Aspas retas dentro de um texto precisam de uma `\` antes: `"magnum ammo": "munição \"magnum\""`. Sem ela, o arquivo inteiro não pode ser lido. Aspas curvas (“ ”) não precisam.
- Quando uma palavra tem dois sentidos no jogo, você pode dar outra tradução para um lugar específico, indicado pelo nome do arquivo do jogo que a mostra (aqui, `careerMenu`):

```json
"FIRE": { "text": "FOGO", "in": { "careerMenu": "PODER DE FOGO" } }
```

Quando uma atualização muda um texto em inglês, a tradução antiga deixa de ser usada e o texto novo aparece em inglês até você traduzi-lo.

## Os textos do launcher (`launcher.json`)

Não mude:

- As chaves, à esquerda de cada linha.
- Os marcadores entre chaves `{ }`, como `{name}` ou `{count}`. Mantenha todos, onde a sua frase precisar, e não acrescente nenhum.
- As tags `<b>`, `<code>` e `<kbd>`, em volta das mesmas palavras. Elas mostram texto em negrito, nomes de arquivos e teclas.
- Os nomes de arquivos, configurações e código, como `qm.toml`, `mnb.exe` ou `[sprites]`.

Algumas mensagens mudam conforme um número. Em inglês:

```json
"mods.installed_tab.selected": { "one": "{count} mod selected", "other": "{count} mods selected" }
```

Em português:

```json
"mods.installed_tab.selected": { "one": "{count} mod selecionado", "other": "{count} mods selecionados" }
```

Alguns idiomas precisam de outras formas (`zero`, `two`, `few`, `many`): acrescente as que o seu usa e mantenha `other`. As [regras de plural do CLDR](https://www.unicode.org/cldr/charts/latest/supplemental/language_plural_rules.html) (página em inglês) listam as formas de cada idioma. Você também pode tirar as formas que o seu idioma não usa. Não é preciso mudar mais nada: nenhum arquivo guarda uma contagem de linhas ou formas.

> **Para o português do Brasil:** `one` e `other` bastam. `one` vale para 0 e para 1 (“0 mod selecionado”), então mantenha `{count}` em vez de escrever “1” ou “um”. `many` só serve para milhões exatos; sem ele, aparece `other`.

As chaves que começam com `qm.` são as mensagens que o QuarterMaster escreve enquanto verifica os mods e executa o jogo. São muitas, e boa parte só é vista por autores de mods. Traduza as que quiser. Os marcadores delas são numerados: `{1}`, `{2}` etc. Quando uma dessas mensagens muda em inglês, a chave também muda e a tradução antiga é descartada.

## Fontes (`fonts/`)

A fonte do jogo tem letras latinas, cirílicas e gregas. Idiomas que usam outras, como chinês, japonês ou coreano, precisam de uma fonte que você possa compartilhar; muitas das que usam a licença SIL Open Font License permitem isso. Dessa fonte são usadas só as letras que faltam na do jogo. Reduza a sua fonte aos caracteres de que o seu idioma precisa: uma fonte chinesa completa passa de 10 MB.

Árabe e hebraico não funcionam no jogo: ele não consegue escrever da direita para a esquerda.

## Testando o pacote

No launcher, **Settings > Appearance > Language > Add from a file** (Configurações > Aparência > Idioma > Adicionar de um arquivo) carrega seu pacote em `.zip` e já o ativa. Se você adicionar o pacote de novo, ele substitui o anterior.

`qm language check <pasta ou zip>` verifica um pacote do mesmo jeito que o launcher e o jogo. O comando aponta cada texto que não pode ser usado e o motivo, conta os textos que ainda estão em inglês e lista os 20 primeiros de cada arquivo, com o texto em inglês. Um texto que é igual no seu idioma, como `GitHub`, também entra na conta; deixe como está. O `qm.exe` vem com o QuarterMaster.

## Enviando o pacote

Quando mudar um pacote que já foi publicado, aumente a `version` no `language.json` dele: só assim os jogadores que já o têm recebem o novo.

Abra no GitHub um *pull request* que adicione sua pasta a `languages/`. Se você não tem prática com o GitHub, abra uma *issue* e anexe o zip.

Depois que o seu pacote for aceito, os jogadores poderão escolher o idioma a partir da próxima versão do QuarterMaster. O download é feito quando eles o escolhem.

## O que continua em inglês

Os registros (*logs*), os relatórios de falha (*crash reports*), a tela de falha e o arquivo criado para relatar um bug (*bug report*), para que quem for ler consiga entender. A [wiki de modding](https://gamiseus.github.io/wiki/) também continua em inglês.
