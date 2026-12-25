<script lang="ts">
  import { t } from "../../../lib/i18n.svelte";
  import { Button, IconButton } from "../../../components/ui";
  import { IconClose } from "../../../components/icons";
  import { getAt, startOf, type Field, type Json, type Obj, type Path } from "../../../lib/engine/mapedit";
  import { editDoc } from "../../../lib/engine/editdoc";
  import { mapEdits } from "../../../lib/stores/mapedits.svelte";
  import SchemaField from "./SchemaField.svelte";

  interface Props {
    /** A table of names to values (field.item: each value). */
    field: Field;
    at: Path;
    label: string;
    keep: number;
  }

  let { field, at, label, keep }: Props = $props();

  const edits = editDoc(mapEdits);

  const table = $derived.by(() => {
    const v = getAt(edits.doc, at);
    return (v !== null && typeof v === "object" && !Array.isArray(v) ? v : {}) as Obj;
  });
  const names = $derived(Object.keys(table));
  let fresh = $state("");
  const taken = $derived(fresh.trim() !== "" && names.includes(fresh.trim()));
  const free = $derived((field.keyOptions ?? []).filter((k) => !names.includes(k)));

  function add() {
    const k = fresh.trim();
    if (k === "" || taken) return;
    const v = field.item ? startOf(field.item, undefined) : "";
    edits.set([...at, k], (v ?? "") as Json);
    fresh = "";
  }
  function remove(k: string) {
    const next = { ...table };
    delete next[k];
    if (Object.keys(next).length === 0) edits.unset(at, keep);
    else edits.set(at, next);
  }
</script>

<div class="map" role="group" aria-label={label}>
  {#each names as k (k)}
    <div class="row">
      <div class="value">
        {#if field.item?.kind === "object"}
          <div class="name">{k}</div>
          <SchemaField table={{ fields: field.item.fields ?? [], path: [...at, k], on: field.key, within: `${label} ${k}` }} keep={at.length + 1} />
        {:else if field.item}
          <SchemaField field={{ ...field.item, key: k, help: "" }} path={at} keep={at.length + 1} parent={field.key} within={label} />
        {/if}
      </div>
      <IconButton icon={IconClose} label={t("modengine.maps_editor.entry_remove", { name: k })} onclick={() => remove(k)} />
    </div>
  {/each}
  <div class="add">
    {#if field.keyOptions}
      <select aria-label={t("modengine.maps_editor.entry_name", { name: label })} bind:value={fresh}>
        <option value="">{t("modengine.maps_editor.pick_one")}</option>
        {#each free as o (o)}<option value={o}>{o}</option>{/each}
      </select>
    {:else}
      <input
        type="text"
        aria-label={t("modengine.maps_editor.entry_name", { name: label })}
        aria-invalid={taken}
        placeholder={t("modengine.maps_editor.entry_name", { name: label })}
        bind:value={fresh}
        onkeydown={(e) => e.key === "Enter" && add()}
      />
    {/if}
    <Button size="sm" variant="ghost" disabled={fresh.trim() === "" || taken} onclick={add}>{t("modengine.maps_editor.entry_add")}</Button>
  </div>
  {#if taken}<p class="error" role="alert">{t("modengine.maps_editor.entry_taken", { name: fresh.trim() })}</p>{/if}
</div>

<style>
  .map {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-1);
    min-width: 0;
  }

  .row {
    display: flex;
    align-items: flex-start;
    gap: var(--qm-space-1);
    padding: 2px 0 2px var(--qm-space-2);
    border-left: 2px solid var(--qm-border);
  }

  .value {
    flex: 1;
    min-width: 0;
  }

  .name {
    padding-top: 6px;
    font-family: var(--qm-font-mono);
    font-size: var(--qm-text-12);
  }

  .add {
    display: flex;
    gap: var(--qm-space-1);
  }

  .add > :first-child {
    flex: 1;
    min-width: 0;
  }

  .error {
    margin: 0;
    color: var(--qm-danger);
    font-size: var(--qm-text-12);
  }
</style>
