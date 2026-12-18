<script lang="ts">
  import { qm, t } from "../../../lib/i18n.svelte";
  import { untrack } from "svelte";
  import { IconClose } from "../../../components/icons";
  import { Button, Callout, EmptyState, IconButton, ScrollRegion, Select, Skeleton } from "../../../components/ui";
  import type { PatchExecutionRecord, StackMode } from "../../../lib/bindings";
  import { waitingNotes } from "../../../lib/diagnostics/health";
  import { modOfName } from "../../../lib/patches/compat";
  import { orderNotes, stackSentences, unlistedConflicts } from "../../../lib/patches/explain";
  import { stackModes } from "../../../lib/patches/stacks";
  import { app } from "../../../lib/stores/app.svelte";
  import { loadOrder } from "../../../lib/stores/loadorder.svelte";
  import { mods } from "../../../lib/stores/mods.svelte";
  import { patches } from "../../../lib/stores/patches.svelte";
  import { patchView } from "../../../lib/stores/patchview.svelte";
  import { profiles } from "../../../lib/stores/profiles.svelte";
  import { lineRules } from "../../../lib/stores/linerules.svelte";
  import { stacking } from "../../../lib/stores/stacking.svelte";
  import AllOrder from "./AllOrder.svelte";
  import AssetsView from "./AssetsView.svelte";
  import DiffView from "./DiffView.svelte";
  import OrderView from "./OrderView.svelte";
  import FileList from "./FileList.svelte";
  import FixesView from "./FixesView.svelte";
  import PatchInspector from "./PatchInspector.svelte";
  import PatchNotes from "./PatchNotes.svelte";
  import PatchStrip from "./PatchStrip.svelte";
  import LineRulesNotice from "./LineRulesNotice.svelte";
  import StackingNotice from "./StackingNotice.svelte";
  import StackModeDialog from "./StackModeDialog.svelte";
  import StackView from "./StackView.svelte";

  /** One line under the view switcher saying what the picked view is for. */
  const VIEW_NOTES = $derived({
    changes: t("mods.patches_view.note_changes"),
    order: t("mods.patches_view.note_order"),
    fixes: t("mods.patches_view.note_fixes"),
    assets: t("mods.patches_view.note_assets"),
  });

  let modFilter = $state("");
  /** The stacking mode being previewed before Apply. */
  let modeDraft = $state<StackMode>("dependencies");
  let modeOpen = $state(false);
  /** Remounts the Select after a cancelled change, so it shows the mode in use again. */
  let modeKey = $state(0);

  const vanilla = $derived(profiles.activeSummary?.is_builtin ?? false);
  // While a write's new simulation runs, the last one stays on screen (and the views keep their state).
  const sim = $derived(loadOrder.shown);
  const stats = $derived(sim.status === "ready" ? sim.data.file_stats : []);
  /** Why patched files were not (all) compiled with the game's Lua, when they were not. */
  const compileNote = $derived(sim.status === "ready" ? sim.data.compile_check.note : null);
  /** The mods to look up a rung's patch in: the mod its id names, else every enabled mod. */
  const modsOf = (id: string) => {
    const mod = modOfName(id);
    return mod ? [mod] : (profiles.active?.enabled_mods ?? []);
  };
  /** A patch's name from its mod's patch list, else its id. */
  function patchName(id: string): string {
    for (const m of modsOf(id)) {
      const entry = patches.get(m);
      if (entry.status !== "ready") continue;
      const found = entry.data.find((p) => p.patch_id === id || `${m}:${p.patch_id}` === id);
      if (found?.name) return qm(found.name);
    }
    return id;
  }
  /** Order rules and places the simulation does not use, each with the patch and why (G15). */
  const orderList = $derived(sim.status === "ready" ? orderNotes(sim.data, patchName) : []);
  // The patch lists the unused places need for their names.
  const rungMods = $derived(
    sim.status === "ready" ? [...new Set((sim.data.invalid_rungs ?? []).flatMap((r) => modsOf(r.patch_id)))] : [],
  );
  $effect(() => {
    const ids = rungMods;
    if (ids.length > 0) untrack(() => patches.loadAll(ids));
  });
  /** Adjusted copies the game skips while their mod is off (D19). */
  const waiting = $derived(sim.status === "ready" ? waitingNotes(sim.data.fix_bindings) : []);
  /** Conflicts no file lists (a module, a `[vars]` name): counted in the summary, so shown here. */
  const unlisted = $derived(sim.status === "ready" ? unlistedConflicts(sim.data.conflicts, stats) : []);
  const dismissed = $derived(sim.status === "ready" ? (sim.data.dismissed_conflicts ?? []) : []);
  const modNames = $derived(
    { qm_glue: t("common.your_adjustments"), ...Object.fromEntries((mods.list.status === "ready" ? mods.list.data : []).map((m) => [m.id, m.name])) } as Record<string, string>,
  );
  const canMutate = $derived(app.startupDone);
  /** Views that use the patch inspector; the narrow layout hides it for the others. */
  const inspectorShown = $derived(
    patchView.view === "changes" || (patchView.view === "order" && patchView.orderScope === "file"),
  );
  /** With no patch picked there is nothing to detail: the file keeps the column's width. */
  const inspectorEmpty = $derived(!patchView.detail);
  let diffView = $state<DiffView>();
  /** Fixes and Assets are about the whole profile: no file list or patch details beside them. */
  const wholeProfile = $derived(patchView.view === "fixes" || patchView.view === "assets");
  const modName = (id: string) => modNames[id] ?? id;
  /** The selected patch's stacking notes in the shown file. */
  const stackNotes = $derived(
    patchView.patch && patchView.diff.status === "ready"
      ? stackSentences(patchView.patch, patchView.diff.data.result.stacks ?? [], modName)
      : [],
  );

  /** The selected patch's record in the shown file. */
  const selectedRecord = $derived(
    patchView.patch && patchView.diff.status === "ready"
      ? (patchView.diff.data.result.records.find((r) => r.patch_id === patchView.patch) ?? null)
      : null,
  );

  function pickMode(mode: StackMode) {
    if (mode === stacking.mode) return;
    modeDraft = mode;
    modeOpen = true;
  }

  // A closed dialog leaves the Select on the mode in use.
  $effect(() => {
    if (!modeOpen) untrack(() => modeKey++);
  });

  // While the stacking notice is unseen, check what dependency order would change.
  $effect(() => {
    void stacking.ensure();
  });

  function summary(records: PatchExecutionRecord[]): string {
    const applied = records.filter((r) => r.status === "applied").length;
    const broken = records.filter((r) => ["zero_matches", "count_mismatch", "aborted"].includes(r.status)).length;
    return broken > 0 ? t("mods.patches_view.summary_broken", { applied, broken }) : t("mods.patches_view.summary", { applied });
  }

  // Show the first file when nothing is picked yet, or when the picked file is no longer changed.
  $effect(() => {
    if (stats.length === 0) return;
    if (!patchView.file || !stats.some((s) => s.target_file === patchView.file)) {
      patchView.selectFile(stats[0].target_file);
    }
  });
</script>

{#snippet waitingList()}
  <PatchNotes {unlisted} orderList={[]} {waiting} {modNames} {dismissed} {canMutate} />
{/snippet}

{#snippet views(scopes: boolean)}
  <div class="views" role="group" aria-label={t("mods.patches_tab.view")}>
    <Button size="sm" variant={patchView.view === "changes" ? "secondary" : "ghost"} aria-pressed={patchView.view === "changes"} onclick={() => (patchView.view = "changes")}>{t("mods.patches_tab.changes")}</Button>
    <Button size="sm" variant={patchView.view === "order" ? "secondary" : "ghost"} aria-pressed={patchView.view === "order"} onclick={() => (patchView.view = "order")}>{t("mods.patches_tab.order")}</Button>
    <Button size="sm" variant={patchView.view === "fixes" ? "secondary" : "ghost"} aria-pressed={patchView.view === "fixes"} onclick={() => (patchView.view = "fixes")}>{t("mods.patches_tab.fixes")}</Button>
    <Button size="sm" variant={patchView.view === "assets" ? "secondary" : "ghost"} aria-pressed={patchView.view === "assets"} onclick={() => (patchView.view = "assets")}>{t("mods.patches_tab.assets")}</Button>
    {#if scopes && patchView.view === "order"}
      <span class="sep" aria-hidden="true"></span>
      <Button size="sm" variant={patchView.orderScope === "file" ? "secondary" : "ghost"} aria-pressed={patchView.orderScope === "file"} onclick={() => (patchView.orderScope = "file")}>{t("mods.patches_tab.this_file")}</Button>
      <Button size="sm" variant={patchView.orderScope === "all" ? "secondary" : "ghost"} aria-pressed={patchView.orderScope === "all"} onclick={() => (patchView.orderScope = "all")}>{t("mods.patches_tab.all_patches")}</Button>
      <Button size="sm" variant={patchView.orderScope === "stacks" ? "secondary" : "ghost"} aria-pressed={patchView.orderScope === "stacks"} onclick={() => (patchView.orderScope = "stacks")}>{t("mods.patches_tab.shared_lines")}</Button>
    {/if}
  </div>
{/snippet}

{#snippet viewNote()}
  <p class="qm-muted view-note">{VIEW_NOTES[patchView.view]}</p>
{/snippet}
{#if vanilla}
  <EmptyState title={t("mods.patches_tab.no_patches")} body={t("mods.patches_view.vanilla_text")} />
{:else if sim.status !== "ready" || stats.length === 0}
  <!-- No file to show yet, but the fixes (Waiting ones too) stay reachable. -->
  <div class="patches-wrap bare">
    {@render views(false)}
    {@render viewNote()}
    {#if patchView.view === "fixes"}
      {@render waitingList()}
      <ScrollRegion label={t("mods.patches_tab.fixes")}><FixesView {modNames} {canMutate} /></ScrollRegion>
    {:else if patchView.view === "assets"}
      <ScrollRegion label={t("mods.patches_tab.assets")}><AssetsView {modNames} {canMutate} /></ScrollRegion>
    {:else if sim.status === "loading"}
      <div aria-busy="true" aria-label={t("mods.patches_tab.loading_patches")}><Skeleton lines={6} /></div>
    {:else if sim.status === "error"}
      <Callout tone="danger" title={t("mods.patches_tab.could_not_load_the_patch")}>
        {qm(sim.message)}
        {#snippet action()}<Button size="sm" onclick={() => loadOrder.load().catch(() => {})}>{t("common.retry")}</Button>{/snippet}
      </Callout>
    {:else}
      {@render waitingList()}
      <EmptyState title={t("mods.patches_tab.no_changed_files")} body={t("mods.patches_view.no_files_text")} />
    {/if}
  </div>
{:else}
  <div class="patches-wrap" aria-busy={loadOrder.refreshing}>
  <!-- The view switcher leads the tab and stays put while the columns under it change. -->
  <div class="pt-head">
    {@render views(true)}
    {#key modeKey}
      <Select
        label={t("mods.patches_tab.code_at_shared_lines")}
        title={t("mods.patches_tab.when_several_mods_add_code")}
        items={stackModes()}
        bind:value={() => stacking.mode, (v) => pickMode(v)}
        disabled={!canMutate}
        class="stack-mode"
      />
    {/key}
  </div>
  {@render viewNote()}
  {#if stacking.showNotice}
    <StackingNotice {modNames} {canMutate} />
  {/if}
  {#if lineRules.showNotice}
    <LineRulesNotice {canMutate} />
  {/if}
  <PatchNotes {unlisted} {orderList} {waiting} {compileNote} {modNames} {dismissed} {canMutate} />
  <div class={["patches-tab", { "no-inspector": !inspectorShown, "inspector-empty": inspectorEmpty, "whole-profile": wholeProfile }]}>
    <ScrollRegion label={t("mods.patches_tab.changed_files")} class="pt-files">
      <FileList {stats} selected={patchView.file} {modNames} bind:modFilter onselect={(f) => patchView.selectFile(f)} />
    </ScrollRegion>

    <section class="center" aria-label={t("mods.patches_tab.file_changes")}>
      {#if patchView.view === "fixes"}
        <ScrollRegion label={t("mods.patches_tab.fixes")}><FixesView {modNames} {canMutate} /></ScrollRegion>
      {:else if patchView.view === "assets"}
        <ScrollRegion label={t("mods.patches_tab.assets")}><AssetsView {modNames} {canMutate} /></ScrollRegion>
      {:else if patchView.view === "order" && patchView.orderScope === "all"}
        <ScrollRegion label={t("mods.patches_tab.all_patches_in_order")}><AllOrder {stats} {modNames} /></ScrollRegion>
      {:else if patchView.view === "order" && patchView.orderScope === "stacks"}
        <ScrollRegion label={t("mods.patches_tab.shared_lines")}><StackView {modNames} {canMutate} /></ScrollRegion>
      {:else if patchView.diff.status === "loading"}
        <div aria-busy="true" aria-label={t("mods.patches_tab.loading_the_file")}><Skeleton lines={8} /></div>
      {:else if patchView.diff.status === "error"}
        <Callout tone="danger" title={t("mods.patches_tab.could_not_load_this_file")}>
          {qm(patchView.diff.message)}
          {#snippet action()}<Button size="sm" onclick={() => patchView.refresh()}>{t("common.retry")}</Button>{/snippet}
        </Callout>
      {:else}
        {@const diff = patchView.diff.data}
        {#if patchView.view === "order"}
          <ScrollRegion label={t("mods.patches_tab.patch_order")}>
            <OrderView
              file={diff.result.target_file}
              patchIds={diff.result.records.map((r) => r.patch_id)}
              {modNames}
              {canMutate}
              summary={summary(diff.result.records)}
              edges={sim.status === "ready" ? (sim.data.inferred_edges ?? []).filter((e) => e.target_file === diff.result.target_file) : []}
            />
          </ScrollRegion>
        {:else}
        <PatchStrip
          records={diff.result.records}
          selected={patchView.patch}
          {modNames}
          colourMods={diff.result.mods_touching}
          onselect={(id) => {
            patchView.selectPatch(id);
            diffView?.showPatch(id);
          }}
        />
        <div class="diff"><DiffView bind:this={diffView} {diff} {modNames} {modFilter} focusPatch={patchView.patch} /></div>
        {/if}
      {/if}
    </section>

    <ScrollRegion label={t("mods.patches_tab.patch_details")} class="pt-inspector">
      {#if patchView.detail}
        <div class="inspector-close">
          <IconButton icon={IconClose} label={t("mods.patches_tab.close_patch_details")} onclick={() => patchView.selectPatch(null)} />
        </div>
      {/if}
      {#if !patchView.detail}
        <p class="qm-muted">{t("mods.patches_tab.pick_a_patch_above_the")}</p>
      {:else if patchView.detail.status === "loading"}
        <div aria-busy="true" aria-label={t("mods.patches_tab.loading_the_patch")}><Skeleton lines={5} /></div>
      {:else if patchView.detail.status === "error"}
        <Callout tone="danger" title={t("mods.patches_tab.could_not_load_this_patch")}>
          {qm(patchView.detail.message)}
          {#snippet action()}<Button size="sm" onclick={() => patchView.refresh()}>{t("common.retry")}</Button>{/snippet}
        </Callout>
      {:else}
        <PatchInspector
          detail={patchView.detail.data}
          {modNames}
          {canMutate}
          {stackNotes}
          record={selectedRecord}
          onselect={(id) => patchView.openPatch(id)}
        />
      {/if}
    </ScrollRegion>
  </div>
  </div>
  <StackModeDialog bind:open={modeOpen} mode={modeDraft} {modNames} {canMutate} />
{/if}

<style>
  /* The tab measures itself: the Mods area is narrower than the window by the sidebar. */
  .patches-wrap {
    container-type: inline-size;
    display: flex;
    flex-direction: column;
    min-height: 0;
    height: 100%;
  }

  /* No file grid: the view switcher, then the state or the fixes. */
  .patches-wrap.bare {
    gap: var(--qm-space-3);
    padding-top: var(--qm-space-3);
  }

  .view-note {
    flex: none;
    margin: var(--qm-space-2) 0 0;
    font-size: var(--qm-text-12);
  }

  .pt-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--qm-space-3);
    padding-top: var(--qm-space-3);
  }

  /* Label and trigger on one row. */
  .pt-head :global(.stack-mode) {
    flex-direction: row;
    align-items: center;
    gap: var(--qm-space-2);
  }

  .patches-wrap > :global(.stacking-notice) {
    margin-top: var(--qm-space-3);
  }

  .patches-tab {
    flex: 1;
    display: grid;
    grid-template-columns: minmax(190px, 240px) minmax(0, 1fr) minmax(260px, 340px);
    grid-template-areas: "files center inspector";
    gap: var(--qm-space-4);
    min-height: 0;
    padding-top: var(--qm-space-4);
  }

  .patches-tab :global(.pt-files) {
    grid-area: files;
  }

  .patches-tab :global(.pt-inspector) {
    grid-area: inspector;
  }

  /* No patch picked: no empty column beside the file. */
  .patches-tab.inspector-empty:not(.whole-profile) {
    grid-template-columns: minmax(190px, 240px) minmax(0, 1fr);
    grid-template-areas: "files center";
  }

  .patches-tab.inspector-empty :global(.pt-inspector) {
    display: none;
  }

  /* The close button sits over the top right corner of the details. */
  .inspector-close {
    position: relative;
    z-index: 1;
    display: flex;
    justify-content: flex-end;
    height: 0;
  }

  /* Fixes and Assets take the whole width. */
  .patches-tab.whole-profile {
    grid-template-columns: minmax(0, 1fr);
    grid-template-rows: minmax(0, 1fr);
    grid-template-areas: "center";
  }

  .patches-tab.whole-profile :global(.pt-files),
  .patches-tab.whole-profile :global(.pt-inspector) {
    display: none;
  }

  /* Narrow: the inspector goes under the diff so the code keeps its width. */
  @container (max-width: 1080px) {
    .patches-tab {
      grid-template-columns: minmax(170px, 210px) minmax(0, 1fr);
      grid-template-rows: minmax(0, 3fr) minmax(0, 2fr);
      grid-template-areas:
        "files center"
        "files inspector";
    }

    /* Fixes, All patches and Shared lines do not use the inspector: the center takes its row. */
    .patches-tab.no-inspector {
      grid-template-rows: minmax(0, 1fr);
      grid-template-areas: "files center";
    }

    .patches-tab.no-inspector :global(.pt-inspector) {
      display: none;
    }

    .patches-tab.inspector-empty:not(.whole-profile) {
      grid-template-columns: minmax(170px, 210px) minmax(0, 1fr);
      grid-template-rows: minmax(0, 1fr);
      grid-template-areas: "files center";
    }

    .patches-tab.whole-profile {
      grid-template-columns: minmax(0, 1fr);
      grid-template-areas: "center";
    }
  }

  .center {
    grid-area: center;
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-2);
    min-width: 0;
    min-height: 0;
  }

  .views {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--qm-space-1);
  }

  .sep {
    width: 1px;
    height: 20px;
    margin: 0 var(--qm-space-2);
    background: var(--qm-border);
  }

  .diff {
    flex: 1;
    min-height: 0;
  }

  p {
    margin: 0;
  }
</style>
