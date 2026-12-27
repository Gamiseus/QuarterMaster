<script lang="ts">
  import { t } from "../../lib/i18n.svelte";
  import { Button, Dialog } from "../../components/ui";
  import { engine } from "../../lib/stores/engine.svelte";
  import { unsavedWork } from "../../lib/stores/unsaved.svelte";

  let busy = $state(false);
  let kept: string[] = [];
  /** The one tool it is about, when a tab is closed. */
  const only = $derived(engine.pendingLeave?.of ?? null);
  /** What the question is about; while it saves and closes, what it was about. */
  const dirty = $derived.by(() => {
    if (engine.pendingLeave && !busy) kept = unsavedWork().filter((w) => !only || w.view === only).map((w) => w.name);
    return kept;
  });

  async function saveAll() {
    const of = only;
    busy = true;
    try {
      if (of) await engine.saveTool(of);
      else
      // What comes next leaves the mod: it does not wait for a check.
      await engine.saveAll(false);
    } finally {
      busy = false;
    }
    // A file that could not be saved (changed on disk, an error) keeps the screen where it is.
    engine.pendingLeave?.resolve(of ? !engine.dirtyIn(of) : !engine.hasUnsaved);
  }

  function dontSave() {
    if (only) engine.discardTool(only);
    else engine.discardAll();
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
    <Button variant="primary" disabled={busy} aria-busy={busy} data-autofocus="" onclick={saveAll}>{only ? t("common.save") : t("modengine.unsaved_dialog.save_all")}</Button>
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
