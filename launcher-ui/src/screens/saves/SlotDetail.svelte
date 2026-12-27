<script lang="ts">
  import { qm, t } from "../../lib/i18n.svelte";
  import { untrack } from "svelte";
  import { Button, EmptyState, ScrollRegion, Skeleton } from "../../components/ui";
  import type { SaveSummary } from "../../lib/bindings";
  import { app } from "../../lib/stores/app.svelte";
  import { game } from "../../lib/stores/game.svelte";
  import { saves } from "../../lib/stores/saves.svelte";
  import { isEmptySave } from "../../lib/saves/dossier";
  import Backups from "./Backups.svelte";
  import Dossier from "./Dossier.svelte";
  import ModDataSection from "./ModDataSection.svelte";
  import ModsUsed from "./ModsUsed.svelte";
  import Ribbons from "./Ribbons.svelte";
  import SlotHeader from "./SlotHeader.svelte";
  import Soldiers from "./Soldiers.svelte";

  /** The last dossier shown per slot, kept on screen while a refetch runs after an invalidation. */
  let shown = $state<{ id: string; data: SaveSummary } | null>(null);

  const slot = $derived(saves.list?.find((s) => s.profile.id === saves.current) ?? null);
  const id = $derived(slot?.profile.id ?? null);
  const detail = $derived(id ? saves.detail.get(id) : undefined);

  $effect(() => {
    const target = id;
    if (target && detail === undefined) untrack(() => void saves.loadDetail(target));
  });

  $effect(() => {
    if (id && detail?.status === "ready") shown = { id, data: detail.data };
  });

  const summary = $derived(detail?.status === "ready" ? detail.data : shown && shown.id === id ? shown.data : null);

  const startup = $derived(app.startupDone ? null : t("common.after_startup"));
  const activeBusy = $derived(slot?.is_active && game.isBusy);
  const backupBlocked = $derived(startup ?? (activeBusy ? t("saves.common.close_to_back_up") : null));
  const restoreBlocked = $derived(startup ?? (game.isBusy ? t("saves.slot_detail.close_to_restore") : null));
  const changeBlocked = $derived(startup ?? (activeBusy ? t("saves.slot_detail.close_to_change") : null));
</script>

<ScrollRegion class="slot-detail" label={slot?.profile.name ?? t("saves.saves_screen.saves")}>
  {#if !slot}
    {#if saves.list === null}
      <div aria-busy="true" aria-label={t("saves.slot_detail.loading_slot")}><Skeleton lines={6} /></div>
    {:else}
      <EmptyState title={t("saves.slot_detail.no_slots")} body={t("saves.slot_detail.no_slots_text")} />
    {/if}
  {:else}
    <SlotHeader {slot} {summary} />
    <div class="parts">
      <div class="col">
        {#if summary}
          {#if isEmptySave(summary)}
            <EmptyState title={t("saves.dossier_tab.no_progress_yet")} body={t("saves.dossier_tab.empty_text")} />
          {:else}
            <Dossier {summary} />
            <Soldiers {summary} />
          {/if}
        {:else if detail?.status === "error"}
          <div role="alert" class="error">
            <p>{qm(detail.message)}</p>
            <Button size="sm" onclick={() => id && saves.loadDetail(id)}>{t("common.retry")}</Button>
          </div>
        {:else}
          <div aria-busy="true" aria-label={t("saves.slot_detail.loading_dossier")}><Skeleton lines={6} /></div>
        {/if}
      </div>
      <div class="col">
        <Backups profile={slot.profile} {backupBlocked} {restoreBlocked} deleteBlocked={startup} />
        {#if summary}<Ribbons {summary} />{/if}
        <ModsUsed profile={slot.profile} />
        {#if summary?.mod_data && summary.mod_data.length > 0}
          <ModDataSection data={summary.mod_data} profile={slot.profile} blocked={changeBlocked} />
        {/if}
      </div>
    </div>
  {/if}
</ScrollRegion>

<style>
  :global(.slot-detail) {
    min-width: 0;
    min-height: 0;
    padding: var(--qm-space-3) var(--qm-space-4) var(--qm-space-5);
    container-type: inline-size;
  }

  .parts {
    display: grid;
    align-items: start;
    gap: var(--qm-space-4);
    margin-top: var(--qm-space-4);
  }

  .col {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-4);
    min-width: 0;
    container-type: inline-size;
  }

  .col > :global(.empty) {
    padding: 0;
  }

  /* A wide window: what was done on the left, what belongs to the slot on the right. */
  @container (min-width: 60em) {
    .parts {
      grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    }
  }

  /* Figures stand in as many columns as fit. */
  .col :global(.qm-kv) {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 17em), 1fr));
    column-gap: var(--qm-space-5);
  }

  .error p {
    margin: 0 0 var(--qm-space-2);
  }
</style>
