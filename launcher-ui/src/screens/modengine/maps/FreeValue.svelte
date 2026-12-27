<script lang="ts">
  import { t } from "../../../lib/i18n.svelte";
  import { Button, IconButton } from "../../../components/ui";
  import { IconClose } from "../../../components/icons";
  import type { Json, Obj } from "../../../lib/engine/mapedit";
  import FreeValue from "./FreeValue.svelte";

  // A value the schema leaves open (kept for Lua, say): picked as text, a number, yes or no, a
  // list or a table, each part edited the same way, so nothing is typed as code.
  interface Props {
    value: Json | undefined;
    name: string;
    describedby?: string;
    onchange: (v: Json | undefined) => void;
    /** Nested in a list or table: no "unset" choice, a part is taken out with its ×. */
    nested?: boolean;
  }

  let { value, name, describedby, onchange, nested = false }: Props = $props();

  type Kind = "" | "text" | "number" | "bool" | "list" | "table";
  const kindOf = (v: Json | undefined): Kind =>
    v === undefined || v === null ? "" : typeof v === "string" ? "text" : typeof v === "number" ? "number" : typeof v === "boolean" ? "bool" : Array.isArray(v) ? "list" : "table";
  const kind = $derived(kindOf(value));
  const START: Record<Exclude<Kind, "">, Json> = { text: "", number: 0, bool: true, list: [], table: {} };
  let fresh = $state("");

  const list = $derived(Array.isArray(value) ? value : []);
  const table = $derived((value !== null && typeof value === "object" && !Array.isArray(value) ? value : {}) as Obj);
</script>

<div class="free" class:nested>
  <div class="line">
    <select
      class="kind"
      aria-label={t("modengine.maps_editor.free_kind", { name })}
      aria-describedby={describedby}
      value={kind}
      onchange={(e) => {
        const k = e.currentTarget.value as Kind;
        onchange(k === "" ? undefined : START[k]);
      }}
    >
      {#if !nested}<option value="">{t("modengine.maps_editor.default")}</option>{/if}
      <option value="text">{t("modengine.maps_editor.free_text")}</option>
      <option value="number">{t("modengine.maps_editor.free_number")}</option>
      <option value="bool">{t("modengine.maps_editor.free_bool")}</option>
      <option value="list">{t("modengine.maps_editor.free_list")}</option>
      <option value="table">{t("modengine.maps_editor.free_table")}</option>
    </select>
    {#if kind === "text"}
      <input type="text" aria-label={name} value={value as string} onchange={(e) => onchange(e.currentTarget.value)} />
    {:else if kind === "number"}
      <input type="number" step="any" aria-label={name} value={value as number} onchange={(e) => onchange(Number(e.currentTarget.value) || 0)} />
    {:else if kind === "bool"}
      <label class="yes"><input type="checkbox" checked={value === true} onchange={(e) => onchange(e.currentTarget.checked)} />{t("modengine.maps_editor.yes")}</label>
    {/if}
  </div>
  {#if kind === "list"}
    <div class="parts">
      {#each list as item, i (i)}
        <div class="part">
          <FreeValue
            nested
            value={item}
            name={`${name} ${i + 1}`}
            onchange={(v) => {
              const next = [...list];
              next[i] = v ?? null;
              onchange(next);
            }}
          />
          <IconButton icon={IconClose} label={t("modengine.maps_editor.entry_remove", { name: `${name} ${i + 1}` })} onclick={() => onchange(list.filter((_, k) => k !== i))} />
        </div>
      {/each}
      <Button size="sm" variant="ghost" onclick={() => onchange([...list, ""])}>{t("modengine.maps_editor.item_add", { name })}</Button>
    </div>
  {:else if kind === "table"}
    <div class="parts">
      {#each Object.keys(table) as k (k)}
        <div class="part">
          <span class="key">{k}</span>
          <FreeValue nested value={table[k]} name={`${name} ${k}`} onchange={(v) => onchange({ ...table, [k]: v ?? null })} />
          <IconButton
            icon={IconClose}
            label={t("modengine.maps_editor.entry_remove", { name: k })}
            onclick={() => {
              const next = { ...table };
              delete next[k];
              onchange(next);
            }}
          />
        </div>
      {/each}
      <div class="add">
        <input type="text" aria-label={t("modengine.maps_editor.entry_name", { name })} placeholder={t("modengine.maps_editor.entry_name", { name })} bind:value={fresh} />
        <Button
          size="sm"
          variant="ghost"
          disabled={fresh.trim() === "" || fresh.trim() in table}
          onclick={() => {
            onchange({ ...table, [fresh.trim()]: "" });
            fresh = "";
          }}>{t("modengine.maps_editor.entry_add")}</Button
        >
      </div>
    </div>
  {/if}
</div>

<style>
  .free {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .line {
    display: flex;
    align-items: center;
    gap: var(--qm-space-1);
  }

  .line > * {
    flex: 1;
    min-width: 0;
  }

  .line .kind {
    flex: 0 1 calc(var(--qm-text-13) * 8.6);
  }

  .yes {
    display: inline-flex;
    align-items: center;
    gap: var(--qm-space-1);
    font-size: var(--qm-text-12);
  }

  .parts {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding-left: var(--qm-space-2);
    border-left: 2px solid var(--qm-border);
  }

  .parts > :global(button) {
    align-self: flex-start;
  }

  .part {
    display: flex;
    align-items: flex-start;
    gap: var(--qm-space-1);
  }

  .key {
    min-width: calc(var(--qm-text-13) * 4.9);
    padding-top: 6px;
    font-family: var(--qm-font-mono);
    font-size: var(--qm-text-12);
  }

  .add {
    display: flex;
    gap: var(--qm-space-1);
  }

  .add input {
    flex: 1;
    min-width: 0;
  }
</style>
