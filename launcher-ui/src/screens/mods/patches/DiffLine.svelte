<script lang="ts">
  import { t } from "../../../lib/i18n.svelte";
  import { IconChevronDown } from "../../../components/icons";
  import { splitMatches } from "../../../lib/diagnostics/logfilter";
  import type { ViewLine } from "../../../lib/patches/diff";

  interface Props {
    line: ViewLine;
    mode: "split" | "unified";
    /** Mod colour number (1 to 8), or 0 for none. */
    colour: number;
    /** Mod name shown on the first line of a change (empty to hide it). */
    tag: string;
    /** The name stands in a column of its own; without room for one, at the end of the line's own row. */
    named: boolean;
    dimmed: boolean;
    /** A line of the picked patch. */
    picked?: boolean;
    /** Clicking a changed line picks its patch. */
    onpick?: () => void;
    /** Long lines wrap inside their column (the row is as tall as its longest side). */
    wrap?: boolean;
    /** Marked wherever it stands in the code. */
    query?: string;
    /** The place the search stands at. */
    current?: boolean;
    onexpand: () => void;
  }

  let { line, mode, colour, tag, named, dimmed, picked = false, onpick, wrap = false, query = "", current = false, onexpand }: Props = $props();

  const sign = $derived(line.kind === "added" ? "+" : line.kind === "removed" ? "-" : line.kind === "replaced" ? "~" : "");
  const hidden = $derived(line.fold ? line.fold.end - line.fold.start : 0);
</script>

{#snippet code(text: string, part?: [number, number])}{#if query && text}{#each splitMatches(text, query) as p, i (i)}{#if p.match}<mark>{p.text}</mark>{:else}{p.text}{/if}{/each}{:else if part && part[1] > part[0]}{text.slice(0, part[0])}<b>{text.slice(part[0], part[1])}</b>{text.slice(part[1])}{:else}{text}{/if}{/snippet}

{#if line.fold}
  <div class={["row", "fold", { changed: line.fold.changed }]}>
    <button type="button" class="expand" onclick={onexpand}>
      <IconChevronDown />
      {line.fold.changed ? t("mods.diff_line.show_more", { count: hidden }) : t("mods.diff_line.show_unchanged", { count: hidden })}
    </button>
  </div>
{:else}
  <!-- The list of patches picks one from the keyboard; the click is a shortcut to it. -->
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class={["row", line.kind, mode, `qm-attr-${colour}`, { dimmed, wrap, picked, current }]} onclick={onpick}>
    {#if mode === "split"}
      <span class="n">{line.left?.n ?? ""}</span>
      <span class="text left">{@render code(line.left?.text ?? "", line.parts?.left)}</span>
      <span class="n">{line.right?.n ?? ""}</span>
      <span class="text right">{@render code(line.right?.text ?? "", line.parts?.right)}</span>
    {:else}
      <span class="n">{line.left?.n ?? ""}</span>
      <span class="n">{line.right?.n ?? ""}</span>
      <span class="sign" aria-hidden="true">{sign}</span>
      <span class="text">{@render code((line.right ?? line.left)?.text ?? "", line.right ? line.parts?.right : line.parts?.left)}</span>
    {/if}
    <span class={["tag", { over: tag && !named }]} title={tag || undefined}>{#if tag}<span class="square" aria-hidden="true"></span>{tag}{/if}</span>
  </div>
{/if}

<style>
  .row {
    display: grid;
    align-items: stretch;
    height: 100%;
    font-family: var(--qm-font-mono);
    font-size: var(--qm-text-12);
    line-height: var(--qm-diff-row-h);
    cursor: text;
  }

  .row.split {
    grid-template-columns: 6ch minmax(0, 1fr) 6ch minmax(0, 1fr) var(--diff-tag, 0ch);
  }

  .row.unified {
    grid-template-columns: 6ch 6ch 2ch minmax(0, 1fr) var(--diff-tag, 0ch);
  }

  /* Only the code is taken along when lines are copied. */
  .n,
  .sign,
  .tag {
    user-select: none;
  }

  .n {
    padding-right: var(--qm-space-2);
    color: var(--qm-text-muted);
    font-variant-numeric: tabular-nums;
    text-align: right;
  }

  .text {
    overflow: hidden;
    white-space: pre;
    text-overflow: ellipsis;
  }

  /* Wrapped: every character can end a line, so a line's height follows from its length alone. */
  .row.wrap .text {
    height: 100%;
    white-space: break-spaces;
    word-break: break-all;
    text-overflow: clip;
  }

  /* The mod's name in a column of its own after the code, kept at the right edge of the view while
     the code scrolls sideways. */
  .tag {
    position: sticky;
    right: 0;
    min-width: 0;
    height: var(--qm-diff-row-h);
    overflow: hidden;
    background: var(--line, var(--qm-code));
    font-family: var(--qm-font-sans);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .tag:not(:empty) {
    padding: 0 var(--qm-space-2);
  }

  /* Over the end of the row; the code scrolls far enough to come out from under it. */
  .tag.over {
    justify-self: end;
    width: max-content;
    max-width: 24ch;
  }

  .square {
    display: inline-block;
    width: 0.6em;
    height: 0.6em;
    margin-right: 6px;
    background: var(--attr, var(--qm-border-strong));
  }

  /* Changed lines carry the colour of what happened to them, on the side where it happened. */
  .row:is(.added, .replaced) {
    --line: var(--qm-add);
  }

  .row.split.added > :nth-child(3),
  .row.split.added > .right,
  .row.split.replaced > :nth-child(3),
  .row.split.replaced > .right,
  .row.unified.added {
    background: var(--qm-add);
  }

  .row.split.removed > :nth-child(1),
  .row.split.removed > .left,
  .row.split.replaced > :nth-child(1),
  .row.split.replaced > .left,
  .row.unified.removed {
    background: var(--qm-del);
  }

  .row.unified.removed {
    --line: var(--qm-del);
  }

  /* The other side has no such line. */
  .row.split.added > :nth-child(-n + 2),
  .row.split.removed > :is(:nth-child(3), .right) {
    background: color-mix(in oklab, var(--qm-code), var(--qm-text) 4%);
  }

  .row.picked > .n {
    color: var(--qm-text);
    font-weight: 600;
  }

  .row.split.picked > :is(:nth-child(3), .right),
  .row.unified.picked.added {
    --line: var(--qm-add-strong);

    background: var(--qm-add-strong);
  }

  .row.picked:is(.added, .replaced) {
    --line: var(--qm-add-strong);
  }

  .row.split.picked:is(.removed, .replaced) > :is(:nth-child(1), .left),
  .row.unified.picked.removed {
    --line: var(--qm-del-strong);

    background: var(--qm-del-strong);
  }

  .row.split.picked.removed > :is(:nth-child(3), .right) {
    background: color-mix(in oklab, var(--qm-code), var(--qm-text) 4%);
  }

  /* The words of a replaced line that are not the same on both sides. */
  b {
    border-radius: 2px;
    background: color-mix(in oklab, transparent, var(--qm-text) 17%);
    font-weight: inherit;
  }

  mark {
    border-radius: 2px;
    background: var(--qm-accent);
    color: var(--qm-accent-contrast);
  }

  .row.current {
    position: relative;
  }

  .row.current::after {
    content: "";
    position: absolute;
    inset: 0;
    z-index: 1;
    border: 1px solid var(--qm-text-muted);
    pointer-events: none;
  }

  .row.dimmed {
    opacity: 0.45;
  }

  .row.fold {
    display: flex;
    background: var(--qm-panel);
  }

  .expand {
    display: flex;
    flex: 1;
    align-items: center;
    gap: var(--qm-space-2);
    padding: 0 var(--qm-space-4);
    border: 0;
    background: none;
    color: var(--qm-text-muted);
    font: inherit;
    font-family: var(--qm-font-sans);
    font-size: var(--qm-text-12);
    text-align: left;
  }

  .expand:hover {
    color: var(--qm-text);
  }

  .expand:focus-visible {
    outline: none;
    box-shadow: inset var(--qm-focus-ring);
  }
</style>
