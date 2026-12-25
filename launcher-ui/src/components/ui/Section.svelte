<script lang="ts">
  import type { Snippet } from "svelte";
  import type { HTMLAttributes } from "svelte/elements";
  import Heading from "./Heading.svelte";

  interface Props extends HTMLAttributes<HTMLElement> {
    title: string;
    description?: string;
    level?: 2 | 3;
    /** The content reaches the box's edges: lists and tables whose rows have their own room. */
    flush?: boolean;
    /** False: only the band shows (a button in `actions` opens the rest). */
    open?: boolean;
    /** Buttons on the right of the section heading. */
    actions?: Snippet;
    children?: Snippet;
  }

  let { title, description, level = 3, flush = false, open = true, actions, class: className = "", children, ...rest }: Props = $props();

  const uid = $props.id();
</script>

<!-- A titled group on a page or in a dialog: a box with its name on a band. Never one in another. -->
<section class={["qm-section", { closed: !open }, className]} aria-labelledby="{uid}-title" {...rest}>
  <header class="qm-band">
    <div class="titles">
      <Heading {level} id="{uid}-title">{title}</Heading>
      {#if description}<p class="qm-muted description">{description}</p>{/if}
    </div>
    {#if actions}<div class="actions">{@render actions()}</div>{/if}
  </header>
  {#if open}<div class={["inside", { flush }]}>{@render children?.()}</div>{/if}
</section>

<style>
  .qm-section {
    min-width: 0;
    border: 1px solid var(--qm-border);
    border-radius: var(--qm-radius-md);
  }

  .closed > .qm-band {
    border-bottom: 0;
  }

  /* The name, and what it is about after it while there is room on the line. */
  .titles {
    display: flex;
    flex: 1 1 auto;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 0 var(--qm-space-3);
    min-width: 0;
    max-width: 100%;
    overflow-wrap: anywhere;
  }

  .description {
    margin: 0;
    font-size: var(--qm-text-12);
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }

  .inside {
    display: flex;
    flex-direction: column;
    gap: var(--qm-gap-item);
    padding: var(--qm-space-3);
    font-size: var(--qm-text-13);
  }

  .inside.flush {
    gap: 0;
    padding: 0;
  }
</style>
