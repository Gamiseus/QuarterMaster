<script lang="ts">
  import type { MapPreview } from "../../../lib/bindings";
  import { prepare, render, SCREEN_H, type Loaded } from "../../../lib/engine/mapdraw";

  interface Props {
    preview: MapPreview;
    /** Each image's picture, by its id, once loaded. */
    pictures: Map<number, Loaded>;
    /** Bumped each time a picture comes in. */
    version: number;
    /** Screen pixels per game pixel; 0: the map's height fills the view. */
    zoom: number;
    screens: boolean;
    /** Lay the night over a night battle, as the game does. */
    night: boolean;
    label: string;
  }

  let { preview, pictures, version, zoom, screens, night, label }: Props = $props();

  let box = $state<HTMLDivElement | null>(null);
  let canvas = $state<HTMLCanvasElement | null>(null);
  let viewW = $state(0);
  let viewH = $state(0);
  let left = $state(0);
  let top = $state(0);
  let raf = 0;

  const prep = $derived(prepare(preview));
  const scale = $derived(zoom > 0 ? zoom : Math.max(0.05, (viewH || SCREEN_H) / SCREEN_H));
  const fullW = $derived(prep.width * scale);

  function paint() {
    raf = 0;
    const c = canvas;
    const ctx = c?.getContext("2d");
    if (!c || !ctx || viewW <= 0) return;
    const dpr = window.devicePixelRatio || 1;
    const w = Math.round(viewW * dpr);
    const h = Math.round(Math.min(viewH, SCREEN_H * scale) * dpr);
    if (c.width !== w) c.width = w;
    if (c.height !== h) c.height = h;
    render(ctx, preview, prep, pictures, left / scale, top / scale, viewW / scale, scale, dpr, screens, night);
  }

  // Drawn again when anything it shows changes, once a frame at most.
  $effect(() => {
    void [preview, prep, version, scale, screens, night, left, top, viewW, viewH, canvas];
    if (!raf) raf = requestAnimationFrame(paint);
  });
  $effect(() => () => cancelAnimationFrame(raf));

  // The map runs left to right: the wheel moves along it, and so does a drag.
  function wheel(e: WheelEvent) {
    if (!box || e.ctrlKey) return;
    const d = Math.abs(e.deltaX) > Math.abs(e.deltaY) ? e.deltaX : e.deltaY;
    if (d === 0) return;
    e.preventDefault();
    box.scrollLeft += d;
  }
  // Not passive, so the page itself does not scroll as well.
  $effect(() => {
    const el = box;
    if (!el) return;
    el.addEventListener("wheel", wheel, { passive: false });
    return () => el.removeEventListener("wheel", wheel);
  });
  let grab: { x: number; y: number; left: number; top: number } | null = null;
  function down(e: PointerEvent) {
    if (!box || e.button !== 0) return;
    grab = { x: e.clientX, y: e.clientY, left: box.scrollLeft, top: box.scrollTop };
    (e.currentTarget as Element).setPointerCapture(e.pointerId);
  }
  function move(e: PointerEvent) {
    if (!grab || !box) return;
    box.scrollLeft = grab.left - (e.clientX - grab.x);
    box.scrollTop = grab.top - (e.clientY - grab.y);
  }
  function up() {
    grab = null;
  }

  // A new map, or another zoom: back to the start, or the same place.
  let lastPreview: MapPreview | null = null;
  $effect(() => {
    if (preview !== lastPreview && box) {
      lastPreview = preview;
      box.scrollLeft = 0;
      box.scrollTop = 0;
      left = 0;
      top = 0;
    }
  });
</script>

<div
  class="view"
  bind:this={box}
  bind:clientWidth={viewW}
  bind:clientHeight={viewH}
  style:height={zoom > 0 ? `calc(${Math.ceil(SCREEN_H * zoom)}px + 1rem)` : undefined}
  onscroll={() => {
    left = box?.scrollLeft ?? 0;
    top = box?.scrollTop ?? 0;
  }}
  onpointerdown={down}
  onpointermove={move}
  onpointerup={up}
  onpointercancel={up}
  role="presentation"
>
  <div class="track" role="img" aria-label={label} style:width={`${fullW}px`} style:height={`${SCREEN_H * scale}px`}>
    <canvas bind:this={canvas} aria-hidden="true" style:width={`${viewW}px`} style:height={`${Math.min(viewH, SCREEN_H * scale)}px`} style:left={`${left}px`} style:top={`${top}px`}></canvas>
  </div>
</div>

<style>
  /* Most of the window, never more than the map: the map's height fills it at Fit height. */
  .view {
    position: relative;
    flex: none;
    height: clamp(15rem, calc(100vh - 19rem), 47rem);
    max-height: clamp(15rem, calc(100vh - 19rem), 47rem);
    overflow: auto;
    border: 1px solid var(--qm-border);
    border-radius: var(--qm-radius-sm);
    background: #000;
    cursor: grab;
    touch-action: pan-x;
  }

  .track {
    position: relative;
  }

  canvas {
    position: absolute;
    display: block;
  }
</style>
