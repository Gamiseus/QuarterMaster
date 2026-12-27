<script lang="ts">
  import { untrack } from "svelte";
  import type { MapImage, MapPieceMark, MapPreview } from "../../../lib/bindings";
  import { groupColour } from "../../../lib/engine/mapedit";
  import { heightOf, prepare, render, type Loaded } from "../../../lib/engine/mapdraw";
  import { boxBetween, dragged, gripAt, gripsOf, inShape, reached, shapeFromMark, sizeOf, type Grip, type Shape } from "../../../lib/engine/maparea";
  import { t } from "../../../lib/i18n.svelte";
  import { DROP, type Dropped } from "./pull.svelte";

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
    /** The map type's entry picked (roads, buildings, objects): what it put down is outlined. */
    entry?: { list: string; index: number } | null;
    /** The map type's own areas as the editor holds them, drawn in place of the built ones. */
    drawn?: { shape: Shape; label: string; obstacle: boolean; margin: number }[] | null;
    /** The area picked. */
    area?: number | null;
    /** An area is being drawn: the next drag is it. */
    drawing?: boolean;
    /** The lines between linked placements. */
    links?: { from: [number, number]; to: [number, number]; i: number }[];
    ondraw?: (s: Shape) => void;
    ondrawcancel?: () => void;
    onpickarea?: (i: number) => void;
    onshape?: (i: number, s: Shape) => void;
    /** The focused group's box dragged by its sides. */
    onfocusbox?: (was: Shape, s: Shape) => void;
    /** Picking pieces and dragging fixed ones (the editor is open). */
    editing?: boolean;
    onpick?: (i: number | null) => void;
    /** A fixed placement dragged by dx, dy game pixels. */
    /** An arrow key: moves the placement picked. False when none is, and the view scrolls. */
    onnudge?: (dx: number, dy: number) => boolean;
    onmovefixed?: (fixed: number, dx: number, dy: number) => void;
    /** A piece ("kind:name") or a group dropped on the map, at a game x, y: placed by hand there. */
    onplace?: (what: { piece: string } | { group: string }, x: number, y: number) => void;
    /** Fixed placements the build shows nothing for (a minefield, a fire): marked with their name. */
    unseen?: MapPieceMark[];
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
    entry = null,
    drawn = null,
    area = null,
    drawing = false,
    links = [],
    ondraw,
    ondrawcancel,
    onpickarea,
    onshape,
    onfocusbox,
    editing = false,
    onpick,
    onnudge,
    onmovefixed,
    onplace,
    unseen = [],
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
  /** A shape being drawn or dragged, before it is set: a new area's, area `i`'s, or the focused
   * group's box. */
  let shaping = $state<{ what: "new" | "area" | "focus"; i: number; was: Shape; shape: Shape } | null>(null);
  /** What a press here would drag, for the pointer's look. */
  let over = $state<Grip | null>(null);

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
  const seen = $derived(preview.pieces?.length ?? 0);
  const pieces = $derived([...(preview.pieces ?? []), ...unseen]);
  const roofFade = (img: MapImage) => (fadeRoofs && img.global?.endsWith("_roof") ? 0.35 : 1);

  const CARRIED_NAMES: Record<string, string> = {
    zone: "modengine.maps_editor.carries_zone",
    spawns: "modengine.maps_editor.carries_spawns",
    garrison: "modengine.maps_editor.carries_garrison",
    objective: "modengine.maps_editor.carries_objective",
  };
  /** What each piece starts with the battle, in one label. */
  const carried = $derived.by(() => {
    const at = new Map<string, { x: number; y: number; what: string }>();
    for (const c of preview.carried ?? []) {
      const k = `${c.x},${c.y}`;
      const what = t(CARRIED_NAMES[c.key] ?? c.key);
      const was = at.get(k);
      at.set(k, { x: c.x, y: c.y, what: was ? `${was.what} · ${what}` : what });
    }
    return [...at.values()];
  });
  const focusShape = $derived<Shape | null>(focus?.box ? { kind: "box", x0: focus.box[0], y0: focus.box[1], x1: focus.box[2], y1: focus.box[3] } : null);

  function outline(ctx: CanvasRenderingContext2D, s: Shape, by = 0) {
    ctx.beginPath();
    if (s.kind === "circle") ctx.arc(s.x, s.y, s.r + by, 0, Math.PI * 2);
    else ctx.rect(s.x0 - by, s.y0 - by, s.x1 - s.x0 + 2 * by, s.y1 - s.y0 + 2 * by);
  }
  /** An area: its edge; one soldiers are taken round hatched, with its margin dashed. */
  function paintArea(ctx: CanvasRenderingContext2D, s: Shape, colour: string, obstacle: boolean, margin: number) {
    ctx.strokeStyle = colour;
    ctx.lineWidth = 3 / scale;
    outline(ctx, s);
    ctx.stroke();
    if (!obstacle) return;
    ctx.save();
    outline(ctx, s);
    ctx.clip();
    ctx.lineWidth = 1.5 / scale;
    ctx.globalAlpha = 0.6;
    const [x0, y0, x1, y1] = s.kind === "circle" ? [s.x - s.r, s.y - s.r, s.x + s.r, s.y + s.r] : [s.x0, s.y0, s.x1, s.y1];
    const step = Math.max(12 / scale, (x1 - x0 + y1 - y0) / 400);
    ctx.beginPath();
    for (let d = x0 - (y1 - y0); d < x1; d += step) {
      ctx.moveTo(d, y1);
      ctx.lineTo(d + (y1 - y0), y0);
    }
    ctx.stroke();
    ctx.restore();
    if (margin > 0) {
      ctx.lineWidth = 1.5 / scale;
      ctx.setLineDash([4 / scale, 4 / scale]);
      outline(ctx, s, margin);
      ctx.stroke();
      ctx.setLineDash([]);
    }
  }
  /** Words on the map, on a dark ground to be read over anything. */
  function tag(ctx: CanvasRenderingContext2D, text: string, x: number, y: number) {
    const w = ctx.measureText(text).width;
    ctx.fillStyle = "rgba(0, 0, 0, 0.65)";
    ctx.fillRect(x - 3 / scale, y - 12 / scale, w + 6 / scale, 16 / scale);
    ctx.fillStyle = "#fff";
    ctx.fillText(text, x, y);
  }
  function grips(ctx: CanvasRenderingContext2D, s: Shape) {
    const k = 4 / scale;
    ctx.fillStyle = "#fff";
    ctx.strokeStyle = "#000";
    ctx.lineWidth = 1 / scale;
    for (const g of gripsOf(s)) {
      ctx.fillRect(g.x - k, g.y - k, 2 * k, 2 * k);
      ctx.strokeRect(g.x - k, g.y - k, 2 * k, 2 * k);
    }
  }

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
    if (areas) {
      for (const a of preview.areas) {
        // The editor's own areas are drawn as it holds them, below.
        if (drawn && a.index !== null) continue;
        paintArea(ctx, shapeFromMark(a), a.kind === "impassable" ? "#ff4040" : a.kind === "water" ? "#40a0ff" : "#ffd040", a.obstacle, a.margin);
      }
      ctx.font = `${12 / scale}px sans-serif`;
      for (const c of carried) tag(ctx, c.what, c.x, c.y);
    }
    drawn?.forEach((d, i) => {
      if (!areas && i !== area) return;
      const s = shaping?.what === "area" && shaping.i === i ? shaping.shape : d.shape;
      paintArea(ctx, s, i === area ? "#fff" : "#ffd040", d.obstacle, d.margin);
      ctx.font = `${12 / scale}px sans-serif`;
      const [x, y] = s.kind === "circle" ? [s.x - s.r * 0.7, s.y - s.r * 0.7] : [s.x0, s.y0];
      // Its name where it can be read: at its left side on screen.
      if (d.label) tag(ctx, d.label, Math.max(x, left / scale) + 4 / scale, y + 16 / scale);
      if (i === area && editing) grips(ctx, s);
    });
    if (shaping?.what === "new") paintArea(ctx, shaping.shape, "#fff", false, 0);
    // From each placement to the one linked to it.
    if (links.length > 0) {
      ctx.strokeStyle = "rgba(120, 230, 255, 0.95)";
      ctx.fillStyle = "rgba(120, 230, 255, 0.95)";
      ctx.lineWidth = 2 / scale;
      for (const l of links) {
        ctx.beginPath();
        ctx.moveTo(...l.from);
        ctx.lineTo(...l.to);
        ctx.stroke();
        ctx.beginPath();
        ctx.arc(l.to[0], l.to[1], 4 / scale, 0, Math.PI * 2);
        ctx.fill();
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
      const fs = focusShape as Extract<Shape, { kind: "box" }>;
      const { x0, y0, x1, y1 } = shaping?.what === "focus" && shaping.shape.kind === "box" ? shaping.shape : fs;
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
      if (editing && onfocusbox) grips(ctx, { kind: "box", x0, y0, x1, y1 });
    }
    if (footprints || selected !== null || dragging || focus || entry || unseen.length > 0) {
      ctx.font = `${12 / scale}px sans-serif`;
      pieces.forEach((p, i) => {
        const sel = i === selected;
        const e = p.entry ?? null;
        const mine = (focus !== null && !e && groupOf(p.group) === focus.group) || (e !== null && entry !== null && e.list === entry.list && e.index === entry.index);
        if (!footprints && !sel && !mine && dragging?.i !== i && i < seen) return;
        const [x0, y0, x1, y1] = p.bx;
        const off = dragging?.i === i ? dragging : null;
        // The group's own name, as the outline colours it.
        ctx.strokeStyle = sel ? "#fff" : groupColour(e ? `${e.list} ${e.index}` : (p.group.split(":").pop() ?? p.group));
        ctx.lineWidth = (sel || mine ? 3 : 2) / scale;
        ctx.setLineDash(p.fixed !== null ? [6 / scale, 4 / scale] : []);
        ctx.strokeRect(x0 + (off?.dx ?? 0), y0 + (off?.dy ?? 0), x1 - x0, y1 - y0);
        if (i >= seen) tag(ctx, p.member, x0 + (off?.dx ?? 0), y0 + (off?.dy ?? 0) - 6 / scale);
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
    void [preview, prep, version, scale, screens, night, areas, footprints, starts, fadeRoofs, auras, selected, focus, entry, unseen, drawn, area, links, shaping, dragging, left, top, viewW, viewH, canvas, strip];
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

  // A piece or a group pulled here is put down where the pointer was let go, on the map.
  function dropped(e: Event) {
    if (!editing) return;
    const d = (e as CustomEvent<Dropped>).detail;
    const [x, y] = at(d);
    onplace?.(d.what, Math.max(0, Math.min(preview.end_line, x)), Math.max(0, Math.min(H, y)));
  }
  $effect(() => {
    const el = box;
    if (!el) return;
    el.addEventListener(DROP, dropped);
    return () => el.removeEventListener(DROP, dropped);
  });

  // One picked in the outline comes into view.
  $effect(() => {
    const bx = selected !== null ? untrack(() => pieces[selected]?.bx) : undefined;
    if (!bx || !box) return;
    untrack(() => {
      const [x, y] = [((bx[0] + bx[2]) / 2) * scale, ((bx[1] + bx[3]) / 2) * scale];
      if (x < box!.scrollLeft || x > box!.scrollLeft + viewW) box!.scrollLeft = x - viewW / 2;
      if (y < box!.scrollTop || y > box!.scrollTop + viewH) box!.scrollTop = y - viewH / 2;
    });
  });

  /** The game pixel under a pointer. */
  function at(e: { clientX: number; clientY: number }): [number, number] {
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

  /** What a press at a game pixel takes hold of: a grip of the picked area or the focused
   * group's box, or the picked area itself. */
  function holdAt(x: number, y: number): { what: "area" | "focus"; i: number; grip: Grip; was: Shape } | null {
    if (!editing) return null;
    const reach = 9 / scale;
    const a = area !== null ? (drawn?.[area]?.shape ?? null) : null;
    if (a && area !== null && onshape) {
      const grip = gripAt(a, x, y, reach) ?? (inShape(a, x, y) ? "move" : null);
      if (grip) return { what: "area", i: area, grip, was: a };
    }
    if (focusShape && onfocusbox) {
      const grip = gripAt(focusShape, x, y, reach);
      if (grip) return { what: "focus", i: 0, grip, was: focusShape };
    }
    return null;
  }
  /** The smallest area under a game pixel. */
  function areaAt(x: number, y: number): number | null {
    let best: number | null = null;
    drawn?.forEach((d, i) => {
      if (inShape(d.shape, x, y) && (best === null || sizeOf(d.shape) < sizeOf((drawn ?? [])[best].shape))) best = i;
    });
    return best;
  }

  let grip: Grip | null = null;
  let grab: { x: number; y: number; left: number; top: number; gx: number; gy: number; moved: boolean; piece: number | null } | null = null;
  function down(e: PointerEvent) {
    if (!box || e.button !== 0) return;
    const [gx, gy] = at(e);
    const hit = editing && !drawing ? pieceAt(gx, gy) : null;
    // A hand placement under the pointer is what moves, whatever area it lies in.
    const hold = drawing || (hit !== null && pieces[hit].fixed !== null) ? null : holdAt(gx, gy);
    if (drawing && ondraw) {
      const s = boxBetween(gx, gy, gx, gy, preview.end_line, H);
      shaping = { what: "new", i: 0, was: s, shape: s };
    } else if (hold) {
      grip = hold.grip;
      shaping = { what: hold.what, i: hold.i, was: hold.was, shape: hold.was };
    }
    grab = { x: e.clientX, y: e.clientY, left: box.scrollLeft, top: box.scrollTop, gx, gy, moved: false, piece: hit !== null && pieces[hit].fixed !== null ? hit : null };
    (e.currentTarget as Element).setPointerCapture(e.pointerId);
  }
  function move(e: PointerEvent) {
    if (!grab || !box) {
      if (editing && box) {
        const [gx, gy] = at(e);
        over = drawing ? null : (holdAt(gx, gy)?.grip ?? null);
      }
      return;
    }
    if (Math.abs(e.clientX - grab.x) + Math.abs(e.clientY - grab.y) > 4) grab.moved = true;
    if (shaping) {
      if (!grab.moved) return;
      const [gx, gy] = at(e);
      const L = preview.end_line;
      const shape =
        shaping.what === "new" ? boxBetween(grab.gx, grab.gy, gx, gy, L, H) : grip === "r" ? reached(shaping.was, gx, gy) : dragged(shaping.was, grip ?? "move", gx - grab.gx, gy - grab.gy, L, H);
      shaping = { ...shaping, shape };
      return;
    }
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
    const s = shaping;
    shaping = null;
    if (s?.what === "new") {
      // A click draws one of a usual size there.
      const [x, y] = [g.gx, g.gy];
      ondraw?.(g.moved ? s.shape : boxBetween(x - 200, y - 120, x + 200, y + 120, preview.end_line, H));
      return;
    }
    if (s && g.moved) {
      if (s.what === "area") onshape?.(s.i, s.shape);
      else onfocusbox?.(s.was, s.shape);
      return;
    }
    if (g.piece !== null && g.moved && dragging) {
      const f = pieces[g.piece].fixed;
      if (f !== null) onmovefixed?.(f, Math.round(dragging.dx), Math.round(dragging.dy));
    } else if (!g.moved && editing) {
      const [gx, gy] = at(e);
      const p = pieceAt(gx, gy);
      const a = areas || area !== null ? areaAt(gx, gy) : null;
      // An area over ground picks the area; a piece smaller than it, the piece.
      const [x0, y0, x1, y1] = p !== null ? pieces[p].bx : [0, 0, Infinity, 1];
      if (a !== null && onpickarea && sizeOf((drawn ?? [])[a].shape) < (x1 - x0) * (y1 - y0)) onpickarea(a);
      else onpick?.(p);
    }
    dragging = null;
  }
  function cancel() {
    grab = null;
    dragging = null;
    shaping = null;
  }
  function jump(e: MouseEvent) {
    if (!box || !strip) return;
    const r = strip.getBoundingClientRect();
    const k = stripK;
    box.scrollLeft = ((e.clientX - r.left) / k) * scale - viewW / 2;
    box.scrollTop = ((e.clientY - r.top) / k) * scale - viewH / 2;
  }

  // Drawing an area: the map has the keys (Enter puts one in the middle, Esc leaves it).
  $effect(() => {
    if (!drawing) return;
    // Once the menu it was asked from has given the focus back to its button.
    const timer = setTimeout(() => box?.focus(), 50);
    return () => clearTimeout(timer);
  });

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
    class:drawing
    style:cursor={over ? (over === "move" ? "move" : over === "r" ? "nesw-resize" : `${over}-resize`) : undefined}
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
    data-takes={editing && onplace ? "piece group" : undefined}
    onkeydown={(e) => {
      if (drawing && box && (e.key === "Escape" || e.key === "Enter")) {
        e.preventDefault();
        cancel();
        const [x, y] = [(box.scrollLeft + viewW / 2) / scale, (box.scrollTop + Math.min(viewH, trackH) / 2) / scale];
        if (e.key === "Escape") ondrawcancel?.();
        else ondraw?.(boxBetween(x - 200, y - 120, x + 200, y + 120, preview.end_line, H));
        return;
      }
      const by = ({ ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] } as Record<string, [number, number]>)[e.key];
      const far = e.shiftKey ? 10 : 1;
      if (by && editing && onnudge?.(by[0] * far, by[1] * far)) return e.preventDefault();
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
  {#if drawing}<p class="hint" role="status">{t("modengine.maps_editor.draw_hint")}</p>{/if}
  <canvas class="paint" bind:this={canvas} aria-hidden="true" style:width={`${viewW}px`} style:height={`${Math.min(viewH, trackH)}px`}></canvas>
  </div>
</div>

<style>
  .strip {
    display: block;
    border-bottom: 1px solid var(--qm-border);
    background: #000;
    cursor: pointer;
  }

  /* The strip over the map; the map takes the rest of the space it is given (its height fills
     it at Fit height). Two maps share it. */
  .map {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: calc(var(--qm-text-13) * 8);
  }

  .frame {
    position: relative;
    flex: 1;
    min-height: 0;
    overflow: hidden;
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

  /* On the map, not beside it: the map must not change size as a drawing starts. */
  .hint {
    position: absolute;
    top: var(--qm-space-2);
    left: 50%;
    z-index: 1;
    max-width: 90%;
    margin: 0;
    padding: var(--qm-space-1) var(--qm-space-3);
    border: 1px solid var(--qm-accent);
    border-radius: var(--qm-radius-sm);
    background: var(--qm-raised);
    color: var(--qm-text);
    font-size: var(--qm-text-12);
    transform: translateX(-50%);
    pointer-events: none;
  }

  .view.drawing {
    outline: 2px dashed var(--qm-accent);
    outline-offset: -2px;
    cursor: cell;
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
