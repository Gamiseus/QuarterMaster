<script lang="ts" module>
  export interface MenuItem {
    label: string;
    onselect?: () => void;
    /** Its keys, shown beside it: "Ctrl+S". */
    shortcut?: string;
    danger?: boolean;
    disabled?: boolean;
    /** Shown as muted secondary text on a disabled item (also its aria-description). */
    disabledReason?: string;
    /** Secondary muted line under the label. */
    description?: string;
    /** When defined the item is a checkable menu item and shows a check mark while true. */
    checked?: boolean;
    /** Draws a divider above this item. */
    separatorBefore?: boolean;
    /** A menu of its own beside this item; `onselect` is then not used. */
    items?: MenuItem[];
  }
</script>
<script lang="ts">
  // The entries of a menu, for a button's menu and the menu bar alike.
  import { DropdownMenu } from "bits-ui";
  import { IconCheck, IconChevronRight } from "../icons";
  import MenuItems from "./MenuItems.svelte";

  let { items, keepOpen = false }: { items: MenuItem[]; keepOpen?: boolean } = $props();
</script>

{#snippet itemBody(item: MenuItem)}
  <span class="qm-menu-row">
    <span class="qm-menu-label">{item.label}</span>
    {#if item.shortcut}<span class="qm-menu-keys">{item.shortcut}</span>{/if}
    {#if item.checked}
      <span class="qm-menu-check" aria-hidden="true"><IconCheck /></span>
    {/if}
  </span>
  {#if item.description}
    <span class="qm-menu-desc">{item.description}</span>
  {/if}
  {#if item.disabled && item.disabledReason}
    <span class="qm-menu-reason" aria-hidden="true">{item.disabledReason}</span>
  {/if}
{/snippet}

{#each items as item, i (i)}
  {#if item.separatorBefore}
    <DropdownMenu.Separator class="qm-menu-separator" />
  {/if}
  {#if item.items && !item.disabled}
    <DropdownMenu.Sub>
      <DropdownMenu.SubTrigger class="qm-menu-item">
        <span class="qm-menu-row"><span class="qm-menu-label">{item.label}</span><IconChevronRight /></span>
      </DropdownMenu.SubTrigger>
      <DropdownMenu.SubContent class="qm-menu-content" collisionPadding={8}>
        <MenuItems items={item.items} {keepOpen} />
      </DropdownMenu.SubContent>
    </DropdownMenu.Sub>
  {:else if item.checked !== undefined}
    <DropdownMenu.CheckboxItem
      class={["qm-menu-item", { danger: item.danger }]}
      checked={item.checked}
      closeOnSelect={!keepOpen}
      disabled={item.disabled}
      onSelect={item.onselect}
      {...{ "aria-description": item.disabled ? item.disabledReason : undefined }}
    >
      {@render itemBody(item)}
    </DropdownMenu.CheckboxItem>
  {:else}
    <DropdownMenu.Item
      class={["qm-menu-item", { danger: item.danger }]}
      disabled={item.disabled}
      onSelect={item.onselect}
      {...{ "aria-description": item.disabled ? item.disabledReason : undefined }}
    >
      {@render itemBody(item)}
    </DropdownMenu.Item>
  {/if}
{/each}

<style>
  :global(.qm-menu-content) {
    z-index: var(--qm-z-popover);
    max-width: calc(100vw - var(--qm-space-4));
    padding: var(--qm-space-1) 0;
    border: 1px solid var(--qm-menu-edge);
    border-radius: var(--qm-radius-sm);
    background: var(--qm-popover);
    color: var(--qm-text);
    font-size: var(--qm-text-13);
    min-width: min(16em, 90vw);
    max-height: var(--bits-floating-available-height, 80vh);
    overflow-y: auto;
  }

  :global(.qm-menu-content:focus-visible) {
    box-shadow: none;
  }

  :global(.qm-menu-item) {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    justify-content: center;
    min-height: var(--qm-row-h);
    max-width: min(30em, 90vw);
    padding: var(--qm-space-1) var(--qm-space-4);
    cursor: pointer;
    user-select: none;
  }

  :global(.qm-menu-item[data-highlighted]) {
    background: var(--qm-raised);
  }

  :global(.qm-menu-item.danger) {
    color: var(--qm-danger);
  }

  :global(.qm-menu-row) {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--qm-space-3);
    align-self: stretch;
  }

  :global(.qm-menu-check) {
    display: inline-flex;
  }

  :global(.qm-menu-check .qm-icon) {
    width: var(--qm-text-13);
    height: var(--qm-text-13);
  }

  :global(.qm-menu-keys) {
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
    white-space: nowrap;
  }

  :global(.qm-menu-separator) {
    height: 1px;
    margin: var(--qm-space-1) 0;
    background: var(--qm-border);
  }

  :global(.qm-menu-reason),
  :global(.qm-menu-desc) {
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
  }

  :global(.qm-menu-item[data-disabled]) {
    opacity: 0.5;
    cursor: default;
  }
</style>
