<script lang="ts">
  // Things of one kind side by side: their plain values in columns, the mod's strong and the
  // game's faint, typed into like a spreadsheet. With several rows picked a value goes into all.
  import { tick, untrack } from "svelte";
  import { t } from "../../lib/i18n.svelte";
  import { call } from "../../lib/api";
  import { commands, type ThingKind } from "../../lib/bindings";
  import { IconChevronDown } from "../../components/icons";
  import { Button, Combo, ConfirmDialog, LazyRows, Menu, Select, type ComboItem, type MenuItem } from "../../components/ui";
  import type { Json } from "../../lib/engine/mapedit";
  import { offersFor, readOffers } from "../../lib/engine/offers";
  import { columnsOf, editsFor, gamesText, linesFor, mineText, sorted, startColumns, TABLE_KINDS, type CellEdit, type Column, type Line } from "../../lib/engine/table";
  import { isTable, words, type Row, unsided } from "../../lib/engine/things";
  import { engine } from "../../lib/stores/engine.svelte";
  import { layout } from "../../lib/stores/layout.svelte";
  import { detailOf, kindLabel, outline } from "../../lib/stores/outline.svelte";
  import { toasts } from "../../lib/stores/toasts.svelte";
  import ToolHelp from "./ToolHelp.svelte";

  let filter = $state("");
  /** Only the rows and columns the mod sets something in. */
  let changedOnly = $state(false);
  let sort = $state<{ key: string; down: boolean } | null>(null);
  /** The cell the keys are on; `null` for the column is the name. */
  let at = $state<{ row: string; column: string | null } | null>(null);
  let picked = $state.raw<ReadonlySet<string>>(new Set());
  let editing = $state<{ text: string; whole: boolean } | null>(null);
  let texts = $state.raw<Record<string, Json | undefined>>({});
  /** Typed and written, until the files are read again. */
  let typed = $state.raw<Record<string, string>>({});
  let box = $state<HTMLElement | null>(null);
  let menuAt = $state<DOMRect | null>(null);
  let deleting = $state<Row[] | null>(null);

  const kinds = $derived(TABLE_KINDS.filter((k) => (outline.mine.get(k) ?? []).some(isTable) || outline.game[k === "soldier" ? "soldier_numbers" : k]));
  const kind = $derived<ThingKind>(layout.table && kinds.includes(layout.table) ? layout.table : (kinds[0] ?? "weapon"));
  /** The rows' order as first shown: one that is changed stays where it is. */
  let order: { of: string; keys: string[] } = { of: "", keys: [] };
  const rows = $derived.by(() => {
    const now = outline.rows(kind).filter((r) => r.things.length === 0 || isTable(r));
    const of = `${kind} ${outline.withGame}`;
    if (order.of === of) {
      const was = new Map(order.keys.map((x, i) => [x, i]));
      // The game's "soldier:grunt@allied" is "soldier:grunt" once the mod changes it.
      const bare = new Map(order.keys.map((x, i): [string, number] => [unsided(x), i]).reverse());
      const place = (r: Row) => was.get(r.key) ?? (r.things.length === 0 ? Infinity : (bare.get(`${kind}:${r.replaces ?? r.id}`) ?? -1));
      now.sort((a, b) => (place(a) === place(b) ? 0 : place(a) - place(b)));
    }
    order = { of, keys: now.map((r) => r.key) };
    return now;
  });

  $effect(() => {
    const k = kind;
    untrack(() => void outline.readGame(k));
  });

  // The files these things are in, as they are typed.
  let seq = 0;
  $effect(() => {
    void outline.rev;
    const files = [...new Set(rows.flatMap((r) => r.things.map((x) => x.file)))].filter((f) => f.endsWith(".toml"));
    const n = ++seq;
    void Promise.all(
      files.map(async (f) => {
        const text = await engine.peek(f);
        const values = text === null ? undefined : ((await call(commands.engineFieldValues(text, []), { expect: ["invalid_input"] }).catch(() => undefined)) as Json | undefined);
        // A file in the middle of being typed keeps what it had.
        return [f, values ?? untrack(() => texts[f])] as const;
      }),
    ).then((all) => {
      if (n !== seq) return;
      texts = Object.fromEntries(all);
      typed = {};
    });
  });

  const lines = $derived(outline.data ? linesFor(rows, { outline: outline.data, game: outline.game }, texts) : []);
  const all = $derived(columnsOf(lines));
  const start = $derived(startColumns(all, lines));
  const chosen = $derived(layout.columns[kind] ?? {});
  const columns = $derived(changedOnly ? all.filter((c) => lines.some((l) => mineText(l, c) !== "")) : all.filter((c) => chosen[c.id] ?? start.has(c.id)));
  const q = $derived(filter.trim().toLowerCase());
  const shown = $derived.by(() => {
    const some = changedOnly ? lines.filter((l) => l.row.things.length > 0 && columns.some((c) => mine(l, c) !== "")) : lines;
    const found = q ? some.filter((l) => [l.row.label, l.row.id, l.row.replaces ?? ""].some((x) => x.toLowerCase().includes(q))) : some;
    const by = sort && sort.key !== "" ? all.find((c) => c.id === sort?.key) : null;
    if (by) return sorted(found, by, sort?.down ?? false);
    return sort ? [...found].sort((a, b) => (sort?.down ? -1 : 1) * a.row.label.localeCompare(b.row.label)) : found;
  });
  const chosenLines = $derived(shown.filter((l) => picked.has(l.row.key)));

  const isYes = (c: Column) => c.field.kind === "bool" || c.key === "rgCapable";
  const listed = (c: Column) => !isYes(c) && (c.field.kind === "enum" || !!c.field.options?.length);
  /** Words read from the left, numbers stand under one another from the right. */
  const isText = (c: Column) => listed(c) || (!c.number && c.field.kind !== "number" && c.field.kind !== "integer" && !isYes(c));
  const widths = $derived(columns.map((c) => (!isText(c) ? (c.label.length > 18 ? 8.5 : 6.4) : listed(c) ? 8 : 11)));
  /** The Outline has the switch as well, when it is on screen. */
  const outlineShown = $derived(layout.showLeft && layout.tab === "outline");

  const idOf = (l: Line, c: Column) => `${l.row.key}|${c.id}`;
  const mine = (l: Line, c: Column) => typed[idOf(l, c)] ?? mineText(l, c);
  const reads = (c: Column, s: string) => (listed(c) ? words(s) : isYes(c) ? (s === "true" || s === "1" ? t("modengine.maps_editor.yes") : s === "false" || s === "0" ? t("modengine.maps_editor.no") : s) : s);

  function offers(c: Column): ComboItem[] {
    if (isYes(c)) return [{ value: c.number ? "1" : "yes", label: t("modengine.maps_editor.yes") }, { value: c.number ? "0" : "no", label: t("modengine.maps_editor.no") }];
    const list = c.number ? [] : offersFor(c.field, lines[0]?.part.table ?? "");
    return list.length > 0 ? list : (c.field.options ?? []).map((value) => ({ value, label: words(value) }));
  }

  /** Yes and no in the program's language, as a cell shows and copies them, are what the file has for them. */
  function asWritten(e: CellEdit): CellEdit {
    if (!isYes(e.column)) return e;
    const s = e.text.trim().toLowerCase();
    const yes = [t("modengine.maps_editor.yes").toLowerCase(), "yes", "true", "1"].includes(s);
    const no = [t("modengine.maps_editor.no").toLowerCase(), "no", "false", "0"].includes(s);
    return yes || no ? { ...e, text: e.column.number ? (yes ? "1" : "0") : yes ? "yes" : "no" } : e;
  }

  /** Writes cells, all as one step. */
  function put(given: CellEdit[]) {
    const cells = given.map(asWritten);
    const good = cells.flatMap((e) => {
      const edits = editsFor(e);
      return edits ? [{ e, w: { part: e.line.part, edits } }] : [];
    });
    if (good.length < cells.filter((e) => e.line.has.has(e.column.id)).length) toasts.info(t("modengine.table.not_read", { text: cells[0].text }));
    if (good.length === 0) return;
    typed = { ...typed, ...Object.fromEntries(good.map(({ e }) => [idOf(e.line, e.column), e.text.trim()])) };
    outline.write(good.map((g) => g.w)).catch(() => (typed = {}));
  }

  /** The rows a cell's edit goes to: all that are picked, when it is in one of them. */
  const group = (l: Line) => (picked.has(l.row.key) && chosenLines.length > 1 ? chosenLines : [l]);

  function focusCell() {
    void tick().then(() => {
      const el = box?.querySelector<HTMLElement>('[tabindex="0"]');
      el?.focus({ preventScroll: true });
      el?.scrollIntoView({ block: "nearest", inline: "nearest" });
    });
  }

  function select(l: Line, column: string | null, e: { shiftKey: boolean; ctrlKey: boolean; metaKey: boolean } | null) {
    const from = shown.findIndex((x) => x.row.key === at?.row);
    const to = shown.indexOf(l);
    if (e?.shiftKey && from >= 0) picked = new Set([...picked, ...shown.slice(Math.min(from, to), Math.max(from, to) + 1).map((x) => x.row.key)]);
    else if (e && (e.ctrlKey || e.metaKey)) {
      const next = new Set(picked);
      if (!next.delete(l.row.key)) next.add(l.row.key);
      picked = next;
    } else if (!picked.has(l.row.key) || column === null) picked = new Set([l.row.key]);
    at = { row: l.row.key, column };
    editing = null;
    outline.pick(l.row);
  }

  function edit(l: Line, c: Column, text: string | null) {
    if (!l.has.has(c.id) || mine(l, c) === "...") return;
    if (!c.number) readOffers(c.field, l.part.table);
    editing = { text: text ?? mine(l, c), whole: text === null };
  }

  /** Ends the typing. Enter on a text left as it is puts it into the other picked rows as well. */
  function commit(text: string, move: "down" | "right" | "left" | null, entered = move === "down") {
    const l = shown.find((x) => x.row.key === at?.row);
    const c = columns.find((x) => x.id === at?.column);
    if (!editing || !l || !c) return;
    editing = null;
    const many = group(l).length > 1;
    if (text.trim() !== mine(l, c) || (entered && many)) put(group(l).map((line) => ({ line, column: c, text })));
    // Several picked rows stay picked, for the next value.
    if (move === "down" && many) focusCell();
    else if (move === "down") go(1, 0, false);
    else if (move) go(0, move === "right" ? 1 : -1, false);
    // Left with a click elsewhere, the keys are there now.
    else if (box?.contains(document.activeElement)) focusCell();
  }

  /** Moves the cell; with Shift the rows on the way are picked. */
  function go(down: number, right: number, more: boolean) {
    const r = shown.findIndex((x) => x.row.key === at?.row);
    const l = shown[Math.max(0, Math.min(shown.length - 1, r + down))];
    if (!l) return;
    const c = Math.max(-1, Math.min(columns.length - 1, columns.findIndex((x) => x.id === at?.column) + right));
    if (down !== 0) {
      picked = more ? new Set([...picked, l.row.key]) : new Set([l.row.key]);
      outline.pick(l.row);
    }
    at = { row: l.row.key, column: columns[c]?.id ?? null };
    focusCell();
  }

  const cell = (l: Line, c: Column) => mine(l, c) || gamesText(l, c, true);

  function copy() {
    const c = columns.find((x) => x.id === at?.column);
    const from = chosenLines.length > 1 ? chosenLines : shown.filter((l) => l.row.key === at?.row);
    void navigator.clipboard.writeText(from.map((l) => (c ? cell(l, c) : l.row.id)).join("\n"));
  }

  /** The whole table as shown, for a spreadsheet. */
  function copyAll() {
    const head = [t("modengine.table.name"), t("modengine.outline.id"), ...columns.map((c) => c.label)];
    void navigator.clipboard.writeText([head, ...shown.map((l) => [l.row.label, l.row.id, ...columns.map((c) => cell(l, c))])].map((r) => r.map((x) => x.replace(/[\t\n]+/g, " ")).join("\t")).join("\n"));
    toasts.info(t("modengine.table.copied", { count: shown.length }));
  }

  /** From the menu: where the window may not read the clipboard, the keys still can. */
  async function pasteFromMenu() {
    const text = await navigator.clipboard.readText().catch(() => null);
    if (text === null) toasts.info(t("modengine.common.press_paste"));
    else paste(text);
  }

  function paste(from: string) {
    const text = from.replace(/\r/g, "").replace(/\n$/, "");
    const r = shown.findIndex((x) => x.row.key === at?.row);
    const c = columns.findIndex((x) => x.id === at?.column);
    if (text === "" || r < 0 || c < 0) return;
    const block = text.split("\n").map((l) => l.split("\t"));
    if (block.length === 1 && block[0].length === 1) return put(group(shown[r]).map((line) => ({ line, column: columns[c], text })));
    const into = chosenLines.length > 1 ? chosenLines : shown.slice(r);
    put(block.flatMap((cells, i) => cells.flatMap((x, j) => (into[i] && columns[c + j] ? [{ line: into[i], column: columns[c + j], text: x }] : []))));
  }

  function takeKeys(el: HTMLInputElement) {
    el.focus();
    if (untrack(() => editing?.whole)) el.select();
  }

  function clear() {
    const l = shown.find((x) => x.row.key === at?.row);
    const c = columns.find((x) => x.id === at?.column);
    if (l && c) put(group(l).map((line) => ({ line, column: c, text: "" })));
  }

  /** The first picked row's value into the rows below it. */
  function fill() {
    const c = columns.find((x) => x.id === at?.column);
    const [from, ...into] = chosenLines;
    if (c && into.length > 0) put(into.map((line) => ({ line, column: c, text: cell(from, c) })));
  }

  function onkeydown(e: KeyboardEvent) {
    if (editing || !at) return;
    const l = shown.find((x) => x.row.key === at?.row);
    const c = columns.find((x) => x.id === at?.column);
    const mod = e.ctrlKey || e.metaKey;
    const k = e.key.toLowerCase();
    if (e.key === "ArrowDown") go(1, 0, e.shiftKey);
    else if (e.key === "ArrowUp") go(-1, 0, e.shiftKey);
    else if (e.key === "ArrowRight") go(0, 1, false);
    else if (e.key === "ArrowLeft") go(0, -1, false);
    else if (e.key === "PageDown") go(15, 0, e.shiftKey);
    else if (e.key === "PageUp") go(-15, 0, e.shiftKey);
    else if (e.key === "Home") go(mod ? -shown.length : 0, -columns.length, false);
    else if (e.key === "End") go(mod ? shown.length : 0, columns.length, false);
    else if (mod && k === "a") picked = new Set(shown.map((x) => x.row.key));
    else if (mod && k === "c") copy();
    else if (mod && k === "d") fill();
    else if (e.key === "Escape" && picked.size > 1) picked = new Set([at.row]);
    else if (e.key === "Delete" || e.key === "Backspace") c ? clear() : e.key === "Delete" && remove();
    else if (l && (e.key === "Enter" || e.key === "F2")) c ? edit(l, c, null) : void outline.show(l.row).catch(() => {});
    else if (l && c && !mod && !e.altKey && e.key.length === 1 && e.key !== " ") edit(l, c, e.key);
    else return;
    e.preventDefault();
    e.stopPropagation();
  }

  function context(e: MouseEvent, l: Line, column: string | null) {
    e.preventDefault();
    if (!picked.has(l.row.key)) select(l, column, null);
    else at = { row: l.row.key, column };
    menuAt = new DOMRect(e.clientX, e.clientY, 0, 0);
  }

  function remove() {
    const gone = chosenLines.map((l) => l.row).filter((r) => r.things.length > 0);
    if (gone.length > 0) deleting = gone;
  }

  const items = $derived.by((): MenuItem[] => {
    const l = shown.find((x) => x.row.key === at?.row);
    if (!l) return [];
    const own = chosenLines.filter((x) => x.row.things.length > 0).length;
    return [
      { label: t("modengine.outline.go_to_lines"), disabled: l.row.things.length === 0, onselect: () => void outline.lines(l.row).catch(() => {}) },
      { label: t("modengine.outline.copy_values"), separatorBefore: true, onselect: () => void outline.copyValues(l.row).catch(() => {}) },
      { label: outline.copied ? t("modengine.outline.paste_values_of", { name: outline.copied.of }) : t("modengine.outline.paste_values"), disabled: !outline.fits(l.row), onselect: () => void outline.pasteValues(chosenLines.map((x) => x.row)).catch(() => {}) },
      { label: t("modengine.table.copy_cell"), shortcut: "Ctrl+C", separatorBefore: true, onselect: copy },
      { label: t("modengine.table.paste_cell"), shortcut: "Ctrl+V", disabled: at?.column === null, onselect: () => void pasteFromMenu() },
      { label: t("modengine.table.fill"), shortcut: "Ctrl+D", disabled: at?.column === null || chosenLines.length < 2, onselect: fill },
      { label: t("modengine.table.clear"), shortcut: "Del", disabled: at?.column === null, onselect: clear },
      { label: t("modengine.table.take_out", { count: own }), danger: true, separatorBefore: true, disabled: own === 0, onselect: remove },
    ];
  });

  function setColumn(key: string) {
    layout.columns = { ...layout.columns, [kind]: { ...chosen, [key]: !(chosen[key] ?? start.has(key)) } };
  }

  // The cell goes along with what is picked elsewhere, and there is always one.
  $effect(() => {
    const now = shown.find((l) => l.row.key === outline.picked);
    untrack(() => {
      const there = shown.some((l) => l.row.key === at?.row);
      if (now ? now.row.key === at?.row : there || shown.length === 0) return;
      at = { row: (now ?? shown[0]).row.key, column: columns.some((c) => c.id === at?.column) ? (at?.column ?? null) : (columns[0]?.id ?? null) };
      if (now) picked = new Set([now.row.key]);
      // The Inspector shows something of this table, not what was picked in another view.
      else if (!q && outline.picked?.split(":")[0] !== kind) outline.pick(shown[0].row);
      void tick().then(() => box?.querySelector('[tabindex="0"]')?.scrollIntoView({ block: "nearest" }));
    });
  });
</script>

{#snippet field(l: Line, c: Column)}
  {@const list = offers(c)}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    class="edit"
    onkeydowncapture={(e) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        editing = null;
        focusCell();
      } else if (e.key === "Tab" || (e.key === "Enter" && list.length === 0)) {
        e.preventDefault();
        e.stopPropagation();
        commit((e.target as HTMLInputElement).value, e.key === "Tab" ? (e.shiftKey ? "left" : "right") : "down");
        // The list took Enter for itself, and nothing changed.
      } else if (e.key === "Enter") setTimeout(() => editing && ((editing = null), focusCell()));
    }}
  >
    {#if list.length > 0}
      <Combo label={c.label} placeholder={gamesText(l, c)} value={mine(l, c)} items={list} many={c.field.kind === "strings" || c.field.kind === "kinds"} start={editing?.whole ? true : editing?.text} onchange={(s) => commit(s, null)} />
    {:else}
      <input type="text" aria-label={`${l.row.label}: ${c.label}`} placeholder={gamesText(l, c)} value={editing?.text} spellcheck="false" onblur={(e) => editing && commit(e.currentTarget.value, null)} {@attach takeKeys} />
    {/if}
  </div>
{/snippet}

<section class="qm-tool" aria-label={t("modengine.table.table")}>
  <div class="qm-tool-bar" role="toolbar" aria-label={t("modengine.table.table")}>
    <div class="kind">
      <Select label={t("modengine.table.kind")} hideLabel items={kinds.map((k) => ({ value: k, label: kindLabel(k) }))} bind:value={() => kind, (v) => ((layout.table = (v as ThingKind) ?? "weapon"), (picked = new Set()), (sort = null), (at = null))} />
    </div>
    <input class="qm-field" type="search" placeholder={t("modengine.outline.filter")} aria-label={t("modengine.outline.filter")} bind:value={filter} onkeydown={(e) => (e.key === "ArrowDown" || e.key === "Enter") && (e.preventDefault(), focusCell())} />
    {#if !outlineShown}
      <div class="qm-segments" role="group" aria-label={t("modengine.outline.which")}>
        <button type="button" aria-pressed={!outline.withGame} onclick={() => (outline.withGame = false)}>{t("modengine.outline.in_this_mod")}</button>
        <button type="button" aria-pressed={outline.withGame} onclick={() => (outline.withGame = true)}>{t("modengine.outline.the_games_too")}</button>
      </div>
    {/if}
    <label class="only"><input type="checkbox" class="qm-check" bind:checked={changedOnly} /> {t("modengine.inspector.changed_only")}</label>
    <Menu label={t("modengine.table.columns")} keepOpen items={all.map((c) => ({ label: c.label, checked: chosen[c.id] ?? start.has(c.id), onselect: () => setColumn(c.id) }))}>
      {#snippet trigger({ props })}
        <Button {...props} disabled={changedOnly} size="sm" variant="ghost">{t("modengine.table.columns")} <IconChevronDown /></Button>
      {/snippet}
    </Menu>
    <Button size="sm" variant="ghost" title={t("modengine.table.copy_all_title")} disabled={shown.length === 0} onclick={copyAll}>{t("modengine.table.copy_all")}</Button>
    <span class="count" role="status">{chosenLines.length > 1 ? t("modengine.table.picked", { count: chosenLines.length }) : t("modengine.table.rows", { count: shown.length })}</span>
  </div>

  {#if shown.length === 0}
    <div class="none">
      <p>{q ? t("modengine.outline.nothing_found") : t("modengine.table.none", { kind: kindLabel(kind) })}</p>
      {#if q}<Button size="sm" onclick={() => (filter = "")}>{t("modengine.outline.clear_filter")}</Button>{/if}
      {#if changedOnly}<Button size="sm" onclick={() => (changedOnly = false)}>{t("modengine.table.all_rows")}</Button>{/if}
      {#if !outline.withGame}<Button size="sm" onclick={() => (outline.withGame = true)}>{q ? t("modengine.outline.look_in_the_games") : t("modengine.outline.show_the_games")}</Button>{/if}
    </div>
  {:else}
    <!-- svelte-ignore a11y_interactive_supports_focus -->
    <div class="grid" role="grid" aria-multiselectable="true" aria-rowcount={shown.length + 1} aria-label={kindLabel(kind)} bind:this={box} {onkeydown} onpaste={(e) => { if (editing) return; e.preventDefault(); paste(e.clipboardData?.getData("text/plain") ?? ""); }} style:--widths={widths.map((w) => `${w}em`).join(" ")} style:--wide={`${widths.reduce((a, w) => a + w, 0)}em`}>
      <div class="line heads" role="row">
        {#snippet head(key: string, label: string, hover: string)}
          {@const on = sort?.key === key}
          <button type="button" role="columnheader" aria-sort={on ? (sort?.down ? "descending" : "ascending") : "none"} title={hover} onclick={() => (sort = !on ? { key, down: key !== "" } : sort?.down === (key !== "") ? { key, down: key === "" } : null)}>
            <span>{label}</span>{#if on}<span class={["way", { up: !sort?.down }]}><IconChevronDown /></span>{/if}
          </button>
        {/snippet}
        {@render head("", t("modengine.table.name"), t("modengine.table.name"))}
        {#each columns as c (c.id)}{@render head(c.id, c.label, `${c.label} (${c.key})`)}{/each}
      </div>
      {#snippet line(l: Line)}
        {@const on = at?.row === l.row.key}
        {@const beside = detailOf(l.row)}
        <div class={["line", { picked: picked.has(l.row.key), games: l.row.things.length === 0 }]} role="row" aria-selected={picked.has(l.row.key)}>
          <!-- svelte-ignore a11y_click_events_have_key_events -->
          <div class={["cell", "who", { on: on && at?.column === null }]} role="rowheader" tabindex={on && at?.column === null ? 0 : -1} title={[l.row.label, l.row.id === l.row.label ? "" : l.row.id, beside].filter(Boolean).join(", ")} onclick={(e) => select(l, null, e)} ondblclick={() => void outline.show(l.row).catch(() => {})} oncontextmenu={(e) => context(e, l, null)}><span class="name">{l.row.label}</span>{#if beside}<span class="beside">{beside}</span>{/if}</div>
          {#each columns as c (c.id)}
            {@const here = on && at?.column === c.id}
            {@const own = mine(l, c)}
            {@const has = l.has.has(c.id)}
            {@const text = reads(c, own || gamesText(l, c))}
            {#if here && editing}
              <div class="cell on" role="gridcell">{@render field(l, c)}</div>
            {:else}
              <!-- svelte-ignore a11y_click_events_have_key_events -->
              <div class={["cell", { on: here, own: own !== "", no: !has, text: isText(c) }]} role="gridcell" aria-disabled={has ? undefined : "true"} tabindex={here ? 0 : -1} title={own ? t("modengine.table.game_has", { value: `${text}`, game: gamesText(l, c) || "-" }) : text} onclick={(e) => select(l, c.id, e)} ondblclick={() => edit(l, c, null)} oncontextmenu={(e) => context(e, l, c.id)}>{text}</div>
            {/if}
          {/each}
        </div>
      {/snippet}
      <LazyRows items={shown} key={(l) => l.row.key} row={line} within={box} height="var(--qm-row-h)" keep={[shown.findIndex((l) => l.row.key === at?.row)]} />
    </div>
  {/if}
  <ToolHelp text={t("modengine.table.how")} />
</section>

<Menu bind:open={() => menuAt !== null, (v) => !v && (menuAt = null)} anchor={menuAt ? { getBoundingClientRect: () => menuAt ?? new DOMRect() } : null} label={t("modengine.table.table")} {items} onclosed={() => focusCell()} />

<ConfirmDialog
  bind:open={() => deleting !== null, (v) => !v && (deleting = null)}
  title={t("modengine.table.take_out_title", { count: deleting?.length ?? 0 })}
  body={`${deleting?.slice(0, 12).map((r) => r.label).join(", ") ?? ""}${(deleting?.length ?? 0) > 12 ? ", ..." : ""}. ${t("modengine.table.take_out_text")}`}
  confirmLabel={t("modengine.table.take_out", { count: deleting?.length ?? 0 })}
  onconfirm={() => {
    const gone = deleting;
    picked = new Set();
    if (gone) void outline.takeOut(gone).catch(() => {});
  }}
/>

<style>
  .only {
    display: inline-flex;
    align-items: center;
    gap: var(--qm-space-1);
    font-size: var(--qm-text-12);
    white-space: nowrap;
  }

  .kind {
    flex: 1 1 8em;
    max-width: 12em;
  }

  .qm-tool-bar input[type="search"] {
    flex: 1 1 6em;
    max-width: 14em;
    min-width: 0;
  }

  .count {
    margin-left: auto;
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
  }

  .none {
    display: flex;
    flex: 1;
    flex-wrap: wrap;
    align-content: flex-start;
    gap: var(--qm-space-2);
    padding: var(--qm-space-4);
  }

  .none p {
    flex-basis: 100%;
    margin: 0;
    color: var(--qm-text-muted);
  }

  .grid {
    container-type: inline-size;
    flex: 1;
    min-height: 0;
    overflow: auto;
    background: var(--qm-canvas);
    font-size: var(--qm-text-13);
  }

  .line {
    --name: min(18em, 42cqw);

    display: grid;
    grid-template-columns: minmax(var(--name), 1fr) var(--widths);
    min-width: calc(var(--name) + var(--wide));
    height: var(--qm-row-h);
    border-bottom: 1px solid var(--qm-border);
  }

  .heads {
    position: sticky;
    top: 0;
    z-index: 3;
    height: auto;
    min-height: var(--qm-row-h);
  }

  .heads button {
    display: flex;
    align-items: center;
    gap: 2px;
    min-width: 0;
    padding: 2px var(--qm-space-2);
    border: 0;
    border-right: 1px solid var(--qm-border);
    background: linear-gradient(var(--qm-band), var(--qm-band)), var(--qm-panel);
    font-size: var(--qm-text-12);
    font-weight: 600;
    text-align: left;
  }

  .heads button:hover {
    background: var(--qm-raised);
  }

  .heads span {
    min-width: 0;
    overflow-wrap: break-word;
    line-height: 1.25;
  }

  .heads .way {
    flex: none;
  }

  .heads .up {
    transform: rotate(180deg);
  }

  .heads button:first-child,
  .who {
    position: sticky;
    left: 0;
    z-index: 1;
  }

  .cell {
    min-width: 0;
    padding: 0 var(--qm-space-2);
    overflow: hidden;
    border-right: 1px solid var(--qm-border);
    color: var(--qm-text-muted);
    line-height: calc(var(--qm-row-h) - 1px);
    text-align: right;
    text-overflow: ellipsis;
    white-space: nowrap;
    cursor: default;
    font-variant-numeric: tabular-nums;
    user-select: none;
  }

  .cell.text,
  .who {
    text-align: left;
  }

  .who {
    display: flex;
    gap: var(--qm-space-2);
    background: var(--qm-panel);
    color: var(--qm-text);
  }

  .who span {
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .beside {
    flex: 0 999 auto;
    margin-left: auto;
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
  }

  .games .who {
    color: var(--qm-text-muted);
  }

  .cell.own {
    color: var(--qm-text);
    font-weight: 600;
  }

  .cell.no {
    background: var(--qm-panel);
  }

  .picked .cell {
    background: var(--qm-raised);
  }

  .cell.on {
    outline: 2px solid var(--qm-accent);
    outline-offset: -2px;
  }

  .cell:focus-visible {
    box-shadow: none;
  }

  .cell:has(.edit) {
    padding: 0;
    overflow: visible;
  }

  .edit {
    height: 100%;
  }

  .edit :global(input) {
    width: 100%;
    height: 100%;
    padding: 0 var(--qm-space-2);
    border: 0;
    background: var(--qm-field);
    color: var(--qm-text);
    font: inherit;
  }
</style>
