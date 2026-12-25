<script lang="ts">
  import { t } from "../../lib/i18n.svelte";
  import { Button, ConfirmDialog, FieldRow, Section, Switch } from "../../components/ui";
  import type { SettingsPatch } from "../../lib/bindings";
  import { formatTimestamp } from "../../lib/saves/format";
  import { app } from "../../lib/stores/app.svelte";
  import { game } from "../../lib/stores/game.svelte";
  import { jobs } from "../../lib/stores/jobs.svelte";
  import { updates } from "../../lib/stores/updates.svelte";

  const s = $derived(app.settings);
  const disabled = $derived(!app.startupDone || !s);
  const checking = $derived(jobs.list.some((j) => j.kind === "updates_refresh"));
  const checkedAt = $derived(updates.report.status === "ready" ? updates.report.data.checked_at : "");

  const own = $derived(updates.launcher);
  /** Swapping the launcher closes it; not while the game or an install is using it. */
  const ownBlocked = $derived(
    !app.startupDone ? t("common.after_startup") : game.isBusy ? t("settings.updates_card.close_game") : updates.installing ? t("settings.updates_card.wait_mods") : null,
  );
  let rollbackOpen = $state(false);

  function save(patch: Partial<SettingsPatch>) {
    app.updateSettings(patch).catch(() => {});
  }
</script>

<Section title={t("settings.updates_card.updates")} level={2} class="settings-card" data-part="updates" tabindex={-1}>
  <div class="own" data-testid="launcher-update">
    <div class="own-text">
      <span class="own-name">{t("settings.updates_card.own_name", { version: own?.current_version ?? "" })}</span>
      <span class="qm-muted own-state">
        {#if !own}
          {t("common.checking")}
        {:else if own.update_available}
          {t("settings.updates_card.available", { version: own.latest_version })}
        {:else if own.release_tag === ""}
          {t("settings.updates_card.not_checked")}
        {:else}
          {t("settings.updates_card.up_to_date")}
        {/if}
      </span>
    </div>
    <div class="own-actions">
      {#if own?.update_available}
        <Button
          size="sm"
          variant="primary"
          disabled={ownBlocked !== null || updates.updatingLauncher}
          title={ownBlocked ?? undefined}
          onclick={() => updates.installLauncher().catch(() => {})}
        >
          {updates.updatingLauncher ? t("common.updating") : t("settings.updates_card.update_restart")}
        </Button>
      {/if}
      {#if own?.rollback_available}
        <Button size="sm" variant="ghost" disabled={ownBlocked !== null || updates.updatingLauncher} title={ownBlocked ?? undefined} onclick={() => (rollbackOpen = true)}>
          {t("settings.updates_card.go_back_to_the_previous")}
        </Button>
      {/if}
    </div>
  </div>
  <div>
    <FieldRow label={t("settings.updates_card.check_for_updates_automatically")} help={t("settings.updates_card.check_help")}>
      <Switch
        label={t("settings.updates_card.check_for_updates_automatically")}
        hideLabel
        {disabled}
        bind:checked={() => s?.auto_check_updates ?? true, (v) => save({ auto_check_updates: v })}
      />
    </FieldRow>
    <FieldRow
      label={t("settings.updates_card.install_mod_updates_automatically")}
      help={t("settings.updates_card.install_help")}
    >
      <Switch
        label={t("settings.updates_card.install_mod_updates_automatically")}
        hideLabel
        {disabled}
        bind:checked={() => s?.auto_install_updates ?? false, (v) => save({ auto_install_updates: v })}
      />
    </FieldRow>
    <FieldRow
      label={t("settings.updates_card.keep_the_old_version_when")}
      help={t("settings.updates_card.keep_help")}
    >
      <Switch
        label={t("settings.updates_card.keep_the_old_version_when")}
        hideLabel
        {disabled}
        bind:checked={() => s?.keep_old_mod_versions ?? false, (v) => save({ keep_old_mod_versions: v })}
      />
    </FieldRow>
  </div>
  <div class="check">
    <Button size="sm" disabled={!app.startupDone || checking} onclick={() => updates.refresh().catch(() => {})}>{t("settings.updates_card.check_now")}</Button>
    <span class="qm-muted when">{t("settings.updates_card.last_checked", { when: checkedAt ? formatTimestamp(checkedAt) : t("settings.updates_card.never") })}</span>
  </div>
</Section>

<ConfirmDialog
  bind:open={rollbackOpen}
  title={t("settings.updates_card.go_back_to_the_previous")}
  body={t("settings.updates_card.rollback_body")}
  confirmLabel={t("settings.updates_card.go_back_and_restart")}
  danger={false}
  onconfirm={() => updates.rollbackLauncher()}
/>

<style>
  .own {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--qm-space-2) var(--qm-space-3);
    padding-bottom: var(--qm-space-2);
    border-bottom: 1px solid var(--qm-border);
  }

  .own-text {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .own-name {
    font-size: var(--qm-text-13);
  }

  .own-state {
    font-size: var(--qm-text-12);
  }

  .own-actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--qm-space-2);
  }

  .check {
    padding-top: var(--qm-space-3);
    border-top: 1px solid var(--qm-border);
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--qm-space-1) var(--qm-space-3);
  }

  .when {
    font-size: var(--qm-text-12);
  }
</style>
