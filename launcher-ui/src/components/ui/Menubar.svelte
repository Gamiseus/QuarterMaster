<script lang="ts">
  import { Menubar } from "bits-ui";
  import MenuItems, { type MenuItem } from "./MenuItems.svelte";

  let { menus, label }: { menus: { label: string; items: MenuItem[] }[]; label: string } = $props();
</script>

<Menubar.Root class="qm-menubar" aria-label={label}>
  {#each menus as m (m.label)}
    <Menubar.Menu>
      <Menubar.Trigger class="qm-menubar-item">{m.label}</Menubar.Trigger>
      <Menubar.Portal>
        <Menubar.Content class="qm-menu-content" align="start" sideOffset={2} collisionPadding={8}><MenuItems items={m.items} /></Menubar.Content>
      </Menubar.Portal>
    </Menubar.Menu>
  {/each}
</Menubar.Root>

<style>
  :global(.qm-menubar) {
    display: flex;
    align-items: center;
  }

  :global(.qm-menubar-item) {
    height: calc(var(--qm-row-h) - 2px);
    padding: 0 var(--qm-space-2);
    border: 0;
    border-radius: var(--qm-radius-sm);
    background: none;
    font-size: var(--qm-text-13);
    white-space: nowrap;
  }

  :global(.qm-menubar-item:is(:hover, [data-state="open"])) {
    background: var(--qm-raised);
  }
</style>
