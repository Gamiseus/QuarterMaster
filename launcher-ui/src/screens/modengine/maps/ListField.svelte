<script lang="ts">
  import { untrack } from "svelte";
  import { t } from "../../../lib/i18n.svelte";
  import { Button, IconButton, Menu } from "../../../components/ui";
  import { IconChevronDown, IconChevronRight, IconClose, IconMore } from "../../../components/icons";
  import { getAt, startOf, summaryOf, type Field, type Json, type Path } from "../../../lib/engine/mapedit";
  import { editDoc } from "../../../lib/engine/editdoc";
  import { mapEdits } from "../../../lib/stores/mapedits.svelte";
  import { outline } from "../../../lib/stores/outline.svelte";
  import SchemaField from "./SchemaField.svelte";

  interface Props {
    /** A list of tables (field.item: each one's fields). */
    field: Field;
    /** The list's own path. */
    at: Path;
    /** Its name, before each item's number in the items' controls' names. */
    label: string;
    keep: number;
  }

  let { field, at, label, keep }: Props = $props();

  const edits = editDoc(mapEdits);

  const list = $derived.by(() => {
    const v = getAt(edits.doc, at);
    return Array.isArray(v) ? v : [];
  });
  /** Items opened by hand; a new one opens. */
  let open = $state<Record<number, boolean>>({});
  $effect(() => {
    const u = outline.unfold;
    if (u && untrack(() => at.join(".")) === u.list) open = { [u.at]: true };
  });

  function write(next: Json[]) {
    if (next.length === 0) edits.unset(at, keep);
    else edits.set(at, next);
  }
  function add() {
    const item = field.item ? startOf(field.item, undefined) : {};
    open = { ...open, [list.length]: true };
    write([...list, item]);
  }
  function move(i: number, by: number) {
    const j = i + by;
    if (j < 0 || j >= list.length) return;
    const next = [...list];
    [next[i], next[j]] = [next[j], next[i]];
    open = { ...open, [i]: open[j] ?? false, [j]: open[i] ?? false };
    write(next);
  }
  function copy(i: number) {
    const next = [...list];
    next.splice(i + 1, 0, structuredClone(list[i]) as Json);
    write(next);
  }
  function remove(i: number) {
    write(list.filter((_, k) => k !== i));
    open = {};
  }
</script>

<div class="list" role="group" aria-label={label}>
  {#each list as item, i (i)}
    {@const isOpen = open[i] ?? false}
    {@const name = t("modengine.maps_editor.item_n", { name: label, n: i + 1 })}
    <section class="card" class:open={isOpen} aria-label={name}>
      <header>
        <button type="button" class="title" aria-expanded={isOpen} onclick={() => (open = { ...open, [i]: !isOpen })}>
          {#if isOpen}<IconChevronDown />{:else}<IconChevronRight />{/if}
          <span class="n">{i + 1}</span>
          <span class="sum">{summaryOf(item) || t("modengine.maps_editor.item_empty")}</span>
        </button>
        <Menu
          align="end"
          items={[
            { label: t("modengine.maps_editor.item_up"), disabled: i === 0, onselect: () => move(i, -1) },
            { label: t("modengine.maps_editor.item_down"), disabled: i === list.length - 1, onselect: () => move(i, 1) },
            { label: t("modengine.maps_editor.item_copy"), onselect: () => copy(i) },
          ]}
        >
          {#snippet trigger({ props })}
            <IconButton icon={IconMore} label={t("modengine.maps_editor.item_more", { name })} {...props} />
          {/snippet}
        </Menu>
        <IconButton icon={IconClose} label={t("modengine.maps_editor.item_remove", { name })} onclick={() => remove(i)} />
      </header>
      {#if isOpen && field.item}
        <div class="body">
          <SchemaField table={{ fields: field.item.fields ?? [], path: [...at, i], on: field.key, within: name }} keep={at.length + 1} />
        </div>
      {/if}
    </section>
  {/each}
  <Button size="sm" variant="ghost" onclick={add}>{t("modengine.maps_editor.item_add", { name: label })}</Button>
</div>

<style>
  .list {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-1);
    min-width: 0;
  }

  .list > :global(button) {
    align-self: flex-start;
  }

  .card {
    border: 1px solid var(--qm-border);
    border-radius: var(--qm-radius-sm);
    background: var(--qm-panel);
  }

  .card.open {
    border-color: var(--qm-border-strong);
  }

  header {
    display: flex;
    align-items: center;
    gap: 2px;
    padding-right: 2px;
  }

  .title {
    display: flex;
    flex: 1;
    align-items: center;
    gap: var(--qm-space-1);
    min-width: 0;
    min-height: 28px;
    padding: 0 var(--qm-space-1);
    border: none;
    background: none;
    color: inherit;
    font-size: var(--qm-text-12);
    text-align: left;
  }

  .n {
    color: var(--qm-text-muted);
    font-variant-numeric: tabular-nums;
  }

  .sum {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .body {
    padding: 0 var(--qm-space-2) var(--qm-space-1);
    border-top: 1px solid var(--qm-border);
  }
</style>
