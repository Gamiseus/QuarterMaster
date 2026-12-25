<script lang="ts">
  import { qm, t } from "../../lib/i18n.svelte";
  import type { Attachment } from "svelte/attachments";
  import { IconGrip, IconLock, IconMore, IconUnlock } from "../../components/icons";
  import { Badge, Checkbox, IconButton, Select, Tooltip } from "../../components/ui";
  import type { ModSummary } from "../../lib/bindings";
  import { modChanges, modStates, type ModStatus } from "../../lib/modlist/status";
  import type { Columns } from "./columns";
  import { openMod } from "./mods-view.svelte";

  interface Props {
    mod: ModSummary;
    enabled: boolean;
    status: ModStatus | undefined;
    columns: Columns;
    /** 1-based resolved load position; null when the mod is not in the resolved order. */
    position: number | null;
    /** Solver reasons when the solver moved this mod; null when it kept the user's order. */
    movedReasons: string[] | null;
    locked: boolean;
    selected: boolean;
    /** The list's roving tab stop. */
    active: boolean;
    canMutate: boolean;
    /** Null while the list is sorted by a column: rows then have no grip. */
    handle: Attachment<HTMLElement> | null;
    onenabledchange: (enabled: boolean) => void;
    ontogglelock: () => void;
    /** Opens the row's menu at the button. */
    onmenu: (at: HTMLElement) => void;
    /** Picks which installed version this profile uses (shown when the mod has more than one). */
    onversionchange: (version: string) => void;
  }

  let { mod, enabled, status, columns, position, movedReasons, locked, selected, active, canMutate, handle, onenabledchange, ontogglelock, onmenu, onversionchange }: Props = $props();

  const tab = $derived(active ? 0 : -1);
  const movedText = $derived(movedReasons && movedReasons.length > 0 ? movedReasons.map((r) => qm(r)).join("; ") : t("mods.mod_row.moved_text"));
  const states = $derived(modStates(status, enabled));
  const changes = $derived(modChanges(mod));
  /** Without room for the column, only what replaces an army is still said. */
  const replaces = $derived(!columns.changes && mod.kind === "faction" ? changes : "");
  const twoLines = $derived(replaces !== "" || states.length > 0 || movedReasons !== null);
</script>

<div
  role="row"
  class={["row", { selected, dimmed: !enabled, two: twoLines }]}
  tabindex={tab}
  aria-selected={selected}
  aria-label={mod.name}
  data-key={mod.id}
>
  <div role="gridcell" class="cell grip">
    {#if handle && !locked}<span class="handle" aria-hidden="true" {@attach handle}><IconGrip /></span>{/if}
  </div>
  <div role="gridcell" class="cell">
    <Checkbox checked={enabled} label={t("mods.mod_row.enable", { name: mod.name })} hideLabel disabled={!canMutate} tabindex={tab} onCheckedChange={(v: boolean) => onenabledchange(v)} />
  </div>
  <div role="gridcell" class="cell pos">{enabled && position !== null ? position : ""}</div>
  <div role="gridcell" class="cell"><span class="title" title={mod.name}>{mod.name}</span></div>
  {#if columns.author}<div role="gridcell" class="cell quiet"><span class="cut" title={mod.authors.join(", ")}>{mod.authors.join(", ")}</span></div>{/if}
  {#if columns.category}<div role="gridcell" class="cell quiet"><span class="cut" title={mod.category}>{mod.category ?? ""}</span></div>{/if}
  {#if columns.changes}<div role="gridcell" class="cell quiet"><span class="cut" title={mod.kind !== "assets" && mod.kind !== "faction" && changes ? t("status.hint_patches") : changes}>{changes}</span></div>{/if}
  <div role="gridcell" class="cell version quiet">
    <!-- Asset-only mods have no real version (the library files them under a placeholder). -->
    {#if mod.kind === "assets"}
      {#if !columns.changes}<span class="cut">{changes}</span>{/if}
    {:else if mod.installed_versions.length > 1}
      <Select
        label={t("mods.mod_row.version_of", { name: mod.name })}
        hideLabel
        class="version-pick"
        items={mod.installed_versions.map((v) => ({ value: v, label: v }))}
        disabled={!canMutate}
        tabindex={tab}
        bind:value={() => mod.version, (v) => v !== mod.version && onversionchange(v)}
      />
    {:else}
      <span class="cut" title={mod.version}>{mod.version}</span>
    {/if}
    {#if status?.updateAvailable}<Badge tone="accent" title={t("status.hint_update")}>{t("status.update")}</Badge>{/if}
  </div>
  <div role="gridcell" class="cell end">
    <IconButton
      icon={locked ? IconLock : IconUnlock}
      label={locked ? t("mods.mod_row.unlock") : t("mods.mod_row.lock")}
      class={locked ? "is-locked" : ""}
      disabled={!canMutate}
      tabindex={tab}
      onclick={ontogglelock}
    />
    <IconButton icon={IconMore} label={t("mods.mod_row.menu_of", { name: mod.name })} aria-haspopup="menu" tabindex={tab} onclick={(e: MouseEvent) => onmenu(e.currentTarget as HTMLElement)} />
  </div>
  {#if twoLines}
    <div role="gridcell" class="states">
      {#if replaces}<span class="qm-muted">{replaces}</span>{/if}
      {#each states as s (s.kind)}<button type="button" class="qm-link state" tabindex={tab} title={s.hint} onclick={() => openMod(mod.id, "patches")}><Badge tone={s.tone}>{s.text}</Badge></button>{/each}
      {#if movedReasons}
        <Tooltip text={movedText}>
          {#snippet children({ props })}
            <button {...props} type="button" class="moved" tabindex={tab} aria-label={t("mods.mod_row.moved_label", { text: movedText })}>
              <Badge tone="warn">{t("mods.mod_row.moved")}</Badge><span class="cut why">{movedText}</span>
            </button>
          {/snippet}
        </Tooltip>
      {/if}
    </div>
  {/if}
</div>

<style>
  .row {
    display: grid;
    grid-template-columns: var(--qm-mod-columns);
    align-items: center;
    column-gap: var(--qm-space-2);
    padding: 0 var(--qm-space-2) 0 var(--qm-space-1);
    border-bottom: 1px solid var(--qm-border);
    font-size: var(--qm-text-13);
    user-select: none;
  }

  .row:hover {
    background: var(--qm-hover);
  }

  .row.selected {
    background: var(--qm-raised);
  }

  .row:focus-visible {
    box-shadow: inset 0 0 0 2px var(--qm-text);
  }

  .cell {
    display: flex;
    align-items: center;
    gap: var(--qm-space-2);
    min-width: 0;
    min-height: calc(var(--qm-row-h) + 2px);
  }

  .cut {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .handle {
    display: inline-flex;
    padding: var(--qm-space-1) 2px;
    color: var(--qm-text-muted);
    cursor: grab;
    opacity: 0.45;
  }

  .row:is(:hover, :focus-within) .handle {
    opacity: 1;
  }

  .pos {
    justify-content: flex-end;
    padding-right: var(--qm-space-2);
    color: var(--qm-text-muted);
    font-variant-numeric: tabular-nums;
  }

  .title {
    min-width: 0;
    padding-block: 3px;
    font-weight: 500;
    overflow-wrap: anywhere;
  }

  .quiet {
    color: var(--qm-text-muted);
    font-variant-numeric: tabular-nums;
  }

  .dimmed .title {
    color: var(--qm-text-muted);
    font-weight: 400;
  }

  /* The version picker: as plain as the version text, with a chevron. */
  .version :global(.version-pick) {
    flex: 1;
    min-width: 0;
    max-width: calc(var(--qm-text-13) * 8);
    margin-left: -6px;
  }

  .version :global(.version-pick .qm-select-trigger) {
    width: 100%;
    min-height: calc(var(--qm-row-h) - 6px);
    padding: 0 5px;
    gap: var(--qm-space-1);
    border-color: transparent;
    background: none;
  }

  .version {
    flex-wrap: wrap;
    align-content: center;
    gap: 0 var(--qm-space-2);
  }

  .version .cut {
    flex: none;
    max-width: 100%;
  }

  .version :global(.version-pick .qm-select-trigger:hover) {
    border-color: var(--qm-edge);
  }

  .end {
    justify-content: flex-end;
    gap: 0;
  }

  .end :global(.icon-btn) {
    width: calc(var(--qm-row-h) - 3px);
    height: calc(var(--qm-row-h) - 3px);
    background: none;
    opacity: 0;
  }

  .end :global(.icon-btn[aria-haspopup]) {
    opacity: 0.6;
  }

  .row:is(:hover, :focus-within) .end :global(.icon-btn),
  .end :global(.icon-btn.is-locked) {
    opacity: 1;
  }

  /* What is wrong with the mod, under its name. */
  .states {
    display: flex;
    grid-column: 4 / -1;
    flex-wrap: wrap;
    gap: 0 var(--qm-space-3);
    min-width: 0;
    margin-top: -4px;
    padding-bottom: 5px;
  }

  .moved {
    display: flex;
    gap: var(--qm-space-2);
    min-width: 0;
    padding: 0;
    border: 0;
    border-radius: var(--qm-radius-sm);
    background: none;
  }

  .why {
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
    line-height: 1.5;
  }
</style>
