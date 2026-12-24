<script lang="ts">
  import { qm, t } from "../../../lib/i18n.svelte";
  import { Badge, Button, Callout, ConfirmDialog, IconButton, Menu, Splitter, Tabs } from "../../../components/ui";
  import { IconMore } from "../../../components/icons";
  import type { MapGroupReport, MapPieceMark } from "../../../lib/bindings";
  import { mapEdits } from "../../../lib/stores/mapedits.svelte";
  import GroupLibrary from "./GroupLibrary.svelte";
  import MapOutline from "./MapOutline.svelte";
  import MapProperties from "./MapProperties.svelte";
  import PiecePicker from "./PiecePicker.svelte";

  interface Props {
    folder: string;
    picked: MapPieceMark | null;
    /** What the group shown put down in the last build. */
    report: MapGroupReport | null;
    /** The map's length, for the curve along it. */
    length: number;
    /** The map type was taken out of the mod. */
    onremoved: () => void;
  }

  let { folder, picked, report, length, onremoved }: Props = $props();

  let tab = $state("properties");
  let confirmDelete = $state(false);
  let catalogueRev = $state(0);
  /** The outline's height once dragged; until then it takes what it needs, up to a third. */
  let outlineH = $state<number | null>(null);
  let boxH = $state(0);
  let allH = $state(0);

  const tabs = $derived([
    { value: "properties", label: t("modengine.maps_editor.properties") },
    { value: "pieces", label: t("modengine.maps_editor.pieces") },
    { value: "library", label: t("modengine.maps_editor.library") },
  ]);
  const title = $derived(typeof mapEdits.doc.name === "string" && mapEdits.doc.name ? mapEdits.doc.name : mapEdits.key);

  // Ctrl+S saves, Ctrl+Z and Ctrl+Y (or Ctrl+Shift+Z) undo and redo, unless a field has the keys.
  function keys(e: KeyboardEvent) {
    if (!(e.ctrlKey || e.metaKey) || e.altKey) return;
    const k = e.key.toLowerCase();
    if (k === "s") {
      e.preventDefault();
      if (mapEdits.dirty) void mapEdits.save();
      return;
    }
    const el = e.target as HTMLElement | null;
    if (el && (el.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(el.tagName))) return;
    if (k === "z" && !e.shiftKey) {
      e.preventDefault();
      mapEdits.undo();
    } else if (k === "y" || (k === "z" && e.shiftKey)) {
      e.preventDefault();
      mapEdits.redo();
    }
  }

  async function remove() {
    if (await mapEdits.remove()) onremoved();
  }
</script>

<svelte:window onkeydown={keys} />

<section class="inspector" aria-label={t("modengine.maps_editor.label", { name: mapEdits.key })} aria-busy={mapEdits.loading} bind:clientHeight={allH}>
  <header class="head">
    <div class="title">
      <h2 title={mapEdits.key}>{title}</h2>
      {#if mapEdits.dirty}
        <Badge tone="warn" title={t("modengine.maps_editor.unsaved")}>{t("modengine.maps_editor.unsaved_badge")}</Badge>
      {:else}
        <Badge tone="ok">{t("modengine.maps_editor.saved_badge")}</Badge>
      {/if}
    </div>
    <div class="actions">
      <Button size="sm" variant="primary" title={t("modengine.maps_editor.save_title")} onclick={() => void mapEdits.save()} disabled={!mapEdits.dirty || mapEdits.saving}>{t("modengine.maps_editor.save")}</Button>
      <Button size="sm" variant="ghost" title={t("modengine.maps_editor.undo_title")} onclick={() => mapEdits.undo()} disabled={!mapEdits.canUndo}>{t("modengine.maps_editor.undo")}</Button>
      <Button size="sm" variant="ghost" title={t("modengine.maps_editor.redo_title")} onclick={() => mapEdits.redo()} disabled={!mapEdits.canRedo}>{t("modengine.maps_editor.redo")}</Button>
      <Menu
        align="end"
        items={[
          { label: t("modengine.maps_editor.revert"), description: t("modengine.maps_editor.revert_text"), disabled: !mapEdits.dirty, onselect: () => mapEdits.discard() },
          { label: t("modengine.maps_editor.delete"), description: t("modengine.maps_editor.delete_text"), danger: true, separatorBefore: true, onselect: () => (confirmDelete = true) },
        ]}
      >
        {#snippet trigger({ props })}
          <IconButton icon={IconMore} label={t("modengine.maps_editor.more")} {...props} />
        {/snippet}
      </Menu>
    </div>
  </header>
  {#if mapEdits.changedOnDisk}
    <Callout tone="warn" title={t("modengine.editor_pane.changed_on_disk")}>
      {t("modengine.maps_editor.changed_text", { name: mapEdits.key })}
      {#snippet action()}
        <Button size="sm" onclick={() => void mapEdits.reload()}>{t("modengine.editor_pane.reload")}</Button>
        <Button size="sm" variant="ghost" onclick={() => void mapEdits.save(true)}>{t("modengine.editor_pane.keep_mine")}</Button>
      {/snippet}
    </Callout>
  {/if}
  {#if mapEdits.error}<Callout tone="danger" title={t("modengine.maps_editor.problem")}>{qm(mapEdits.error) ?? mapEdits.error}</Callout>{/if}
  {#if mapEdits.message}<p class="note" role="status">{qm(mapEdits.message) ?? mapEdits.message}</p>{/if}
  {#each mapEdits.warnings as w, i (i)}<p class="note warn">{qm(w) ?? w}</p>{/each}

  <div class="outline-box" class:sized={outlineH !== null} class:short={allH > 0 && allH < 560} style:height={outlineH !== null ? `${outlineH}px` : undefined} bind:clientHeight={boxH}>
    <MapOutline />
  </div>
  <Splitter
    orientation="horizontal"
    bind:value={() => outlineH ?? boxH, (v) => (outlineH = v)}
    min={72}
    max={Math.max(120, allH - 220)}
    label={t("modengine.maps_editor.resize_outline")}
    onreset={() => (outlineH = null)}
  />

  <Tabs bind:value={tab} {tabs} fill>
    {#snippet content(v)}
      <div class="pane">
        {#if v === "properties"}
          <MapProperties {picked} {report} {length} />
        {:else if v === "pieces"}
          <PiecePicker {folder} rev={catalogueRev} />
        {:else}
          <GroupLibrary {folder} ontaken={() => catalogueRev++} />
        {/if}
      </div>
    {/snippet}
  </Tabs>
</section>

<ConfirmDialog
  bind:open={confirmDelete}
  title={t("modengine.maps_editor.delete_title", { name: mapEdits.key })}
  body={t("modengine.maps_editor.delete_body")}
  confirmLabel={t("modengine.maps_editor.delete")}
  onconfirm={remove}
/>

<style>
  .inspector {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: var(--qm-space-2);
    min-height: 0;
  }

  /* The panel's own boxes, lists and text fields: compact, in the app's colours and focus ring. */
  .inspector :global(:is(input:not([type="range"], [type="checkbox"], [type="radio"]), select, textarea)) {
    min-height: 28px;
    padding: 2px var(--qm-space-2);
    border: 1px solid var(--qm-border-strong);
    border-radius: var(--qm-radius-sm);
    background: var(--qm-canvas);
    color: var(--qm-text);
    font: inherit;
    font-size: var(--qm-text-12);
    transition: border-color var(--qm-dur-fast) var(--qm-ease);
  }

  .inspector :global(:is(input, select, textarea):hover:not(:disabled, [type="range"], [type="checkbox"])) {
    border-color: var(--qm-accent);
  }

  .inspector :global(:is(input, select, textarea)[aria-invalid="true"]) {
    border-color: var(--qm-danger);
  }

  .inspector :global(:is(input, textarea)::placeholder) {
    color: var(--qm-text-muted);
    font-style: italic;
  }

  .inspector :global(input[type="checkbox"]) {
    accent-color: var(--qm-accent);
  }

  .head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--qm-space-2);
  }

  .title {
    display: flex;
    align-items: center;
    gap: var(--qm-space-2);
    min-width: 0;
  }

  h2 {
    margin: 0;
    overflow: hidden;
    font-family: var(--qm-font-sans);
    font-size: var(--qm-text-16);
    letter-spacing: normal;
    text-transform: none;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .actions {
    display: flex;
    align-items: center;
    gap: var(--qm-space-1);
  }

  .note {
    margin: 0;
    font-size: var(--qm-text-12);
  }

  .note.warn {
    color: var(--qm-warn);
  }

  /* The outline takes what it needs up to a third of the panel; the tabs take the rest. */
  .outline-box {
    display: flex;
    flex: 0 1 auto;
    flex-direction: column;
    min-height: 4.5rem;
    max-height: 34%;
    padding: var(--qm-space-1);
    border: 1px solid var(--qm-border);
    border-radius: var(--qm-radius-sm);
    background: var(--qm-surface);
  }

  /* A short panel (a small window) keeps most of its height for the properties. */
  .outline-box.short {
    max-height: 22%;
  }

  .outline-box.sized {
    flex: none;
    max-height: none;
  }

  /* The splitter sits in the gap between the outline and the tabs. */
  .inspector > :global(.qm-splitter) {
    margin: calc(-1 * var(--qm-space-2)) 0;
  }

  .outline-box > :global(.outline) {
    flex: 1;
  }

  /* Its width decides whether a property's label sits beside its control or above it. */
  .pane {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding-right: var(--qm-space-1);
    container: props / inline-size;
  }
</style>
