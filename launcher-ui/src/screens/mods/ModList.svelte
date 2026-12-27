<script lang="ts">
  import { t } from "../../lib/i18n.svelte";
  import { tick, untrack } from "svelte";
  import type { Action } from "svelte/action";
  import type { Attachment } from "svelte/attachments";
  import {
    dndzone,
    SHADOW_ITEM_MARKER_PROPERTY_NAME,
    type DndEvent,
    type DndZoneAttributes,
    type Options,
  } from "svelte-dnd-action";
  import type { ModSummary, ProfileSeparator } from "../../lib/bindings";
  import { rowKey, type OrderRow } from "../../lib/modlist/order";
  import type { ModStatus } from "../../lib/modlist/status";
  import type { SortColumn } from "../../lib/modlist/filter";
  import { dropTarget, groupTarget, sectionCounts, sectionKeys, sectionStep, stepTarget } from "../../lib/modlist/view";
  import { IconChevronDown } from "../../components/icons";
  import { Menu } from "../../components/ui";
  import { call } from "../../lib/api";
  import { commands } from "../../lib/bindings";
  import { app } from "../../lib/stores/app.svelte";
  import { showEngine } from "../../lib/engine/windows";
  import { installs } from "../../lib/stores/installs.svelte";
  import { updates } from "../../lib/stores/updates.svelte";
  import { columnsFor } from "./columns";
  import { modsView } from "./mods-view.svelte";
  import { selection, type SelectMode } from "../../lib/stores/selection.svelte";
  import type { ModListController } from "./modlist-controller.svelte";
  import ModRow from "./ModRow.svelte";
  import SeparatorRow from "./SeparatorRow.svelte";

  interface Props {
    controller: ModListController;
    visible: OrderRow[];
    modsById: Map<string, ModSummary>;
    status: Map<string, ModStatus>;
    positions: Map<string, { index: number; reasons: string[] }>;
    moved: Set<string>;
    /** Why nothing can be changed now; null when it can. */
    blocked: string | null;
    oneditseparator: (sep: ProfileSeparator) => void;
    onremoveseparator: (sep: ProfileSeparator) => void;
    onaddseparator: () => void;
    onuninstall: (mods: ModSummary[]) => void;
    uninstallBlocked?: string | null;
    /** Keyboard cursor row key (bindable; the screen inserts new separators before it). */
    cursor?: string | null;
    /** The column the mods are sorted by; null is the load order, the only one that counts in the game. */
    sort?: { by: SortColumn; down: boolean } | null;
  }

  let {
    controller,
    visible,
    modsById,
    status,
    positions,
    moved,
    blocked,
    oneditseparator,
    onremoveseparator,
    onaddseparator,
    onuninstall,
    uninstallBlocked = null,
    cursor = $bindable(null),
    sort = $bindable(null),
  }: Props = $props();

  const canMutate = $derived(blocked === null);
  let width = $state(0);
  const columns = $derived(columnsFor(width, 13 * (app.settings?.text_scale ?? 1)));
  const heads = $derived<{ by: SortColumn; label: string }[]>([
    { by: "name", label: t("components.search_box.mod") },
    ...(columns.author ? [{ by: "author" as const, label: t("mods.overview_tab.authors") }] : []),
    ...(columns.category ? [{ by: "category" as const, label: t("mods.overview_tab.category") }] : []),
    ...(columns.changes ? [{ by: "changes" as const, label: t("mods.mod_list.changes") }] : []),
    { by: "version", label: t("common.version") },
  ]);

  /** A column's head: sorts by it, then the other way round, then back to the load order. */
  function sortBy(by: SortColumn) {
    sort = sort?.by !== by ? { by, down: false } : sort.down ? null : { by, down: true };
  }

  /** Matches --qm-dur-fast (120ms) in tokens.css; dnd needs the number. */
  const FLIP_MS = 120;
  const reducedMotion = typeof matchMedia === "function" && matchMedia("(prefers-reduced-motion: reduce)").matches;
  const flipMs = reducedMotion ? 0 : FLIP_MS;

  /** Rows slide to their new place; unlike svelte's flip they are not stretched when a row's height changes. */
  const shift = (_: Element, { from, to }: { from: DOMRect; to: DOMRect }) => ({
    duration: flipMs,
    css: (_t: number, u: number) => `transform: translateY(${u * (from.top - to.top)}px)`,
  });

  type Item = { id: string; row: OrderRow; [SHADOW_ITEM_MARKER_PROPERTY_NAME]?: boolean };

  let container = $state<HTMLElement | null>(null);
  let dragItems = $state<Item[] | null>(null);
  let armed = $state(false);
  /** Focus was in the list; restore it when a re-render drops it. */
  let keepFocus = false;

  const keys = $derived(visible.map(rowKey));
  const items = $derived<Item[]>(dragItems ?? visible.map((row) => ({ id: rowKey(row), row })));
  const activeKey = $derived(cursor !== null && keys.includes(cursor) ? cursor : (keys[0] ?? null));
  const counts = $derived(sectionCounts(controller.rows));

  // Pointer drag only: the zone stays drag-disabled (so dnd's own Space/Enter keyboard drag
  // never runs) until a handle is pressed. Alt+Up/Down is the keyboard path.
  const options = $derived<Options<Item>>({
    items,
    flipDurationMs: flipMs,
    dragDisabled: !armed || !canMutate || sort !== null,
    zoneTabIndex: -1,
    zoneItemTabIndex: -1,
    autoAriaDisabled: true,
    dropTargetStyle: {},
    type: "qm-mod-rows",
    // The row under the pointer hangs on the page, outside the table that sets the columns.
    transformDraggedElement: (el) => {
      el?.style.setProperty("--qm-mod-columns", columns.css);
      el?.classList.add("qm-dragged-row");
    },
  });

  let zoneApi: { update: (o: Options<Item>) => void } | null = null;
  const zone: Action<HTMLElement, Options<Item>, DndZoneAttributes<Item>> = (node, opts) => {
    const z = dndzone(node, opts) as { update: (o: Options<Item>) => void; destroy: () => void };
    zoneApi = z;
    return {
      update: (o) => z.update(o),
      destroy: () => {
        z.destroy();
        zoneApi = null;
      },
    };
  };

  function disarm() {
    armed = false;
  }

  /** Native listener: must enable the zone before the mousedown reaches the row wrapper. */
  const handle: Attachment<HTMLElement> = (el) => {
    const arm = () => {
      if (!canMutate) return;
      armed = true;
      zoneApi?.update({ ...options, dragDisabled: false });
      window.addEventListener("mouseup", disarm, { once: true });
      window.addEventListener("touchend", disarm, { once: true });
    };
    el.addEventListener("mousedown", arm);
    el.addEventListener("touchstart", arm, { passive: true });
    return () => {
      el.removeEventListener("mousedown", arm);
      el.removeEventListener("touchstart", arm);
    };
  };

  function onconsider(e: CustomEvent<DndEvent<Item>>) {
    dragItems = e.detail.items;
  }

  function onfinalize(e: CustomEvent<DndEvent<Item>>) {
    const finalKeys = e.detail.items.map((i) => i.id);
    const dragged = e.detail.info.id;
    dragItems = null;
    armed = false;
    if (!keys.includes(dragged)) return;
    if (!selection.selected.has(dragged)) selection.select(dragged, "replace", keys);
    cursor = dragged;
    const group = targets(dragged);
    void controller.move(group, dropTarget(controller.rows, group, finalKeys, dragged, controller.locked));
  }

  function rowEl(key: string): HTMLElement | null {
    for (const el of container?.querySelectorAll<HTMLElement>('[role="row"]') ?? []) {
      if (el.dataset.key === key) return el;
    }
    return null;
  }

  function focusKey(key: string) {
    cursor = key;
    rowEl(key)?.focus();
  }

  /** Puts the keyboard cursor on a row and brings the row into view. */
  export function show(key: string) {
    cursor = key;
    void tick().then(() => rowEl(key)?.scrollIntoView?.({ block: "nearest" }));
  }

  // Keyed re-ordering can drop focus from a moved row; put it back on the cursor row.
  $effect(() => {
    void items;
    untrack(() => {
      const lost = document.activeElement === null || document.activeElement === document.body;
      if (keepFocus && lost && activeKey) tick().then(() => rowEl(activeKey)?.focus());
    });
  });

  /** Rows an action applies to: the visible part of the selection when the row is in it, else the row. */
  function targets(key: string): string[] {
    if (!selection.selected.has(key)) return [key];
    return keys.filter((k) => selection.selected.has(k));
  }

  function separatorOf(key: string): ProfileSeparator | null {
    const row = visible.find((r) => rowKey(r) === key);
    return row?.kind === "separator" ? row.sep : null;
  }

  function toggleRow(key: string) {
    const sep = separatorOf(key);
    if (sep) {
      void controller.updateSeparator(sep.id, { collapsed: !sep.collapsed });
      return;
    }
    const ids = targets(key).filter((k) => modsById.has(k));
    void controller.setEnabled(ids, !controller.enabled[key]);
  }

  async function step(key: string, dir: -1 | 1) {
    if (!canMutate || sort !== null) return;
    const group = targets(key);
    const to = stepTarget(controller.rows, group, keys, dir, controller.locked);
    if (to === null) return;
    void controller.move(group, to);
    await tick();
    focusKey(key);
  }

  // ---- the menu of a row: its button, a right click, or Shift+F10 ----

  let menuKey = $state<string | null>(null);
  let menuOpen = $state(false);
  let menuAt = $state.raw<{ getBoundingClientRect: () => DOMRect } | null>(null);

  function openMenu(key: string, at: { getBoundingClientRect: () => DOMRect }) {
    if (!selection.selected.has(key)) selection.select(key, "replace", keys);
    cursor = key;
    menuKey = key;
    menuAt = at;
    menuOpen = true;
  }

  function oncontextmenu(e: MouseEvent) {
    const row = (e.target as HTMLElement).closest<HTMLElement>('[role="row"]');
    const key = row?.dataset.key;
    if (!row || !key) return;
    e.preventDefault();
    const { clientX: x, clientY: y } = e;
    // From the keyboard there is no pointer: the menu opens at the row.
    openMenu(key, e.button === 2 && (x || y) ? { getBoundingClientRect: () => new DOMRect(x, y, 0, 0) } : row);
  }

  const seps = $derived(controller.rows.flatMap((r) => (r.kind === "separator" ? [r.sep] : [])));
  const later = $derived(blocked ?? undefined);

  /** The groups the mods can go to, for the row's menu and the bar over several mods. */
  export function groupItems(ids: string[]) {
    const to = (sep: string | null) => () => void controller.move(ids, groupTarget(controller.rows, ids, sep, controller.locked));
    return [...seps.map((s) => ({ label: s.title, onselect: to(s.id) })), { label: t("mods.mod_list.no_group"), separatorBefore: true, onselect: to(null) }];
  }

  /** Why these mods cannot be uninstalled now, or null. */
  const uninstallHeld = (ids: string[]) => uninstallBlocked ?? (ids.some((i) => modsById.get(i)?.is_workspace_linked) ? t("mods.mod_list.workspace_mod") : null);
  const uninstall = (ids: string[]) => onuninstall(ids.flatMap((i) => modsById.get(i) ?? []));

  function modMenu(key: string, mod: ModSummary) {
    const ids = targets(key).filter((k) => modsById.has(k));
    const one = ids.length === 1;
    const on = controller.enabled[key] ?? mod.enabled;
    const locked = controller.locked.has(key);
    const still = later ?? (sort !== null ? t("mods.mod_list.sorted_no_move") : ids.every((i) => controller.locked.has(i)) ? t("mods.mod_list.locked_no_move") : undefined);
    const update = one && !mod.is_workspace_linked ? updates.available.find((u) => u.mod_id === key) : undefined;
    const held = installs.blockReason();
    const kept = uninstallHeld(ids);
    return [
      { label: on ? t("common.disable") : t("common.enable"), disabled: !canMutate, disabledReason: later, onselect: () => void controller.setEnabled(ids, !on) },
      ...(update ? [{ label: t("mods.update_action.update_to", { version: update.latest_version }), disabled: held !== null, disabledReason: held ?? undefined, onselect: () => void updates.install(key).catch(() => {}) }] : []),
      { label: t("modengine.vehicles_view.move_up"), separatorBefore: true, disabled: still !== undefined, disabledReason: still, onselect: () => void step(key, -1) },
      { label: t("modengine.vehicles_view.move_down"), disabled: still !== undefined, onselect: () => void step(key, 1) },
      ...(seps.length > 0 ? [{ label: t("mods.mod_list.move_to_group"), disabled: later !== undefined, disabledReason: later, items: groupItems(ids) }] : []),
      ...(one ? [{ label: locked ? t("mods.mod_row.unlock") : t("mods.mod_row.lock"), disabled: !canMutate, onselect: () => void controller.toggleLock(key) }] : []),
      { label: t("mods.filter_bar.add_separator"), disabled: !canMutate, onselect: onaddseparator },
      ...(one
        ? [
            { label: t("modengine.mod_engine_screen.open_folder"), separatorBefore: true, onselect: () => void call(commands.modReveal(key)).catch(() => {}) },
            { label: mod.is_workspace_linked ? t("mods.overview_tab.edit_engine") : t("mods.overview_tab.open_engine"), onselect: () => void showEngine(mod, mod.is_workspace_linked).catch(() => {}) },
          ]
        : []),
      {
        label: t("mods.common.uninstall_more"),
        danger: true,
        separatorBefore: true,
        disabled: kept !== null,
        disabledReason: kept ?? undefined,
        onselect: () => uninstall(ids),
      },
    ];
  }

  function groupMenu(sep: ProfileSeparator) {
    const own = sectionKeys(controller.rows, sep.id);
    const ids = own.slice(1);
    const move = (dir: -1 | 1) => {
      const to = sectionStep(controller.rows, sep.id, dir);
      return { disabled: !canMutate || to === null, onselect: () => to !== null && void controller.move(own, to) };
    };
    const off = { disabled: !canMutate, disabledReason: later };
    return [
      { label: sep.collapsed ? t("mods.separator_row.expand") : t("mods.separator_row.collapse"), ...off, onselect: () => void controller.updateSeparator(sep.id, { collapsed: !sep.collapsed }) },
      { label: t("mods.mod_list.fold_all"), disabled: !canMutate, onselect: () => void controller.collapseAll(true) },
      { label: t("mods.mod_list.open_all"), disabled: !canMutate, onselect: () => void controller.collapseAll(false) },
      { label: t("mods.mod_list.enable_group"), separatorBefore: true, disabled: !canMutate || ids.length === 0, onselect: () => void controller.setEnabled(ids, true) },
      { label: t("mods.mod_list.disable_group"), disabled: !canMutate || ids.length === 0, onselect: () => void controller.setEnabled(ids, false) },
      { label: t("mods.mod_list.section_up"), separatorBefore: true, ...move(-1) },
      { label: t("mods.mod_list.section_down"), ...move(1) },
      { label: t("mods.filter_bar.add_separator"), separatorBefore: true, disabled: !canMutate, onselect: onaddseparator },
      { label: t("mods.separator_row.edit_separator"), disabled: !canMutate, onselect: () => oneditseparator(sep) },
      { label: t("mods.separator_row.remove_separator"), danger: true, disabled: !canMutate, onselect: () => onremoveseparator(sep) },
    ];
  }

  const menuItems = $derived.by(() => {
    if (!menuOpen || menuKey === null) return [];
    const sep = separatorOf(menuKey);
    const mod = modsById.get(menuKey);
    return sep ? groupMenu(sep) : mod ? modMenu(menuKey, mod) : [];
  });

  export function selectAll() {
    const ids = visible.flatMap((r) => (r.kind === "mod" ? [r.id] : []));
    selection.selected = new Set(ids);
    if (!selection.focused || !ids.includes(selection.focused)) selection.focused = ids[0] ?? null;
  }

  function goTo(key: string, mode: SelectMode | null) {
    focusKey(key);
    if (mode) selection.select(key, mode, keys);
  }

  function onkeydown(e: KeyboardEvent) {
    const el = e.target as HTMLElement;
    if (el.getAttribute("role") !== "row" || !el.dataset.key) return;
    const key = el.dataset.key;
    const idx = keys.indexOf(key);
    const ctrl = e.ctrlKey || e.metaKey;
    const mode: SelectMode | null = e.shiftKey ? "range" : ctrl ? null : "replace";
    switch (e.key) {
      case "ArrowDown":
      case "ArrowUp": {
        e.preventDefault();
        const dir = e.key === "ArrowDown" ? 1 : -1;
        if (e.altKey) void step(key, dir);
        else if (keys[idx + dir]) goTo(keys[idx + dir], mode);
        break;
      }
      case "Home":
      case "End": {
        e.preventDefault();
        const next = e.key === "Home" ? keys[0] : keys[keys.length - 1];
        if (next) goTo(next, mode);
        break;
      }
      case " ": {
        e.preventDefault();
        if (ctrl) selection.select(key, "toggle", keys);
        else if (e.shiftKey) selection.select(key, "range", keys);
        else if (canMutate) toggleRow(key);
        break;
      }
      case "a":
      case "A": {
        if (!ctrl) break;
        e.preventDefault();
        selectAll();
        break;
      }
      case "Enter": {
        const sep = separatorOf(key);
        if (sep && canMutate) {
          e.preventDefault();
          oneditseparator(sep);
        } else if (!sep) modsView.asked = { id: key, page: true };
        break;
      }
      case "Delete": {
        const sep = separatorOf(key);
        if (sep && canMutate) {
          e.preventDefault();
          onremoveseparator(sep);
        } else if (!sep) {
          const ids = targets(key).filter((k) => modsById.has(k));
          if (uninstallHeld(ids) !== null) break;
          e.preventDefault();
          uninstall(ids);
        }
        break;
      }
    }
  }

  function onclick(e: MouseEvent) {
    const target = e.target as HTMLElement;
    const row = target.closest<HTMLElement>('[role="row"]');
    const key = row?.dataset.key;
    if (!row || !key) return;
    cursor = key;
    if (target.closest("button, input, a")) return;
    const mode: SelectMode = e.shiftKey ? "range" : e.ctrlKey || e.metaKey ? "toggle" : "replace";
    selection.select(key, mode, keys);
    row.focus();
  }

  function ondblclick(e: MouseEvent) {
    const key = (e.target as HTMLElement).closest<HTMLElement>('[role="row"]')?.dataset.key;
    const sep = key ? separatorOf(key) : null;
    if (sep && canMutate && !(e.target as HTMLElement).closest("button")) oneditseparator(sep);
  }

  function onfocusin(e: FocusEvent) {
    keepFocus = true;
    const key = (e.target as HTMLElement).closest<HTMLElement>('[role="row"]')?.dataset.key;
    if (key) cursor = key;
  }

  function onfocusout(e: FocusEvent) {
    const next = e.relatedTarget as Node | null;
    if (next && !container?.contains(next)) keepFocus = false;
  }
</script>

<div class="table" role="grid" tabindex="-1" aria-label={t("mods.mod_list.mods")} aria-multiselectable="true" bind:clientWidth={width} style:--qm-mod-columns={columns.css}>
  <div class="head" role="row">
    <span role="columnheader" aria-label={t("mods.mod_list.grip")}></span>
    <span role="columnheader" aria-label={t("mods.detail_panel.enabled")}></span>
    <span role="columnheader" class="order" aria-sort={sort ? "none" : "ascending"}>
      <button type="button" onclick={() => (sort = null)}>{t("mods.patches_tab.order")}</button>
    </span>
    {#each heads as h (h.by)}
      <span role="columnheader" aria-sort={sort?.by === h.by ? (sort.down ? "descending" : "ascending") : "none"}>
        <button type="button" onclick={() => sortBy(h.by)}><span class="cut" title={h.label}>{h.label}</span>{#if sort?.by === h.by}<IconChevronDown class={sort.down ? "" : "up"} />{/if}</button>
      </span>
    {/each}
    <span role="columnheader" aria-label={t("mods.filter_bar.more_actions")}></span>
  </div>
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div
  bind:this={container}
  class="rows"
  role="rowgroup"
  use:zone={options}
  {onconsider}
  {onfinalize}
  {onkeydown}
  {onclick}
  {ondblclick}
  {onfocusin}
  {onfocusout}
  {oncontextmenu}
>
  {#each items as item (item.id)}
    {@const row = item.row}
    <div class={["item", { shadow: item[SHADOW_ITEM_MARKER_PROPERTY_NAME] }]} role="presentation" animate:shift>
      {#if row.kind === "separator"}
        <SeparatorRow
          sep={row.sep}
          count={counts.get(row.sep.id) ?? 0}
          selected={selection.selected.has(item.id)}
          active={activeKey === item.id}
          {canMutate}
          {handle}
          ontogglecollapse={() => controller.updateSeparator(row.sep.id, { collapsed: !row.sep.collapsed })}
          onmenu={(at) => openMenu(item.id, at)}
        />
      {:else}
        {@const mod = modsById.get(row.id)}
        {#if mod}
          <ModRow
            {mod}
            {columns}
            enabled={controller.enabled[row.id] ?? mod.enabled}
            status={status.get(row.id)}
            position={positions.get(row.id)?.index ?? null}
            movedReasons={moved.has(row.id) ? (positions.get(row.id)?.reasons ?? []) : null}
            locked={controller.locked.has(row.id)}
            selected={selection.selected.has(item.id)}
            active={activeKey === item.id}
            {canMutate}
            handle={sort ? null : handle}
            onenabledchange={(v) => controller.setEnabled([row.id], v)}
            ontogglelock={() => controller.toggleLock(row.id)}
            onmenu={(at) => openMenu(item.id, at)}
            onversionchange={(v) => controller.setVersion(row.id, v)}
          />
        {/if}
      {/if}
    </div>
  {/each}
</div>
</div>

<Menu bind:open={menuOpen} anchor={menuAt} items={menuItems} label={t("mods.filter_bar.more_actions")} onclosed={() => menuKey && rowEl(menuKey)?.focus()} />

<style>
  .head {
    position: sticky;
    top: 0;
    z-index: 2;
    display: grid;
    grid-template-columns: var(--qm-mod-columns);
    align-items: center;
    column-gap: var(--qm-space-2);
    min-height: var(--qm-row-h);
    padding: 0 var(--qm-space-2) 0 var(--qm-space-1);
    border-bottom: 1px solid var(--qm-border);
    background: linear-gradient(var(--qm-band), var(--qm-band)) var(--qm-canvas);
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
  }

  .head > span {
    display: flex;
    min-width: 0;
  }

  .head > .order {
    justify-content: flex-end;
  }

  .head button {
    display: flex;
    align-items: center;
    gap: 2px;
    min-width: 0;
    min-height: calc(var(--qm-row-h) - 4px);
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
    font-size: inherit;
    white-space: nowrap;
  }

  .head button:hover {
    color: var(--qm-text);
  }

  .head :global(.up) {
    transform: rotate(180deg);
  }

  .cut {
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .rows {
    min-height: 100%;
    padding-bottom: var(--qm-space-4);
  }

  :global(.qm-dragged-row) {
    opacity: 1 !important;
    background: var(--qm-raised) !important;
    outline: 1px solid var(--qm-menu-edge) !important;
  }

  /* Rows out of view are not laid out: a list of hundreds opens as fast as a short one. */
  .item {
    content-visibility: auto;
    contain-intrinsic-block-size: auto calc(var(--qm-row-h) + 3px);
  }

  /* The head stays on top, over a row brought into view right at the edge. */
  .item > :global([role="row"]) {
    scroll-margin-top: var(--qm-row-h);
  }

  .item.shadow {
    opacity: 0.4;
    outline: 1px dashed var(--qm-text);
    outline-offset: -1px;
  }
</style>
