<script lang="ts">
  import type { Snippet } from "svelte";
  import ScrollRegion from "./ScrollRegion.svelte";
  import Heading from "./Heading.svelte";

  interface Props {
    title: string;
    /** One or two plain sentences under the heading saying what the screen is for. */
    intro?: string;
    /** Right after the heading: the views of the place. */
    views?: Snippet;
    /** Buttons next to the heading. */
    actions?: Snippet;
    /**
     * True (default): the body is one scroll region under the heading. False: the body is a plain
     * column that fills the height, for screens that lay out their own scroll regions.
     */
    scroll?: boolean;
    class?: string;
    children?: Snippet;
  }

  let { title, intro, views, actions, scroll = true, class: className = "", children }: Props = $props();
</script>

<!-- A screen fills the window under the title bar; it never scrolls as a page. -->
<section class={["qm-screen", className]} aria-label={title}>
  <header>
    <div class={["head", { full: intro && actions }]}>
      <Heading level={1}>{title}</Heading>
      {@render views?.()}
      {#if intro}<p class="qm-muted intro">{intro}</p>{/if}
      {#if actions}<div class="actions">{@render actions()}</div>{/if}
    </div>
  </header>
  {#if scroll}
    <ScrollRegion class="qm-screen-body scrolls">{@render children?.()}</ScrollRegion>
  {:else}
    <div class="qm-screen-body">{@render children?.()}</div>
  {/if}
</section>

<style>
  .qm-screen {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }

  header {
    flex: none;
    border-bottom: 1px solid var(--qm-border);
    container-type: inline-size;
  }

  /* The name of the place, what it is for, and its buttons, on one line while there is room. */
  .head {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: var(--qm-space-1) var(--qm-space-4);
    padding: var(--qm-space-3) var(--qm-space-4) var(--qm-space-2);
  }

  .intro {
    flex: 1 1 22em;
    margin: 0;
    font-size: var(--qm-text-13);
  }

  /* With buttons too and no room for all three, what it is for goes under them. */
  @container (max-width: 66em) {
    .full .intro {
      order: 1;
      flex-basis: 100%;
    }
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    margin-left: auto;
  }

  .qm-screen :global(.qm-screen-body) {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
  }

  /* A scrolling body keeps its own height; its content stacks at natural size. */
  .qm-screen :global(.qm-screen-body.scrolls) {
    display: block;
    padding: var(--qm-space-4) var(--qm-space-4) var(--qm-space-5);
  }

  .qm-screen :global(.qm-screen-body.scrolls > * + *) {
    margin-top: var(--qm-space-4);
  }
</style>
