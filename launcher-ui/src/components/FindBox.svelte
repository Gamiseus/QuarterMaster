<script lang="ts" module>
  export interface Hit {
    key: string;
    label: string;
    /** Other names it is found by, such as its id. */
    also?: string;
    /** Its keys, for a command. */
    keys?: string;
    /** Named the same, it comes after the others. */
    late?: boolean;
    /** What kind of thing it is, and whose. */
    kind: string;
    go: () => void;
  }
</script>
<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import { IconSearch } from "./icons";
  import { Kbd } from "./ui";

  interface Props {
    /** What is searched; asked for while the box is open. */
    hits: () => Hit[];
    /** The box is opened: time to read what is searched, until the promise is kept. */
    onopen?: () => unknown;
    placeholder: string;
    /** What stands there before anything is typed. */
    before?: () => Hit[];
    /** What the list ends with, for a text that is no name: another place to look for it. */
    beyond?: (text: string) => Hit;
    /** The letter that, with Ctrl, goes to the box. */
    shortcut: string;
  }

  let { hits: list, onopen, placeholder, before, beyond, shortcut }: Props = $props();

  const MAX = 12;
  const uid = $props.id();
  let text = $state("");
  let open = $state(false);
  let at = $state(0);
  let box = $state<HTMLInputElement | null>(null);

  const all = $derived(open ? list() : []);

  /** The name itself first, then names that start with the text or have it as a word, short ones before long. */
  const hits = $derived.by(() => {
    const q = text.trim().toLowerCase();
    if (!q) return open ? (before?.() ?? []).slice(0, MAX) : [];
    const words = q.split(/\s+/);
    const found = all.filter((h) => words.every((w) => `${h.label} ${h.also ?? ""}`.toLowerCase().includes(w)));
    const rank = (h: Hit) => {
      const name = h.label.toLowerCase();
      if (name === q) return h.late ? 0.5 : 0;
      return (h.late ? 0.5 : 0) + (name.startsWith(q) ? 1 : ` ${name}`.includes(` ${q}`) ? 1.05 : 2) + Math.min(name.length, 80) / 200;
    };
    return found.map((h) => ({ h, at: rank(h) })).sort((a, b) => a.at - b.at).slice(0, MAX).map((x) => x.h).concat(beyond ? [beyond(text.trim())] : []);
  });

  /** What had the keys before the box. */
  let came: HTMLElement | null = null;
  let reading: Promise<unknown> | null = null;
  function show() {
    open = true;
    const mine: Promise<unknown> = Promise.resolve(onopen?.())
      .catch(() => {})
      .then(() => reading === mine && (reading = null));
    reading = mine;
  }

  /** Enter before all is read waits for it, or a name just typed would be looked for as text. */
  async function enter() {
    if (reading && hits.length <= (beyond ? 1 : 0)) await reading;
    if (open) pick(hits[at]);
  }

  function close() {
    open = false;
    text = "";
    at = 0;
  }

  function pick(h: Hit | undefined) {
    if (!h) return;
    close();
    box?.blur();
    h.go();
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === "ArrowDown") at = Math.min(at + 1, hits.length - 1);
    else if (e.key === "ArrowUp") at = Math.max(at - 1, 0);
    else if (e.key === "Enter") void enter();
    else if (e.key === "Escape") {
      close();
      // The keys go back to where they were.
      if (came?.isConnected) came.focus({ preventScroll: true });
      else box?.blur();
    } else return;
    e.preventDefault();
  }

  function onWindowKeydown(e: KeyboardEvent) {
    if (e.key.toLowerCase() !== shortcut || !(e.ctrlKey || e.metaKey) || e.shiftKey || e.altKey) return;
    // Not from inside a dialog: the box is behind it.
    if (document.querySelector("dialog[open]")) return;
    e.preventDefault();
    box?.focus();
  }
</script>

<svelte:window onkeydown={onWindowKeydown} />

<div class="search">
  <IconSearch />
  <input
    bind:this={box}
    type="text"
    role="combobox"
    aria-label={placeholder}
    aria-expanded={hits.length > 0}
    aria-controls="{uid}-list"
    aria-activedescendant={hits[at] ? `${uid}-${at}` : undefined}
    placeholder={placeholder}
    title="Ctrl+{shortcut.toUpperCase()}"
    spellcheck="false"
    bind:value={
      () => text,
      (v) => {
        text = v;
        at = 0;
      }
    }
    onfocus={(e) => {
      came = e.relatedTarget instanceof HTMLElement ? e.relatedTarget : null;
      show();
    }}
    onblur={close}
    {onkeydown}
  />
  {#if open && (text.trim() || hits.length > 0)}
    <ul id="{uid}-list" role="listbox" aria-label={placeholder}>
      {#each hits as h, i (h.key)}
        <!-- svelte-ignore a11y_click_events_have_key_events -->
        <li id="{uid}-{i}" role="option" aria-selected={i === at} title={h.label} onpointerdown={(e) => e.preventDefault()} onclick={() => pick(h)}>
          <span class="label">{h.label}</span><span class="kind">{h.kind}{#if h.keys} <Kbd>{h.keys}</Kbd>{/if}</span>
        </li>
      {:else}
        <li class="none" role="option" aria-selected="false">{t("components.search_box.nothing")}</li>
      {/each}
    </ul>
  {/if}
</div>

<style>
  .search {
    position: relative;
    display: flex;
    align-items: center;
    min-width: 0;
    height: calc(var(--qm-row-h) - 2px);
    padding-left: var(--qm-space-2);
    border: 1px solid var(--qm-edge);
    border-radius: var(--qm-radius-sm);
    background: var(--qm-field);
    color: var(--qm-text-muted);
    font-size: var(--qm-text-13);
  }

  .search:focus-within {
    box-shadow: var(--qm-focus-ring);
  }

  .search > :global(.qm-icon) {
    flex: none;
  }

  input {
    flex: 1;
    min-width: 0;
    height: 100%;
    padding: 0 var(--qm-space-2);
    border: 0;
    background: none;
    color: var(--qm-text);
    font: inherit;
  }

  input:focus-visible {
    box-shadow: none;
  }

  input::placeholder {
    color: var(--qm-text-muted);
  }

  ul {
    position: absolute;
    top: calc(100% + 4px);
    right: -2px;
    left: -2px;
    z-index: var(--qm-z-popover);
    margin: 0;
    padding: var(--qm-space-1) 0;
    border: 1px solid var(--qm-menu-edge);
    border-radius: var(--qm-radius-sm);
    background: var(--qm-popover);
    color: var(--qm-text);
    list-style: none;
  }

  li {
    display: flex;
    align-items: center;
    gap: var(--qm-space-3);
    min-height: var(--qm-row-h);
    padding: 0 var(--qm-space-3);
    cursor: pointer;
  }

  li[aria-selected="true"],
  li:not(.none):hover {
    background: var(--qm-raised);
  }

  .none {
    color: var(--qm-text-muted);
    cursor: default;
  }

  .label {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .kind {
    flex: 0 1 auto;
    margin-left: auto;
    overflow: hidden;
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
