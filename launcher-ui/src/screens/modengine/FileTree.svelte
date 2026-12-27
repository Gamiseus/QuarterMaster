<script lang="ts">
  import { t } from "../../lib/i18n.svelte";
  import { tick, untrack } from "svelte";
  import { Button, ConfirmDialog, IconButton, LazyRows, Menu } from "../../components/ui";
  import { IconChevronDown, IconChevronRight, IconFolderPlus, IconMore, IconPlus } from "../../components/icons";
  import { readPicked } from "../../lib/dragdrop";
  import { cleanName, parentOf, treeRows, type TreeRow } from "../../lib/engine/tree";
  import { engine, isDirty } from "../../lib/stores/engine.svelte";
  import { outline } from "../../lib/stores/outline.svelte";
  import NameDialog from "../profiles/NameDialog.svelte";

  /** A mod with more entries than this opens with its folders closed. */
  const OPEN_LIMIT = 40;

  interface Props {
    /** A file asked for from the Outline: picked here, with its folders open. */
    reveal?: string | null;
    /** Shows what a file holds, or what uses it, in the Outline. */
    onoutline: (path: string) => void;
  }

  let { reveal = $bindable(null), onoutline }: Props = $props();

  let collapsed = $state(new Set<string>());
  let filter = $state("");
  let menuAt = $state<DOMRect | null>(null);
  let box = $state<HTMLElement | null>(null);
  /** The row the folder actions apply to; a file's row means its folder for New. */
  let picked = $state<string | null>(null);
  let creating = $state<"file" | "folder" | null>(null);
  let renaming = $state(false);
  let deleting = $state(false);
  let input = $state<HTMLInputElement | null>(null);

  const editable = $derived(engine.target?.kind === "workspace");
  const q = $derived(filter.trim().toLowerCase());
  const files = $derived(treeRows(engine.tree, new Set()).filter((r) => !r.entry.folder));
  const rows = $derived(q ? files.filter((r) => r.entry.path.toLowerCase().includes(q)).map((r) => ({ ...r, depth: 0, name: r.entry.path })) : treeRows(engine.tree, collapsed));
  const pickedEntry = $derived(engine.tree.find((e) => e.path === picked) ?? null);
  const baseFolder = $derived(pickedEntry ? (pickedEntry.folder ? pickedEntry.path : parentOf(pickedEntry.path)) : "");
  const dirtyPaths = $derived(new Set(engine.files.filter(isDirty).map((f) => f.path)));

  const changedPaths = $derived(new Set(engine.files.filter((f) => f.changedOnDisk).map((f) => f.path)));

  const troubled = $derived.by(() => {
    const out = new Map<string, "error" | "warning">();
    for (const p of outline.problems) if (p.path && p.severity !== "info" && out.get(p.path) !== "error") out.set(p.path, p.severity);
    return out;
  });

  // Each mod starts with its folders open, or closed when it has many files.
  let shownFor: unknown = null;
  $effect(() => {
    const t = engine.target;
    const tree = engine.tree;
    if (t === shownFor || tree.length === 0) return;
    shownFor = t;
    picked = null;
    filter = "";
    collapsed = new Set(tree.length > OPEN_LIMIT ? tree.filter((e) => e.folder).map((e) => e.path) : []);
  });

  $effect(() => {
    const path = reveal;
    if (!path) return;
    untrack(() => {
      reveal = null;
      filter = "";
      picked = path;
      unfold(path);
      void tick().then(() => box?.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: "nearest" }));
    });
  });

  // The open file's folders open with it, so it can be found in the tree.
  $effect(() => {
    const path = engine.active;
    if (path) untrack(() => unfold(path));
  });

  function unfold(path: string) {
    const parts = path.split("/");
    const next = new Set(collapsed);
    let changed = false;
    for (let i = 1; i < parts.length; i++) changed = next.delete(parts.slice(0, i).join("/")) || changed;
    if (changed) collapsed = next;
  }

  function toggle(path: string) {
    const next = new Set(collapsed);
    if (next.has(path)) next.delete(path);
    else next.add(path);
    collapsed = next;
  }

  function choose(path: string, folder: boolean) {
    picked = path;
    if (folder) toggle(path);
    // An image of a workspace mod opens in the sprite line-up.
    else if (editable && /\.(png|jpe?g|bmp)$/i.test(path)) engine.openSprite(path);
    else engine.open(path).catch(() => {});
  }

  async function create(name: string) {
    const clean = cleanName(name);
    if (!clean) throw new Error(t("modengine.file_tree.bad_name"));
    if (!creating) return;
    const path = baseFolder ? `${baseFolder}/${clean}` : clean;
    await engine.create(path, creating === "folder");
    picked = path;
  }

  async function rename(name: string) {
    const to = cleanName(name);
    if (!to) throw new Error(t("modengine.file_tree.bad_name"));
    if (!pickedEntry || to === pickedEntry.path) return;
    await engine.rename(pickedEntry.path, to);
    picked = to;
  }

  function menu(e: MouseEvent, path: string | null) {
    e.preventDefault();
    e.stopPropagation();
    if (!editable) return;
    picked = path;
    menuAt = e.type === "contextmenu" ? new DOMRect(e.clientX, e.clientY, 0, 0) : (e.currentTarget as HTMLElement).getBoundingClientRect();
  }

  async function bring() {
    const made = await engine.importFiles(baseFolder, await readPicked(input));
    if (made[0]) picked = made[0];
  }

  /** From the filter into what it found: Enter opens the first, the arrow goes to it. */
  function onfilter(e: KeyboardEvent) {
    if (e.key === "Escape") filter = "";
    else if (e.key === "ArrowDown") box?.querySelector<HTMLElement>(".row")?.focus();
    else if (e.key === "Enter" && q) box?.querySelector<HTMLElement>(".row")?.click();
    else return;
    e.preventDefault();
  }

  /** To a row that may be far from view, and so not drawn yet. */
  async function focus(path: string | undefined) {
    if (!path) return;
    picked = path;
    await tick();
    box?.querySelector<HTMLElement>(`[data-path="${CSS.escape(path)}"]`)?.focus();
  }

  function onkeydown(e: KeyboardEvent) {
    const all = [...(box?.querySelectorAll<HTMLElement>(".row") ?? [])];
    const now = document.activeElement as HTMLElement;
    const i = all.indexOf(now);
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      all[i + (e.key === "ArrowDown" ? 1 : -1)]?.focus();
      return;
    }
    if (e.key === "Home" || e.key === "End") {
      e.preventDefault();
      void focus(rows.at(e.key === "Home" ? 0 : -1)?.entry.path);
      return;
    }
    if (e.key === "ArrowLeft" || e.key === "ArrowRight") {
      const path = now.dataset.path ?? "";
      if (now.ariaExpanded === String(e.key === "ArrowLeft")) toggle(path);
      else if (e.key === "ArrowLeft") void focus(parentOf(path));
      return;
    }
    // The keys work on the row they are pressed on.
    if (now.dataset.path) picked = now.dataset.path;
    if (!editable || !pickedEntry) return;
    if (e.key === "F2") renaming = true;
    else if (e.key === "Delete") deleting = true;
    else return;
    e.preventDefault();
  }

  const items = $derived([
    { label: t("common.open"), disabled: !pickedEntry || pickedEntry.folder, onselect: () => pickedEntry && choose(pickedEntry.path, false) },
    { label: t("modengine.file_tree.new_file"), separatorBefore: true, onselect: () => (creating = "file") },
    { label: t("modengine.file_tree.new_folder"), onselect: () => (creating = "folder") },
    { label: t("modengine.file_tree.add_files"), onselect: () => input?.click() },
    { label: t("modengine.file_tree.show_in_outline"), separatorBefore: true, disabled: !pickedEntry || pickedEntry.folder, onselect: () => pickedEntry && onoutline(pickedEntry.path) },
    { label: t("modengine.file_tree.copy_path"), disabled: !pickedEntry, onselect: () => void navigator.clipboard.writeText(picked ?? "") },
    { label: t("modengine.history.earlier"), disabled: !pickedEntry || pickedEntry.folder || pickedEntry.kind === "image" || pickedEntry.kind === "audio", onselect: () => (engine.history = picked) },
    { label: t("modengine.outline.duplicate"), separatorBefore: true, disabled: !pickedEntry || pickedEntry.folder, onselect: () => pickedEntry && void engine.duplicate(pickedEntry.path).catch(() => {}) },
    { label: t("modengine.file_tree.rename_move"), shortcut: "F2", disabled: !pickedEntry, onselect: () => (renaming = true) },
    { label: t("modengine.file_tree.move_to_the_recycle_bin"), shortcut: "Del", danger: true, disabled: !pickedEntry, onselect: () => (deleting = true) },
  ]);

  async function remove() {
    if (!pickedEntry) return;
    await engine.remove(pickedEntry.path);
    picked = null;
  }
</script>

<section class="files" aria-label={t("modengine.file_tree.files")}>
  <div class="bar">
    <input type="search" placeholder={t("modengine.file_tree.filter")} aria-label={t("modengine.file_tree.filter")} bind:value={filter} onkeydown={onfilter} />
    {#if editable}
      <IconButton icon={IconPlus} label={t("modengine.file_tree.new_file")} onclick={() => (creating = "file")} />
      <IconButton icon={IconFolderPlus} label={t("modengine.file_tree.new_folder")} onclick={() => (creating = "folder")} />
      <input bind:this={input} hidden multiple type="file" onchange={() => void bring().catch(() => {})} />
    {/if}
  </div>
  {#if rows.length === 0}
    <div class="qm-muted empty">
      <p>{q ? t("modengine.outline.nothing_found") : editable ? t("modengine.file_tree.empty_editable") : t("modengine.file_tree.empty")}</p>
      {#if q}<Button size="sm" onclick={() => (filter = "")}>{t("modengine.outline.clear_filter")}</Button>{/if}
    </div>
  {:else}
    <ul class="tree" role="tree" aria-label={t("modengine.file_tree.files_of_the_mod")} bind:this={box} {onkeydown} oncontextmenu={(e) => menu(e, null)}>
      {#snippet file(r: TreeRow)}
        {@const open = !collapsed.has(r.entry.path)}
        <li role="none" class={{ on: picked === r.entry.path || engine.active === r.entry.path }}>
          <button
            type="button"
            role="treeitem"
            data-path={r.entry.path}
            title={r.entry.path}
            aria-selected={picked === r.entry.path}
            aria-expanded={r.entry.folder ? open : undefined}
            class={["row", { picked: picked === r.entry.path, active: engine.active === r.entry.path, folder: r.entry.folder }]}
            style:padding-left={`calc(var(--qm-space-2) + ${r.depth} * var(--qm-space-4))`}
            onclick={() => choose(r.entry.path, r.entry.folder)}
            oncontextmenu={(e) => menu(e, r.entry.path)}
          >
            {#if r.entry.folder}
              <span class="chev" aria-hidden="true">{#if open}<IconChevronDown />{:else}<IconChevronRight />{/if}</span>
            {:else}
              <span class={["dot", `k-${r.entry.kind}`]} aria-hidden="true"></span>
            {/if}
            <span class="label">{r.name}</span>
            {#if troubled.has(r.entry.path)}<span class={["trouble", troubled.get(r.entry.path)]} aria-label={t("modengine.editor_pane.problems")}></span>{/if}
            {#if changedPaths.has(r.entry.path)}<span class="trouble warning" title={t("modengine.editor_pane.changed_on_disk")} aria-label={t("modengine.editor_pane.changed_on_disk")}></span>{/if}
            {#if dirtyPaths.has(r.entry.path)}<span class="unsaved" aria-label={t("modengine.file_tree.unsaved_changes")}>*</span>{/if}
          </button>
          {#if editable}<IconButton class="more" icon={IconMore} tabindex={-1} label={t("modengine.outline.more_for", { name: r.name })} onclick={(e: MouseEvent) => menu(e, r.entry.path)} />{/if}
        </li>
      {/snippet}
      <LazyRows items={rows} key={(r) => r.entry.path} row={file} within={box} height="(var(--qm-row-h) * 0.8)" keep={[rows.findIndex((r) => r.entry.path === picked), rows.findIndex((r) => r.entry.path === engine.active)]} />
    </ul>
    {#if engine.treeTruncated}<p class="qm-muted empty">{t("modengine.file_tree.some_files_are_not_listed")}</p>{/if}
  {/if}
</section>

<Menu bind:open={() => menuAt !== null, (v) => !v && (menuAt = null)} anchor={menuAt ? { getBoundingClientRect: () => menuAt ?? new DOMRect() } : null} label={picked ?? undefined} {items} />

<NameDialog
  says
  bind:open={() => creating !== null, (v) => !v && (creating = null)}
  title={creating === "folder" ? t("modengine.file_tree.new_folder") : t("modengine.file_tree.new_file")}
  label={creating === "folder" ? t("modengine.file_tree.folder_name") : t("modengine.file_tree.file_name")}
  description={baseFolder ? t("modengine.file_tree.in_folder", { folder: baseFolder }) : t("modengine.file_tree.in_mod")}
  submitLabel={t("common.create")}
  onsubmit={create}
/>
<NameDialog
  bind:open={renaming}
  title={t("modengine.file_tree.rename_move")}
  says
  label={t("modengine.file_tree.new_place")}
  initial={pickedEntry?.path ?? ""}
  submitLabel={t("common.rename")}
  onsubmit={rename}
/>
<ConfirmDialog
  bind:open={deleting}
  title={t("modengine.file_tree.move_to_the_recycle_bin_2")}
  body={pickedEntry ? (pickedEntry.folder ? t("modengine.file_tree.delete_folder_body", { path: pickedEntry.path }) : t("modengine.file_tree.delete_body", { path: pickedEntry.path })) : ""}
  confirmLabel={t("modengine.file_tree.move_to_the_recycle_bin")}
  onconfirm={remove}
/>

<style>
  .files {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
  }

  .bar {
    display: flex;
    align-items: center;
    gap: 2px;
    padding: var(--qm-space-2);
    border-bottom: 1px solid var(--qm-border);
  }

  .bar input {
    flex: 1;
    min-width: 0;
    height: calc(var(--qm-row-h) - 2px);
    margin-right: var(--qm-space-1);
    padding: 0 var(--qm-space-2);
    border: 1px solid var(--qm-edge);
    border-radius: var(--qm-radius-sm);
    background: var(--qm-field);
    color: var(--qm-text);
    font: inherit;
  }

  .trouble {
    flex: none;
    width: 7px;
    height: 7px;
    margin-left: auto;
    border-radius: 50%;
    background: var(--qm-warn);
  }

  .trouble.error {
    background: var(--qm-danger);
  }

  .trouble + .unsaved {
    margin-left: 0;
  }

  .tree {
    flex: 1;
    min-height: 0;
    margin: 0;
    padding: 0;
    overflow: auto;
    list-style: none;
  }

  li {
    position: relative;
  }

  li :global(.more) {
    position: absolute;
    top: 0;
    right: var(--qm-space-1);
    height: 100%;
    opacity: 0;
  }

  li:is(:hover, :focus-within, .on) :global(.more) {
    opacity: 1;
  }

  /* The row's text makes room for the button instead of keeping it free in every row. */
  li:is(:hover, :focus-within, .on) .row {
    padding-right: calc(var(--qm-row-h) + var(--qm-space-1));
  }

  .empty p {
    margin: 0 0 var(--qm-space-2);
  }

  .row {
    display: flex;
    align-items: center;
    gap: var(--qm-space-2);
    width: 100%;
    min-height: calc(var(--qm-row-h) * 0.8);
    padding-right: var(--qm-space-2);
    border: 0;
    background: none;
    color: var(--qm-text);
    font: inherit;
    font-size: var(--qm-text-13);
    text-align: left;
    cursor: pointer;
  }

  .row:focus-visible {
    box-shadow: inset var(--qm-focus-ring);
  }

  .row:hover {
    background: var(--qm-hover);
  }

  .row.picked,
  .row.active {
    background: var(--qm-raised);
  }

  .row.folder {
    color: var(--qm-text-muted);
  }

  .chev {
    display: inline-flex;
    width: var(--qm-icon-size);
  }

  .dot {
    flex: none;
    width: 8px;
    height: 8px;
    margin: 0 4px;
    border-radius: 50%;
    background: var(--qm-border-strong);
  }

  .k-lua {
    background: var(--qm-info);
  }

  .k-toml {
    background: var(--qm-accent);
  }

  .k-json {
    background: var(--qm-warn);
  }

  .k-markdown,
  .k-text {
    background: var(--qm-text-muted);
  }

  .label {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .unsaved {
    margin-left: auto;
    color: var(--qm-accent-text);
    font-weight: 700;
  }

  .empty {
    margin: 0;
    padding: var(--qm-space-3);
    font-size: var(--qm-text-12);
  }
</style>
