<script lang="ts">
  import { t } from "../../../lib/i18n.svelte";
  import { Button, IconButton } from "../../../components/ui";
  import { IconClose } from "../../../components/icons";
  import type { Json } from "../../../lib/engine/mapedit";

  interface Props {
    /** numbers: a list of numbers (size: a fixed count, as [dx, dy]); points: a list of [x, y]. */
    kind: "numbers" | "points";
    value: Json | undefined;
    size?: number;
    name: string;
    describedby?: string;
    onchange: (v: Json | undefined) => void;
  }

  let { kind, value, size, name, describedby, onchange }: Props = $props();

  const list = $derived(Array.isArray(value) ? value : []);
  const num = (s: string) => (s.trim() === "" || !Number.isFinite(Number(s)) ? 0 : Number(s));

  function setAt(i: number, v: Json) {
    const next = [...list];
    next[i] = v;
    onchange(next);
  }
  function remove(i: number) {
    const next = list.filter((_, k) => k !== i);
    onchange(next.length > 0 ? next : undefined);
  }
</script>

{#if kind === "numbers" && size}
  <!-- A fixed count: one box each, all set together. -->
  <div class="fixed" role="group" aria-label={name} aria-describedby={describedby}>
    {#each Array.from({ length: size }, (_, i) => i) as i (i)}
      <input
        type="number"
        step="any"
        aria-label={`${name} ${i + 1}`}
        value={typeof list[i] === "number" ? list[i] : ""}
        onchange={(e) => {
          const next = Array.from({ length: size }, (_, k) => (typeof list[k] === "number" ? list[k] : 0));
          next[i] = num(e.currentTarget.value);
          onchange(next);
        }}
      />
    {/each}
  </div>
{:else}
  <div class="items" role="group" aria-label={name} aria-describedby={describedby}>
    {#each list as item, i (i)}
      <div class="item">
        {#if kind === "points"}
          {@const pt = Array.isArray(item) ? item : [0, 0]}
          <span class="n" aria-hidden="true">{i + 1}</span>
          <input type="number" step="any" aria-label={t("modengine.maps_editor.point_x", { name, n: i + 1 })} value={typeof pt[0] === "number" ? pt[0] : 0} onchange={(e) => setAt(i, [num(e.currentTarget.value), typeof pt[1] === "number" ? pt[1] : 0])} />
          <input type="number" step="any" aria-label={t("modengine.maps_editor.point_y", { name, n: i + 1 })} value={typeof pt[1] === "number" ? pt[1] : 0} onchange={(e) => setAt(i, [typeof pt[0] === "number" ? pt[0] : 0, num(e.currentTarget.value)])} />
        {:else}
          <input type="number" step="any" aria-label={`${name} ${i + 1}`} value={typeof item === "number" ? item : 0} onchange={(e) => setAt(i, num(e.currentTarget.value))} />
        {/if}
        <IconButton icon={IconClose} label={t("modengine.maps_editor.entry_remove", { name: `${name} ${i + 1}` })} onclick={() => remove(i)} />
      </div>
    {/each}
    <Button size="sm" variant="ghost" onclick={() => onchange([...list, kind === "points" ? [0, 0] : 0])}>{t("modengine.maps_editor.item_add", { name })}</Button>
  </div>
{/if}

<style>
  .fixed {
    display: flex;
    gap: var(--qm-space-1);
  }

  .fixed input {
    flex: 1;
    min-width: 0;
    max-width: calc(var(--qm-text-13) * 7.4);
  }

  .items {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .items > :global(button) {
    align-self: flex-start;
  }

  .item {
    display: flex;
    align-items: center;
    gap: var(--qm-space-1);
  }

  .item input {
    flex: 1;
    min-width: 0;
    max-width: calc(var(--qm-text-13) * 7.4);
  }

  .n {
    min-width: calc(var(--qm-text-13) * 1.5);
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
    font-variant-numeric: tabular-nums;
  }
</style>
