# 翻译 QuarterMaster 和游戏

*[English version](TRANSLATING.md)*

语言包（*language pack*）可以把 Mud and Blood、QuarterMaster 的启动器（*launcher*）以及 QuarterMaster 在游戏内的界面显示为同一种语言。语言包都放在 [`languages/`](languages/) 里，每种语言一个文件夹，以语言代码命名：`zh-Hans`、`de`、`pt-BR`。语言包里没有的内容会显示英文，所以不必等全部翻译完，就可以使用和提交。

语言包只包含文本和字体，没有任何可执行的内容。使用其他语言时，只要没有启用模组，Steam 成就就保持开启。

> **关于中文：** 简体中文语言包已经有了，就在 `languages/zh-Hans`。想改进它，直接修改那个文件夹里的文件即可，不需要从头开始。下面的步骤适用于新的语言，例如繁体中文（`zh-Hant`）。

## 开始一种新语言

1. 复制 `languages/example` 文件夹，并用你的语言代码给副本命名，例如 `languages/zh-Hant`。
2. 填写 `language.json`：语言代码（`code`）、用该语言本身书写的语言名称（`name`，例如 `繁體中文`）、英文名称（`english_name`，例如 `Chinese (Traditional)`）、版本（`version`）和作者（`authors`）。
3. 翻译 `launcher.json` 和 `game.json`。示例中的这两个文件包含全部英文文本：

   - `launcher.json` 左边是键，说明文本用在哪里，右边是英文。直接用译文替换英文：`"common.cancel": "Cancel"` 改为 `"common.cancel": "取消"`。
   - `game.json` 左边是英文。把译文写在右边的空引号里。

请不要改动 `languages/example`：等你的副本里没有英文了，还要靠它来对照。如果你使用支持 JSON 文件的翻译软件，请把示例里的 `launcher.json` 设为源文件，把你自己的设为目标文件。

| 文件 | 内容 |
| --- | --- |
| `language.json` | 语言包的基本信息。`note` 可以不填：它是给玩家看的一行说明，例如还有哪些内容是英文。 |
| `game.json` | 游戏的文本，以及 QuarterMaster 在游戏内的文本：先是英文，然后是你的译文。 |
| `launcher.json` | 启动器的文本，以键为索引。 |
| `mods/<mod id>.json` | 某个模组的文本（`<mod id>` 是模组的 ID），写法与 `game.json` 相同。模组也可以[自带译文](https://gamiseus.github.io/wiki/replacing-art-and-sound/#other-languages-languages)（英文页面）。 |
| `fonts/` | 最多两个 `.ttf` 或 `.otf` 文件，用来补充游戏字体缺少的字符。每个字体旁边都要放上它的许可证，文件名相同，扩展名为 `.txt`。 |

包含任何其他文件的语言包都会被拒绝。

## 游戏的文本（`game.json`）

```json
{
 "OPTIONS": "选项",
 "{1#} men lost": "损失 {1} 人",
 "{1} picked up by {2}": "{2}拾取了{1}"
}
```

- 英文必须原样保留。程序靠它来查找游戏里的文本，而且是整条匹配：英文文本 `mine` 的译文绝不会影响 `a bounding mine`。
- `{1}`、`{2}` 代表游戏填入的内容：名字、武器或数字。`{1#}` 一定是数字。译文里每一个都要用到，顺序按你的句子需要来定。在译文中，`{1#}` 直接写成 `{1}`。
- 填入的内容如果有自己的条目，也会被翻译。
- 每个条目只有一条译文，没有随数字变化的形式。有些文本的单数和复数各有一个条目（`{1#} more kill` 和 `{1#} more kills`），两条可以用相同的译文。
- 有些文本在游戏里以全大写显示，不需要为它们另外添加条目。
- 没有单独条目的长文本（例如家书）会由其中各行或各句的条目拼接而成。只要有一句没有条目，整段都会保留英文。
- `\n` 是换行符。请在读起来自然的地方换行：游戏里的文本框不会变大。
- 文本里的直引号 `"` 前面要加 `\`：`"magnum ammo": "\"马格南\"弹药"`。不加的话，整个文件都无法读取。弯引号（“ ”）不用加。
- 如果一个词在游戏里有两种意思，可以为某一处单独提供另一种译文，并用显示该文本的游戏文件的名称来标明位置（这里是 `careerMenu`）：

```json
"FIRE": { "text": "开火", "in": { "careerMenu": "火力" } }
```

如果更新改动了某条英文文本，旧的译文就不再使用，新文本会显示英文，直到你把它翻译出来。

## 启动器的文本（`launcher.json`）

以下内容请保持不变：

- 每行左边的键。
- 花括号里的占位符，例如 `{name}` 或 `{count}`。每一个都要保留，位置按句子需要来放，不要添加新的。
- `<b>`、`<code>` 和 `<kbd>` 标记，仍然包住相同的词。它们分别显示为粗体、文件名和按键。
- 文件、设置和代码的名称，例如 `qm.toml`、`mnb.exe` 或 `[sprites]`。

有些消息会随数字变化。英文是：

```json
"mods.installed_tab.selected": { "one": "{count} mod selected", "other": "{count} mods selected" }
```

中文是：

```json
"mods.installed_tab.selected": { "other": "已选择 {count} 个模组" }
```

有些语言需要其他形式（`zero`、`two`、`few`、`many`）：请添加你的语言会用到的形式，并保留 `other`。[CLDR 复数规则](https://www.unicode.org/cldr/charts/latest/supplemental/language_plural_rules.html)（英文页面）列出了每种语言的形式。你的语言用不到的形式也可以删掉。除此之外什么都不用改：没有任何文件记录行数或形式的数量。

> **关于中文：** 只需要 `other`，可以删掉 `one`。

以 `qm.` 开头的键，是 QuarterMaster 在检查模组和运行游戏时输出的消息。这类消息很多，其中不少只有模组作者才会看到。挑你想翻译的翻译即可。它们的占位符用编号表示：`{1}`、`{2}` 等。这类消息的英文一旦改动，键也会随之改变，旧的译文就会作废。

## 字体（`fonts/`）

游戏字体包含拉丁字母、西里尔字母和希腊字母。使用其他文字的语言，例如中文、日文或韩文，需要一个你有权分发的字体；许多采用 SIL Open Font License 的字体都可以。游戏只会从中取用自带字体缺少的字符。请把字体精简到你的语言所需的字符：完整的中文字体超过 10 MB。

> **关于中文：** `languages/zh-Hans/fonts` 里的字体只包含常用的简体汉字。繁体中文需要另外准备字体。

阿拉伯文和希伯来文在游戏里无法使用：游戏不支持从右向左显示文字。

## 试用语言包

在启动器中，通过 **Settings > Appearance > Language > Add from a file**（中文界面：设置 > 外观 > 语言 > 从文件添加）可以加载 `.zip` 格式的语言包，并立即切换到该语言。再次添加会替换原来的语言包。

`qm language check <文件夹或 zip>` 会按照启动器和游戏的方式检查语言包。它会列出每条无法使用的文本及原因，统计还有多少内容是英文，并列出每个文件的前 20 条及其英文原文。译文与英文相同的文本，例如 `GitHub`，也会被计入，保持原样即可。`qm.exe` 随 QuarterMaster 一起提供。

## 提交语言包

修改已经发布的语言包时，请提高其 `language.json` 中的 `version`：只有这样，已经安装它的玩家才会收到新版本。

在 GitHub 上提交一个 *pull request*，把你的文件夹添加到 `languages/`。如果你不熟悉 GitHub，可以新建一个 *issue*，并附上 zip 文件。

语言包被收录后，从 QuarterMaster 的下一个版本起，玩家就可以选择这种语言。选择时会自动下载。

## 保留英文的内容

日志（*logs*）、崩溃报告（*crash reports*）、崩溃画面，以及为错误报告（*bug report*）生成的文件都保留英文，这样查看它们的人才能看懂。[模组制作 wiki](https://gamiseus.github.io/wiki/) 也保留英文。
