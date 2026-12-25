<script lang="ts">
  import { qm, t } from "../lib/i18n.svelte";
  import { loadOrder } from "../lib/stores/loadorder.svelte";
  import { prelaunch } from "../lib/stores/prelaunch.svelte";
  import FixButton from "./FixButton.svelte";
  import { Button } from "./ui";

  const errors = $derived(loadOrder.errors);
  const more = $derived(errors.length - 1);
</script>

{#if errors.length > 0}
  <div class="banner" role="alert">
    <span class="message">
      {qm(errors[0].message)}{#if more > 0}<span class="more"> {t("components.blocking_banner.more", { count: more })}</span>{/if}
    </span>
    <div class="actions">
      <FixButton diagnostic={errors[0]} />
      {#if !prelaunch.vanillaActive}
        <Button size="sm" onclick={() => prelaunch.review()}>{t("common.review")}</Button>
      {/if}
    </div>
  </div>
{/if}

<style>
  .banner {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--qm-space-2);
    margin-bottom: var(--qm-space-2);
  }

  .message {
    min-width: 0;
    color: var(--qm-danger);
    overflow-wrap: anywhere;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .more {
    color: var(--qm-text-muted);
  }
</style>
