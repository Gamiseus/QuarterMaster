<script lang="ts">
  import { DropdownMenu } from "bits-ui";
  import type { Snippet } from "svelte";
  import MenuItems, { type MenuItem } from "./MenuItems.svelte";

  interface Props {
    /** Spread `props` onto the button that opens the menu. */
    trigger?: Snippet<[{ props: Record<string, unknown> }]>;
    /** Without a trigger: whether it is open, and where. */
    open?: boolean;
    anchor?: { getBoundingClientRect: () => DOMRect } | null;
    /** Without a trigger: puts the focus back when it closes. */
    onclosed?: () => void;
    label?: string;
    items: MenuItem[];
    align?: "start" | "center" | "end";
    /** Checkable items leave the menu open, so several can be turned on and off in a row. */
    keepOpen?: boolean;
  }

  let { trigger, items, align = "start", keepOpen = false, open = $bindable(false), anchor = null, onclosed, label }: Props = $props();
</script>

<DropdownMenu.Root bind:open>
  {#if trigger}
    <DropdownMenu.Trigger>
      {#snippet child({ props })}
        {@render trigger({ props })}
      {/snippet}
    </DropdownMenu.Trigger>
  {/if}
  <DropdownMenu.Portal>
    <DropdownMenu.Content
      class="qm-menu-content"
      sideOffset={trigger ? 4 : 2}
      collisionPadding={8}
      {align}
      customAnchor={trigger ? undefined : anchor}
      aria-label={label}
      onCloseAutoFocus={(e: Event) => {
        if (!onclosed) return;
        e.preventDefault();
        onclosed();
      }}
    >
      <MenuItems {items} {keepOpen} />
    </DropdownMenu.Content>
  </DropdownMenu.Portal>
</DropdownMenu.Root>
