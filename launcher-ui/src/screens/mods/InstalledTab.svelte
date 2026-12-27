<script lang="ts">
  import { t } from "../../lib/i18n.svelte";
  import { untrack } from "svelte";
  import { IconMore, IconPlus } from "../../components/icons";
  import { Button, EmptyState, IconButton, Menu, Screen, ScrollRegion, Skeleton, Splitter } from "../../components/ui";
  import { cssVars } from "../../lib/actions/cssVars";
  import type { ModPatchStatus, ModSummary } from "../../lib/bindings";
  import { clampScale } from "../../lib/settings/typescale";
  import { clampPageWidth, defaultPageWidth, loadSplit, PAGE_MIN, saveSplit, widthClass } from "../../lib/layout/split";
  import { filterRows, sortRows, type FilterChip, type SortColumn } from "../../lib/modlist/filter";
  import { movedBySolver, resolvedPosition, rowKey, type OrderRow } from "../../lib/modlist/order";
  import { assembleStatus } from "../../lib/modlist/status";
  import { collapseRows } from "../../lib/modlist/view";
  import { app } from "../../lib/stores/app.svelte";
  import { installs } from "../../lib/stores/installs.svelte";
  import { loadOrder } from "../../lib/stores/loadorder.svelte";
  import { panelFocus } from "../../lib/panel-focus";
  import { mods } from "../../lib/stores/mods.svelte";
  import { modsView } from "./mods-view.svelte";
  import { patches } from "../../lib/stores/patches.svelte";
  import { profiles } from "../../lib/stores/profiles.svelte";
  import { selection } from "../../lib/stores/selection.svelte";
  import { updates } from "../../lib/stores/updates.svelte";
  import DetailPanel from "./detail/DetailPanel.svelte";
  import UninstallDialog from "./detail/UninstallDialog.svelte";
  import FilterBar, { chipLabel } from "./FilterBar.svelte";
  import { modList } from "./modlist-controller.svelte";
  import ModList from "./ModList.svelte";
  import SeparatorDialogs from "./SeparatorDialogs.svelte";
  import UpdatesNote from "./UpdatesNote.svelte";

  let text = $state("");
  let chips = $state<Set<FilterChip>>(new Set());
  let sort = $state<{ by: SortColumn; down: boolean } | null>(null);
  let table = $state<ReturnType<typeof ModList>>();

  // Another screen asked for a filter (the "updates are ready" toast's Review).
  $effect(() => {
    const wanted = modsView.showChips;
    if (wanted === null) return;
    untrack(() => {
      chips = new Set(wanted);
      text = "";
      modsView.showChips = null;
    });
  });
  let separators = $state<SeparatorDialogs>();
  /** The list's keyboard cursor row. */
  let cursor = $state<string | null>(null);

  // The mod's page has a width of its own and the table takes the rest of the window.
  let windowWidth = $state(1280);
  let areaWidth = $state(0);
  const cls = $derived(widthClass(windowWidth, clampScale(app.settings?.text_scale ?? 1)));
  const narrow = $derived(cls === "narrow");
  /** The width the user dragged to for this window class; null means the default. */
  let chosen = $state<number | null>(null);
  $effect(() => {
    const c = cls;
    untrack(() => (chosen = loadSplit(c)));
  });
  const pageWidth = $derived(chosen === null ? defaultPageWidth(areaWidth) : clampPageWidth(chosen, areaWidth));
  const pageMax = $derived(clampPageWidth(Number.POSITIVE_INFINITY, areaWidth));

  function setWidth(v: number) {
    chosen = v;
    saveSplit(cls, v);
  }

  function resetWidth() {
    chosen = null;
    saveSplit(cls, null);
  }

  // Narrow windows: details open over the list when they are asked for (a click, Enter, another page).
  let overlayOpen = $state(false);

  function openFromRow(e: MouseEvent) {
    const el = e.target as HTMLElement;
    // A tick, the version or a button of the row does its own job and leaves the list in view.
    if (narrow && el.closest('[role="row"][data-key]:not([data-key^="sep:"])') && (el.closest(".state") || !el.closest("button, input"))) overlayOpen = true;
  }

  function closeOverlay() {
    overlayOpen = false;
    const id = selection.focused;
    if (id) document.querySelector<HTMLElement>(`[role="row"][data-key="${CSS.escape(id)}"]`)?.focus();
  }

  // Rebuild from the stores whenever they change and no write is in flight.
  $effect(() => {
    const list = mods.list;
    const profile = profiles.active;
    if (list.status !== "ready" || !profile || modList.busy) return;
    const data = $state.snapshot(list.data);
    const doc = $state.snapshot(profile);
    untrack(() => modList.sync(data, doc));
  });

  const canMutate = $derived(app.startupDone);
  /** Turning on, moving, locking and folding write the active profile. */
  const canEdit = $derived(modList.blocked === null);
  const ready = $derived(mods.list.status === "ready" && profiles.active !== null);
  const modItems = $derived(mods.list.status === "ready" ? mods.list.data : []);
  // Forget patch state of mods that are no longer installed.
  $effect(() => {
    if (mods.list.status !== "ready") return;
    const ids = mods.list.data.map((m) => m.id);
    untrack(() => patches.retain(ids));
  });
  const modsById = $derived(new Map(modItems.map((m) => [m.id, { ...m, enabled: modList.enabled[m.id] ?? m.enabled }])));
  const patchStates = $derived(
    new Map(
      modItems.flatMap((m): [string, ModPatchStatus[]][] => {
        const p = patches.get(m.id);
        return p.status === "ready" ? [[m.id, p.data]] : [];
      }),
    ),
  );
  // Row status needs every enabled mod's patch states, not only the one open in the detail panel.
  $effect(() => {
    if (loadOrder.shown.status !== "ready") return;
    const ids = modItems.filter((m) => modsById.get(m.id)?.enabled && m.patch_count > 0).map((m) => m.id);
    untrack(() => patches.loadAll(ids));
  });
  const status = $derived(
    assembleStatus(
      modItems,
      loadOrder.shown.status === "ready" ? loadOrder.shown.data : null,
      updates.report.status === "ready" ? updates.report.data : null,
      patchStates,
    ),
  );
  const filtering = $derived(text.trim() !== "" || chips.size > 0);
  const visible = $derived.by(() => {
    if (!filtering && !sort) return collapseRows(modList.rows, selection.selected);
    const found = filterRows(modList.rows, modsById, status, text, chips);
    if (sort) return sortRows(found, modsById, sort.by, sort.down);
    // A group none of whose mods match says nothing.
    return found.filter((r, i) => r.kind === "mod" || found[i + 1]?.kind === "mod");
  });
  const counts = $derived.by<Record<FilterChip, number>>(() => {
    const all = [...modsById.values()];
    const enabled = all.filter((m) => m.enabled).length;
    return {
      enabled,
      disabled: all.length - enabled,
      conflicts: all.filter((m) => (status.get(m.id)?.conflicts ?? 0) > 0).length,
      updates: all.filter((m) => status.get(m.id)?.updateAvailable).length,
    };
  });
  const isMod = (r: OrderRow) => r.kind === "mod" && modsById.has(r.id);
  /** Where the page's mod stands among the shown ones: when it is uninstalled, the one that takes its place is next. */
  let place = 0;
  // The page always has a mod: the first one until another is picked.
  $effect(() => {
    if (!ready) return;
    const shown = visible.filter(isMod).map(rowKey);
    const id = selection.focused;
    if (id && modsById.has(id)) {
      if (shown.includes(id)) place = shown.indexOf(id);
      return;
    }
    const gone = id !== null && !id.startsWith("sep:");
    if (narrow && !gone) return;
    const next = shown[Math.min(place, shown.length - 1)] ?? modList.rows.filter(isMod).map(rowKey)[0];
    untrack(() => {
      overlayOpen = false;
      if (!next) return;
      selection.select(next, "replace", []);
      if (gone) table?.show(next);
    });
  });
  // Another page opened a mod, Enter was pressed on one, or one was just installed.
  $effect(() => {
    const asked = modsView.asked;
    if (!asked || !table || !modList.rows.some((r) => isMod(r) && rowKey(r) === asked.id)) return;
    untrack(() => {
      modsView.asked = null;
      if (!visible.some((r) => rowKey(r) === asked.id)) showAll();
      selection.select(asked.id, "replace", []);
      if (asked.page && narrow) overlayOpen = true;
      table?.show(asked.id);
    });
  });
  const resolution = $derived(loadOrder.resolution.status === "ready" ? loadOrder.resolution.data : null);
  const positions = $derived(resolution ? resolvedPosition(resolution) : new Map());
  const moved = $derived(resolution ? movedBySolver(modList.rows, resolution) : new Set<string>());
  // Hidden rows must never be moved or toggled: drop them from the selection when the view changes.
  $effect(() => {
    if (!ready) return;
    const shown = new Set(visible.map(rowKey));
    const selected = selection.selected;
    if ([...selected].every((k) => shown.has(k))) return;
    untrack(() => (selection.selected = new Set([...selected].filter((k) => shown.has(k)))));
  });

  const focusedMod = $derived(selection.focused ? (modsById.get(selection.focused) ?? null) : null);

  // Several mods picked (Ctrl or Shift click, or Select all): one bar acts on all of them.
  const selectedMods = $derived(visible.flatMap((r) => (r.kind === "mod" && selection.selected.has(r.id) ? (modsById.get(r.id) ?? []) : [])));
  const uninstallBlocked = $derived(installs.blockReason("uninstall"));
  const uninstallHeld = $derived(uninstallBlocked ?? (selectedMods.some((m) => m.is_workspace_linked) ? t("mods.mod_list.workspace_mod") : null));
  let removeOpen = $state(false);
  /** The mods the dialog names, captured when it opened. */
  let removeTargets = $state<ModSummary[]>([]);

  function showAll() {
    text = "";
    chips = new Set();
  }

  function askUninstall(list: ModSummary[]) {
    removeTargets = list;
    removeOpen = true;
  }

  const moreItems = $derived([
    ...(modItems.length > 1 ? [{ label: t("mods.filter_bar.select_all"), onselect: () => table?.selectAll() }] : []),
    {
      label: t("mods.filter_bar.add_separator"),
      disabled: !canEdit,
      disabledReason: modList.blocked ?? undefined,
      onselect: () => separators?.edit(null),
    },
  ]);

  function onWindowKey(e: KeyboardEvent) {
    if (e.defaultPrevented) return;
    const target = e.target as HTMLElement | null;
    if (e.key === "Escape" && narrow && overlayOpen && !e.defaultPrevented) {
      if (target?.closest?.('[role="menu"], [role="listbox"], .qm-dialog')) return;
      e.preventDefault();
      closeOverlay();
      return;
    }
    if (!(e.ctrlKey || e.metaKey) || e.altKey) return;
    if (target?.closest?.('input:not([type="checkbox"]):not([type="radio"]), textarea, [contenteditable="true"], dialog, [role="dialog"]')) return;
    const key = e.key.toLowerCase();
    if (key === "z" && !e.shiftKey) {
      e.preventDefault();
      void modList.undo();
    } else if (key === "y" || (key === "z" && e.shiftKey)) {
      e.preventDefault();
      void modList.redo();
    }
  }
</script>

<svelte:window onkeydown={onWindowKey} bind:innerWidth={windowWidth} />

<div class={["installed", { narrow }]} bind:clientWidth={areaWidth} use:cssVars={{ "--qm-page-w": `${pageWidth}px` }}>
  <Screen title={t("mods.mods_screen.mods")} intro={t("mods.mods_screen.intro")} scroll={false}>
  {#snippet actions()}
    {@const blocked = installs.blockReason()}
    {#if updates.eligible.length > 0}
      <Button disabled={blocked !== null} title={blocked ?? undefined} onclick={() => updates.installAll()}>
        {t("mods.filter_bar.update_all", { count: updates.eligible.length })}
      </Button>
    {/if}
    <Menu items={moreItems} align="end">
      {#snippet trigger({ props })}
        <IconButton icon={IconMore} label={t("mods.filter_bar.more_actions")} {...props} />
      {/snippet}
    </Menu>
    <Button disabled={!canMutate} onclick={() => (modsView.adding = true)}><IconPlus />{t("mods.filter_bar.add_mod")}</Button>
  {/snippet}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="list-col" onclick={openFromRow}>
    <div class="top">
      {#if selectedMods.length > 1}
        <div class="selection-bar" role="toolbar" aria-label={t("mods.installed_tab.selected_mods")}>
          <span class="count">{t("mods.installed_tab.selected", { count: selectedMods.length })}</span>
          <Button disabled={!canEdit} onclick={() => void modList.setEnabled(selectedMods.map((m) => m.id), true)}>{t("common.enable")}</Button>
          <Button disabled={!canEdit} onclick={() => void modList.setEnabled(selectedMods.map((m) => m.id), false)}>{t("common.disable")}</Button>
          {#if table && modList.rows.some((r) => r.kind === "separator")}
            <Menu items={table.groupItems(selectedMods.map((m) => m.id))}>
              {#snippet trigger({ props })}<Button {...props} disabled={!canEdit}>{t("mods.mod_list.move_to_group")}</Button>{/snippet}
            </Menu>
          {/if}
          <Button
            variant="danger"
            disabled={!canMutate || uninstallHeld !== null}
            title={uninstallHeld ?? undefined}
            onclick={() => askUninstall(selectedMods)}>{t("mods.common.uninstall_more")}</Button
          >
          <Button class="clear" variant="ghost" onclick={() => (selection.selected = new Set(selection.focused ? [selection.focused] : []))}>{t("common.clear")}</Button>
        </div>
      {:else}
        <FilterBar
          bind:text
          bind:chips
          {counts}
        />
      {/if}
      <UpdatesNote />
    </div>
    <ScrollRegion class="list-scroll edge">
      {#if !ready}
        <div class="skeleton" aria-busy="true" aria-label={t("mods.installed_tab.loading_mods")}>
          {#each [1, 2, 3, 4, 5] as n (n)}
            <Skeleton />
          {/each}
        </div>
      {:else if modItems.length === 0}
        <EmptyState
          title={t("mods.installed_tab.no_mods_installed")}
          body={t("mods.installed_tab.empty_text")}
        >
          {#snippet action()}
            <Button variant="primary" disabled={!canMutate} onclick={() => (modsView.adding = true)}>{t("mods.installed_tab.add_a_mod_from_a")}</Button>
          {/snippet}
        </EmptyState>
      {:else}
        <ModList
          bind:this={table}
          controller={modList}
          {visible}
          {modsById}
          {status}
          {positions}
          {moved}
          blocked={modList.blocked}
          bind:cursor
          bind:sort
          oneditseparator={(sep) => separators?.edit(sep)}
          onremoveseparator={(sep) => separators?.remove(sep)}
          onaddseparator={() => separators?.edit(null)}
          onuninstall={askUninstall}
          {uninstallBlocked}
        />
        {#if filtering && !visible.some((r) => r.kind === "mod")}
          <p class="none">
            {t("mods.installed_tab.no_mods_match_the_filter")}
            {#if text.trim()}
              <button type="button" class="qm-link" onclick={() => (text = "")}>{t("mods.installed_tab.remove_filter", { name: `"${text.trim()}"` })}</button>
            {/if}
            {#each chips as chip (chip)}
              <button type="button" class="qm-link" onclick={() => (chips = new Set([...chips].filter((c) => c !== chip)))}>{t("mods.installed_tab.remove_filter", { name: chipLabel(chip) })}</button>
            {/each}
            {#if chips.size + (text.trim() ? 1 : 0) > 1}
              <button type="button" class="qm-link" onclick={showAll}>{t("mods.installed_tab.show_all", { count: modItems.length })}</button>
            {/if}
          </p>
        {/if}
      {/if}
    </ScrollRegion>
    {#if ready && modItems.length > 0}
      <div class="foot">
        {#if sort}
          <span class="say">{t("mods.installed_tab.sorted_text")}</span>
          <Button size="sm" onclick={() => (sort = null)}>{t("mods.installed_tab.back_to_order")}</Button>
        {:else}
          <span class="say">{modList.blocked ?? t("mods.installed_tab.tick_a_mod_to_turn")}</span>
        {/if}
        <span class="undo">
          {#if modList.undoName !== null}
            <Button size="sm" variant="ghost" title="{modList.undoName} (Ctrl+Z)" disabled={!canEdit} onclick={() => void modList.undo()}>{t("common.undo")}</Button>
          {/if}
          {#if modList.redoName !== null}
            <Button size="sm" variant="ghost" title="{modList.redoName} (Ctrl+Y)" disabled={!canEdit} onclick={() => void modList.redo()}>{t("common.redo")}</Button>
          {/if}
        </span>
      </div>
    {/if}
  </div>
  </Screen>
  {#if !narrow}
    <Splitter bind:value={() => pageWidth, setWidth} min={PAGE_MIN} max={pageMax} after label={t("mods.installed_tab.resize_the_mod_list")} onreset={resetWidth} />
    <aside class="detail" aria-label={t("mods.installed_tab.mod_details")}>
      <DetailPanel
        mod={focusedMod}
        {canMutate}
        blocked={modList.blocked}
      />
    </aside>
  {:else if overlayOpen && focusedMod}
    <div class="overlay" role="dialog" {@attach panelFocus} aria-modal="false" aria-label={t("mods.installed_tab.mod_details")}>
      <DetailPanel
        mod={focusedMod}
        status={status.get(focusedMod.id)}
        {canMutate}
        blocked={modList.blocked}
        onenabledchange={(enabled) => modList.setEnabled([focusedMod.id], enabled)}
        onclose={closeOverlay}
      />
    </div>
  {/if}
</div>

<SeparatorDialogs bind:this={separators} {cursor} />
<UninstallDialog bind:open={removeOpen} targets={removeTargets} />

<style>
  .installed {
    position: relative;
    display: flex;
    flex: 1;
    min-width: 0;
    min-height: 0;
  }

  .list-col {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }

  .top {
    display: flex;
    flex: none;
    flex-direction: column;
    gap: var(--qm-space-2);
    padding: var(--qm-space-2) var(--qm-space-4);
    border-bottom: 1px solid var(--qm-border);
  }

  .detail {
    display: flex;
    flex: none;
    flex-direction: column;
    width: var(--qm-page-w);
    min-height: 0;
    border-left: 1px solid var(--qm-border);
    background: var(--qm-panel);
  }

  .overlay {
    position: absolute;
    inset: 0 0 0 auto;
    z-index: var(--qm-z-panel);
    display: flex;
    flex-direction: column;
    width: min(40em, 94%);
    border-left: 1px solid var(--qm-border);
    background: var(--qm-panel);
  }

  /* In the place of the filters, so the rows stay where they are. */
  .selection-bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }

  .selection-bar .count {
    margin-right: var(--qm-space-2);
    font-weight: 600;
  }

  .selection-bar > :global(.clear) {
    margin-left: auto;
  }

  .skeleton {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-2);
    padding: var(--qm-space-2) var(--qm-space-4);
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

  .say {
    min-width: 0;
  }

  .undo {
    display: flex;
    flex: none;
    margin-left: auto;
  }

  .none {
    display: flex;
    flex-wrap: wrap;
    gap: var(--qm-space-1) var(--qm-space-3);
    margin: 0;
    padding: var(--qm-space-4);
    font-size: var(--qm-text-13);
  }
</style>
