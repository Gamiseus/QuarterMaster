<script lang="ts">
  import { t } from "../../../lib/i18n.svelte";
  import type { OrderItem } from "../../../lib/patches/order";

  interface Props {
    now: OrderItem[];
    after: OrderItem[];
    /** The patch that moves. */
    id: string;
    modName: (id: string) => string;
  }

  let { now, after, id, modName }: Props = $props();

  /** The part of the order the move changes, with one patch around it. */
  const changed = $derived(now.flatMap((x, i) => (x.id === after[i]?.id ? [] : [i])));
  const from = $derived(Math.max(0, (changed[0] ?? 0) - 1));
  const to = $derived((changed.at(-1) ?? 0) + 2);
</script>

<div class="compare">
  {#each [[t("mods.order_view.order_now"), now], [t("mods.order_view.order_after"), after]] as const as [label, list] (label)}
    <div>
      <p class="qm-muted">{label}</p>
      <ol start={from + 1} aria-label={label}>
        {#each list.slice(from, to) as x (x.id)}
          <li class={{ moved: x.id === id }}>{x.name} <span class="qm-muted">{modName(x.mod)}</span></li>
        {/each}
      </ol>
    </div>
  {/each}
</div>

<style>
  .compare {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(14em, 1fr));
    gap: var(--qm-space-3) var(--qm-space-5);
    margin-bottom: var(--qm-space-3);
  }

  p,
  ol {
    margin: 0;
  }

  ol {
    padding-left: 2.2em;
  }

  .moved {
    font-weight: 600;
  }

  .moved .qm-muted {
    font-weight: 400;
  }
</style>
