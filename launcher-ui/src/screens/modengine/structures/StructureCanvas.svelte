<script lang="ts">
  import { t } from "../../../lib/i18n.svelte";
  import { untrack } from "svelte";
  import type { StructureZone } from "../../../lib/bindings";
  import { zoomStep } from "../../../lib/engine/sprites";
  import {
    boundsOf,
    centreOf,
    colourOf,
    facingNormal,
    floorCover,
    handles,
    holds,
    holdsIn,
    movedZone,
    newZone,
    outline,
    placed,
    placedZone,
    reshaped,
    sight,
    snapLines,
    snapped,
    unplaced,
    type Pt,
  } from "../../../lib/engine/structures";
  import { structures } from "../../../lib/stores/structures.svelte";

  const HANDLE = 8;
  const MARGIN = 40;
  /** Screen pixels a point snaps across. */
  const SNAP = 6;

  interface Props {
    zoom?: number;
  }
  let { zoom = $bindable(1) }: Props = $props();

  let stage = $state<HTMLDivElement | null>(null);
  let width = $state(0);
  let height = $state(0);
  /** Where the structure's middle is on the stage, in screen pixels. */
  let origin = $state<{ x: number; y: number }>({ x: 0, y: 0 });
  let pointer = $state<Pt | null>(null);
  let fitted = "";
  let manual = false;

  type Drag =
    | { kind: "pan"; from: { x: number; y: number }; origin: { x: number; y: number } }
    | { kind: "move"; i: number; from: Pt; start: StructureZone; at: { x: number; y: number }; moved: boolean }
    | { kind: "handle"; i: number; h: number; start: StructureZone; at: { x: number; y: number }; moved: boolean }
    | { kind: "draw"; shape: "line" | "box" | "circle"; from: Pt; to: Pt }
    | { kind: "test"; which: "shooter" | "soldier" };
  let drag = $state<Drag | null>(null);
  /** A polygon being drawn, its corners in the frame. */
  let poly = $state<Pt[]>([]);
  let cursor = $state("default");

  const profile = $derived(structures.profile);
  const opened = $derived(structures.opened);
  const building = $derived(structures.building);
  /** The size the object is drawn at: a building always at the game's own. */
  const size = $derived(building ? 10 : structures.size);
  const turn = $derived(structures.turn);
  const showFortified = $derived(structures.state === "fortified" && !!structures.urls.fortified);
  const showDestroyed = $derived(structures.state === "destroyed" && !!structures.urls.destroyed);
  const imageUrl = $derived(showFortified ? structures.urls.fortified : showDestroyed ? structures.urls.destroyed : structures.urls.image);
  const imgW = $derived(opened?.width ?? 0);
  const imgH = $derived(opened?.height ?? 0);
  /** The picture shown, at its own size and centred, as the game draws a wreck and
   * QuarterMaster a fortified floor. */
  const shownW = $derived((showFortified ? opened?.fortified_width : showDestroyed ? opened?.destroyed_width : 0) || imgW);
  const shownH = $derived((showFortified ? opened?.fortified_height : showDestroyed ? opened?.destroyed_height : 0) || imgH);
  const floors = $derived(building && structures.showFloors && structures.state !== "destroyed" ? (opened?.floors ?? []) : []);

  const toScreen = (p: Pt) => ({ x: origin.x + p[0] * zoom, y: origin.y + p[1] * zoom });
  const toWorld = (p: { x: number; y: number }): Pt => [(p.x - origin.x) / zoom, (p.y - origin.y) / zoom];
  const toFrame = (w: Pt): Pt => unplaced(w, turn, size);
  const toPlaced = (f: Pt): Pt => placed(f, turn, size);

  /** The world's box round everything shown. */
  function worldBounds() {
    const pts: Pt[] = [];
    if (imgW && imgH) for (const c of [[-imgW / 2, -imgH / 2], [imgW / 2, -imgH / 2], [imgW / 2, imgH / 2], [-imgW / 2, imgH / 2]] as Pt[]) pts.push(toPlaced(c));
    const zb = boundsOf((profile?.zones ?? []).map((z) => placedZone(z, turn, size)));
    if (Number.isFinite(zb.minx)) pts.push([zb.minx, zb.miny], [zb.maxx, zb.maxy]);
    for (const f of floors) {
      if (f.radius > 0) pts.push([f.x - f.radius, f.y - f.radius], [f.x + f.radius, f.y + f.radius]);
      else pts.push([f.x, f.y], [f.x + f.width, f.y + f.length]);
    }
    if (!pts.length) pts.push([-50, -50], [50, 50]);
    const xs = pts.map((p) => p[0]);
    const ys = pts.map((p) => p[1]);
    return { x: Math.min(...xs), y: Math.min(...ys), w: Math.max(...xs) - Math.min(...xs), h: Math.max(...ys) - Math.min(...ys) };
  }

  export function fit(): void {
    manual = false;
    if (width <= 0 || height <= 0) return;
    const b = worldBounds();
    const room = Math.min((width - 2 * MARGIN) / Math.max(1, b.w), (height - 2 * MARGIN) / Math.max(1, b.h));
    const z = room >= 1 ? Math.min(16, Math.floor(room)) : Math.max(0.1, room);
    zoom = z;
    origin = { x: width / 2 - (b.x + b.w / 2) * z, y: height / 2 - (b.y + b.h / 2) * z };
  }

  export function zoomTo(z: number, at?: { x: number; y: number }): void {
    manual = true;
    const p = at ?? { x: width / 2, y: height / 2 };
    const w = toWorld(p);
    zoom = z;
    origin = { x: p.x - w[0] * z, y: p.y - w[1] * z };
  }

  export function zoomBy(dir: 1 | -1): void {
    zoomTo(zoomStep(zoom, dir));
  }

  // Fits for a new structure and as the canvas changes size, until zoomed or moved by hand.
  $effect(() => {
    const key = `${opened?.key ?? ""}|${imgW}x${imgH}|${turn}|${size}`;
    const w = width;
    const h = height;
    untrack(() => {
      if (key !== fitted) {
        fitted = key;
        manual = false;
      }
      if (!manual && w > 0 && h > 0) fit();
    });
  });

  // A tool change ends a polygon being drawn.
  $effect(() => {
    void structures.tool;
    untrack(() => (poly = []));
  });

  function local(e: PointerEvent | WheelEvent | MouseEvent) {
    const r = stage?.getBoundingClientRect();
    return { x: e.clientX - (r?.left ?? 0), y: e.clientY - (r?.top ?? 0) };
  }

  /** A frame point snapped to the picture's edges and the zones' corners, unless Alt. */
  function snap(f: Pt, alt: boolean, skip: number | null = null): Pt {
    if (alt || !profile) return [Math.round(f[0]), Math.round(f[1])];
    const lines = snapLines(structures.drawn, profile.zones, skip);
    const reach = SNAP / (zoom * (size / 10));
    const s = snapped(f, lines.xs, lines.ys, reach);
    // A point that snapped keeps the line it met; a free one lands on a whole pixel.
    const fit = (v: number, was: number) => (v === was ? Math.round(v) : Math.round(v * 100) / 100);
    return [fit(s[0], f[0]), fit(s[1], f[1])];
  }

  /** The zone under a world point: the smallest that holds it (a window over its wall). */
  function zoneAt(w: Pt): number | null {
    if (!profile) return null;
    let best: number | null = null;
    let area = Infinity;
    const f = toFrame(w);
    const reach = 4 / (zoom * (size / 10));
    profile.zones.forEach((z, i) => {
      if (!holdsIn(z, structures.state) && i !== structures.selected) return;
      let inside = holds(z, f[0], f[1]);
      if (!inside && z.shape === "line" && z.points.length >= 2) {
        // A thin line is easy to miss: a few pixels round it count.
        const [a, b] = z.points as Pt[];
        const dx = b[0] - a[0];
        const dy = b[1] - a[1];
        const l2 = dx * dx + dy * dy || 1;
        const t = Math.max(0, Math.min(1, ((f[0] - a[0]) * dx + (f[1] - a[1]) * dy) / l2));
        inside = Math.hypot(f[0] - (a[0] + t * dx), f[1] - (a[1] + t * dy)) <= Math.max(reach, (z.thickness ?? 8) / 2);
      }
      if (!inside) return;
      const b = boundsOf([z]);
      const a = Math.max(1, (b.maxx - b.minx) * (b.maxy - b.miny));
      if (a < area) {
        area = a;
        best = i;
      }
    });
    return best;
  }

  function handleAt(p: { x: number; y: number }): number | null {
    const z = structures.zone;
    if (!z) return null;
    const hs = handles(z).map((h) => toScreen(toPlaced(h)));
    for (let i = hs.length - 1; i >= 0; i--) if (Math.hypot(hs[i].x - p.x, hs[i].y - p.y) <= HANDLE) return i;
    return null;
  }

  function testAt(p: { x: number; y: number }): "shooter" | "soldier" | null {
    for (const which of ["soldier", "shooter"] as const) {
      const w = structures[which];
      if (!w) continue;
      const s = toScreen(w);
      if (Math.hypot(s.x - p.x, s.y - p.y) <= HANDLE + 2) return which;
    }
    return null;
  }

  function addZone(z: StructureZone) {
    if (!profile) return;
    const at = profile.zones.length;
    structures.set({ ...profile, zones: [...profile.zones, z] });
    // The new zone is picked, to set it up on its card.
    structures.selected = at;
    structures.tool = "select";
  }

  function finishPoly() {
    if (poly.length >= 3) addZone(newZone("poly", poly));
    poly = [];
  }

  function onpointerdown(e: PointerEvent) {
    if (e.button !== 0 && e.button !== 1) return;
    stage?.focus();
    const p = local(e);
    const w = toWorld(p);
    const tool = structures.tool;
    if (e.button === 1 || !profile) {
      startPan(p);
    } else if (tool === "test") {
      const on = testAt(p);
      if (on) drag = { kind: "test", which: on };
      else {
        // Press where the shooter stands, let go where the soldier is.
        structures.shooter = w;
        structures.soldier = w;
        drag = { kind: "test", which: "soldier" };
      }
    } else if (tool === "line" || tool === "box" || tool === "circle") {
      const f = snap(toFrame(w), e.altKey);
      drag = { kind: "draw", shape: tool, from: f, to: f };
    } else if (tool === "poly") {
      const f = snap(toFrame(w), e.altKey);
      if (poly.length >= 3) {
        const first = toScreen(toPlaced(poly[0]));
        if (Math.hypot(first.x - p.x, first.y - p.y) <= HANDLE) {
          finishPoly();
          e.preventDefault();
          return;
        }
      }
      poly = [...poly, f];
    } else {
      const h = handleAt(p);
      const sel = structures.selected;
      if (h !== null && sel !== null && structures.zone) {
        drag = { kind: "handle", i: sel, h, start: structures.zone, at: p, moved: false };
      } else {
        const i = zoneAt(w);
        if (i !== null) {
          structures.selected = i;
          drag = { kind: "move", i, from: toFrame(w), start: profile.zones[i], at: p, moved: false };
        } else {
          structures.selected = null;
          startPan(p);
        }
      }
    }
    stage?.setPointerCapture(e.pointerId);
    e.preventDefault();
  }

  function startPan(p: { x: number; y: number }) {
    manual = true;
    drag = { kind: "pan", from: p, origin: { ...origin } };
    cursor = "grabbing";
  }

  function replace(i: number, z: StructureZone) {
    if (!profile) return;
    structures.set({ ...profile, zones: profile.zones.map((q, n) => (n === i ? z : q)) }, false);
  }

  function onpointermove(e: PointerEvent) {
    const p = local(e);
    const w = toWorld(p);
    pointer = toFrame(w);
    const d = drag;
    if (!d) {
      const tool = structures.tool;
      if (tool === "select") cursor = handleAt(p) !== null ? "crosshair" : zoneAt(w) !== null ? "move" : "grab";
      else if (tool === "test") cursor = testAt(p) ? "move" : "crosshair";
      else cursor = "crosshair";
      return;
    }
    // A click picks a zone and leaves it where it is.
    if ((d.kind === "move" || d.kind === "handle") && !d.moved) {
      if (Math.hypot(p.x - d.at.x, p.y - d.at.y) < 3) return;
      structures.beginChange();
      d.moved = true;
    }
    if (d.kind === "pan") {
      origin = { x: d.origin.x + p.x - d.from.x, y: d.origin.y + p.y - d.from.y };
    } else if (d.kind === "move") {
      const f = toFrame(w);
      let dx = f[0] - d.from[0];
      let dy = f[1] - d.from[1];
      // The first corner snaps; the rest follow it.
      const h0 = handles(d.start)[0];
      if (h0) {
        const s = snap([h0[0] + dx, h0[1] + dy], e.altKey, d.i);
        dx = s[0] - h0[0];
        dy = s[1] - h0[1];
      }
      replace(d.i, movedZone(d.start, dx, dy));
    } else if (d.kind === "handle") {
      replace(d.i, reshaped(d.start, d.h, snap(toFrame(w), e.altKey, d.i)));
    } else if (d.kind === "draw") {
      drag = { ...d, to: snap(toFrame(w), e.altKey) };
    } else if (d.kind === "test") {
      structures[d.which] = w;
    }
  }

  function onpointerup(e: PointerEvent) {
    const d = drag;
    drag = null;
    if (d?.kind === "pan") cursor = "grab";
    if (d?.kind === "draw") {
      const [a, b] = [d.from, d.to];
      const far = Math.hypot(b[0] - a[0], b[1] - a[1]) >= 2;
      if (far && d.shape === "line") addZone(newZone("line", [a, b]));
      else if (far && d.shape === "box" && Math.abs(b[0] - a[0]) >= 1 && Math.abs(b[1] - a[1]) >= 1) addZone(newZone("box", [a, b]));
      else if (far && d.shape === "circle") addZone(newZone("circle", [a], Math.hypot(b[0] - a[0], b[1] - a[1])));
    }
    if (stage?.hasPointerCapture(e.pointerId)) stage.releasePointerCapture(e.pointerId);
  }

  function ondblclick() {
    if (structures.tool !== "poly") return;
    // The second press of the two put the last corner down once more.
    poly = poly.slice(0, -1);
    finishPoly();
  }

  let wheel = 0;
  function onwheel(e: WheelEvent) {
    e.preventDefault();
    wheel += e.deltaMode === 0 ? e.deltaY : Math.sign(e.deltaY) * 100;
    if (Math.abs(wheel) < 60) return;
    const dir = wheel < 0 ? 1 : -1;
    wheel = 0;
    zoomTo(zoomStep(zoom, dir), local(e));
  }

  function onkeydown(e: KeyboardEvent) {
    if (drag) return;
    const sel = structures.selected;
    const z = structures.zone;
    const step = e.shiftKey ? 10 : 1;
    const arrows: Record<string, Pt> = { ArrowLeft: [-step, 0], ArrowRight: [step, 0], ArrowUp: [0, -step], ArrowDown: [0, step] };
    const a = arrows[e.key];
    if (a && z && sel !== null && profile) {
      // Arrows move it on the screen, so in the frame when the preview is turned.
      const d = unplaced(a, turn, size);
      structures.set({ ...profile, zones: profile.zones.map((q, n) => (n === sel ? movedZone(z, d[0], d[1]) : q)) });
      e.preventDefault();
    } else if ((e.key === "Delete" || e.key === "Backspace") && z && sel !== null && profile) {
      structures.set({ ...profile, zones: profile.zones.filter((_, n) => n !== sel) });
      structures.selected = null;
      e.preventDefault();
    } else if (e.key === "Enter" && structures.tool === "poly") {
      finishPoly();
      e.preventDefault();
    } else if (e.key === "Escape") {
      if (poly.length) poly = [];
      else if (structures.tool !== "select") structures.tool = "select";
      else structures.selected = null;
      e.preventDefault();
    } else if (e.key === "+" || e.key === "=") {
      zoomBy(1);
      e.preventDefault();
    } else if (e.key === "-") {
      zoomBy(-1);
      e.preventDefault();
    } else if (e.key === "0") {
      fit();
      e.preventDefault();
    }
  }

  // ---- What is drawn ----

  const sharp = $derived(zoom > 1);
  const imageTransform = $derived(`translate(${origin.x} ${origin.y}) scale(${zoom}) rotate(${turn}) scale(${size / 10})`);

  /** Each zone as it lands in the world, with what it shows. */
  const shown = $derived.by(() => {
    if (!profile) return [];
    return profile.zones.map((z, i) => {
      const w = placedZone(z, turn, size);
      const on = holdsIn(z, structures.state);
      const colour = colourOf(z);
      const pts = w.shape === "circle" ? [] : outline(w).map((p) => toScreen(p));
      const c = w.shape === "circle" && w.points[0] ? toScreen(w.points[0] as Pt) : null;
      const r = (w.radius ?? 0) * zoom;
      const n = facingNormal(w);
      const mid = centreOf(w);
      const arrow = n && (z.cover ?? 0) > 0 ? { from: toScreen(mid), to: toScreen([mid[0] + n[0] * (18 / zoom), mid[1] + n[1] * (18 / zoom)]) } : null;
      return { i, z, on, colour, pts, c, r, arrow };
    });
  });

  const selectedShown = $derived(structures.selected === null ? null : (shown[structures.selected] ?? null));
  const handleDots = $derived(structures.zone ? handles(structures.zone).map((h) => toScreen(toPlaced(h))) : []);

  const floorShapes = $derived(
    floors.map((f, i) => {
      if (f.radius > 0) {
        const c = toScreen([f.x, f.y]);
        return { i, circle: true, x: c.x, y: c.y, r: f.radius * zoom, w: 0, h: 0, label: c };
      }
      const p = toScreen([f.x, f.y]);
      return { i, circle: false, x: p.x, y: p.y, r: 0, w: f.width * zoom, h: f.length * zoom, label: { x: p.x + 4, y: p.y + 12 } };
    }),
  );

  const preview = $derived.by(() => {
    const d = drag;
    if (d?.kind !== "draw") return null;
    if (d.shape === "circle") {
      const c = toScreen(toPlaced(d.from));
      return { circle: true, x: c.x, y: c.y, r: Math.hypot(d.to[0] - d.from[0], d.to[1] - d.from[1]) * zoom * (size / 10), pts: [] };
    }
    const z = newZone(d.shape, [d.from, d.to]);
    return { circle: false, x: 0, y: 0, r: 0, pts: outline(placedZone(z, turn, size)).map((p) => toScreen(p)) };
  });
  const polyPts = $derived(poly.map((p) => toScreen(toPlaced(p))));

  /** The test line, cut where sight is blocked. */
  const testLine = $derived.by(() => {
    const a = structures.shooter;
    const b = structures.soldier;
    if (!a || !b || !profile) return null;
    const zones = profile.zones.map((z) => placedZone(z, turn, size));
    const s = sight(zones, structures.state, a, b);
    return { a: toScreen(a), b: toScreen(b), hit: s.at ? toScreen(s.at) : null };
  });

  const pts = (list: { x: number; y: number }[]) => list.map((c) => `${c.x},${c.y}`).join(" ");
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
<div
  class={["stage", `ground-${structures.ground}`]}
  bind:this={stage}
  bind:clientWidth={width}
  bind:clientHeight={height}
  role="application"
  aria-label={t("modengine.structure_canvas.structure_canvas")}
  aria-describedby="structure-canvas-help"
  tabindex="0"
  style:cursor
  {onpointerdown}
  {onpointermove}
  {onpointerup}
  onpointercancel={onpointerup}
  onpointerleave={() => (pointer = null)}
  {ondblclick}
  {onwheel}
  {onkeydown}
>
  <svg class="overlay" {width} {height}>
    {#if imageUrl && structures.showImage && imgW && imgH}
      <g transform={imageTransform}>
        <image href={imageUrl} x={-shownW / 2} y={-shownH / 2} width={shownW} height={shownH} class={{ sharp }} preserveAspectRatio="none" />
      </g>
    {/if}

    {#each floorShapes as f (f.i)}
      {#if f.circle}
        <circle class="floor" cx={f.x} cy={f.y} r={f.r} />
      {:else}
        <rect class="floor" x={f.x} y={f.y} width={f.w} height={f.h} />
      {/if}
    {/each}

    {#each shown as s (s.i)}
      <g class={["zone", { off: !s.on, picked: s.i === structures.selected }]} style:--zone={s.colour}>
        {#if s.c}
          <circle cx={s.c.x} cy={s.c.y} r={s.r} />
        {:else if s.pts.length}
          <polygon points={pts(s.pts)} />
        {/if}
        {#if s.arrow && s.on}
          <line class="arrow" x1={s.arrow.from.x} y1={s.arrow.from.y} x2={s.arrow.to.x} y2={s.arrow.to.y} />
          <circle class="arrow-tip" cx={s.arrow.to.x} cy={s.arrow.to.y} r="2.5" />
        {/if}
      </g>
    {/each}

    {#if selectedShown}
      {#each handleDots as h, i (i)}
        <rect class="handle" x={h.x - 4.5} y={h.y - 4.5} width="9" height="9" />
      {/each}
    {/if}

    {#if preview}
      {#if preview.circle}
        <circle class="drawing" cx={preview.x} cy={preview.y} r={preview.r} />
      {:else}
        <polygon class="drawing" points={pts(preview.pts)} />
      {/if}
    {/if}
    {#if polyPts.length}
      <polyline class="drawing" points={pts(polyPts)} />
      {#each polyPts as c, i (i)}
        <rect class="handle" x={c.x - 3.5} y={c.y - 3.5} width="7" height="7" />
      {/each}
    {/if}

    {#if testLine}
      <line class="sight clear" x1={testLine.a.x} y1={testLine.a.y} x2={testLine.hit?.x ?? testLine.b.x} y2={testLine.hit?.y ?? testLine.b.y} />
      {#if testLine.hit}
        <line class="sight blocked" x1={testLine.hit.x} y1={testLine.hit.y} x2={testLine.b.x} y2={testLine.b.y} />
        <circle class="hit" cx={testLine.hit.x} cy={testLine.hit.y} r="4" />
      {/if}
    {/if}
    {#if structures.shooter}
      {@const s = toScreen(structures.shooter)}
      <g class="marker shooter"><circle cx={s.x} cy={s.y} r="7" /><line x1={s.x - 10} y1={s.y} x2={s.x + 10} y2={s.y} /><line x1={s.x} y1={s.y - 10} x2={s.x} y2={s.y + 10} /></g>
    {/if}
    {#if structures.soldier}
      {@const s = toScreen(structures.soldier)}
      <g class="marker soldier"><circle cx={s.x} cy={s.y} r="6" /></g>
    {/if}
  </svg>

  {#each floorShapes as f (f.i)}
    {#if opened?.floors[f.i] && zoom >= 0.3}
      <span class="floor-label" style:left="{f.label.x}px" style:top="{f.label.y}px">{opened.floors[f.i].name || t("modengine.structure_canvas.floor")}{profile ? ", " + t("modengine.structure_canvas.cover", { n: Math.round(floorCover(profile, opened.floors[f.i], structures.state)) }) : ""}</span>
    {/if}
  {/each}

  <div class="readout" aria-hidden="true">
    {#if pointer}x {Math.round(pointer[0])}, y {Math.round(pointer[1])}{/if}
  </div>
</div>

<style>
  .stage {
    position: relative;
    flex: 1;
    min-width: 0;
    min-height: 0;
    overflow: hidden;
    touch-action: none;
    user-select: none;
  }

  .stage:focus-visible {
    box-shadow: inset var(--qm-focus-ring);
    outline: none;
  }

  .ground-checker {
    background-color: #8f8f8f;
    background-image: conic-gradient(#b4b4b4 25%, transparent 0 50%, #b4b4b4 0 75%, transparent 0);
    background-size: 16px 16px;
  }

  .ground-dark {
    background: #1b1f1b;
  }

  .ground-light {
    background: #f2f2ee;
  }

  .overlay {
    position: absolute;
    inset: 0;
    overflow: visible;
    pointer-events: none;
  }

  image.sharp {
    image-rendering: pixelated;
  }

  .floor {
    fill: #ffffff14;
    stroke: #ffffffb0;
    stroke-dasharray: 2 3;
    stroke-width: 1;
  }

  .floor-label {
    position: absolute;
    padding: 0 4px;
    border-radius: 2px;
    background: #000000a0;
    color: #ffffff;
    font-family: var(--qm-font-mono);
    font-size: var(--qm-text-12);
    white-space: nowrap;
    pointer-events: none;
  }

  .zone polygon,
  .zone circle {
    fill: color-mix(in srgb, var(--zone) 30%, transparent);
    stroke: var(--zone);
    stroke-width: 1.5;
  }

  .zone.off {
    opacity: 0.3;
  }

  .zone.off polygon,
  .zone.off circle {
    stroke-dasharray: 3 3;
  }

  .zone.picked polygon,
  .zone.picked circle {
    stroke-width: 2.5;
    fill: color-mix(in srgb, var(--zone) 45%, transparent);
  }

  .arrow {
    stroke: var(--zone);
    stroke-width: 2;
  }

  .arrow-tip {
    fill: var(--zone);
    stroke: none;
  }

  .handle {
    fill: #ffffff;
    stroke: #1d5f9e;
    stroke-width: 1.5;
  }

  .drawing {
    fill: #5fb4ff33;
    stroke: #5fb4ff;
    stroke-width: 1.5;
    stroke-dasharray: 4 3;
  }

  .sight {
    stroke-width: 2;
  }

  .sight.clear {
    stroke: #57c26b;
  }

  .sight.blocked {
    stroke: #e5534b;
    stroke-dasharray: 5 4;
  }

  .hit {
    fill: #e5534b;
  }

  .marker circle {
    fill: none;
    stroke-width: 2;
  }

  .marker line {
    stroke-width: 1.5;
  }

  .shooter circle,
  .shooter line {
    stroke: #ff6a5c;
  }

  .soldier circle {
    fill: #5fb4ff;
    stroke: #ffffff;
  }

  .readout {
    position: absolute;
    right: var(--qm-space-2);
    bottom: var(--qm-space-1);
    padding: 1px 6px;
    border-radius: var(--qm-radius-sm);
    background: #000000a0;
    color: #ffffff;
    font-family: var(--qm-font-mono);
    font-size: var(--qm-text-12);
  }

  .readout:empty {
    display: none;
  }
</style>
