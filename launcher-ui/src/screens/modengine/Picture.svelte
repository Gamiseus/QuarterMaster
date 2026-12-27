<script lang="ts">
  // A picture of the mod or the game, as large as its box; empty until it is read.
  import type { SpriteRef } from "../../lib/bindings";
  import { pictures } from "../../lib/stores/pictures.svelte";

  interface Props {
    of: SpriteRef | null;
    /** Read only once it is on screen: for long lists. */
    lazy?: boolean;
    alt?: string;
  }

  let { of, lazy = false, alt = "" }: Props = $props();

  let box = $state<HTMLElement | null>(null);
  const url = $derived(of ? pictures.url(of) : undefined);

  $effect(() => {
    const r = of;
    if (!r || url || !box) return;
    if (!lazy) return pictures.read(r);
    const seen = new IntersectionObserver((e) => e.some((x) => x.isIntersecting) && pictures.read(r), { rootMargin: "200px" });
    seen.observe(box);
    return () => seen.disconnect();
  });
</script>

<span class="picture" bind:this={box}>{#if url}<img src={url} {alt} draggable="false" />{/if}</span>

<style>
  .picture {
    display: grid;
    place-items: center;
    width: 100%;
    height: 100%;
    min-width: 0;
    min-height: 0;
    overflow: hidden;
    /* Neither the game's dark guns nor its light uniforms are lost on it, in any theme. */
    background: #7d7f78;
  }

  .picture:empty {
    background: none;
  }

  img {
    display: block;
    max-width: calc(100% - 4px);
    max-height: calc(100% - 4px);
    object-fit: contain;
  }
</style>
