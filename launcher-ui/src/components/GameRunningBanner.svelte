<script lang="ts">
  import { qm, t } from "../lib/i18n.svelte";
  import { game } from "../lib/stores/game.svelte";
  import { IconClose } from "./icons";
  import { IconButton } from "./ui";

  const message = $derived(
    qm(game.banner) ?? (game.isRunning ? t("components.game_running_banner.running") : null),
  );
</script>

{#if message}
  <div class="banner" role="status">
    <span>{message}</span>
    {#if game.banner}
      <IconButton icon={IconClose} label={t("common.dismiss")} onclick={() => game.dismissBanner()} />
    {/if}
  </div>
{/if}

<style>
  .banner {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--qm-space-3);
    padding: var(--qm-space-1) var(--qm-space-3) var(--qm-space-1) var(--qm-space-5);
    background: var(--qm-raised);
    border-bottom: 1px solid var(--qm-border);
    box-shadow: inset 3px 0 0 var(--qm-warn);
    color: var(--qm-text);
  }
</style>
