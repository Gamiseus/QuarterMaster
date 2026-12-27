<script lang="ts">
  import { qm, t } from "../lib/i18n.svelte";
  import { game } from "../lib/stores/game.svelte";
  import { loadOrder } from "../lib/stores/loadorder.svelte";
  import { prelaunch } from "../lib/stores/prelaunch.svelte";
  import { Button } from "./ui";

  // Why Launch is off, or did not work the last time.
  // The error gate cannot be checked: Launch stays off until a retry loads the resolution and the simulation.
  const checkFailed = $derived(
    !prelaunch.vanillaActive && (loadOrder.resolution.status === "error" || loadOrder.simulation.status === "error"),
  );
  const stage = $derived(game.status.stage);
</script>

{#if checkFailed}
  <div class="says">
    <p>{t("components.launch_button.check_failed")}</p>
    <Button size="sm" aria-label={t("components.launch_button.retry_checking_the_load_order")} onclick={() => loadOrder.load().catch(() => {})}>
      {t("common.retry")}
    </Button>
  </div>
{/if}
{#if stage.stage === "failed"}
  <p class="says" role="alert">{qm(stage.reason)}</p>
{/if}

<style>
  .says {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--qm-space-2);
    margin: var(--qm-space-2) var(--qm-space-1) 0;
    color: var(--qm-danger);
    overflow-wrap: anywhere;
  }

  p {
    margin: 0;
  }
</style>
