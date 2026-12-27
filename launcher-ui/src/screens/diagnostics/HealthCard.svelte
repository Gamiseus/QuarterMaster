<script lang="ts">
  import { qm, t } from "../../lib/i18n.svelte";
  import { Badge, Button, ConfirmDialog, Inset, ScrollRegion, Skeleton, Heading } from "../../components/ui";
  import type { RunEntry } from "../../lib/bindings";
  import { canRepairDll, canRestoreClean, healthRows, type HealthTone } from "../../lib/diagnostics/health";
  import { app } from "../../lib/stores/app.svelte";
  import { diagnostics } from "../../lib/stores/diagnostics.svelte";
  import { game } from "../../lib/stores/game.svelte";
  import { profiles } from "../../lib/stores/profiles.svelte";
  import SafeLaunchDialog from "./SafeLaunchDialog.svelte";

  const TONE_LABEL: Record<HealthTone, string> = $derived({
    ok: t("settings.appearance_card.sample_ok"),
    warn: t("settings.appearance_card.sample_check"),
    danger: t("settings.appearance_card.sample_problem"),
    neutral: t("settings.appearance_card.sample_info"),
  });
  /** Files named in the card and in the clear dialog; the rest are counted. */
  const SHOWN_FILES = 10;

  let repairOpen = $state(false);
  let restoreOpen = $state(false);
  let clearOpen = $state(false);
  let moveOpen = $state(false);
  let causeOpen = $state(false);
  /** The crashed run the dialog looks into; kept while a test run becomes the last run. */
  let causeRun = $state<RunEntry | null>(null);
  let acknowledging = $state(false);

  const report = $derived(diagnostics.health.status === "ready" ? diagnostics.health.data : null);
  /** Problems first, then things to check: the card scrolls, and what needs a look must not sit below the fold. */
  const RANK: Record<HealthTone, number> = { danger: 0, warn: 1, neutral: 2, ok: 2 };
  const rows = $derived(
    report
      ? [...healthRows(report, game.isBusy, profiles.activeSummary?.id ?? null, (id) => profiles.list.find((p) => p.id === id)?.name)].sort(
          (a, b) => RANK[a.tone] - RANK[b.tone],
        )
      : [],
  );
  const canChange = $derived(app.startupDone && !game.isBusy);
  const canRepair = $derived(report !== null && app.startupDone && canRepairDll(report, game.isBusy));
  const canRestore = $derived(report !== null && app.startupDone && canRestoreClean(report, game.isBusy));
  const files = $derived(report?.overwrite_files ?? []);
  const saveFiles = $derived(report?.save_overrides ?? []);

  function findCause() {
    causeRun = report?.last_run ?? null;
    causeOpen = true;
  }

  async function acknowledge() {
    acknowledging = true;
    try {
      await diagnostics.acknowledgeUpdate();
    } catch {
      // call() already showed the banner or toast.
    } finally {
      acknowledging = false;
    }
  }
</script>

{#snippet fileList(label: string, files: string[])}
  <ul class="files" aria-label={label}>
    {#each files.slice(0, SHOWN_FILES) as file (file)}<li>{file}</li>{/each}
    {#if files.length > SHOWN_FILES}
      <li class="qm-muted">{t("common.and_more", { count: files.length - SHOWN_FILES })}</li>
    {/if}
  </ul>
{/snippet}

<section class="health" aria-label={t("diagnostics.health_card.health")}>
  <header class="qm-band">
    <Heading level={2}>{t("diagnostics.health_card.health")}</Heading>
    {#if report}
      <div class="actions">
        {#if game.isBusy}<span class="qm-muted reason">{t("diagnostics.health_card.close_the_game_to_repair")}</span>{/if}
        <Button
          size="sm"
          disabled={!canRepair}
          title={t("diagnostics.health_card.put_the_game_hook_winmm")}
          onclick={() => (repairOpen = true)}>{t("diagnostics.health_card.repair_hook")}</Button
        >
        <Button
          size="sm"
          disabled={!canRestore}
          title={t("diagnostics.health_card.remove_quartermaster_s_files_from")}
          onclick={() => (restoreOpen = true)}>{t("diagnostics.health_card.restore_clean")}</Button
        >
      </div>
    {/if}
  </header>
  {#if !report}
    <div class="pad" aria-busy="true" aria-label={t("diagnostics.health_card.checking_the_game_folder")}><Skeleton lines={5} /></div>
  {:else}
    <ScrollRegion class="card-scroll edge" label={t("diagnostics.health_card.health_details")}>
      <ul class="rows" aria-label={t("diagnostics.health_card.health_checks")}>
        {#each rows as row (row.label)}
          <li class="row">
            <span class="label">{row.label}</span>
            <Badge tone={row.tone}>{TONE_LABEL[row.tone]}</Badge>
            <div class="detail">
              <span>{qm(row.detail)}</span>
              {#if row.action === "clear_overwrite"}
                {#if files.length > 0}
                  <Inset>{@render fileList(t("diagnostics.health_card.overwrite_files"), files)}</Inset>
                {/if}
                <Button size="sm" disabled={!canChange} onclick={() => (clearOpen = true)}>{t("diagnostics.health_card.clear_overwrite_folder")}</Button>
              {:else if row.action === "move_save_files"}
                <Inset>{@render fileList(t("health.save_folder"), saveFiles)}</Inset>
                <Button size="sm" disabled={!canChange} onclick={() => (moveOpen = true)}>{t("diagnostics.health_card.move_save_files")}</Button>
              {:else if row.action === "acknowledge_update"}
                <Button size="sm" disabled={!app.startupDone || acknowledging} onclick={acknowledge}>{t("diagnostics.health_card.mark_as_checked")}</Button>
              {:else if row.action === "find_cause"}
                <Button size="sm" disabled={!canChange} onclick={() => findCause()}>{t("diagnostics.health_card.find_the_cause")}</Button>
              {/if}
            </div>
          </li>
        {/each}
      </ul>
    </ScrollRegion>
  {/if}
</section>

<SafeLaunchDialog bind:open={causeOpen} run={causeRun} />
<ConfirmDialog
  bind:open={repairOpen}
  title={t("diagnostics.health_card.repair_the_game_hook")}
  body={t("diagnostics.health_card.repair_body")}
  confirmLabel={t("diagnostics.health_card.repair")}
  onconfirm={() => diagnostics.repairDll()}
/>
<ConfirmDialog
  bind:open={restoreOpen}
  title={t("diagnostics.health_card.restore_the_clean_game_folder")}
  body={t("diagnostics.health_card.restore_body")}
  confirmLabel={t("diagnostics.health_card.restore")}
  onconfirm={() => diagnostics.restoreClean()}
/>
<ConfirmDialog
  bind:open={clearOpen}
  title={t("diagnostics.health_card.clear_the_overwrite_folder")}
  body={t("diagnostics.health_card.clear_body")}
  confirmLabel={t("common.clear")}
  onconfirm={() => diagnostics.clearOverwrite()}
>
  <Inset>{@render fileList(t("diagnostics.health_card.files_to_delete"), files)}</Inset>
</ConfirmDialog>
<ConfirmDialog
  bind:open={moveOpen}
  title={t("diagnostics.health_card.move_save_files_title")}
  body={t("diagnostics.health_card.move_save_files_body")}
  confirmLabel={t("diagnostics.health_card.move_save_files")}
  onconfirm={() => diagnostics.moveSaveFiles()}
>
  <Inset>{@render fileList(t("health.save_folder"), saveFiles)}</Inset>
</ConfirmDialog>

<style>
  .health {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }

  .health > .qm-band {
    padding-inline: var(--qm-space-4);
  }

  .health > :global(.card-scroll) {
    flex: 0 1 auto;
    min-height: 0;
    container-type: inline-size;
  }

  .pad {
    padding: var(--qm-space-3) var(--qm-space-4);
  }

  /* The checks' names and states take the width of the longest, so the texts line up. */
  .rows {
    display: grid;
    grid-template-columns: fit-content(11em) auto minmax(0, 1fr);
    margin: 0;
    padding: 0;
    font-size: var(--qm-text-13);
    list-style: none;
  }

  .row {
    display: grid;
    grid-column: 1 / -1;
    grid-template-columns: subgrid;
    gap: 0 var(--qm-space-3);
    align-items: baseline;
    padding: 5px var(--qm-space-4);
  }

  .row + .row {
    border-top: 1px solid var(--qm-border);
  }

  /* A narrow column: the check and its state on one line, the text under them. */
  @container (max-width: 27rem) {
    .rows {
      grid-template-columns: auto minmax(0, 1fr);
    }

    .detail {
      grid-column: 1 / -1;
    }
  }

  .detail {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--qm-space-2);
    min-width: 0;
  }

  .detail > :global(.qm-inset) {
    align-self: stretch;
  }

  .files {
    margin: 0;
    padding-left: var(--qm-space-4);
    font-family: var(--qm-font-mono);
    font-size: var(--qm-text-12);
    overflow-wrap: anywhere;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--qm-space-1);
  }

  .reason {
    font-size: var(--qm-text-12);
  }
</style>
