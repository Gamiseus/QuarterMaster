<script lang="ts">
  import type { MapImage, MapPieceMark, MapPreview } from "../../../lib/bindings";
  import { GROUP_DRAG, PIECE_DRAG, groupColour } from "../../../lib/engine/mapedit";
  import { heightOf, prepare, render, type Loaded } from "../../../lib/engine/mapdraw";
  import { t } from "../../../lib/i18n.svelte";

  interface Props {
    preview: MapPreview;
    /** Each image's picture, by its id, once loaded. */
    pictures: Map<number, Loaded>;
    /** Bumped each time a picture comes in. */
    version: number;
    /** Screen pixels per game pixel; 0: the map's height fills the view. Ctrl and the wheel
     * zoom about the pointer, and set it. */
    zoom: number;
    screens: boolean;
    /** Lay the night over a night battle, as the game does. */
    night: boolean;
    /** Outline the areas the map type's groups marked. */
    areas?: boolean;
    /** Each group's pieces outlined in its colour. */
    footprints?: boolean;
    /** The squad's start (kept clear) and the side the enemy comes in from, as bands. */
    starts?: boolean;
    /** Roofs drawn faded, as when soldiers are inside. */
    fadeRoofs?: boolean;
    /** How far each aura held by an object reaches, as rings. */
    auras?: boolean;
    /** The piece picked (its index in the preview's pieces). */
    selected?: number | null;
    /** The group the editor shows: its pieces outlined, and the box it may go in (the rest
     * dimmed). Its name as the preview's pieces end it ("trees" or "trees:saplings"). */
    focus?: { group: string; box: [number, number, number, number] | null; label: string } | null;
    /** Picking pieces and dragging fixed ones (the editor is open). */
    editing?: boolean;
    onpick?: (i: number | null) => void;
    /** A fixed placement dragged by dx, dy game pixels. */
    onmovefixed?: (fixed: number, dx: number, dy: number) => void;
    /** A piece ("kind:name") or a group dropped on the map, at a game x, y: placed by hand there. */
    onplace?: (what: { piece: string } | { group: string }, x: number, y: number) => void;
    label: string;
  }

  let {
    preview,
    pictures,
    version,
    zoom = $bindable(),
    screens,
    night,
    areas = false,
    footprints = false,
    starts = false,
    fadeRoofs = false,
    auras = false,
    selected = null,
    focus = null,
    editing = false,
    onpick,
    onmovefixed,
    onplace,
    label,
  }: Props = $props();

  let box = $state<HTMLDivElement | null>(null);
  let canvas = $state<HTMLCanvasElement | null>(null);
  let strip = $state<HTMLCanvasElement | null>(null);
  let viewW = $state(0);
  let viewH = $state(0);
  let left = $state(0);
  let top = $state(0);
  let raf = 0;
  /** A fixed placement being dragged: its piece and how far. */
  let dragging = $state<{ i: number; dx: number; dy: number } | null>(null);

  const prep = $derived(prepare(preview));
  /** The map's height: 720, or a map type's own. */
  const H = $derived(heightOf(preview));
  const fitScale = $derived(Math.max(0.05, (viewH || H) / H));
  const scale = $derived(zoom > 0 ? zoom : fitScale);
  const fullW = $derived(prep.width * scale);
  // Whole pixels, never past the view at fit height: a fraction over would show a scrollbar,
  // which takes height, which changes the fit (and the drawing flickered between the two).
  const trackH = $derived(Math.floor(H * scale));
  /** The strip's scale: the whole map's width in the view's, no taller than 120 pixels. */
  const stripK = $derived(Math.min(viewW / Math.max(1, prep.width), 120 / H));
  const groupOf = (full: string) => full.split(":").slice(2).join(":");
  const pieces = $derived(preview.pieces ?? []);
  const roofFade = (img: MapImage) => (fadeRoofs && img.global?.endsWith("_roof") ? 0.35 : 1);

  function overlays(ctx: CanvasRenderingContext2D, dpr: number) {
    ctx.setTransform(scale * dpr, 0, 0, scale * dpr, -left * dpr, -top * dpr);
    ctx.globalAlpha = 1;
    if (starts) {
      ctx.fillStyle = "rgba(60, 140, 255, 0.18)";
      ctx.fillRect(0, 0, 600, H);
      ctx.fillStyle = "rgba(255, 70, 70, 0.18)";
      ctx.fillRect(preview.end_line - 200, 0, 200, H);
      ctx.fillStyle = "#fff";
      ctx.font = `${14 / scale}px sans-serif`;
      ctx.fillText(t("modengine.maps_view.start_band"), 10, 20 / scale);
      ctx.fillText(t("modengine.maps_view.enemy_band"), preview.end_line - 190, 20 / scale);
    }
    if (areas && preview.areas.length > 0) {
      ctx.lineWidth = 3 / scale;
      for (const a of preview.areas) {
        ctx.strokeStyle = a.kind === "impassable" ? "#ff4040" : a.kind === "water" ? "#40a0ff" : "#ffd040";
        ctx.beginPath();
        if (a.circle) ctx.arc(a.nums[0], a.nums[1], a.nums[2], 0, Math.PI * 2);
        else ctx.rect(a.nums[0], a.nums[1], a.nums[2] - a.nums[0], a.nums[3] - a.nums[1]);
        ctx.stroke();
      }
    }
    if (auras) {
      ctx.strokeStyle = "rgba(255, 220, 80, 0.8)";
      ctx.lineWidth = 1.5 / scale;
      ctx.setLineDash([5 / scale, 5 / scale]);
      for (const [x, y, r] of preview.auras ?? []) {
        ctx.beginPath();
        ctx.arc(x, y, r, 0, Math.PI * 2);
        ctx.stroke();
      }
      ctx.setLineDash([]);
    }
    // The night's lights: fires and lamps, glowing over the dark.
    if (night && preview.night && (preview.lights?.length ?? 0) > 0) {
      ctx.globalCompositeOperation = "lighter";
      for (const [x, y, size] of preview.lights ?? []) {
        const r = 120 + size * 250;
        const g = ctx.createRadialGradient(x, y, 0, x, y, r);
        g.addColorStop(0, "rgba(255, 190, 110, 0.45)");
        g.addColorStop(1, "rgba(255, 190, 110, 0)");
        ctx.fillStyle = g;
        ctx.fillRect(x - r, y - r, 2 * r, 2 * r);
      }
      ctx.globalCompositeOperation = "source-over";
    }
    if (footprints) {
      ctx.fillStyle = "#fff";
      ctx.strokeStyle = "#000";
      ctx.lineWidth = 2 / scale;
      ctx.font = `${12 / scale}px sans-serif`;
      for (const c of preview.crossings ?? []) {
        ctx.beginPath();
        ctx.arc(c.x, c.y, 8 / scale, 0, Math.PI * 2);
        ctx.fill();
        ctx.stroke();
        ctx.fillText(c.shape, c.x + 10 / scale, c.y - 10 / scale);
      }
    }
    // The group the editor shows: where it may go, the rest dimmed.
    if (focus?.box) {
      const [x0, y0, x1, y1] = focus.box;
      const W = Math.max(prep.width, x1);
      ctx.fillStyle = "rgba(0, 0, 0, 0.45)";
      ctx.fillRect(0, 0, W, Math.max(0, y0));
      ctx.fillRect(0, y1, W, Math.max(0, H - y1));
      ctx.fillRect(0, y0, Math.max(0, x0), y1 - y0);
      ctx.fillRect(x1, y0, Math.max(0, W - x1), y1 - y0);
      ctx.strokeStyle = "rgba(255, 255, 255, 0.85)";
      ctx.lineWidth = 1.5 / scale;
      ctx.setLineDash([8 / scale, 6 / scale]);
      ctx.strokeRect(x0, y0, x1 - x0, y1 - y0);
      ctx.setLineDash([]);
      ctx.fillStyle = "#fff";
      ctx.font = `${12 / scale}px sans-serif`;
      ctx.fillText(focus.label, x0 + 6 / scale, y0 + 16 / scale);
    }
    if (footprints || selected !== null || dragging || focus) {
      pieces.forEach((p, i) => {
        const sel = i === selected;
        const mine = focus !== null && groupOf(p.group) === focus.group;
        if (!footprints && !sel && !mine && dragging?.i !== i) return;
        const [x0, y0, x1, y1] = p.bx;
        const off = dragging?.i === i ? dragging : null;
        // The group's own name, as the outline colours it.
        ctx.strokeStyle = sel ? "#fff" : groupColour(p.group.split(":").pop() ?? p.group);
        ctx.lineWidth = (sel || mine ? 3 : 2) / scale;
        ctx.setLineDash(p.fixed !== null ? [6 / scale, 4 / scale] : []);
        ctx.strokeRect(x0 + (off?.dx ?? 0), y0 + (off?.dy ?? 0), x1 - x0, y1 - y0);
      });
      ctx.setLineDash([]);
    }
    ctx.setTransform(1, 0, 0, 1, 0, 0);
  }

  function paint() {
    raf = 0;
    const c = canvas;
    const ctx = c?.getContext("2d");
    if (!c || !ctx || viewW <= 0) return;
    const dpr = window.devicePixelRatio || 1;
    const w = Math.round(viewW * dpr);
    const h = Math.round(Math.min(viewH, trackH) * dpr);
    if (c.width !== w) c.width = w;
    if (c.height !== h) c.height = h;
    render(ctx, preview, prep, pictures, left / scale, top / scale, viewW / scale, scale, dpr, screens, night, roofFade);
    overlays(ctx, dpr);
    paintStrip();
  }

  // The strip: the whole map, small, and where the view is on it.
  function paintStrip() {
    const s = strip;
    const ctx = s?.getContext("2d");
    if (!s || !ctx || viewW <= 0) return;
    const k = stripK;
    const h = Math.max(8, Math.round(H * k));
    if (s.width !== viewW) s.width = viewW;
    if (s.height !== h) s.height = h;
    render(ctx, preview, prep, pictures, 0, 0, prep.width, k, 1, false, night, roofFade);
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.strokeStyle = "#fff";
    ctx.lineWidth = 2;
    ctx.strokeRect((left / scale) * k + 1, (top / scale) * k + 1, (viewW / scale) * k - 2, Math.min(H, viewH / scale) * k - 2);
  }

  // Drawn again when anything it shows changes, once a frame at most.
  $effect(() => {
    void [preview, prep, version, scale, screens, night, areas, footprints, starts, fadeRoofs, auras, selected, focus, dragging, left, top, viewW, viewH, canvas, strip];
    if (!raf) raf = requestAnimationFrame(paint);
  });
  $effect(() => () => cancelAnimationFrame(raf));

  // The wheel moves along the map; with Ctrl it zooms about the pointer.
  function wheel(e: WheelEvent) {
    if (!box) return;
    if (e.ctrlKey) {
      e.preventDefault();
      const r = box.getBoundingClientRect();
      const px = e.clientX - r.left;
      const py = e.clientY - r.top;
      const gx = (box.scrollLeft + px) / scale;
      const gy = (box.scrollTop + py) / scale;
      const next = Math.max(0.03, Math.min(4, scale * (e.deltaY < 0 ? 1.15 : 1 / 1.15)));
      zoom = next;
      // After the track is laid out at the new size: the same game pixel under the pointer.
      requestAnimationFrame(() => {
        if (!box) return;
        box.scrollLeft = gx * next - px;
        box.scrollTop = gy * next - py;
      });
      return;
    }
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

  /** The game pixel under a pointer. */
  function at(e: PointerEvent | MouseEvent): [number, number] {
    const r = box!.getBoundingClientRect();
    return [(e.clientX - r.left + box!.scrollLeft) / scale, (e.clientY - r.top + box!.scrollTop) / scale];
  }
  /** The piece under a game pixel, the smallest first. */
  function pieceAt(x: number, y: number): number | null {
    let best: number | null = null;
    let area = Infinity;
    pieces.forEach((p, i) => {
      const [x0, y0, x1, y1] = p.bx;
      if (x >= x0 && x <= x1 && y >= y0 && y <= y1) {
        const a = (x1 - x0) * (y1 - y0);
        if (a < area) {
          area = a;
          best = i;
        }
      }
    });
    return best;
  }

  let grab: { x: number; y: number; left: number; top: number; gx: number; gy: number; moved: boolean; piece: number | null } | null = null;
  function down(e: PointerEvent) {
    if (!box || e.button !== 0) return;
    const [gx, gy] = at(e);
    const hit = editing ? pieceAt(gx, gy) : null;
    grab = { x: e.clientX, y: e.clientY, left: box.scrollLeft, top: box.scrollTop, gx, gy, moved: false, piece: hit !== null && pieces[hit].fixed !== null ? hit : null };
    (e.currentTarget as Element).setPointerCapture(e.pointerId);
  }
  function move(e: PointerEvent) {
    if (!grab || !box) return;
    if (Math.abs(e.clientX - grab.x) + Math.abs(e.clientY - grab.y) > 4) grab.moved = true;
    if (grab.piece !== null) {
      const [gx, gy] = at(e);
      dragging = { i: grab.piece, dx: gx - grab.gx, dy: gy - grab.gy };
      return;
    }
    box.scrollLeft = grab.left - (e.clientX - grab.x);
    box.scrollTop = grab.top - (e.clientY - grab.y);
  }
  function up(e: PointerEvent) {
    const g = grab;
    grab = null;
    if (!g) return;
    if (g.piece !== null && g.moved && dragging) {
      const f = pieces[g.piece].fixed;
      if (f !== null) onmovefixed?.(f, Math.round(dragging.dx), Math.round(dragging.dy));
    } else if (!g.moved && editing) {
      const [gx, gy] = at(e);
      onpick?.(pieceAt(gx, gy));
    }
    dragging = null;
  }
  function cancel() {
    grab = null;
    dragging = null;
  }
  function jump(e: MouseEvent) {
    if (!box || !strip) return;
    const r = strip.getBoundingClientRect();
    const k = stripK;
    box.scrollLeft = ((e.clientX - r.left) / k) * scale - viewW / 2;
    box.scrollTop = ((e.clientY - r.top) / k) * scale - viewH / 2;
  }

  // A new map: back to the start. The same map built again (an edit, another seed): the same place.
  let lastWidth = 0;
  $effect(() => {
    if (!box) return;
    if (Math.abs(prep.width - lastWidth) > 1) {
      lastWidth = prep.width;
      box.scrollLeft = 0;
      box.scrollTop = 0;
      left = 0;
      top = 0;
    }
  });
</script>

<div class="map">
  <canvas class="strip" bind:this={strip} aria-label={t("modengine.maps_view.strip_label")} onclick={jump} style:width={`${viewW}px`}></canvas>
  <div class="frame">
  <!-- Focusable so the keys scroll it (the arrows; Home and End for the map's start and end).
       A scrolling region takes the tab key: Svelte does not count it as interactive. -->
  <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
  <div
    class="view"
    class:editing
    class:fit={zoom <= 0 && trackH <= viewH}
    bind:this={box}
    bind:clientWidth={viewW}
    bind:clientHeight={viewH}
    onscroll={() => {
      left = box?.scrollLeft ?? 0;
      top = box?.scrollTop ?? 0;
    }}
    onpointerdown={down}
    onpointermove={move}
    onpointerup={up}
    onpointercancel={cancel}
    ondragover={(e) => {
      const types = e.dataTransfer?.types ?? [];
      if (editing && onplace && (types.includes(PIECE_DRAG) || types.includes(GROUP_DRAG))) {
        e.preventDefault();
        if (e.dataTransfer) e.dataTransfer.dropEffect = "copy";
      }
    }}
    ondrop={(e) => {
      if (!editing || !onplace || !e.dataTransfer) return;
      const piece = e.dataTransfer.getData(PIECE_DRAG);
      const group = e.dataTransfer.getData(GROUP_DRAG);
      if (!piece && !group) return;
      e.preventDefault();
      const [x, y] = at(e);
      onplace(piece ? { piece } : { group }, x, y);
    }}
    onkeydown={(e) => {
      if (!box || (e.key !== "Home" && e.key !== "End")) return;
      e.preventDefault();
      box.scrollLeft = e.key === "Home" ? 0 : box.scrollWidth;
    }}
    role="group"
    aria-label={t("modengine.maps_view.view_label")}
    tabindex="0"
  >
    <div class="track" role="img" aria-label={label} style:width={`${fullW}px`} style:height={`${trackH}px`}></div>
  </div>
  <!-- Over the view, not in what it scrolls: so the drawing never changes how far it scrolls. -->
  <canvas class="paint" bind:this={canvas} aria-hidden="true" style:width={`${viewW}px`} style:height={`${Math.min(viewH, trackH)}px`}></canvas>
  </div>
</div>

<style>
  .strip {
    display: block;
    margin-bottom: 0.25rem;
    border: 1px solid var(--qm-border);
    background: #000;
    cursor: pointer;
  }

  /* The strip over the map; the map takes the rest of the space it is given (its height fills
     it at Fit height). Two maps share it. */
  .map {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 12rem;
  }

  .frame {
    position: relative;
    flex: 1;
    min-height: 0;
    overflow: hidden;
    border: 1px solid var(--qm-border);
    border-radius: var(--qm-radius-sm);
    background: #000;
  }

  /* Its scrollbar's room is kept whether shown or not, so its width never changes. */
  .view {
    position: absolute;
    inset: 0;
    overflow: auto;
    scrollbar-gutter: stable;
    cursor: grab;
    touch-action: none;
  }

  /* At fit height the whole height shows: nothing to scroll up or down. */
  .view.fit {
    overflow-y: hidden;
  }

  .paint {
    top: 0;
    left: 0;
    pointer-events: none;
  }

  .view.editing {
    cursor: crosshair;
  }

  .track {
    position: relative;
  }

  canvas {
    position: absolute;
    display: block;
  }

  .strip {
    position: static;
  }
</style>
