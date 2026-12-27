<script lang="ts">
  import { t } from "../../lib/i18n.svelte";
  import type { Attachment } from "svelte/attachments";
  import { IconChevronDown, IconGrip, IconMore } from "../../components/icons";
  import { IconButton } from "../../components/ui";
  import type { ProfileSeparator } from "../../lib/bindings";
  import { sepColorIndex } from "../../lib/modlist/view";

  interface Props {
    sep: ProfileSeparator;
    /** Mods in this section. */
    count: number;
    selected: boolean;
    active: boolean;
    canMutate: boolean;
    handle: Attachment<HTMLElement>;
    ontogglecollapse: () => void;
    onmenu: (at: HTMLElement) => void;
  }

  let { sep, count, selected, active, canMutate, handle, ontogglecollapse, onmenu }: Props = $props();

  const tab = $derived(active ? 0 : -1);
  const collapsed = $derived(sep.collapsed === true);
</script>

<!-- The head of a group: the mods under it, down to the next one. -->
<div role="row" class={["row", { selected }]} tabindex={tab} aria-selected={selected} aria-label={t("mods.separator_row.label", { name: sep.title })} data-key={`sep:${sep.id}`}>
  <div role="gridcell" class="cell">
    <span class="handle" aria-hidden="true" {@attach handle}><IconGrip /></span>
  </div>
  <div role="gridcell" class="cell">
    <IconButton
      icon={IconChevronDown}
      label={collapsed ? t("mods.separator_row.expand") : t("mods.separator_row.collapse")}
      class={collapsed ? "chevron collapsed" : "chevron"}
      aria-expanded={!collapsed}
      disabled={!canMutate}
      tabindex={tab}
      onclick={ontogglecollapse}
    />
  </div>
  <div role="gridcell" class="cell name">
    <i style:background="var(--qm-sep-{sepColorIndex(sep.color)})" aria-hidden="true"></i>
    <span class="label" title={sep.title}>{sep.title}</span>
    <span class="count" title={collapsed ? t("mods.separator_row.hidden", { count }) : undefined}>{count}</span>
  </div>
  <div role="gridcell" class="cell end">
    <IconButton icon={IconMore} label={t("mods.mod_row.menu_of", { name: sep.title })} aria-haspopup="menu" tabindex={tab} onclick={(e: MouseEvent) => onmenu(e.currentTarget as HTMLElement)} />
  </div>
</div>

<style>
  .row {
    display: grid;
    grid-template-columns: 18px calc(var(--qm-control-box, 16px) + 4px) minmax(0, 1fr) var(--qm-row-h);
    align-items: center;
    column-gap: var(--qm-space-2);
    padding: 0 var(--qm-space-2) 0 var(--qm-space-1);
    border-bottom: 1px solid var(--qm-border);
    background: var(--qm-band);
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
    min-width: 0;
    min-height: calc(var(--qm-row-h) + 2px);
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

  .name {
    gap: var(--qm-space-2);
  }

  i {
    flex: none;
    width: 9px;
    height: 9px;
    border-radius: 2px;
  }

  .label {
    min-width: 0;
    overflow: hidden;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .count {
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
    font-variant-numeric: tabular-nums;
  }

  .row :global(.icon-btn) {
    width: calc(var(--qm-row-h) - 4px);
    height: calc(var(--qm-row-h) - 4px);
    background: none;
  }

  .end :global(.icon-btn) {
    opacity: 0;
  }

  .row:is(:hover, :focus-within) .end :global(.icon-btn) {
    opacity: 1;
  }

  .row :global(.chevron) {
    margin-left: -4px;
  }

  .row :global(.chevron.collapsed .qm-icon) {
    transform: rotate(-90deg);
  }
</style>
