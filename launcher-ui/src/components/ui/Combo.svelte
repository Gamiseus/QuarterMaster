<script lang="ts" module>
  export interface ComboItem {
    value: string;
    label: string;
    /** Shown at the row's end in place of the value. */
    note?: string;
  }
</script>

<script lang="ts">
  // A text field with a list of what it takes: found by name or by id, and anything else can be
  // typed as well.
  import { onMount, type Snippet } from "svelte";
  import { t } from "../../lib/i18n.svelte";
  import { pickAll } from "./pick-all";

  interface Props {
    value: string;
    items: ComboItem[];
    label: string;
    /** What a row shows before its name. */
    mark?: Snippet<[ComboItem]>;
    /** Several values with commas between: the list is for the one being typed. */
    many?: boolean;
    placeholder?: string;
    bad?: boolean;
    disabled?: boolean;
    /** A field of its own in a tool bar, with an arrow: it picks one of the list. */
    boxed?: boolean;
    title?: string;
    onchange: (value: string) => void;
    onfocus?: () => void;
    /** Takes the keys and opens as it appears; a text is typed into it. */
    start?: string | true;
  }

  let { value, items, label, mark, many = false, placeholder, bad = false, disabled = false, boxed = false, title, onchange, onfocus, start }: Props = $props();

  const MAX = 200;
  const uid = $props.id();
  let open = $state(false);
  let typed = $state<string | null>(null);
  let at = $state(-1);
  let input = $state<HTMLInputElement | null>(null);
  let list = $state<HTMLElement | null>(null);
  let place = $state("");

  const text = $derived(typed ?? value);
  const last = $derived(many ? (text.split(",").pop() ?? "") : text);
  const found = $derived.by(() => {
    // Until something is typed the whole list is there, whatever the field holds.
    const q = typed === null ? "" : last.trim().toLowerCase();
    const hits = q ? items.filter((i) => i.label.toLowerCase().includes(q) || i.value.toLowerCase().includes(q)) : items;
    if (!q) return hits.slice(0, MAX);
    const rank = (i: ComboItem) => (i.value.toLowerCase() === q || i.label.toLowerCase() === q ? 0 : i.label.toLowerCase().startsWith(q) || i.value.toLowerCase().startsWith(q) ? 1 : 2);
    return hits.map((i) => ({ i, at: rank(i) })).sort((a, b) => a.at - b.at).slice(0, MAX).map((x) => x.i);
  });

  function show() {
    if (!input) return;
    const r = input.getBoundingClientRect();
    const below = innerHeight - r.bottom;
    const up = below < 180 && r.top > below;
    // The left edge moves in where a wide list would leave the window.
    const width = Math.max(r.width, Math.min(320, innerWidth - 16));
    place = `left:${Math.max(8, Math.min(r.left, innerWidth - width - 8))}px;width:${width}px;max-height:${Math.min(320, (up ? r.top : below) - 12)}px;${up ? `bottom:${innerHeight - r.top}px` : `top:${r.bottom}px`}`;
    open = true;
    if (boxed && typed === null) at = found.findIndex((i) => i.value === value);
  }

  $effect(() => {
    if (open && found.length > 0) list?.showPopover();
  });

  onMount(() => {
    if (start === undefined) return;
    input?.focus();
    input?.select();
    if (start !== true) {
      typed = start;
      at = 0;
    }
    show();
  });

  $effect(() => {
    if (at >= 0) list?.children[at]?.scrollIntoView({ block: "nearest" });
  });

  function put(v: string) {
    const next = many ? [...text.split(",").slice(0, typed === null ? undefined : -1).map((x) => x.trim()).filter((x) => x !== v), v].filter(Boolean).join(", ") : v;
    end();
    if (next !== value) onchange(next);
  }

  function end() {
    open = false;
    typed = null;
    at = -1;
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      if (!open) show();
      at = Math.max(-1, Math.min(found.length - 1, at + (e.key === "ArrowDown" ? 1 : -1)));
    } else if (e.key === "Enter") {
      if (open && found[at]) put(found[at].value);
      else if (typed !== null) {
        const v = typed;
        end();
        if (v !== value) onchange(v);
      } else return;
    } else if (e.key === "Escape" && open) end();
    else return;
    e.preventDefault();
    e.stopPropagation();
  }
</script>

<input
  bind:this={input}
  type="text"
  role="combobox"
  aria-label={label}
  aria-expanded={open && found.length > 0}
  aria-controls="{uid}-list"
  aria-activedescendant={open && at >= 0 ? `${uid}-${at}` : undefined}
  aria-invalid={bad ? "true" : undefined}
  class={{ bad, boxed, "qm-field": boxed }}
  {disabled}
  title={title ?? (items.find((i) => i.value === value)?.label || undefined)}
  {placeholder}
  spellcheck="false"
  autocomplete="off"
  value={text}
  oninput={(e) => {
    typed = e.currentTarget.value;
    // Enter takes the first that fits; Up, to none, keeps what was typed.
    at = last.trim() ? 0 : -1;
    if (!open) show();
  }}
  onfocus={() => {
    onfocus?.();
  }}
  onpointerdown={show}
  onmousedown={many ? undefined : pickAll}
  onblur={() => {
    const v = typed;
    end();
    if (v !== null && v !== value) onchange(v);
  }}
  {onkeydown}
/>
{#if open && found.length > 0}
  <div bind:this={list} id="{uid}-list" class="list" role="listbox" aria-label={label} popover="manual" style={place}>
    {#each found as i, n (i.value)}
      <!-- svelte-ignore a11y_click_events_have_key_events -->
      <div id="{uid}-{n}" class="item" role="option" tabindex="-1" aria-selected={n === at} onpointerdown={(e) => e.preventDefault()} onclick={() => put(i.value)}>
        {#if mark}<span class="mark">{@render mark(i)}</span>{/if}
        <span class="name">{i.label || i.value}</span>
        {#if i.note}<span class="id">{i.note}</span>{:else if i.label && i.label !== i.value}<span class="id">{i.value}</span>{/if}
      </div>
    {/each}
    {#if items.length > MAX && found.length === MAX}<p>{t("components.combo.more")}</p>{/if}
  </div>
{/if}

<style>
  input::placeholder {
    color: var(--qm-text-muted);
    opacity: 1;
  }

  .boxed {
    min-height: var(--qm-row-h);
    padding-right: 1.8em;
    background-image: linear-gradient(45deg, transparent 50%, var(--qm-text-muted) 50%), linear-gradient(-45deg, transparent 50%, var(--qm-text-muted) 50%);
    background-position:
      right 13px center,
      right 8px center;
    background-size: 5px 5px;
    background-repeat: no-repeat;
    text-overflow: ellipsis;
  }

  .boxed:disabled {
    opacity: 0.5;
  }

  .list {
    position: fixed;
    inset: auto;
    margin: 0;
    padding: var(--qm-space-1);
    overflow: hidden auto;
    border: 1px solid var(--qm-border-strong);
    border-radius: var(--qm-radius-sm);
    background: var(--qm-popover);
    color: var(--qm-text);
    font-size: var(--qm-text-13);
  }

  .item {
    display: flex;
    align-items: center;
    gap: var(--qm-space-2);
    min-height: calc(var(--qm-row-h) - 2px);
    padding: 0 var(--qm-space-2);
    border-radius: var(--qm-radius-sm);
    cursor: default;
  }

  .item:hover {
    background: var(--qm-hover);
  }

  .item[aria-selected="true"] {
    background: var(--qm-raised);
  }

  .mark {
    flex: none;
    width: 2.6em;
    height: 1.7em;
  }

  .name {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .id {
    flex: 0 9 auto;
    min-width: 0;
    margin-left: auto;
    overflow: hidden;
    color: var(--qm-text-muted);
    font-family: var(--qm-font-mono);
    font-size: var(--qm-text-12);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  p {
    margin: 0;
    padding: var(--qm-space-1) var(--qm-space-2);
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
  }
</style>
