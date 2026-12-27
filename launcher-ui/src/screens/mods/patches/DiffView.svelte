<script lang="ts">
  import { t } from "../../../lib/i18n.svelte";
  import { tick, untrack } from "svelte";
  import { IconChevronDown } from "../../../components/icons";
  import { Button, IconButton, TextField, VirtualList } from "../../../components/ui";
  import { cssVars } from "../../../lib/actions/cssVars";
  import type { FileDiff } from "../../../lib/bindings";
  import { modColours } from "../../../lib/stores/modcolours.svelte";
  import { alignRows, changeIndices, collapse, viewLines, type ViewLine } from "../../../lib/patches/diff";
  import DiffLine from "./DiffLine.svelte";

  interface Props {
    diff: FileDiff;
    /** Mod display names by id; ids are shown when a name is missing. */
    modNames?: Record<string, string>;
    mode?: "split" | "unified";
    /** Only this mod's changes stay at full strength ("" for every mod): the file list's filter. */
    modFilter?: string;
    /** The picked patch: the view scrolls to its first change when it is picked or the file loads. */
    focusPatch?: string | null;
    /** The picked patch when the view should stay where it is: clicked in it, or picked by itself. */
    still?: string | null;
    /** Unchanged lines kept around each change before the rest fold away. */
    context?: number;
    /** Clicking a changed line picks its patch. */
    onpick?: (patchId: string) => void;
    /** Fills its place without a frame. */
    flush?: boolean;
  }

  let { diff, modNames = {}, mode = $bindable("split"), context = 3, focusPatch = null, still = null, modFilter = "", onpick, flush = false }: Props = $props();

  let expanded = $state<ReadonlySet<number>>(new Set());
  /** The line the last Next or Previous went to; -1 before any. */
  let cursor = $state(-1);
  let list: { scrollToIndex: (i: number) => void } | undefined = $state();
  /**
   * Split needs two columns of code. Below this width, in text-size units, each column shows
   * only a few characters (a large text size, a narrow preview), so the view starts unified.
   */
  const SPLIT_MIN_EM = 32;
  let root: HTMLElement | undefined = $state();
  let width = $state(0);
  const MODE_KEY = "qm.diff.mode";
  function storedMode(): string | null {
    try {
      return localStorage.getItem(MODE_KEY);
    } catch {
      return null;
    }
  }
  /** False once the user picked a layout: their pick stays. A remembered split still gives way where it doesn't fit. */
  let auto = $state(storedMode() !== "unified");
  if (storedMode() === "unified") mode = "unified";
  $effect(() => {
    if (!auto || !root || width === 0) return;
    const em = parseFloat(getComputedStyle(root).fontSize) || 13;
    // Two columns that do not fit side by side put the changed side out of view, so a file with
    // lines longer than half the view starts unified too (unless the lines wrap).
    const tooLong = !wrap && longest > splitCols;
    mode = width / em < SPLIT_MIN_EM || tooLong ? "unified" : "split";
  });
  function pick(m: "split" | "unified") {
    auto = false;
    mode = m;
    try {
      localStorage.setItem(MODE_KEY, m);
    } catch {
      // The choice then lasts for this visit only.
    }
  }

  const WRAP_KEY = "qm.diff.wrap";
  function storedWrap(): boolean {
    try {
      return localStorage.getItem(WRAP_KEY) === "1";
    } catch {
      return false;
    }
  }
  /** Long lines wrap inside their column instead of scrolling sideways. */
  let wrap = $state(storedWrap());
  function toggleWrap() {
    wrap = !wrap;
    try {
      localStorage.setItem(WRAP_KEY, wrap ? "1" : "0");
    } catch {
      // The choice then lasts for this visit only.
    }
  }
  /** A run of 50 code characters, to measure one. */
  let ruler: HTMLElement | undefined = $state();
  let rulerW = $state(0);
  /** The view's width in code characters. */
  const viewCols = $derived.by(() => {
    void ruler;
    return width / (rulerW > 0 ? rulerW / 50 : 7.3);
  });
  /** A line's width in characters; a tab can take up to eight. */
  const span = (text: string | undefined) => {
    if (!text) return 0;
    let n = text.length;
    for (let i = text.indexOf("\t"); i >= 0; i = text.indexOf("\t", i + 1)) n += 7;
    return n;
  };
  const rowSpan = (l: ViewLine) =>
    l.fold ? 1 : Math.max(1, Math.ceil(span(l.left?.text) / cols), Math.ceil(span(l.right?.text) / cols));

  const rows = $derived(
    alignRows(diff.original_lines, diff.result.attributed_lines, diff.result.records, diff.result.patched_line_count),
  );
  /** What is looked for in the code; the lines that have it stay out of the folds. */
  let query = $state("");
  const wanted = $derived(query.trim().toLowerCase());
  const has = (r: { left?: { text: string }; right?: { text: string } }) => !!(r.left?.text.toLowerCase().includes(wanted) || r.right?.text.toLowerCase().includes(wanted));
  const found = $derived(new Set(wanted ? rows.flatMap((r, i) => (has(r) ? [i] : [])) : []));
  const lines = $derived(viewLines(collapse(rows, context, expanded, found), mode));
  /** The lines that have it, and the one the search stands at. */
  const hits = $derived(wanted ? lines.flatMap((l, i) => (!l.fold && has(l) ? [i] : [])) : []);
  let hit = $state(0);
  async function toHit(n: number) {
    hit = hits.length > 0 ? (n + hits.length) % hits.length : 0;
    await tick();
    if (hits[hit] !== undefined) list?.scrollToIndex(hits[hit]);
  }
  function onfindkey(e: KeyboardEvent) {
    if (e.key === "Enter") void toHit(hit + (e.shiftKey ? -1 : 1));
    else if (e.key === "Escape" && query) query = "";
    else return;
    e.preventDefault();
  }
  function onwindowkey(e: KeyboardEvent) {
    if (!flush || e.key.toLowerCase() !== "f" || !(e.ctrlKey || e.metaKey) || e.shiftKey || e.altKey || document.querySelector("dialog[open]")) return;
    e.preventDefault();
    root?.querySelector<HTMLInputElement>(".find input")?.select();
    root?.querySelector<HTMLInputElement>(".find input")?.focus();
  }
  // Over the file's mods, like the patch strip, so a mod has one colour on the whole tab.
  const colours = $derived(modColours([...diff.result.mods_touching, ...rows.flatMap((r) => (r.mod ? [r.mod] : []))]));
  const name = (mod?: string) => (mod ? (modNames[mod] ?? mod) : "");

  /** With room, the names of the mods stand in a column after the code, and always when lines wrap, so none hides under one. */
  const named = $derived(viewCols >= 110 || (wrap && viewCols >= 50));
  /** The room a name takes, in characters. */
  const nameCols = $derived(Math.min(viewCols >= 110 ? 24 : 14, Math.max(0, ...[...colours.keys()].map((m) => name(m).length))) + 5);
  const tagCols = $derived(named ? nameCols : 0);
  /** How many characters fit one code column. Line numbers, the sign and the scrollbar take about 16 characters. */
  const codeCols = $derived(viewCols - 16 - tagCols);
  /** One column of the split layout, in characters. */
  const splitCols = $derived(Math.max(16, Math.floor(codeCols / 2) - 1));
  const cols = $derived(mode === "split" ? splitCols : Math.max(16, Math.floor(codeCols) - 1));

  const matches = (l: ViewLine) => !modFilter || l.mod === modFilter;
  const filtering = $derived(modFilter !== "");
  /** The longest line, in characters: lines longer than the view scroll sideways instead of being cut. */
  const longest = $derived(
    Math.min(400, rows.reduce((n, r) => Math.max(n, r.left?.text.length ?? 0, r.right?.text.length ?? 0), 0)),
  );
  /** Starts of the changes the filters keep. */
  const changes = $derived(changeIndices(lines).filter((i) => hunk(i).some(matches)));
  const position = $derived(changes.indexOf(cursor));

  function hunk(start: number): ViewLine[] {
    let end = start;
    while (end < lines.length && lines[end].kind !== "same" && lines[end].kind !== "fold") end++;
    return lines.slice(start, end);
  }

  /** The mod tag shows on the first line of each change and wherever the mod changes. */
  function tagFor(i: number): string {
    const l = lines[i];
    if (l.kind === "same" || l.kind === "fold" || !l.mod) return "";
    const prev = lines[i - 1];
    return prev && prev.kind !== "same" && prev.kind !== "fold" && prev.mod === l.mod ? "" : name(l.mod);
  }

  function go(step: 1 | -1) {
    if (changes.length === 0) return;
    const next =
      step === 1
        ? (changes.find((i) => i > cursor) ?? changes[0])
        : ([...changes].reverse().find((i) => i < cursor) ?? changes[changes.length - 1]);
    cursor = next;
    list?.scrollToIndex(next);
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.altKey || e.ctrlKey || e.metaKey) return;
    if (e.key === "n" || e.key === "N") {
      e.preventDefault();
      go(1);
    } else if (e.key === "p" || e.key === "P") {
      e.preventDefault();
      go(-1);
    }
  }

  /** Lines are copied from the side the selection starts on. */
  let side = $state<"left" | "right">("right");
  function onpointerdown(e: PointerEvent) {
    side = (e.target as HTMLElement).closest?.(".left") ? "left" : "right";
  }

  /** A click that ends a selection picks nothing. */
  function pickLine(l: ViewLine) {
    if (l.patch && document.getSelection()?.isCollapsed !== false) onpick?.(l.patch);
  }

  function expand(start: number) {
    expanded = new Set([...expanded, start]);
  }

  /** Scrolls to the first change of `patchId` in this file, if it has one. */
  export function showPatch(patchId: string): boolean {
    const i = lines.findIndex((l) => l.kind !== "same" && l.kind !== "fold" && l.patch === patchId);
    if (i < 0) return false;
    cursor = i;
    list?.scrollToIndex(i);
    return true;
  }

  /** Derived, so new contents of the same file (a patch switched on or off) keep the folds and the place. */
  const file = $derived(diff.result.target_file);

  // A patch picked elsewhere (a deep link, the order view) is scrolled to once the file shows.
  $effect(() => {
    const id = focusPatch;
    void file;
    if (!id || !list || id === untrack(() => still)) return;
    untrack(() => showPatch(id));
  });

  // A different file starts folded and at the top.
  $effect(() => {
    void file;
    expanded = new Set();
    cursor = -1;
    hit = 0;
  });
</script>

<svelte:window onkeydown={onwindowkey} />

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class={["diff-view", `copy-${side}`, { flush }]}
  {onpointerdown}
  bind:this={root}
  bind:clientWidth={width}
  use:cssVars={{ "--diff-len": wrap ? "0" : String(longest), "--diff-cols": mode === "split" ? "2" : "1", "--diff-tag": `${tagCols}ch`, "--diff-end": `${named ? 0 : nameCols * (mode === "split" ? 2 : 1)}ch` }}
>
  <span class="ruler" aria-hidden="true" bind:this={ruler} bind:clientWidth={rulerW}>{"0".repeat(50)}</span>
  <div class="toolbar">
    <div class="modes" role="group" aria-label={t("mods.diff_view.layout")}>
      <span class="qm-segments">
        <Button size="sm" variant="ghost" aria-pressed={mode === "split"} onclick={() => pick("split")}>{t("mods.diff_view.split")}</Button>
        <Button size="sm" variant="ghost" aria-pressed={mode === "unified"} onclick={() => pick("unified")}>{t("mods.diff_view.unified")}</Button>
      </span>
      <Button size="sm" variant={wrap ? "secondary" : "ghost"} aria-pressed={wrap} onclick={toggleWrap} title={t("mods.diff_view.wrap_long_lines_instead_of")}>{t("mods.diff_view.wrap")}</Button>
    </div>
    <span class="qm-muted status" role="status">
      {#if changes.length === 0}
        {filtering ? t("mods.diff_view.no_match") : t("mods.diff_view.no_changes")}
      {:else if position >= 0}
        {t("mods.diff_view.change_of", { n: position + 1, count: changes.length })}
      {:else}
        {t("mods.diff_view.changes", { count: changes.length })}
      {/if}
      {#if flush}<span class="size">{t("mods.file_list.lines", { from: diff.original_lines.length, to: diff.result.patched_line_count })}</span>{/if}
    </span>
    {#if flush}
      <div class="search">
        <TextField class="find" label={t("modengine.keys.find_in_file")} hideLabel placeholder={t("modengine.keys.find_in_file")} title="Ctrl+F" bind:value={query} oninput={() => void toHit(0)} onkeydown={onfindkey} />
        {#if wanted}<span class="qm-muted status" role="status">{hits.length > 0 ? t("modengine.layer_card.n_of", { n: hit + 1, count: hits.length }) : t("components.search_box.nothing")}</span>{/if}
      </div>
    {/if}
    <div class="nav">
      {#if expanded.size > 0}<Button size="sm" variant="ghost" onclick={() => (expanded = new Set())}>{t("mods.diff_view.fold_again")}</Button>{/if}
      <IconButton class="up" icon={IconChevronDown} label={t("mods.diff_view.previous_change_p")} disabled={changes.length === 0} onclick={() => go(-1)} />
      <IconButton icon={IconChevronDown} label={t("mods.diff_view.next_change_n")} disabled={changes.length === 0} onclick={() => go(1)} />
    </div>
  </div>
  <VirtualList
    bind:this={list}
    class="lines"
    items={lines}
    key={(l) => l.key}
    label={t("mods.diff_view.changes_in", { file: diff.result.target_file })}
    {onkeydown}
    rowSpan={wrap ? rowSpan : undefined}
  >
    {#snippet row(l, i)}
      <DiffLine
        line={l}
        {mode}
        colour={l.mod ? (colours.get(l.mod) ?? 0) : 0}
        tag={tagFor(i)}
        {named}
        {wrap}
        query={wanted}
        current={hits[hit] === i}
        dimmed={filtering && l.kind !== "same" && l.kind !== "fold" && !matches(l)}
        picked={focusPatch !== null && l.patch === focusPatch}
        onpick={onpick && l.patch ? () => pickLine(l) : undefined}
        onexpand={() => l.fold && expand(l.fold.start)}
      />
    {/snippet}
  </VirtualList>
</div>

<style>
  .diff-view {
    display: flex;
    flex-direction: column;
    min-height: 0;
    height: 100%;
    gap: var(--qm-space-2);
  }

  .flush {
    gap: 0;
  }

  .flush .toolbar {
    min-height: calc(var(--qm-row-h) + 12px);
    padding: 3px var(--qm-space-3);
    border-bottom: 1px solid var(--qm-border);
  }

  .copy-left :global(.row.split .right),
  .copy-right :global(.row.split .left) {
    user-select: none;
  }

  .size {
    margin-left: var(--qm-space-3);
  }

  .toolbar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--qm-space-2);
  }

  .modes,
  .nav {
    display: flex;
    gap: var(--qm-space-1);
  }

  .nav {
    margin-left: auto;
  }

  .search {
    display: flex;
    flex: 0 1 auto;
    align-items: center;
    gap: var(--qm-space-2);
    margin-left: auto;
  }

  .search :global(.find) {
    width: 13em;
  }

  .search :global(.find input) {
    min-height: calc(var(--qm-row-h) - 2px);
  }

  .search + .nav {
    margin-left: 0;
  }

  .nav :global(.up svg) {
    transform: rotate(180deg);
  }

  .status {
    font-size: var(--qm-text-12);
  }

  .ruler {
    position: absolute;
    visibility: hidden;
    font-family: var(--qm-font-mono);
    font-size: var(--qm-text-12);
    white-space: pre;
  }

  /* Wide enough for the longest line in each code column (a monospace character is about 0.61em). */
  .diff-view :global(.lines) {
    --vl-min-w: calc(var(--diff-len, 0) * var(--diff-cols, 1) * var(--qm-text-12) * 0.61 + 22ch + var(--diff-tag, 0ch) + var(--diff-end, 0ch));
    flex: 1;
    --vl-row-h: var(--qm-diff-row-h);
    border: 1px solid var(--qm-border);
    border-radius: var(--qm-radius-sm);
    background: var(--qm-code);
  }

  .flush :global(.lines) {
    border: 0;
    border-radius: 0;
  }
</style>
