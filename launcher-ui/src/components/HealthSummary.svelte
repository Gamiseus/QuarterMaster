<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import { openConflicts } from "../lib/patches/explain";
  import { app } from "../lib/stores/app.svelte";
  import { fixes } from "../lib/stores/fixes.svelte";
  import { game } from "../lib/stores/game.svelte";
  import { loadOrder } from "../lib/stores/loadorder.svelte";
  import { profiles } from "../lib/stores/profiles.svelte";
  import { saves } from "../lib/stores/saves.svelte";
  import { openConflict, openFixes } from "../screens/mods/mods-view.svelte";
  import { Badge, Tooltip } from "./ui";

  // While a change is checked, the last figures stay: the pane must not jump on every tick.
  const sim = $derived(loadOrder.shown);
  const conflicts = $derived(sim.status === "ready" ? openConflicts(sim.data).length : 0);
  /** Fixes that warn before a launch (D23); they are not conflicts, so they get their own line. */
  const review = $derived(fixes.attention.total);
  const profile = $derived(profiles.activeSummary);
  const slot = $derived(profile?.linked_save_profile_id || null);
</script>

{#if profile && !game.isBusy}
  <p>{profile.name}, {profile.is_builtin ? t("components.launch_says.no_mods") : t("profiles.profile_picker.mods", { count: profile.enabled_count })}</p>
  {#if slot && app.settings?.auto_backup_saves}
    <p class="qm-muted">{t("components.launch_says.backed_up_first", { slot: saves.nameFor(slot) })}</p>
  {/if}
{/if}
{#if sim.status === "error"}
  <p>
    <button type="button" class="qm-link warn" data-testid="health-summary" title={t("components.health_summary.the_check_of_your_mods")} onclick={() => loadOrder.load().catch(() => {})}>
      <Badge tone="warn">{t("components.health_summary.could_not_check_retry")}</Badge>
    </button>
  </p>
{:else if sim.status !== "ready"}
  <p class="qm-muted" data-testid="health-summary" title={t("components.health_summary.checking_how_your_mods_changes")}>{t("common.checking")}</p>
{:else}
  {#if sim.data.total_patches > 0}
    <Tooltip text={t("components.health_summary.patches_are_the_changes_your")} side="right">
      {#snippet children({ props })}
        <p {...props} class="qm-muted" data-testid="health-summary">{t("components.health_summary.patches_ok", { applied: sim.data.applied_patches, total: sim.data.total_patches })}</p>
      {/snippet}
    </Tooltip>
  {/if}
  {#if conflicts > 0}
    <p>
      <button type="button" class="qm-link warn" data-testid="conflict-summary" aria-label={t("components.health_summary.conflicts_open", { count: conflicts })} onclick={openConflict}>
        <Badge tone="warn">{t("components.health_summary.conflicts", { count: conflicts })}</Badge>
      </button>
    </p>
  {/if}
{/if}
{#if review > 0}
  <p>
    <button type="button" class="qm-link warn" data-testid="fix-summary" aria-label={t("components.health_summary.fixes_open", { count: review })} onclick={openFixes}>
      <Badge tone="warn">{t("components.health_summary.fixes_to_review", { count: review })}</Badge>
    </button>
  </p>
{/if}

<style>
  p {
    margin: 0;
    overflow-wrap: anywhere;
  }

  p + p {
    margin-top: 2px;
  }

  .warn {
    color: var(--qm-warn);
  }

  .warn :global(.badge) {
    font-size: var(--qm-text-13);
  }
</style>
