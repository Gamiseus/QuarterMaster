<script lang="ts" module>
  export interface KeyValueItem {
    label: string;
    value: string;
    /** Paths, hashes and ids: monospace, wrapping anywhere. */
    mono?: boolean;
    /** Clicking the value copies it. */
    copy?: boolean;
  }
</script>

<script lang="ts">
  import { t } from "../../lib/i18n.svelte";
  import { toasts } from "../../lib/stores/toasts.svelte";

  interface Props {
    items: KeyValueItem[];
    /** Accessible name of the list. */
    label: string;
    class?: string;
  }

  let { items, label, class: className = "" }: Props = $props();

  async function copy(item: KeyValueItem) {
    try {
      await navigator.clipboard.writeText(item.value);
      toasts.info(t("common.copied"));
    } catch {
      toasts.error(t("common.copy_failed"), t("common.copy_failed_text"));
    }
  }
</script>

<!-- Label and value pairs: a muted label column and a value column. -->
<ul class={["qm-kv", className]} aria-label={label}>
  <!-- By place: two mods can have the same name. -->
  {#each items as item, i (i)}
    <li class="row">
      <span class="key">{item.label}</span>
      {#if item.copy}
        <button
          type="button"
          class={["value", "copy", { mono: item.mono }]}
          aria-label={t("ui.key_value_list.copy", { label: item.label })}
          title={t("common.copy")}
          onclick={() => copy(item)}
        >
          {item.value}
        </button>
      {:else}
        <span class={["value", { mono: item.mono }]}>{item.value}</span>
      {/if}
    </li>
  {/each}
</ul>

<style>
  .qm-kv {
    display: flex;
    flex-direction: column;
    gap: 5px;
    margin: 0;
    padding: 0;
    list-style: none;
    font-size: var(--qm-text-13);
  }

  .row {
    display: grid;
    grid-template-columns: var(--qm-kv-key-w) minmax(0, 1fr);
    gap: 0 var(--qm-space-4);
    align-items: baseline;
  }

  .key {
    color: var(--qm-text-muted);
    overflow-wrap: anywhere;
  }

  .value {
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .mono {
    font-family: var(--qm-font-mono);
    font-size: var(--qm-text-12);
  }

  .copy {
    padding: 0;
    border: 0;
    background: transparent;
    text-align: left;
    text-decoration: underline dotted var(--qm-border-strong);
    text-underline-offset: 3px;
  }

  .copy:hover {
    text-decoration-style: solid;
  }
</style>
