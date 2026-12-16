<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import { isNote } from "../lib/patches/explain";
  import { fixes } from "../lib/stores/fixes.svelte";
  import { loadOrder } from "../lib/stores/loadorder.svelte";
  import { openFixes, openPatches } from "../screens/mods/mods-view.svelte";
  import { Badge } from "./ui";

  const sim = $derived(loadOrder.simulation);
  const conflicts = $derived(sim.status === "ready" ? sim.data.conflicts.filter((c) => !isNote(c) && !(sim.data.dismissed_conflicts ?? []).includes(c.id)).length : 0);
  /** Fixes that warn before a launch (D23); they are not conflicts, so they get their own badge. */
  const review = $derived(fixes.attention.total);
</script>

{#if sim.status === "error"}
  <button type="button" class="retry" data-testid="health-summary" onclick={() => loadOrder.load().catch(() => {})}>
    <Badge tone="warn" title={t("components.health_summary.the_check_of_your_mods")}>{t("components.health_summary.could_not_check_retry")}</Badge>
  </button>
{:else if sim.status !== "ready"}
  <Badge data-testid="health-summary" title={t("components.health_summary.checking_how_your_mods_changes")}>{t("common.checking")}</Badge>
{:else if conflicts > 0}
  <button type="button" class="retry" aria-label={t("components.health_summary.conflicts_open", { count: conflicts })} onclick={openPatches}>
    <Badge tone="warn" data-testid="health-summary">{t("components.health_summary.conflicts", { count: conflicts })}</Badge>
  </button>
{:else}
  <Badge
    tone="ok"
    data-testid="health-summary"
    title={t("components.health_summary.patches_are_the_changes_your")}
    >{t("components.health_summary.patches_ok", { applied: sim.data.applied_patches, total: sim.data.total_patches })}</Badge
  >
{/if}
{#if review > 0}
  <button type="button" class="retry" aria-label={t("components.health_summary.fixes_open", { count: review })} onclick={openFixes}>
    <Badge tone="warn" data-testid="fix-summary">{t("components.health_summary.fixes_to_review", { count: review })}</Badge>
  </button>
{/if}

<style>
  .retry {
    padding: 0;
    border: 0;
    background: transparent;
    cursor: pointer;
  }
</style>
