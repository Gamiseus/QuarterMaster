<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import type { GameStage } from "../lib/bindings";
  import { app } from "../lib/stores/app.svelte";
  import { game } from "../lib/stores/game.svelte";
  import { prelaunch } from "../lib/stores/prelaunch.svelte";
  import { IconLaunch } from "./icons";
  import LaunchProblems from "./LaunchProblems.svelte";
  import { Tooltip } from "./ui";

  interface Props {
    /** The folded pane: a small button, its label in a tooltip. */
    small?: boolean;
  }

  let { small = false }: Props = $props();

  const LABELS: Record<GameStage["stage"], () => string> = {
    idle: () => t("components.launch_button.launch"),
    deploying: () => t("common.preparing"),
    waiting_for_steam: () => t("components.launch_button.waiting_for_steam"),
    running: () => t("components.launch_button.running"),
    cleaning_up: () => t("components.launch_button.cleaning_up"),
    failed: () => t("components.launch_button.launch"),
  };

  const stage = $derived(game.status.stage);
  const label = $derived(prelaunch.checking ? t("common.checking") : LABELS[stage.stage]());
  const disabled = $derived(!prelaunch.canLaunch || prelaunch.checking);
</script>

{#if small}
  <Tooltip text={label} side="right">
    {#snippet children({ props })}
      <button {...props} type="button" class="launch small" data-testid="launch-button" aria-label={label} {disabled} onclick={() => prelaunch.request()}>
        <IconLaunch />
      </button>
    {/snippet}
  </Tooltip>
{:else}
  <button type="button" class={["launch", { busy: game.isBusy }]} data-testid="launch-button" {disabled} onclick={() => prelaunch.request()}>{label}</button>
  {#if !app.startupDone}
    <p class="says">{t("common.after_startup")}</p>
  {/if}
  <LaunchProblems />
{/if}

<style>
  .launch {
    display: block;
    width: 100%;
    min-height: calc(var(--qm-text-20) * 2.6);
    padding: 0 var(--qm-space-4) 2px;
    border: 1px solid var(--qm-edge);
    border-radius: var(--qm-radius-sm);
    background: var(--qm-accent);
    color: var(--qm-accent-contrast);
    font-family: var(--qm-font-display);
    font-size: var(--qm-text-20);
    font-weight: 600;
    text-align: left;
  }

  .launch:hover:not(:disabled) {
    background: color-mix(in oklab, var(--qm-accent), var(--qm-accent-contrast) 10%);
  }

  .launch:disabled {
    background: var(--qm-raised);
    color: var(--qm-text-muted);
  }

  /* What the game is doing is news, not a button that is off. */
  .launch.busy {
    color: var(--qm-text);
    font-family: var(--qm-font-sans);
    font-size: var(--qm-text-14);
  }

  .launch.small {
    display: grid;
    place-items: center;
    width: var(--qm-row-h);
    min-height: var(--qm-row-h);
    padding: 0;
  }

  .says {
    margin: var(--qm-space-2) var(--qm-space-1) 0;
    overflow-wrap: anywhere;
  }
</style>
