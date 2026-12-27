<script lang="ts">
  import { qm, t } from "../../lib/i18n.svelte";
  import { IconMore } from "../../components/icons";
  import { Badge, Button, ConfirmDialog, IconButton, Menu, Select, Heading } from "../../components/ui";
  import type { SaveSlotSummary, SaveSummary } from "../../lib/bindings";
  import { dossierText } from "../../lib/saves/dossier";
  import { slotTags, tagText } from "../../lib/saves/tags";
  import { app } from "../../lib/stores/app.svelte";
  import { game } from "../../lib/stores/game.svelte";
  import { profiles } from "../../lib/stores/profiles.svelte";
  import { saves } from "../../lib/stores/saves.svelte";
  import { toasts } from "../../lib/stores/toasts.svelte";
  import NameDialog from "../profiles/NameDialog.svelte";
  import { leftoverNote } from "../../lib/saves/leftover";
  import CleanupDialog from "./CleanupDialog.svelte";
  import CompareDialog from "./CompareDialog.svelte";

  interface Props {
    slot: SaveSlotSummary;
    /** The parsed save, for export; null while it loads. */
    summary: SaveSummary | null;
  }

  let { slot, summary }: Props = $props();

  const UNLOCK_WARNING = $derived(t("saves.slot_header.unlock_warning"));
  const DELETE_ACTIVE = $derived(t("saves.slot_header.delete_active"));

  let renameOpen = $state(false);
  let cloneOpen = $state(false);
  let deleteOpen = $state(false);
  let unlockOpen = $state(false);
  let resetOpen = $state(false);
  let compareOpen = $state(false);
  let cleanupOpen = $state(false);
  let compareWith = $state<string | null>(null);
  let busy = $state(false);

  const p = $derived(slot.profile);
  const builtin = $derived(p.builtin ?? false);
  /** The profiles that start the game on this slot. */
  const players = $derived(profiles.list.filter((x) => (x.linked_save_profile_id ?? "") === p.id).map((x) => x.name));
  const startup = $derived(app.startupDone ? null : t("common.after_startup"));
  const vanillaMismatch = $derived(
    (p.id === "vanilla") !== (profiles.activeSummary?.is_builtin ?? false)
      ? p.id === "vanilla"
        ? t("saves.slot_header.vanilla_slot")
        : t("saves.slot_header.vanilla_profile")
      : null,
  );
  const switchBlocked = $derived(startup ?? (game.isBusy ? t("saves.slot_header.close_to_switch") : vanillaMismatch));
  const activeBusy = $derived(slot.is_active && game.isBusy);

  const cloneBlocked = $derived(startup ?? (activeBusy ? t("saves.slot_header.close_to_clone") : null));
  const resetBlocked = $derived(startup ?? (game.isBusy ? t("saves.slot_header.close_to_reset") : null));
  const cleanupBlocked = $derived(activeBusy ? t("saves.slot_header.close_to_clean") : null);
  const deleteBlocked = $derived(startup ?? (slot.is_active ? DELETE_ACTIVE : null));
  const others = $derived(
    (saves.list ?? []).filter((s) => s.profile.id !== p.id).map((s) => ({ value: s.profile.id, label: s.profile.name })),
  );

  async function act(action: () => Promise<void>, done?: string) {
    if (busy) return;
    busy = true;
    try {
      await action();
      if (done) toasts.info(done);
    } catch {
      // call() already showed the banner or toast.
    } finally {
      busy = false;
    }
  }

  const switchSlot = () => act(() => saves.activate(p.id), t("saves.slot_header.switched", { name: p.name }));

  const lock = () => act(() => saves.setLock(p.id, true), t("saves.slot_header.locked", { name: p.name }));

  async function exportDossier() {
    if (!summary) return;
    await act(async () => {
      const file = await saves.exportDossier(p.name, dossierText(summary, p));
      if (file) toasts.info(t("saves.slot_header.dossier_saved", { file }));
    });
  }

  function pickCompare(v: string | undefined) {
    if (!v) return;
    compareWith = v;
    compareOpen = true;
  }

  const more = $derived(
    builtin
      ? [
          { label: t("saves.slot_header.export_dossier"), disabled: summary === null, onselect: exportDossier },
          {
            label: t("saves.slot_header.reset_more"),
            separatorBefore: true,
            disabled: resetBlocked !== null,
            disabledReason: resetBlocked ?? undefined,
            onselect: () => (resetOpen = true),
          },
        ]
      : [
          { label: t("common.rename_more"), disabled: startup !== null, disabledReason: startup ?? undefined, onselect: () => (renameOpen = true) },
          { label: t("saves.slot_header.export_dossier"), disabled: summary === null, onselect: exportDossier },
          {
            label: t("saves.slot_header.reset_more"),
            disabled: resetBlocked !== null,
            disabledReason: resetBlocked ?? undefined,
            onselect: () => (resetOpen = true),
          },
          {
            label: t("common.delete_more"),
            separatorBefore: true,
            disabled: deleteBlocked !== null,
            disabledReason: deleteBlocked ?? undefined,
            onselect: () => (deleteOpen = true),
          },
        ],
  );
</script>

<header class="head">
  <div class="title">
    <Heading level={1}>{p.name}</Heading>
    {#if slot.is_active}<Badge tone="accent">{t("saves.slot_header.active")}</Badge>{/if}
    {#each slotTags(p) as tag (tag.label)}
      <Badge tone={tag.tone} icon={false}>{tagText(tag.label)}</Badge>
    {/each}
  </div>
  {#if players.length > 0}<p class="qm-muted reason">{t("saves.slot_header.played_by", { profiles: players.join(", ") })}</p>{/if}
  {#if slot.tamper_note}
    <p class="note" role="note">{qm(slot.tamper_note)}</p>
  {/if}
  {#if slot.leftover}
    <div class="leftover" data-testid="save-leftover">
      <p class="note" role="note">{leftoverNote(slot.leftover)}</p>
      <Button size="sm" disabled={startup !== null} onclick={() => (cleanupOpen = true)}>
        {slot.leftover.cleanable.length > 0 ? t("saves.slot_header.clean_up") : t("saves.slot_header.show_them")}
      </Button>
    </div>
  {/if}
  <div class="actions">
    <Button variant="primary" disabled={slot.is_active || switchBlocked !== null || busy} onclick={switchSlot}>
      {t("saves.slot_header.switch_to_this_slot")}
    </Button>
    {#if !builtin}
      <Button disabled={cloneBlocked !== null} onclick={() => (cloneOpen = true)}>{t("common.clone_more")}</Button>
      {#if p.locked_vanilla}
        <Button disabled={startup !== null || busy} onclick={() => (unlockOpen = true)}>{t("saves.slot_header.unlock")}</Button>
      {:else}
        <Button
          disabled={startup !== null || busy}
          title={t("saves.slot_header.refuses_to_launch_a_profile")}
          onclick={lock}>{t("saves.slot_header.lock")}</Button
        >
      {/if}
    {/if}
    {#if others.length > 0}
      <Select class="compare" label={t("saves.slot_header.compare_with_2")} hideLabel placeholder={t("saves.slot_header.compare_with")} items={others} bind:value={() => undefined, pickCompare} />
    {/if}
    <Menu items={more} align="end">
      {#snippet trigger({ props })}
        <IconButton icon={IconMore} label={t("saves.slot_header.more_slot_actions")} {...props} />
      {/snippet}
    </Menu>
  </div>
  {#if !slot.is_active && switchBlocked}
    <p class="qm-muted reason">{switchBlocked}</p>
  {/if}
  {#if builtin}
    <p class="qm-muted reason">{t("saves.slot_header.the_built_in_slot_for")}</p>
  {/if}
</header>

<NameDialog
  bind:open={renameOpen}
  title={t("saves.slot_header.rename_title", { name: p.name })}
  label={t("saves.slot_header.slot_name")}
  submitLabel={t("common.rename")}
  initial={p.name}
  onsubmit={async (name) => {
    await saves.rename(p.id, name);
    toasts.info(t("saves.slot_header.renamed"));
  }}
/>
<NameDialog
  bind:open={cloneOpen}
  title={t("saves.slot_header.clone_title", { name: p.name })}
  label={t("saves.slot_header.new_slot_name")}
  submitLabel={t("common.clone")}
  disabled={cloneBlocked !== null}
  onsubmit={async (name) => {
    await saves.clone(p.id, name);
    toasts.info(t("saves.slot_header.cloned", { name }));
  }}
/>
<ConfirmDialog
  bind:open={deleteOpen}
  title={t("saves.slot_header.delete_title", { name: p.name })}
  body={t("saves.slot_header.delete_body")}
  confirmLabel={t("common.delete")}
  onconfirm={() => saves.remove(p.id).then(() => toasts.info(t("saves.backups_tab.deleted", { name: p.name })))}
/>
<ConfirmDialog
  bind:open={unlockOpen}
  title={t("saves.slot_header.unlock_title", { name: p.name })}
  body={UNLOCK_WARNING}
  confirmLabel={t("saves.slot_header.unlock")}
  onconfirm={() => saves.setLock(p.id, false).then(() => toasts.info(t("saves.slot_header.unlocked", { name: p.name })))}
/>
<ConfirmDialog
  bind:open={resetOpen}
  title={t("saves.slot_header.reset_title", { name: p.name })}
  body={builtin ? t("saves.slot_header.reset_body_vanilla") : t("saves.slot_header.reset_body")}
  confirmLabel={t("common.reset")}
  onconfirm={() => saves.resetSlot(p.id).then(() => toasts.info(t("saves.slot_header.reset_done", { name: p.name })))}
/>
<CompareDialog bind:open={compareOpen} a={p.id} b={compareWith} />
{#if slot.leftover}
  <CleanupDialog bind:open={cleanupOpen} slotId={p.id} slotName={p.name} leftover={slot.leftover} blocked={cleanupBlocked} />
{/if}

<style>
  .head {
    display: flex;
    flex: none;
    flex-direction: column;
    gap: var(--qm-space-2);
  }

  .title {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 0 var(--qm-space-3);
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--qm-space-2);
  }

  .actions :global(.compare) {
    width: auto;
    max-width: 100%;
  }

  .reason,
  .note {
    margin: 0;
    font-size: var(--qm-text-12);
  }

  .note {
    color: var(--qm-warn);
  }

  .leftover {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--qm-space-2);
  }
</style>
