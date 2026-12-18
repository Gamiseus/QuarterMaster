<script lang="ts">
  import { qm, t } from "../lib/i18n.svelte";
  import type { GameStage } from "../lib/bindings";
  import { game } from "../lib/stores/game.svelte";
  import { loadOrder } from "../lib/stores/loadorder.svelte";
  import { prelaunch } from "../lib/stores/prelaunch.svelte";
  import { Button, Tooltip } from "./ui";

  const LABELS: Record<GameStage["stage"], () => string> = {
    idle: () => t("components.launch_button.launch"),
    deploying: () => t("common.preparing"),
    waiting_for_steam: () => t("components.launch_button.waiting_for_steam"),
    running: () => t("components.launch_button.running"),
    cleaning_up: () => t("components.launch_button.cleaning_up"),
    failed: () => t("components.launch_button.launch"),
  };

  const stage = $derived(game.status.stage);
  // The error gate cannot be checked: Launch stays off until a retry loads the resolution and the simulation.
  const checkFailed = $derived(
    !prelaunch.vanillaActive && (loadOrder.resolution.status === "error" || loadOrder.simulation.status === "error"),
  );
  const label = $derived(prelaunch.checking ? t("common.checking") : LABELS[stage.stage]());
</script>

<div class="launch">
  <Button variant="primary" data-testid="launch-button" disabled={!prelaunch.canLaunch || prelaunch.checking} onclick={() => prelaunch.request()}>
    {label}
  </Button>
  {#if checkFailed}
    <Tooltip text={t("components.launch_button.check_failed")}>
      {#snippet children({ props })}
        <Button
          {...props}
          size="sm"
          variant="ghost"
          aria-label={t("components.launch_button.retry_checking_the_load_order")}
          onclick={() => loadOrder.load().catch(() => {})}
        >
          {t("common.retry")}
        </Button>
      {/snippet}
    </Tooltip>
  {/if}
  {#if stage.stage === "failed"}
    <span class="reason" role="alert" title={qm(stage.reason)}>{qm(stage.reason)}</span>
  {/if}
</div>

<style>
  .launch {
    display: flex;
    align-items: center;
    gap: var(--qm-space-2);
    min-width: 0;
  }

  .reason {
    overflow: hidden;
    max-width: calc(var(--qm-detail-w) / 2);
    color: var(--qm-danger);
    font-size: var(--qm-text-12);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
