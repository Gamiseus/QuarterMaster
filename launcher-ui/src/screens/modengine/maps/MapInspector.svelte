<script lang="ts">
  import { qm, t } from "../../../lib/i18n.svelte";
  import { Button, Callout, ConfirmDialog, IconButton, Menu, Splitter, Tabs } from "../../../components/ui";
  import { IconMore } from "../../../components/icons";
  import type { MapGroupReport, MapPieceMark } from "../../../lib/bindings";
  import { mapEdits } from "../../../lib/stores/mapedits.svelte";
  import SaveBar from "../SaveBar.svelte";
  import GroupLibrary from "./GroupLibrary.svelte";
  import MapOutline from "./MapOutline.svelte";
  import MapProperties from "./MapProperties.svelte";
  import PiecePicker from "./PiecePicker.svelte";
  import PulledPicture from "./PulledPicture.svelte";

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

  async function remove() {
    if (await mapEdits.remove()) onremoved();
  }
</script>

<section class="inspector" aria-label={t("modengine.maps_editor.label", { name: mapEdits.key })} aria-busy={mapEdits.loading} bind:clientHeight={allH}>
  <header class="qm-band">
    <h2 title={mapEdits.key}>{title}</h2>
    <Menu align="end" items={[{ label: t("modengine.maps_editor.delete"), description: t("modengine.maps_editor.delete_text"), danger: true, onselect: () => (confirmDelete = true) }]}>
      {#snippet trigger({ props })}
        <IconButton icon={IconMore} label={t("modengine.maps_editor.more")} {...props} />
      {/snippet}
    </Menu>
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

  <div class="outline-box" class:sized={outlineH !== null} class:short={allH > 0 && allH < 560} style:height={outlineH !== null ? `${outlineH}px` : undefined} bind:clientHeight={boxH}>
    <!-- A group is nothing without a piece: the next thing to do is there. -->
    <MapOutline onadded={() => (tab = "pieces")} />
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

  <SaveBar dirty={mapEdits.dirty} saving={mapEdits.saving} onrevert={() => mapEdits.discard()}>
    {#if mapEdits.error}<Callout tone="danger" title={t("modengine.maps_editor.problem")}>{qm(mapEdits.error) ?? mapEdits.error}</Callout>{/if}
    {#if mapEdits.message}<p role="status">{qm(mapEdits.message) ?? mapEdits.message}</p>{/if}
    {#each mapEdits.warnings as w, i (i)}<p class="warn">{qm(w) ?? w}</p>{/each}
  </SaveBar>
</section>

<PulledPicture />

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
    min-height: 0;
  }

  /* The panel's own boxes, lists and text fields: compact, in the app's colours and focus ring. */
  .inspector :global(:is(input:not([type="range"], [type="checkbox"], [type="radio"]), select, textarea)) {
    min-height: 28px;
    padding: 2px var(--qm-space-2);
    border: 1px solid var(--qm-edge);
    border-radius: var(--qm-radius-sm);
    background: var(--qm-field);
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

  h2 {
    margin: 0;
    overflow: hidden;
    font-family: var(--qm-font-sans);
    font-size: var(--qm-text-13);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  /* The outline takes what it needs up to a third of the panel; the tabs take the rest. */
  .outline-box {
    display: flex;
    flex: 0 1 auto;
    flex-direction: column;
    min-height: calc(var(--qm-text-13) * 5.5);
    max-height: 34%;
    border-bottom: 1px solid var(--qm-border);
  }

  /* A short panel (a small window) keeps most of its height for the properties. */
  .outline-box.short {
    max-height: 22%;
  }

  .inspector :global(.qm-tabs) {
    gap: 0;
  }

  .inspector :global(.qm-tab-list) {
    padding: 0 var(--qm-space-3);
  }

  .outline-box.sized {
    flex: none;
    max-height: none;
  }

  .outline-box > :global(.outline) {
    flex: 1;
  }

  /* Its width decides whether a property's label sits beside its control or above it. */
  .pane {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: var(--qm-space-2) var(--qm-space-3);
    container: props / inline-size;
  }

  .warn {
    color: var(--qm-warn);
  }
</style>
