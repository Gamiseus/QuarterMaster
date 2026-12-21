<script lang="ts">
  import { t } from "../../lib/i18n.svelte";
  import { Button, Dialog } from "../../components/ui";
  import { engine, isDirty } from "../../lib/stores/engine.svelte";
  import { sprites } from "../../lib/stores/sprites.svelte";
  import { structures } from "../../lib/stores/structures.svelte";
  import { studio } from "../../lib/stores/studio.svelte";
  import { vehicleEdits } from "../../lib/stores/vehicles.svelte";
  import { mapEdits } from "../../lib/stores/mapedits.svelte";

  let busy = $state(false);
  const dirty = $derived([
    ...engine.files.filter(isDirty).map((f) => f.path),
    ...(studio.dirty && studio.draft ? [t("modengine.unsaved_dialog.patch", { name: studio.draft.name || studio.draft.id || t("modengine.unsaved_dialog.being_written") })] : []),
    ...(sprites.dirty ? [t("modengine.unsaved_dialog.sprite", { name: sprites.mine?.item.name ?? t("modengine.unsaved_dialog.your_sprite") })] : []),
    ...(structures.dirty ? [t("modengine.unsaved_dialog.structure", { name: structures.opened?.key ?? t("modengine.unsaved_dialog.a_structure") })] : []),
    ...(vehicleEdits.dirty ? [t("modengine.unsaved_dialog.vehicle", { name: vehicleEdits.tag })] : []),
    ...(mapEdits.dirty ? [t("modengine.unsaved_dialog.map_type", { name: mapEdits.key })] : []),
  ]);

  async function saveAll() {
    busy = true;
    try {
      await engine.saveAll();
    } finally {
      busy = false;
    }
    // A file that could not be saved (changed on disk, an error) keeps the screen where it is.
    engine.pendingLeave?.resolve(!engine.hasUnsaved);
  }

  function dontSave() {
    engine.discardAll();
    engine.pendingLeave?.resolve(true);
  }
</script>

<Dialog
  bind:open={() => engine.pendingLeave !== null, (v) => !v && engine.pendingLeave?.resolve(false)}
  title={t("modengine.unsaved_dialog.save_your_changes")}
  description={dirty.length === 1 ? t("modengine.unsaved_dialog.one", { name: dirty[0] }) : t("modengine.unsaved_dialog.many", { count: dirty.length })}
  dismissible={!busy}
>
  {#if dirty.length > 1}
    <ul class="files">
      {#each dirty as p (p)}<li>{p}</li>{/each}
    </ul>
  {/if}
  {#snippet footer()}
    <Button variant="ghost" disabled={busy} onclick={() => engine.pendingLeave?.resolve(false)}>{t("common.cancel")}</Button>
    <Button variant="secondary" disabled={busy} onclick={dontSave}>{t("modengine.unsaved_dialog.don_t_save")}</Button>
    <Button variant="primary" disabled={busy} aria-busy={busy} data-autofocus="" onclick={saveAll}>{t("modengine.unsaved_dialog.save_all")}</Button>
  {/snippet}
</Dialog>

<style>
  .files {
    margin: 0;
    padding-left: var(--qm-space-5);
    font-family: var(--qm-font-mono);
    font-size: var(--qm-text-13);
  }
</style>
