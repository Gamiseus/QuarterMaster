<script lang="ts" generics="T">
  // Rows of one height in a list that scrolls, drawn only near what is in view: a mod can have
  // thousands. The rest keeps its room, so the scroll bar is right.
  import { untrack, type Snippet } from "svelte";
  import { SvelteSet } from "svelte/reactivity";

  interface Props {
    items: T[];
    key: (item: T) => string;
    row: Snippet<[T]>;
    /** What scrolls. */
    within: HTMLElement | null;
    /** A row's height, as CSS has it. */
    height: string;
    /** Rows that are always drawn, by their place: the picked one, to scroll to. */
    keep?: number[];
  }

  let { items, key, row, within, height, keep = [] }: Props = $props();

  const SIZE = 30;
  const near = new SvelteSet<number>();
  let box = $state<HTMLElement | null>(null);
  const count = $derived(Math.ceil(items.length / SIZE));
  const kept = $derived(new Set(keep.map((i) => Math.floor(i / SIZE))));

  $effect(() => {
    void count;
    if (!box || !within) return;
    const watch = new IntersectionObserver(
      (all) => {
        for (const e of all) {
          const n = Number((e.target as HTMLElement).dataset.part);
          if (e.isIntersecting) near.add(n);
          // The row the keys are on stays, or they would be nowhere.
          else if (!e.target.contains(document.activeElement)) near.delete(n);
        }
      },
      { root: within, rootMargin: "400px 0px" },
    );
    untrack(() => {
      for (const el of box?.children ?? []) watch.observe(el);
    });
    return () => watch.disconnect();
  });
</script>

<div class="rows" role="none" bind:this={box}>
  {#each { length: count }, n}
    {@const shown = near.has(n) || kept.has(n)}
    <div role="none" data-part={n} style:height={shown ? null : `calc(${Math.min(SIZE, items.length - n * SIZE)} * ${height})`}>
      {#if shown}{#each items.slice(n * SIZE, (n + 1) * SIZE) as item (key(item))}{@render row(item)}{/each}{/if}
    </div>
  {/each}
</div>
