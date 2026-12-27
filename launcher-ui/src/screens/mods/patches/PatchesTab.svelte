<script lang="ts">
  import { qm, t } from "../../../lib/i18n.svelte";
  import { untrack } from "svelte";
  import { IconClose } from "../../../components/icons";
  import { Button, Callout, EmptyState, IconButton, Screen, ScrollRegion, Select, Skeleton } from "../../../components/ui";
  import type { StackMode } from "../../../lib/bindings";
  import { waitingNotes } from "../../../lib/diagnostics/health";
  import { modOfName } from "../../../lib/patches/compat";
  import { orderNotes, stackSentences, unlistedConflicts } from "../../../lib/patches/explain";
  import { recordState } from "../../../lib/patches/state";
  import { stackModes } from "../../../lib/patches/stacks";
  import { app } from "../../../lib/stores/app.svelte";
  import { loadOrder } from "../../../lib/stores/loadorder.svelte";
  import { mods } from "../../../lib/stores/mods.svelte";
  import { patches } from "../../../lib/stores/patches.svelte";
  import { patchSwitch, patchUndoKey } from "../../../lib/stores/patchswitch.svelte";
  import { patchView } from "../../../lib/stores/patchview.svelte";
  import { profiles } from "../../../lib/stores/profiles.svelte";
  import { lineRules } from "../../../lib/stores/linerules.svelte";
  import { stacking } from "../../../lib/stores/stacking.svelte";
  import { modList } from "../modlist-controller.svelte";
  import AllOrder from "./AllOrder.svelte";
  import AssetsView from "./AssetsView.svelte";
  import DiffView from "./DiffView.svelte";
  import OrderView from "./OrderView.svelte";
  import FileList from "./FileList.svelte";
  import FixesView from "./FixesView.svelte";
  import PatchInspector from "./PatchInspector.svelte";
  import PatchNotes from "./PatchNotes.svelte";
  import PatchList from "./PatchList.svelte";
  import LineRulesNotice from "./LineRulesNotice.svelte";
  import StackingNotice from "./StackingNotice.svelte";
  import StackModeDialog from "./StackModeDialog.svelte";
  import StackView from "./StackView.svelte";
  import { panelFocus } from "../../../lib/panel-focus";

  /** One line at the foot saying what the picked view is for. */
  const VIEW_NOTES = $derived({
    changes: t("mods.patches_view.note_changes"),
    fixes: t("mods.patches_view.note_fixes"),
    assets: t("mods.assets_view.sounds_images_and_fonts_that"),
  });

  const ORDER_NOTES = $derived({
    file: t("mods.order_view.drag_a_patch_to_change"),
    all: t("mods.patches_view.note_order"),
    stacks: t("mods.stack_view.lines_where_several_patches_add"),
  });
  /** What the shown file's patches came to, such as "3 applied, 1 broken in this file." */
  const summary = $derived.by(() => {
    if (!ofFile || patchView.diff.status !== "ready") return "";
    const states = patchView.diff.data.result.records.map(recordState);
    const applied = states.filter((s) => s === "applied").length;
    const broken = states.filter((s) => s === "broken").length;
    return broken > 0 ? t("mods.patches_view.summary_broken", { applied, broken }) : t("mods.patches_view.summary", { applied });
  });
  const say = $derived(patchView.view === "order" ? ORDER_NOTES[patchView.orderScope] : VIEW_NOTES[patchView.view]);

  let modFilter = $state("");
  // The profile no longer has the mod the files are filtered by.
  $effect(() => {
    if (modFilter && sim.status === "ready" && !stats.some((s) => s.mods.includes(modFilter))) modFilter = "";
  });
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
  const canMutate = $derived(modList.blocked === null);
  const ready = $derived(!vanilla && sim.status === "ready" && stats.length > 0);
  /** Views about one file: its patches and the picked one stand beside it. */
  const ofFile = $derived(ready && (patchView.view === "changes" || (patchView.view === "order" && patchView.orderScope === "file")));
  /** The place's width in text sizes: larger text leaves room for less. */
  let width = $state(0);
  let ten = $state(130);
  const em = $derived((width / ten) * 10);
  const roomy = $derived(em >= 74);
  const compact = $derived(em < 46);
  /** With no room beside the code, or put away there, the picked patch's details open over it. */
  let sheet = $state(false);
  const DETAILS_KEY = "qm.patches.details";
  let kept = $state(stored() !== "0");
  function stored(): string | null {
    try {
      return localStorage.getItem(DETAILS_KEY);
    } catch {
      return null;
    }
  }
  /** The details stand beside the code. */
  const beside = $derived(roomy && kept);
  function toggleDetails() {
    if (!roomy) {
      sheet = !sheet;
      return;
    }
    kept = !kept;
    sheet = false;
    try {
      localStorage.setItem(DETAILS_KEY, kept ? "1" : "0");
    } catch {
      // The choice then lasts for this visit only.
    }
  }
  /** A file only whole files replace has no patches to list. */
  const hasDetails = $derived(patchView.patch !== null || patchView.diff.status !== "ready" || patchView.diff.data.result.records.length > 0);
  const sheetOpen = $derived(sheet && !beside && ofFile);
  let diffView = $state<DiffView>();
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

  /** The picked patch the code does not scroll to: picked by a click in it, or the first one by itself. */
  let still = $state<string | null>(null);

  /** A patch picked by its name in the order: its details show. */
  function pick(id: string) {
    patchView.selectPatch(id);
    sheet = true;
  }

  $effect(() => {
    if (!patchView.asked) return;
    untrack(() => {
      sheet = true;
      patchView.asked = false;
    });
  });

  function pickInList(id: string) {
    still = null;
    patchView.selectPatch(id);
    diffView?.showPatch(id);
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.defaultPrevented) return;
    const target = e.target as HTMLElement | null;
    if (e.key === "Escape" && sheetOpen && !target?.closest?.('[role="menu"], [role="listbox"], .qm-dialog')) {
      e.preventDefault();
      sheet = false;
      return;
    }
    if (target?.closest?.('input:not([type="checkbox"]), textarea, [contenteditable="true"], .qm-dialog')) return;
    patchUndoKey(e);
  }

  // A file starts with its first patch picked.
  $effect(() => {
    if (patchView.patch || patchView.diff.status !== "ready") return;
    const { records, target_file } = patchView.diff.data.result;
    if (target_file === patchView.file && records.length > 0) {
      still = records[0].patch_id;
      patchView.selectPatch(records[0].patch_id);
    }
  });

  // Show the first file when nothing is picked yet, or when the picked file is no longer changed.
  $effect(() => {
    if (stats.length === 0) return;
    if (!patchView.file || !stats.some((s) => s.target_file === patchView.file)) {
      patchView.selectFile(stats[0].target_file);
    }
  });
</script>

<svelte:window {onkeydown} />

{#snippet waitingList()}
  <PatchNotes {unlisted} orderList={[]} {waiting} {modNames} {dismissed} {canMutate} />
{/snippet}

{#snippet choice(label: string, on: boolean, onclick: () => void)}
  <Button size="sm" variant="ghost" aria-pressed={on} {onclick}>{label}</Button>
{/snippet}

{#snippet views()}
  <div class="qm-segments" role="group" aria-label={t("mods.patches_tab.view")}>
    {@render choice(t("mods.patches_tab.changes"), patchView.view === "changes", () => (patchView.view = "changes"))}
    {@render choice(t("mods.patches_tab.order"), patchView.view === "order", () => (patchView.view = "order"))}
    {@render choice(t("mods.patches_tab.fixes"), patchView.view === "fixes", () => (patchView.view = "fixes"))}
    {@render choice(t("mods.patches_tab.assets"), patchView.view === "assets", () => (patchView.view = "assets"))}
  </div>
{/snippet}

<!-- The file's patches and their switches: over the details where those stand beside the code, else by the files. -->
{#snippet list()}
  {#if patchView.diff.status === "ready" && patchView.view === "changes" && patchView.diff.data.result.records.length > 0}
    <PatchList records={patchView.diff.data.result.records} selected={patchView.patch} {modNames} {canMutate} onselect={pickInList} />
  {/if}
{/snippet}

{#snippet details()}
  <ScrollRegion label={t("mods.patches_tab.patch_details")}>
    {#if patchView.detail?.status === "loading"}
      <div class="pad" aria-busy="true" aria-label={t("mods.patches_tab.loading_the_patch")}><Skeleton lines={5} /></div>
    {:else if patchView.detail?.status === "error"}
      <div class="pad">
        <Callout tone="danger" title={t("mods.patches_tab.could_not_load_this_patch")}>
          {qm(patchView.detail.message)}
          {#snippet action()}<Button size="sm" onclick={() => patchView.refresh()}>{t("common.retry")}</Button>{/snippet}
        </Callout>
      </div>
    {:else if patchView.detail}
      <PatchInspector
        detail={patchView.detail.data}
        {modNames}
        {canMutate}
        {stackNotes}
        {patchName}
        record={selectedRecord}
        switched={patchView.view === "changes" || beside}
        onselect={(id) => patchView.openPatch(id)}
      />
    {/if}
  </ScrollRegion>
{/snippet}

<div class="patches-place" bind:clientWidth={width}>
  <span class="ten" aria-hidden="true" bind:clientWidth={ten}></span>
  <Screen title={t("mods.detail_panel.patches")} scroll={false} views={vanilla ? undefined : views}>
    {#snippet actions()}
      {#if ofFile && hasDetails}
        <Button size="sm" variant="ghost" aria-expanded={beside || sheetOpen} onclick={toggleDetails}>{t("mods.patches_tab.patch_details")}</Button>
      {/if}
    {/snippet}
    {#if vanilla}
      <EmptyState title={t("mods.patches_tab.no_patches")} body={t("mods.patches_view.vanilla_text")} />
    {:else}
      {#if ready && patchView.view === "order"}
        <div class="bar">
          <div class="qm-segments" role="group" aria-label={t("mods.patches_tab.patch_order")}>
            {@render choice(t("mods.patches_tab.this_file"), patchView.orderScope === "file", () => (patchView.orderScope = "file"))}
            {@render choice(t("mods.patches_tab.all_patches"), patchView.orderScope === "all", () => (patchView.orderScope = "all"))}
            {@render choice(t("mods.patches_tab.shared_lines"), patchView.orderScope === "stacks", () => (patchView.orderScope = "stacks"))}
          </div>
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
      {/if}
      <div class="notices">
        {#if ready}
          {#if stacking.showNotice}<StackingNotice {modNames} {canMutate} />{/if}
          {#if lineRules.showNotice}<LineRulesNotice {canMutate} />{/if}
          <PatchNotes {unlisted} {orderList} {waiting} {compileNote} {modNames} {dismissed} {canMutate} />
        {:else if patchView.view !== "assets"}
          {@render waitingList()}
        {/if}
      </div>
      <div class="body" aria-busy={loadOrder.refreshing}>
        {#if patchView.view === "fixes"}
          <!-- No file to show yet: the fixes (Waiting ones too) stay reachable. -->
          <FixesView {modNames} {canMutate} beside={roomy} />
        {:else if patchView.view === "assets"}
          <AssetsView {modNames} {canMutate} beside={roomy} />
        {:else if sim.status === "loading"}
          <div class="pad grow" aria-busy="true" aria-label={t("mods.patches_tab.loading_patches")}><Skeleton lines={6} /></div>
        {:else if sim.status === "error"}
          <div class="pad grow">
            <Callout tone="danger" title={t("mods.patches_tab.could_not_load_the_patch")}>
              {qm(sim.message)}
              {#snippet action()}<Button size="sm" onclick={() => loadOrder.load().catch(() => {})}>{t("common.retry")}</Button>{/snippet}
            </Callout>
          </div>
        {:else if stats.length === 0}
          <EmptyState title={t("mods.patches_tab.no_changed_files")} body={t("mods.patches_view.no_files_text")}>
            {#snippet action()}<Button size="sm" onclick={() => app.goTo("mods")}>{t("common.mods")}</Button>{/snippet}
          </EmptyState>
        {:else if patchView.view === "order" && patchView.orderScope === "all"}
          <ScrollRegion class="sized edge" label={t("mods.patches_tab.all_patches_in_order")}>
            <AllOrder
              {stats}
              {modNames}
              {canMutate}
              onopen={(file, id) => {
                patchView.selectFile(file);
                if (id) patchView.selectPatch(id);
                patchView.orderScope = "file";
              }}
            />
          </ScrollRegion>
        {:else if patchView.view === "order" && patchView.orderScope === "stacks"}
          <ScrollRegion class="sized edge" label={t("mods.patches_tab.shared_lines")}><StackView {modNames} {canMutate} /></ScrollRegion>
        {:else}
          <div class={["of-file", { compact, listed: !beside }]}>
            <div class="files" role="region" aria-label={t("mods.patches_tab.changed_files")}>
              <FileList {stats} selected={patchView.file} {modNames} {compact} bind:modFilter onselect={(f) => patchView.selectFile(f)} />
              {#if !beside}{@render list()}{/if}
            </div>
            <section class="center" aria-label={t("mods.patches_tab.file_changes")}>
              {#if patchView.diff.status === "loading"}
                <div class="pad" aria-busy="true" aria-label={t("mods.patches_tab.loading_the_file")}><Skeleton lines={8} /></div>
              {:else if patchView.diff.status === "error"}
                <div class="pad">
                  <Callout tone="danger" title={t("mods.patches_tab.could_not_load_this_file")}>
                    {qm(patchView.diff.message)}
                    {#snippet action()}<Button size="sm" onclick={() => patchView.refresh()}>{t("common.retry")}</Button>{/snippet}
                  </Callout>
                </div>
              {:else if patchView.view === "order"}
                {@const result = patchView.diff.data.result}
                <ScrollRegion class="sized edge" label={t("mods.patches_tab.patch_order")}>
                  <OrderView
                    file={result.target_file}
                    records={result.records}
                    {modNames}
                    {canMutate}
                    selected={patchView.patch}
                    onselect={pick}
                    edges={sim.data.inferred_edges?.filter((e) => e.target_file === result.target_file) ?? []}
                  />
                </ScrollRegion>
              {:else}
                <DiffView bind:this={diffView} diff={patchView.diff.data} {modNames} {modFilter} focusPatch={patchView.patch} {still} onpick={(id) => { still = id; patchView.selectPatch(id); }} flush />
              {/if}
            </section>
            {#if beside && hasDetails}<aside class="side" aria-label={t("mods.patches_tab.patch_details")}>{@render list()}{@render details()}</aside>{/if}
          </div>
        {/if}
      </div>
      <div class="foot">
        {#if summary}<span class="sum" role="status">{summary}</span>{/if}
        <span class={["say", { short: compact && !modList.blocked }]} title={compact ? say : undefined}>{modList.blocked ?? say}</span>
        <span class="undo">
          {#if patchSwitch.undoName !== null}
            <Button size="sm" variant="ghost" title="{patchSwitch.undoName} (Ctrl+Z)" disabled={!canMutate} onclick={() => void patchSwitch.undo()}>{t("common.undo")}</Button>
          {/if}
          {#if patchSwitch.redoName !== null}
            <Button size="sm" variant="ghost" title="{patchSwitch.redoName} (Ctrl+Y)" disabled={!canMutate} onclick={() => void patchSwitch.redo()}>{t("common.redo")}</Button>
          {/if}
        </span>
      </div>
    {/if}
  </Screen>
  {#if sheetOpen}
    <div class="sheet" role="dialog" {@attach panelFocus} aria-modal="false" aria-label={t("mods.patches_tab.patch_details")}>
      <div class="close"><IconButton icon={IconClose} label={t("mods.patches_tab.close_patch_details")} onclick={() => (sheet = false)} /></div>
      {@render details()}
    </div>
  {/if}
</div>

<StackModeDialog bind:open={modeOpen} mode={modeDraft} {modNames} {canMutate} />

<style>
  .patches-place {
    position: relative;
    display: flex;
    flex: 1;
    min-width: 0;
    min-height: 0;
    font-size: var(--qm-text-13);
  }

  .ten {
    position: absolute;
    visibility: hidden;
    width: 10em;
    height: 0;
  }

  .bar {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--qm-space-1) var(--qm-space-4);
    padding: var(--qm-space-1) var(--qm-space-4);
    border-bottom: 1px solid var(--qm-border);
  }

  /* Label and trigger on one row. */
  .bar :global(.stack-mode) {
    flex-direction: row;
    align-items: center;
    gap: var(--qm-space-2);
  }

  .notices {
    display: flex;
    flex: none;
    flex-direction: column;
    gap: var(--qm-space-2);
    max-height: 45%;
    padding: 0 var(--qm-space-4);
    overflow-y: auto;
  }

  .notices:has(> :global(*)) {
    padding-block: var(--qm-space-2);
    border-bottom: 1px solid var(--qm-border);
  }

  .body {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
  }

  .pad {
    padding: var(--qm-space-3) var(--qm-space-4);
  }

  .grow {
    flex: 1;
  }

  /* The rows inside measure themselves against their list. */
  .patches-place :global(.sized) {
    container-type: inline-size;
  }

  .of-file {
    display: flex;
    flex: 1;
    min-height: 0;
  }

  .of-file.compact {
    flex-direction: column;
  }

  .files {
    display: flex;
    flex: none;
    flex-direction: column;
    width: clamp(15em, 18%, 28em);
    min-height: 0;
    border-right: 1px solid var(--qm-border);
  }

  .listed .files {
    width: clamp(18em, 26%, 28em);
  }

  .files > :global(.patch-list) {
    border-top: 1px solid var(--qm-border);
    border-bottom: 0;
  }

  .compact .files {
    width: auto;
    border-right: 0;
    border-bottom: 1px solid var(--qm-border);
  }

  .compact .files > :global(.patch-list) {
    max-height: 30vh;
  }

  .center {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }

  .center > :global(.diff-view) {
    flex: 1;
  }

  .side {
    display: flex;
    flex: none;
    flex-direction: column;
    width: clamp(24em, 27%, 42em);
    min-height: 0;
    border-left: 1px solid var(--qm-border);
  }

  .sheet {
    position: absolute;
    inset: 0 0 0 auto;
    z-index: var(--qm-z-panel);
    display: flex;
    flex-direction: column;
    width: min(32em, 94%);
    border-left: 1px solid var(--qm-border);
    background: var(--qm-panel);
  }

  .close {
    display: flex;
    flex: none;
    justify-content: flex-end;
    padding: var(--qm-space-1) var(--qm-space-2) 0;
  }

  .foot {
    display: flex;
    flex: none;
    align-items: center;
    gap: var(--qm-space-2);
    min-height: calc(var(--qm-row-h) + 2px);
    padding: 3px var(--qm-space-2) 3px var(--qm-space-4);
    border-top: 1px solid var(--qm-border);
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
  }

  .sum {
    flex: none;
    margin-right: var(--qm-space-2);
    color: var(--qm-text);
  }

  .say {
    min-width: 0;
  }

  /* The code needs the room more than the hint does. */
  .say.short {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .undo {
    display: flex;
    flex: none;
    margin-left: auto;
  }
</style>
