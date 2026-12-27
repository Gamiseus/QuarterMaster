<script lang="ts">
  import { qm, t as tl } from "../../../lib/i18n.svelte";
  import { Badge, Button, Callout, Checkbox, Combo, Dialog, EmptyState, Select } from "../../../components/ui";
  import { call, errorText } from "../../../lib/api";
  import { tick as painted, untrack } from "svelte";
  import { commands, type OverlayDef, type RunCarry, type SpriteItem, type TurretDef, type TurretRun, type TurretRunRequest, type VehicleChoice, type VehicleOverlay, type VehiclePart, type VehicleTurret, type VehicleView } from "../../../lib/bindings";
  import { engine } from "../../../lib/stores/engine.svelte";
  import { vehicleEdits } from "../../../lib/stores/vehicles.svelte";
  import { arcPath, deg, degreesFrom, facing, into, partAngle, poseOverlay, poseTurrets, rad, reach, shownOverlays, shows, turn, withinArc, type VehiclePose } from "../../../lib/engine/vehicle";
  import Dock from "../Dock.svelte";
  import PanelSection from "../PanelSection.svelte";
  import SaveBar from "../SaveBar.svelte";
  import ToolHelp from "../ToolHelp.svelte";
  import OverlayForm from "./OverlayForm.svelte";
  import TurretForm from "./TurretForm.svelte";

  interface Props {
    folder: string;
  }

  let { folder }: Props = $props();

  let list = $state<VehicleChoice[]>([]);
  let tag = $state("");
  let variant = $state("");
  let view = $state<VehicleView | null>(null);
  let error = $state<string | null>(null);
  let urls = $state<Record<string, string>>({});
  let hull = $state(0);
  let turretDeg = $state(0);
  let turned = $state<Record<string, number>>({});
  /** The turret or overlay open in the side panel: its place in the edited list. */
  let selected = $state<number | null>(null);
  let selectedOverlay = $state<number | null>(null);
  let driver = $state(true);
  let gunner = $state(true);
  let passengers = $state(false);
  let moving = $state(false);
  let firing = $state(false);
  let showArcs = $state(true);
  let showRanges = $state(false);
  let showPivots = $state(true);
  let zoom = $state("fit");
  /** Where the view's middle is, in game pixels from the vehicle's. */
  let pan = $state({ x: 0, y: 0 });
  const STEPS = [0.25, 0.5, 1, 1.5, 2, 3, 4];
  /** Unsaved edits wait on this before another vehicle is shown. */
  let asking = $state<{ resolve: (go: boolean) => void } | null>(null);

  // In action: target markers, and the turrets run against them by the code the game runs
  // (QuarterMaster's turret code, and copies of the game's for its own turret; vehicle_run.rs),
  // a second at a time, each run carrying on from where the last ended, played back as it
  // comes.
  let targets = $state("off");
  let vehicleTargets = $state(false);
  let markers = $state<Record<string, { x: number; y: number }>>({});
  /** The marker each turret holds, by turret id. */
  let holding = $state<Record<string, string>>({});
  let clock = $state(0);
  let runWhy = $state<Record<string, string>>({});
  let gameWhy = $state<string | null>(null);
  let runWarnings = $state<string[]>([]);
  let runError = $state<string | null>(null);
  /** Play or pause; while playing, the battle clock runs. */
  let playing = $state(false);
  let battleTime = $state(0);
  /** Rounds fired since the run started, rounds left, and shots in the air (shown briefly). */
  let roundsFired = $state<Record<string, number>>({});
  let roundsLeft = $state<Record<string, number>>({});
  let shots = $state<{ id: string; x1: number; y1: number; x2: number; y2: number; at: number }[]>([]);
  /** The game's turret: its marker in its machine gun's sights; its main gun locked on. */
  let sights = $state(false);
  let locked = $state(false);
  let svgEl = $state<SVGSVGElement | null>(null);
  let dragging: string | null = null;
  /** What a handle on the drawing is moving: a turret's offset, an end of its arc, its muzzle. */
  let editDrag: { n: number; index: number; what: "offset" | "arc0" | "arc1" | "muzzle"; moved: boolean; x: number; y: number } | null = null;
  /** The stage's size in screen pixels. */
  let stageW = $state(0);
  let stageH = $state(0);
  /** A new vehicle takes the facing the game spawns it with once its view is in. */
  let freshTag = false;
  let lastAsk = 0;
  let raf = 0;

  const CHUNK = 1;
  /** Bumped on each restart: a run asked for before it is dropped. */
  let gen = 0;
  type Chunk = { run: TurretRun; keys: string[]; from: RunCarry | null; startedAt: number | null };
  let queue: Chunk[] = [];
  let fetching = false;
  /** Where the run on show started: a restart carries on from there. */
  let shownFrom: RunCarry | null = null;

  const ZOOMS = $derived([
    { value: "fit", label: tl("modengine.vehicles_view.zoom_fit") },
    { value: "ranges", label: tl("modengine.vehicles_view.zoom_ranges") },
    ...STEPS.map((z) => ({ value: String(z), label: `${z * 100}%` })),
  ]);

  const mine = $derived(vehicleEdits.folder === folder && vehicleEdits.tag === tag && vehicleEdits.variant === (variant || null));
  /** The lists as edited (or as the files have them, before the view is in). */
  const turretEdits = $derived(mine ? vehicleEdits.turrets : (view?.turret_defs ?? []).map((def, i) => ({ was: i, def })));
  const overlayEdits = $derived(mine ? vehicleEdits.overlays : (view?.overlay_defs ?? []).map((def, i) => ({ was: i, def })));

  async function loadList() {
    error = null;
    try {
      list = await call(commands.engineVehicleList(folder), { expect: ["not_found"] });
      const held = vehicleEdits.folder === folder ? vehicleEdits.tag : null;
      if (!list.some((v) => v.tag === tag)) tag = (list.find((v) => v.tag === held) ?? list.find((v) => v.changed) ?? list[0])?.tag ?? "";
    } catch (e) {
      error = errorText(e);
    }
  }

  async function loadView() {
    if (!tag) return;
    error = null;
    const asked = { tag, variant: variant || null };
    try {
      const edits = mine ? vehicleEdits.edits : null;
      const v = await call(commands.engineVehicleView(folder, asked.tag, asked.variant, edits), { expect: ["not_found", "invalid_input"] });
      if (asked.tag !== tag || asked.variant !== (variant || null)) return;
      view = v;
      vehicleEdits.take(folder, asked.tag, asked.variant, v);
      if (freshTag) {
        freshTag = false;
        // As the game spawns them: the Allies' vehicles facing right (270), the Germans' left (90).
        hull = v.side === "allied" ? -90 : 90;
        turretDeg = 0;
      }
      if (selected !== null && selected >= vehicleEdits.turrets.length) selected = null;
      if (selectedOverlay !== null && selectedOverlay >= vehicleEdits.overlays.length) selectedOverlay = null;
      for (const item of images(v)) void fetchImage(item);
    } catch (e) {
      error = errorText(e);
    }
  }

  $effect(() => {
    const f = folder;
    // A vehicle left with unsaved edits is the one shown again.
    untrack(() => {
      if (!tag && vehicleEdits.dirty && vehicleEdits.folder === f) {
        tag = vehicleEdits.tag;
        variant = vehicleEdits.variant ?? "";
      }
    });
    loadList().catch(() => {});
  });

  // Another vehicle: the variant, the turned turrets and the markers start over.
  let lastTag = "";
  $effect(() => {
    const t = tag;
    if (t !== lastTag) {
      // The first is the vehicle left with unsaved edits, as it was; any other starts as itself.
      if (lastTag !== "") variant = "";
      lastTag = t;
      freshTag = true;
      turned = {};
      markers = {};
      selected = null;
      selectedOverlay = null;
      stopRun();
    }
    void variant;
    untrack(() => loadView().catch(() => {}));
  });

  // An edit shows at once: the view is asked again with it, and the turrets run again.
  let editTimer = 0;
  let lastEdits = "";
  $effect(() => {
    const key = JSON.stringify(mine ? vehicleEdits.edits : null);
    if (key === lastEdits) return;
    const first = lastEdits === "";
    lastEdits = key;
    if (first) return;
    clearTimeout(editTimer);
    editTimer = window.setTimeout(() => {
      void loadView().then(() => restart());
    }, 60);
  });

  /** Unsaved edits are settled before another vehicle or variant replaces them. */
  function settle(): Promise<boolean> {
    if (!vehicleEdits.dirty) return Promise.resolve(true);
    asking?.resolve(false);
    return new Promise((resolve) => {
      asking = {
        resolve: (go) => {
          asking = null;
          resolve(go);
        },
      };
    });
  }

  async function pickTag(t: string) {
    if (t === tag || !(await settle())) return;
    vehicleEdits.reset();
    tag = t;
    pan = { x: 0, y: 0 };
  }

  async function pickVariant(v: string) {
    if (v === variant || !(await settle())) return;
    vehicleEdits.reset();
    variant = v;
  }

  // A vehicle asked for from elsewhere.
  $effect(() => {
    const r = vehicleEdits.request;
    if (!r || !list.some((v) => v.tag === r.tag)) return;
    untrack(() => {
      vehicleEdits.request = null;
      if (r.tag === tag) void pickVariant(r.variant);
      else void pickTag(r.tag).then(() => painted()).then(() => pickVariant(r.variant));
    });
  });

  // Saved, from here or with everything else: the view and the list as the files now have them.
  $effect(() => {
    if (!vehicleEdits.saved) return;
    untrack(() => void loadView().then(loadList).catch(() => {}));
  });

  // Changed on disk, by a save from the Inspector or by another program.
  let readRev = vehicleEdits.fileRev;
  $effect(() => {
    if (vehicleEdits.fileRev === readRev) return;
    readRev = vehicleEdits.fileRev;
    untrack(() => void loadView().then(loadList).catch(() => {}));
  });

  function images(v: VehicleView): SpriteItem[] {
    return [
      ...v.parts.map((p) => p.shown.image),
      ...v.turrets.flatMap((t) => (t.image ? [t.image] : [])),
      ...v.overlays.flatMap((o) => (o.image ? [o.image] : [])),
    ];
  }

  const keyOf = (i: SpriteItem) => `${i.sprite.source}:${i.sprite.owner}:${i.sprite.path}`;

  async function fetchImage(i: SpriteItem) {
    const k = keyOf(i);
    // A mod's file is read again each time, so an edit shows; the game's once.
    if (urls[k] && i.sprite.source === "game") return;
    try {
      const u = await call(commands.engineSpriteImage(i.sprite), { expect: ["not_found", "invalid_input"] });
      urls = { ...urls, [k]: u };
    } catch {
      // A picture that does not read is left out of the drawing; the lists still name it.
    }
  }

  const crew = $derived({ driver, gunner, passengers, moving, firing });
  const poseOf = (turretAt: number, t: Record<string, number>): VehiclePose => ({
    body: rad(hull),
    turret: view?.game_turret ? rad(hull + turretAt) : rad(hull),
    turned: Object.fromEntries(Object.entries(t).map(([k, v]) => [k, rad(v)])),
  });
  const pose = $derived(poseOf(turretDeg, turned));
  const poses = $derived(view ? poseTurrets(view.turrets, pose) : {});

  // What the crew and state change on this vehicle: a box only for what something here uses.
  const uses = $derived.by(() => {
    const v = view;
    if (!v) return { driver: false, gunner: false, passengers: false, moving: false, firing: false };
    const whens = [...v.parts.map((p) => p.when), ...v.turrets.map((t) => t.when), ...v.overlays.map((o) => o.when)];
    return {
      driver: whens.includes("driver") || v.game_turret,
      gunner: whens.some((w) => w === "gunner" || w === "manned" || w === "unmanned") || v.game_turret || v.turrets.some((t) => t.gun),
      passengers: whens.includes("passengers"),
      moving: whens.includes("moving") || whens.includes("stopped"),
      firing: whens.includes("firing"),
    };
  });

  // The drawing fills the stage, centred on the vehicle's middle, at a scale the zoom alone sets
  // (screen pixels per game pixel): Fit puts the vehicle in the stage, Fit ranges its turrets'
  // ranges too. What is shown (ranges, arcs, markers) never changes the zoom.
  const fitHalf = $derived(view ? reach(view.parts, view.turrets, view.overlays, false) * 1.15 : 200);
  const rangesHalf = $derived(view ? Math.max(fitHalf, reach(view.parts, view.turrets, view.overlays, true)) : 200);
  const scale = $derived.by(() => {
    const room = Math.max(120, Math.min(stageW, stageH) || 400);
    if (zoom === "fit") return room / (2 * fitHalf);
    if (zoom === "ranges") return room / (2 * rangesHalf);
    return Number.parseFloat(zoom) || 1;
  });
  /** The game pixels in view either side of the middle. */
  const viewW = $derived((stageW || 400) / scale / 2);
  const viewH = $derived((stageH || 400) / scale / 2);

  /** The game's images and the mod's layers, in the order the game draws them. */
  type Step = { kind: "part"; part: VehiclePart } | { kind: "layer"; layer: string };
  const steps = $derived.by<Step[]>(() => {
    if (!view) return [];
    const out: Step[] = [];
    let turretDone = false;
    let driverSeen = false;
    for (const p of view.parts) {
      const later = p.part === "Module1" || p.part === "Gunner" || (p.part === "Driver" && driverSeen);
      if (later && !turretDone) {
        out.push({ kind: "layer", layer: "above_turret" });
        turretDone = true;
      }
      out.push({ kind: "part", part: p });
      if (p.part === "Body") out.push({ kind: "layer", layer: "above_body" });
      if (p.part === "Driver") driverSeen = true;
    }
    if (!turretDone) out.push({ kind: "layer", layer: "above_turret" });
    out.push({ kind: "layer", layer: "top" });
    return out;
  });

  function shownSize(i: SpriteItem | null, size: [number, number] | null): [number, number] {
    if (size) return size;
    return i ? [i.width, i.height] : [0, 0];
  }

  /** A turret's turn in degrees: the slider's range is its arc. */
  function arcOf(t: VehicleTurret): [number, number] {
    return t.arc ? [t.arc[0], t.arc[1]] : [-180, 180];
  }

  function setTurned(t: VehicleTurret, v: number) {
    turned = { ...turned, [t.id]: deg(withinArc(t, rad(v))) };
  }

  const fmt = (n: number) => (Math.round(n * 10) / 10).toString();
  const arcText = (t: VehicleTurret) => (t.aims !== "target" ? tl("modengine.vehicles_view.arc_parent") : t.arc ? tl("modengine.vehicles_view.arc_range", { from: fmt(t.arc[0]), to: fmt(t.arc[1]) }) : tl("modengine.zone_card.all_round").toLowerCase());
  const whereText = (p: VehiclePart) =>
    p.shown.from === "game" ? tl("modengine.vehicles_view.from_game") : p.shown.from === "variant" ? tl("modengine.vehicles_view.from_variant") : p.shown.from === "faction" ? "faction.toml" : "assets";
  /** The file's size and how much of it shows, for a picture of the mod's not shown pixel for pixel. */
  const fileScale = (p: VehiclePart) => {
    const s = p.shown;
    const n = Math.round((100 * s.place.width) / s.image.width);
    return s.from === "game" || !s.image.width || n === 100 ? "" : ", " + tl("modengine.vehicles_view.file_scale", { w: s.image.width, h: s.image.height, n });
  };
  const placed = (p: VehiclePart) => {
    const s = p.shown;
    const whole = s.place.x === 0 && s.place.y === 0 && s.place.width === s.box_width && s.place.height === s.box_height && s.place.rotate === 0 && !s.place.flip_x && !s.place.flip_y;
    if (whole) return "";
    const drawn = tl("modengine.vehicles_view.drawn_at", { w: fmt(s.place.width), h: fmt(s.place.height), x: fmt(s.place.x), y: fmt(s.place.y) });
    return ", " + drawn + (s.place.rotate ? ", " + tl("modengine.vehicles_view.turned", { n: fmt(s.place.rotate) }) : "");
  };
  const settled = (id: string) => view?.turrets.find((t) => t.id === id);
  const settledOverlays = $derived(shownOverlays(overlayEdits.map((e) => e.def), view?.overlays ?? []));
  /** Where a list is read from and saved to, in one line. */
  const whereFrom = (from: string | null, to: string) =>
    from ? (from === to ? tl("modengine.vehicles_view.in_file", { file: to }) : tl("modengine.vehicles_view.from_file", { file: from })) : tl("modengine.vehicles_view.none_yet", { file: to });

  // ---- Editing ----

  function setTurret(i: number, def: TurretDef, drag = "") {
    const old = vehicleEdits.turrets[i]?.def.id;
    vehicleEdits.step(drag || `turret ${i}`, drag !== "");
    vehicleEdits.turrets = vehicleEdits.turrets.map((e, j) => {
      if (j === i) return { ...e, def };
      // A turret renamed: those on it follow.
      if (old && def.id !== old && e.def.parent === old) return { ...e, def: { ...e.def, parent: def.id } };
      return e;
    });
  }

  function moveTurret(i: number, by: -1 | 1) {
    const l = [...vehicleEdits.turrets];
    const j = i + by;
    if (j < 0 || j >= l.length) return;
    [l[i], l[j]] = [l[j], l[i]];
    vehicleEdits.step();
    vehicleEdits.turrets = l;
    selected = j;
  }

  function removeTurret(i: number) {
    vehicleEdits.step();
    vehicleEdits.turrets = vehicleEdits.turrets.filter((_, j) => j !== i);
    selected = null;
  }

  function addTurret() {
    const ids = new Set(vehicleEdits.turrets.map((e) => e.def.id));
    let n = 1;
    while (ids.has(`turret${n}`)) n++;
    const def: TurretDef = { id: `turret${n}`, ...(view?.game_turret ? { parent: "turret" } : {}), aims: "target" };
    vehicleEdits.step();
    vehicleEdits.turrets = [...vehicleEdits.turrets, { was: null, def }];
    selected = vehicleEdits.turrets.length - 1;
  }

  function setOverlay(i: number, def: OverlayDef) {
    vehicleEdits.step(`overlay ${i}`);
    vehicleEdits.overlays = vehicleEdits.overlays.map((e, j) => (j === i ? { ...e, def } : e));
  }

  function moveOverlay(i: number, by: -1 | 1) {
    const l = [...vehicleEdits.overlays];
    const j = i + by;
    if (j < 0 || j >= l.length) return;
    [l[i], l[j]] = [l[j], l[i]];
    vehicleEdits.step();
    vehicleEdits.overlays = l;
    selectedOverlay = j;
  }

  function removeOverlay(i: number) {
    vehicleEdits.step();
    vehicleEdits.overlays = vehicleEdits.overlays.filter((_, j) => j !== i);
    selectedOverlay = null;
  }

  function addOverlay() {
    vehicleEdits.step();
    vehicleEdits.overlays = [...vehicleEdits.overlays, { was: null, def: { file: "vehicles/overlay.png" } }];
    selectedOverlay = vehicleEdits.overlays.length - 1;
  }

  /** The parents a turret may sit on. */
  const parentIds = $derived(["body", "turret", ...turretEdits.map((e) => e.def.id)]);
  const selectedDef = $derived(selected !== null ? turretEdits[selected]?.def : undefined);
  const selectedId = $derived(selectedDef?.id ?? null);

  function pick(id: string) {
    const i = turretEdits.findIndex((e) => e.def.id === id);
    selected = selected === i ? null : i;
  }

  /** The frame a turret's offset is in: its parent's pivot and angle. */
  function parentFrame(t: VehicleTurret): { x: number; y: number; a: number } | null {
    if (t.parent === "body") return { x: 0, y: 0, a: pose.body };
    if (t.parent === "turret") return { x: 0, y: 0, a: pose.turret };
    return poses[t.parent] ?? null;
  }

  /** A handle let go after it moved: the click that follows is not a pick. */
  let suppressClick = false;
  let drags = 0;

  function grabHandle(e: PointerEvent, what: "offset" | "arc0" | "arc1" | "muzzle", id: string) {
    const i = turretEdits.findIndex((x) => x.def.id === id);
    // A turret's pivot moves it only once it is picked; a click picks it.
    if (i < 0 || !mine || (what === "offset" && selected !== i)) return;
    editDrag = { n: ++drags, index: i, what, moved: false, x: e.clientX, y: e.clientY };
    (e.currentTarget as Element).setPointerCapture(e.pointerId);
    e.preventDefault();
  }

  /** The picture taken hold of beside the handles. */
  let held: { x: number; y: number; from: { x: number; y: number }; moved: boolean } | null = null;

  function hold(e: PointerEvent) {
    if (e.defaultPrevented || e.button > 1) return;
    held = { x: e.clientX, y: e.clientY, from: pan, moved: false };
  }

  let wheel = 0;
  function onwheel(e: WheelEvent) {
    e.preventDefault();
    // Lines and pages count as a full step each; a trackpad's many small ones add up to one.
    wheel += e.deltaMode === 0 ? e.deltaY : Math.sign(e.deltaY) * 100;
    if (Math.abs(wheel) < 60) return;
    const next = wheel < 0 ? STEPS.find((z) => z > scale + 0.01) : [...STEPS].reverse().find((z) => z < scale - 0.01);
    wheel = 0;
    const p = svgRaw(e);
    if (!next || !p) return;
    // What is under the mouse stays there.
    const k = scale / next;
    pan = { x: p.x - (p.x - pan.x) * k, y: p.y - (p.y - pan.y) * k };
    zoom = String(next);
  }

  function moveHandle(e: PointerEvent) {
    if (held) {
      if (!held.moved && Math.hypot(e.clientX - held.x, e.clientY - held.y) < 3) return;
      // Only now: a plain click still reaches the turret under it.
      if (!held.moved) (e.currentTarget as Element).setPointerCapture(e.pointerId);
      held.moved = true;
      pan = { x: held.from.x - (e.clientX - held.x) / scale, y: held.from.y - (e.clientY - held.y) / scale };
      return;
    }
    const d = editDrag;
    if (!d) return;
    if (!d.moved && Math.hypot(e.clientX - d.x, e.clientY - d.y) < 3) return;
    d.moved = true;
    const p = svgRaw(e);
    const edit = vehicleEdits.turrets[d.index];
    const t = edit && settled(edit.def.id);
    const tp = t && poses[t.id];
    if (!p || !edit || !t || !tp) return;
    const def = { ...edit.def };
    if (d.what === "offset") {
      const f = parentFrame(t);
      if (!f) return;
      def.offset = into(f.x, f.y, f.a, p.x, p.y);
    } else if (d.what === "muzzle") {
      def.gun = { ...(def.gun ?? {}), muzzle: into(tp.x, tp.y, tp.a, p.x, p.y) };
    } else {
      const arc: [number, number] = [...(def.arc ?? [-90, 90])];
      // Of the same direction's angles the one nearest where the end is now: past straight back it goes on.
      const near = arc[d.what === "arc0" ? 0 : 1];
      const raw = degreesFrom(tp.x, tp.y, tp.rest, p.x, p.y);
      const a = Math.max(-360, Math.min(360, raw + 360 * Math.round((near - raw) / 360)));
      if (d.what === "arc0") arc[0] = Math.min(a, arc[1]);
      else arc[1] = Math.max(a, arc[0]);
      def.arc = arc;
    }
    setTurret(d.index, def, `drag ${d.n}`);
  }

  function dropHandle() {
    held = null;
    suppressClick = !!editDrag?.moved;
    editDrag = null;
  }

  // ---- In action ----

  const TARGET_MODES = $derived([
    { value: "off", label: tl("modengine.vehicles_view.targets_off") },
    { value: "each", label: tl("modengine.vehicles_view.targets_each") },
    { value: "shared", label: tl("modengine.vehicles_view.targets_shared") },
  ]);
  const COLOURS = ["#e8b04a", "#5fb3e8", "#e86a5f", "#8fd16b", "#c58be8", "#e8e05f", "#5fe8c8", "#f0f0f0"];

  /** The markers: one per turret that turns to a target, and the game turret's; or one for
   * all, which each turret takes or not as the runtime picks. */
  const markerKeys = $derived.by<string[]>(() => {
    if (!view || targets === "off") return [];
    if (targets === "shared") return ["shared"];
    // A turret that points with its parent fires at what its parent holds: no marker of its own.
    return [...(view.game_turret ? ["turret"] : []), ...view.turrets.filter((t) => t.aims === "target").map((t) => t.id)];
  });
  const colourOf = (k: string) => COLOURS[Math.max(0, markerKeys.indexOf(k)) % COLOURS.length];
  const markerName = (k: string) => (k === "shared" ? tl("modengine.vehicles_view.all_turrets") : k === "turret" ? tl("modengine.vehicles_view.game_turret_lower") : k);
  /** The game turret's marker, when it has one. */
  const gameMarker = $derived(view?.game_turret ? (markers.turret && markerKeys.includes("turret") ? "turret" : markerKeys.includes("shared") ? "shared" : null) : null);
  /** Whether the markers' kind matters here: a turret that takes one kind, or the game's turret
   * (its machine gun needs a vehicle within 5 degrees, a soldier within 15). */
  const kindMatters = $derived(!!view && (view.game_turret || view.turrets.some((t) => t.targets !== "any")));
  /** A point kept inside the view with room for its marker and the label above it (screen pixels). */
  const inView = (x: number, y: number) => {
    const side = 48 / scale;
    const top = 40 / scale;
    const bottom = 20 / scale;
    return { x: Math.max(pan.x - viewW + side, Math.min(pan.x + viewW - side, x)), y: Math.max(pan.y - viewH + top, Math.min(pan.y + viewH - bottom, y)) };
  };

  // A new marker starts in front of what it is for, inside its range and the drawing, each a
  // little round from the last so none sits on another; then the turrets run.
  $effect(() => {
    const keys = markerKeys;
    untrack(() => {
      const add: Record<string, { x: number; y: number }> = {};
      const far = Math.min(viewW, viewH) * 0.75;
      keys.forEach((k, i) => {
        if (markers[k]) return;
        const spread = rad((i - (keys.length - 1) / 2) * 25);
        let at = { x: 0, y: 0, a: pose.body + spread, r: far };
        if (k === "turret") at = { x: 0, y: 0, a: pose.turret + spread, r: far };
        const t = view?.turrets.find((x) => x.id === k);
        const tp = poses[k];
        if (t && tp) at = { x: tp.x, y: tp.y, a: tp.rest + spread, r: Math.min(t.range * 0.8, far) };
        const f = facing(at.a);
        add[k] = inView(at.x + f.x * at.r, at.y + f.y * at.r);
      });
      if (Object.keys(add).length > 0) markers = { ...markers, ...add };
      if (keys.length === 0) stopRun();
      else {
        if (!playing && battleTime === 0) playing = true;
        restart();
      }
    });
  });

  $effect(() => () => {
    cancelAnimationFrame(raf);
    gen++;
  });

  // The hull or the crew changed while the turrets are in action: they run again from there.
  let poseTimer = 0;
  $effect(() => {
    void hull;
    void driver;
    void gunner;
    if (untrack(() => markerKeys.length === 0)) return;
    clearTimeout(poseTimer);
    poseTimer = window.setTimeout(() => restart(), 150);
    return () => clearTimeout(poseTimer);
  });

  /** Back to no run: the clock, the rounds and what each turret holds start over. */
  function stopRun() {
    cancelAnimationFrame(raf);
    raf = 0;
    gen++;
    queue = [];
    fetching = false;
    shownFrom = null;
    playing = false;
    battleTime = 0;
    holding = {};
    runWhy = {};
    gameWhy = null;
    runWarnings = [];
    roundsFired = {};
    roundsLeft = {};
    shots = [];
    sights = false;
    locked = false;
  }

  /** Something the run depends on changed: while playing, the run starts again from what is
   * shown now (its guns from where the run on show began). */
  function restart() {
    if (markerKeys.length === 0 || !playing) return;
    gen++;
    queue = [];
    fetching = false;
    void fetchNext({ turned: { ...turned }, turret: turretDeg, carry: shownFrom });
  }

  function togglePlay() {
    if (playing) {
      playing = false;
      gen++;
      queue = [];
      fetching = false;
      cancelAnimationFrame(raf);
      raf = 0;
      return;
    }
    playing = true;
    restart();
  }

  /** Asks for the next second from `from`, and plays it after what is queued. */
  async function fetchNext(from: { turned: Record<string, number>; turret: number; carry: RunCarry | null }) {
    if (!view || markerKeys.length === 0 || fetching) return;
    const g = gen;
    const keys = markerKeys;
    fetching = true;
    const req: TurretRunRequest = {
      variant: variant || null,
      hull,
      turret: from.turret,
      driver,
      gunner,
      turned: from.turned,
      markers: keys.map((k) => ({ of: k === "shared" ? null : k, x: markers[k]?.x ?? 0, y: markers[k]?.y ?? 0 })),
      vehicles: vehicleTargets,
      seconds: CHUNK,
      edits: mine ? vehicleEdits.edits : null,
      carry: from.carry,
    };
    try {
      const r = await call(commands.engineVehicleTurretsRun(folder, tag, req), { expect: ["not_found", "invalid_input", "internal"] });
      if (g !== gen) return;
      fetching = false;
      runError = null;
      runWhy = Object.fromEntries(Object.entries(r.why).filter((e): e is [string, string] => e[1] !== undefined));
      gameWhy = r.game_why ?? null;
      runWarnings = r.warnings;
      queue.push({ run: r, keys, from: from.carry, startedAt: null });
      if (!raf) raf = requestAnimationFrame(tick);
      topUp();
    } catch (e) {
      if (g !== gen) return;
      fetching = false;
      runError = errorText(e);
      playing = false;
    }
  }

  /** Keeps the next second asked for while this one plays. */
  function topUp() {
    if (!playing || fetching || queue.length >= 2) return;
    const last = queue[queue.length - 1];
    if (!last) return;
    const end = last.run.frames[last.run.frames.length - 1];
    const t: Record<string, number> = { ...turned };
    for (const [id, v] of Object.entries(end?.turned ?? {})) if (v !== undefined) t[id] = v;
    void fetchNext({ turned: t, turret: end?.turret ?? turretDeg, carry: last.run.carry });
  }

  let shownIndex = -1;
  function tick(now: number) {
    clock = now;
    if (shots.some((s) => now - s.at >= 140)) shots = shots.filter((s) => now - s.at < 140);
    const head = queue[0];
    if (head) {
      if (head.startedAt === null) {
        head.startedAt = now;
        shownIndex = -1;
        shownFrom = head.from;
      }
      const r = head.run;
      const n = r.frames.length;
      const elapsed = (now - head.startedAt) / 1000;
      const i = Math.min(n - 1, Math.floor(elapsed / r.step));
      if (i > shownIndex) {
        for (let j = shownIndex + 1; j <= i; j++) showFrame(r, j, head.keys, now);
        shownIndex = i;
        battleTime = (head.from?.time ?? 0) + (i + 1) * r.step;
      }
      // This second is played: on to the next, once it is in.
      if (elapsed >= n * r.step && queue.length > 1) {
        queue.shift();
        queue[0].startedAt = head.startedAt + n * r.step * 1000;
        shownIndex = -1;
        shownFrom = queue[0].from;
        topUp();
      }
    }
    raf = playing || shots.length > 0 ? requestAnimationFrame(tick) : 0;
  }

  /** One frame: where each turret points, what it holds, its rounds, and the shots it fires. */
  function showFrame(r: TurretRun, j: number, keys: string[], now: number) {
    const f = r.frames[j];
    const next: Record<string, number> = { ...turned };
    for (const [id, v] of Object.entries(f.turned)) if (v !== undefined) next[id] = v;
    turned = next;
    if (view?.game_turret) turretDeg = f.turret;
    sights = f.sights;
    locked = f.locked;
    holding = Object.fromEntries(Object.entries(f.targets).flatMap(([id, m]) => (m !== undefined && keys[m] ? [[id, keys[m]]] : [])));
    const left = Object.fromEntries(Object.entries(f.ammo).filter((e): e is [string, number] => e[1] !== undefined));
    if (Object.keys(left).length > 0) roundsLeft = { ...roundsLeft, ...left };
    if (f.fired.length === 0 || !view) return;
    const at = poseTurrets(view.turrets, poseOf(f.turret, next));
    const add = [];
    const count = { ...roundsFired };
    for (const id of f.fired) {
      const t = view.turrets.find((x) => x.id === id);
      const tp = at[id];
      const k = holding[id];
      const m = k ? markers[k] : undefined;
      count[id] = (count[id] ?? 0) + 1;
      if (!t?.gun || !tp || !m) continue;
      const from = turn(tp.x, tp.y, tp.a, t.gun.muzzle[0], t.gun.muzzle[1]);
      add.push({ id, x1: from.x, y1: from.y, x2: m.x, y2: m.y, at: now });
    }
    roundsFired = count;
    if (add.length > 0) shots = [...shots, ...add];
  }

  /** A point on the drawing, as given. */
  function svgRaw(e: MouseEvent): { x: number; y: number } | null {
    const m = svgEl?.getScreenCTM();
    if (!m) return null;
    const p = new DOMPoint(e.clientX, e.clientY).matrixTransform(m.inverse());
    return { x: p.x, y: p.y };
  }

  function svgPoint(e: PointerEvent): { x: number; y: number } | null {
    const p = svgRaw(e);
    return p && inView(p.x, p.y);
  }

  function grab(e: PointerEvent, k: string) {
    dragging = k;
    (e.currentTarget as Element).setPointerCapture(e.pointerId);
    e.preventDefault();
  }

  // While a marker is dragged, the run starts again from there at most ten times a second.
  function drag(e: PointerEvent, k: string) {
    if (dragging !== k) return;
    const p = svgPoint(e);
    if (!p) return;
    markers = { ...markers, [k]: p };
    const now = performance.now();
    if (now - lastAsk > 100) {
      lastAsk = now;
      restart();
    }
  }

  function drop(k: string) {
    if (dragging !== k) return;
    dragging = null;
    restart();
  }

  function nudge(e: KeyboardEvent, k: string) {
    const step = e.shiftKey ? 50 : 10;
    const d = { ArrowLeft: [-step, 0], ArrowRight: [step, 0], ArrowUp: [0, -step], ArrowDown: [0, step] }[e.key];
    const m = markers[k];
    if (!d || !m) return;
    e.preventDefault();
    markers = { ...markers, [k]: inView(m.x + d[0] / scale, m.y + d[1] / scale) };
    restart();
  }

  /** What each turret does now, in words. */
  const doing = $derived.by(() => {
    const out: { id: string; text: string }[] = [];
    if (!view || markerKeys.length === 0) return out;
    for (const t of view.turrets) {
      if (t.aims !== "target" && !t.gun) continue;
      const parts: string[] = [];
      const own = targets === "shared" ? "shared" : t.id;
      if (runWhy[t.id]) {
        parts.push(qm(runWhy[t.id]));
        if (t.aims === "target" && holding[t.id] && holding[t.id] !== own) parts.push(tl("modengine.vehicles_view.takes_marker", { name: markerName(holding[t.id]) }));
      } else if (holding[t.id]) parts.push(t.aims === "target" ? tl("modengine.vehicles_view.on_target") : tl("modengine.vehicles_view.parent_target"));
      if (t.gun && (roundsFired[t.id] ?? 0) > 0) parts.push(roundsLeft[t.id] !== undefined ? tl("modengine.vehicles_view.fired_left", { count: roundsFired[t.id], left: roundsLeft[t.id] }) : tl("modengine.vehicles_view.fired", { count: roundsFired[t.id] }));
      else if (t.gun && roundsLeft[t.id] === 0) parts.push(tl("modengine.vehicles_view.out_of_rounds"));
      if (parts.length > 0) out.push({ id: t.id, text: parts.join(" ") });
    }
    return out;
  });

  const vehicleItems = $derived(list.map((v) => ({ value: v.tag, label: v.tag, note: v.changed ? tl("modengine.vehicles_view.changed_tag") : undefined })));
  const variantItems = $derived([{ value: "", label: tl("modengine.vehicles_view.itself") }, ...(view?.variants ?? []).map((v) => ({ value: v, label: v }))]);
  const layerOverlays = (layer: string): VehicleOverlay[] => (view?.overlays ?? []).filter((o) => o.layer === layer && shows(o.when, crew));
  const layerTurrets = (layer: string): VehicleTurret[] => (view?.turrets ?? []).filter((t) => t.layer === layer && shows(t.when, crew));
  const changedLists = $derived(
    vehicleEdits.turretsDirty && vehicleEdits.overlaysDirty
      ? tl("modengine.vehicles_view.turrets_and_overlays")
      : vehicleEdits.turretsDirty
        ? tl("modengine.vehicles_view.word_turrets")
        : vehicleEdits.overlaysDirty
          ? tl("modengine.vehicles_view.word_overlays")
          : "",
  );
</script>

{#snippet panel()}
  {#if view}
    <div class="qm-panel-body">
      <PanelSection id="vehicles.turrets" title={tl("modengine.vehicles_view.turrets")}>
        {#snippet actions()}<Button size="sm" variant="ghost" disabled={!mine} onclick={addTurret}>{tl("modengine.vehicles_view.add_turret")}</Button>{/snippet}
        {#if view!.turrets_from || turretEdits.length === 0}<p class="qm-muted small">{whereFrom(view!.turrets_from, view!.turrets_saves_to)}</p>{/if}
        {#if turretEdits.length > 0}
          <ul class="turrets" aria-label={tl("modengine.vehicles_view.turrets")}>
            {#each turretEdits as e, i (i)}
              {@const t = settled(e.def.id)}
              <li class={{ open: selected === i }}>
                <button type="button" class="turret" aria-pressed={selected === i} onclick={() => (selected = selected === i ? null : i)}>
                  <strong>{e.def.id}</strong>
                  {#if t}
                    <span class="small">{tl("modengine.vehicles_view.turret_line", { parent: t.parent, arc: arcText(t), range: fmt(t.range) })}{t.gun ? ", " + (t.gun.fires ? tl("modengine.vehicles_view.fires", { name: t.gun.fires }) : tl("modengine.vehicles_view.machine_gun")) : ""}</span>
                  {:else}
                    <span class="small warn">{tl("modengine.vehicles_view.left_out_see_the_notes")}</span>
                  {/if}
                </button>
                {#if selected === i}
                  <div class="detail small">
                    <div class="row">
                      <Button size="sm" variant="ghost" disabled={i === 0} title={tl("modengine.vehicles_view.drawn_earlier_among_its_layer")} onclick={() => moveTurret(i, -1)}>{tl("modengine.vehicles_view.move_up")}</Button>
                      <Button size="sm" variant="ghost" disabled={i === turretEdits.length - 1} title={tl("modengine.vehicles_view.drawn_later_among_its_layer")} onclick={() => moveTurret(i, 1)}>{tl("modengine.vehicles_view.move_down")}</Button>
                      <Button size="sm" variant="ghost" onclick={() => removeTurret(i)}>{tl("common.remove")}</Button>
                    </div>
                    {#if t}
                      <span>{tl("modengine.vehicles_view.takes", { targets: t.targets, layer: t.layer.replace("_", " ") })}{t.when !== "always" ? ", " + tl("modengine.vehicles_view.only_when", { when: t.when }) : ""}. {tl("modengine.vehicles_view.drag_pivot")}{t.aims === "target" && t.arc ? ", " + tl("modengine.vehicles_view.drag_arc") : ""}{t.gun ? ", " + tl("modengine.vehicles_view.drag_muzzle") : ""}.</span>
                      {#if t.aims === "target"}
                        <label class="field">
                          <span>{tl("modengine.vehicles_view.turned_n", { n: fmt(turned[t.id] ?? 0) })}</span>
                          <input type="range" min={arcOf(t)[0]} max={arcOf(t)[1]} value={turned[t.id] ?? 0} oninput={(ev) => setTurned(t, Number((ev.currentTarget as HTMLInputElement).value))} aria-label={tl("modengine.vehicles_view.id_turned", { id: t.id })} />
                        </label>
                      {/if}
                    {/if}
                  </div>
                  <TurretForm def={e.def} shown={t} parents={parentIds} onchange={(d) => setTurret(i, d)} />
                {/if}
              </li>
            {/each}
          </ul>
        {/if}
      </PanelSection>

      <PanelSection id="vehicles.overlays" title={tl("modengine.vehicles_view.overlays")}>
        {#snippet actions()}<Button size="sm" variant="ghost" disabled={!mine} onclick={addOverlay}>{tl("modengine.vehicles_view.add_overlay")}</Button>{/snippet}
        {#if view!.overlays_from || overlayEdits.length === 0}<p class="qm-muted small">{whereFrom(view!.overlays_from, view!.overlays_saves_to)}</p>{/if}
        {#if overlayEdits.length > 0}
          <ul class="turrets" aria-label={tl("modengine.vehicles_view.overlays")}>
            {#each overlayEdits as e, i (i)}
              {@const o = settledOverlays[i]}
              <li class={{ open: selectedOverlay === i }}>
                <button type="button" class="turret" aria-pressed={selectedOverlay === i} onclick={() => (selectedOverlay = selectedOverlay === i ? null : i)}>
                  <strong>{e.def.file || tl("modengine.vehicles_view.no_image")}</strong>
                  {#if o}<span class="small">{tl("modengine.vehicles_view.follows", { part: o.follows, layer: o.layer.replace("_", " ") })}{o.when !== "always" ? ", " + tl("modengine.vehicles_view.only_when", { when: o.when }) : ""}</span>{/if}
                </button>
                {#if selectedOverlay === i}
                  <div class="detail small">
                    <div class="row">
                      <Button size="sm" variant="ghost" disabled={i === 0} title={tl("modengine.vehicles_view.drawn_earlier_among_its_layer")} onclick={() => moveOverlay(i, -1)}>{tl("modengine.vehicles_view.move_up")}</Button>
                      <Button size="sm" variant="ghost" disabled={i === overlayEdits.length - 1} title={tl("modengine.vehicles_view.drawn_later_among_its_layer")} onclick={() => moveOverlay(i, 1)}>{tl("modengine.vehicles_view.move_down")}</Button>
                      <Button size="sm" variant="ghost" onclick={() => removeOverlay(i)}>{tl("common.remove")}</Button>
                    </div>
                  </div>
                  <OverlayForm def={e.def} shown={o} onchange={(d) => setOverlay(i, d)} />
                {/if}
              </li>
            {/each}
          </ul>
        {/if}
      </PanelSection>

      <PanelSection id="vehicles.state" title={tl("modengine.vehicles_view.crew_and_state")}>
        <label class="field">
          <span>{tl("modengine.vehicles_view.hull_turned_n", { n: hull })}</span>
          <input type="range" min="-180" max="180" bind:value={hull} aria-label={tl("modengine.vehicles_view.hull_turned")} />
        </label>
        {#if view.game_turret}
          <label class="field">
            <span>{tl("modengine.wreck_maker.turned", { n: fmt(turretDeg) })}</span>
            <input type="range" min="-180" max="180" bind:value={turretDeg} aria-label={tl("modengine.vehicles_view.turret_turned")} />
          </label>
        {/if}
        <div class="checks">
          {#if uses.driver}<span title={tl("modengine.vehicles_view.the_game_draws_its_driver")}><Checkbox label={tl("modengine.vehicles_view.driver_in")} bind:checked={driver} /></span>{/if}
          {#if uses.gunner}<span title={tl("modengine.vehicles_view.the_game_draws_its_gunner")}><Checkbox label={tl("modengine.vehicles_view.gunner_in")} bind:checked={gunner} /></span>{/if}
          {#if uses.passengers}<span title={tl("modengine.vehicles_view.the_game_draws_its_passengers")}><Checkbox label={tl("modengine.vehicles_view.passengers")} bind:checked={passengers} /></span>{/if}
          {#if uses.moving}<span title={tl("modengine.vehicles_view.shows_the_overlays_drawn_only")}><Checkbox label={tl("modengine.vehicles_view.moving")} bind:checked={moving} /></span>{/if}
          {#if uses.firing}<span title={tl("modengine.vehicles_view.shows_the_overlays_drawn_as")}><Checkbox label={tl("modengine.vehicles_view.firing")} bind:checked={firing} /></span>{/if}
        </div>
      </PanelSection>

      {#if view.game_turret || view.turrets.some((t) => t.aims === "target" || t.gun)}
        <PanelSection id="vehicles.targets" title={tl("modengine.vehicles_view.targets")}>
          <div class="mode"><Select label={tl("modengine.vehicles_view.targets")} hideLabel items={TARGET_MODES} bind:value={targets} /></div>
          {#if targets !== "off"}
            <div class="play">
              <Button size="sm" variant="secondary" aria-pressed={playing} onclick={togglePlay}>{playing ? tl("diagnostics.log_console.pause") : tl("modengine.vehicles_view.play")}</Button>
              <span class="small qm-muted" aria-live="polite">{tl("modengine.vehicles_view.clock", { state: playing ? tl("components.launch_button.running") : battleTime > 0 ? tl("fixes.badge_paused") : tl("modengine.vehicles_view.stopped"), s: battleTime.toFixed(1) })}</span>
            </div>
            {#if kindMatters}
              <span title={tl("modengine.vehicles_view.the_markers_count_as_vehicles")}>
                <Checkbox
                  label={tl("modengine.vehicles_view.targets_are_vehicles")}
                  bind:checked={vehicleTargets}
                  onCheckedChange={(c) => {
                    vehicleTargets = c;
                    restart();
                  }}
                />
              </span>
            {/if}
          {/if}
          {#if targets !== "off"}
          {#if runError}<Callout tone="warn" title={tl("modengine.vehicles_view.the_turrets_can_t_run")}>{runError}</Callout>{/if}
          <ul class="plain small" aria-label={tl("modengine.vehicles_view.what_the_turrets_do")}>
            {#each doing as d (d.id)}<li><strong>{d.id}</strong>: {d.text}</li>{/each}
            {#if gameMarker}
              <li>
                <strong>{tl("modengine.vehicles_view.the_game_s_turret")}</strong>:
                {#if gameWhy}{gameWhy}{:else if locked}{sights ? tl("modengine.vehicles_view.locked_sights") : tl("modengine.vehicles_view.locked")}{:else if sights}{tl("modengine.vehicles_view.in_sights")}{:else}{tl("modengine.vehicles_view.turning")}{/if}
              </li>
            {/if}
            {#each runWarnings as w, i (i)}<li><Badge tone="warn">{tl("modengine.vehicles_view.runtime")}</Badge> {qm(w)}</li>{/each}
          </ul>
          <p class="qm-muted small">
            {tl("modengine.vehicles_view.markers_help")}
            {#if gameMarker}{tl("modengine.vehicles_view.game_turret_help")}{/if}
          </p>
          {/if}
        </PanelSection>
      {/if}

      <PanelSection id="vehicles.images" title={tl("modengine.vehicles_view.images")}>
        <ul class="plain small" aria-label={tl("modengine.vehicles_view.images")}>
          {#each view.parts as p, i (i)}
            <li>
              <strong>{p.part}</strong>: {p.shown.from === "game" ? p.shown.global : p.shown.image.sprite.path} ({whereText(p)}), {tl("modengine.vehicles_view.box", { w: fmt(p.shown.box_width), h: fmt(p.shown.box_height) })}{placed(p)}{fileScale(p)}{p.when !== "always" ? "; " + (p.when === "passengers" ? tl("modengine.vehicles_view.while_passengers") : tl("modengine.vehicles_view.while_in", { who: p.when })) : ""}
            </li>
          {/each}
        </ul>
      </PanelSection>
      {#if view.notes.length > 0}
        <PanelSection id="vehicles.notes" title={tl("modengine.vehicles_view.notes")}>
          <ul class="plain small" aria-label={tl("modengine.vehicles_view.notes")}>
            {#each view.notes as n, i (i)}<li><Badge tone="warn">{tl("modengine.vehicles_view.note")}</Badge> {qm(n)}</li>{/each}
          </ul>
        </PanelSection>
      {/if}
    </div>
    <SaveBar dirty={mine && vehicleEdits.dirty} saving={vehicleEdits.saving} onrevert={() => vehicleEdits.revert()} disk={mine && vehicleEdits.changedOnDisk ? { path: (vehicleEdits.turretsDirty ? view.turrets_saves_to : view.overlays_saves_to) ?? "qm.toml", reload: () => vehicleEdits.reload(), keep: () => void vehicleEdits.save(true) } : null}>
      {#if mine && vehicleEdits.error}<Callout tone="danger" title={tl("modengine.vehicles_view.not_saved")}>{qm(vehicleEdits.error)}</Callout>{/if}
      {#if mine && vehicleEdits.dirty}
        <p>{tl("modengine.vehicles_view.writes", { what: changedLists, file: (vehicleEdits.turretsDirty ? view.turrets_saves_to : view.overlays_saves_to) ?? "" })}</p>
      {:else if mine && vehicleEdits.saved}
        <p role="status">{qm(vehicleEdits.saved.message)}</p>
        {#each vehicleEdits.saved.warnings as w, i (i)}<p><Badge tone="warn">{tl("modengine.vehicles_view.check")}</Badge> {qm(w)}</p>{/each}
      {/if}
    </SaveBar>
  {/if}
{/snippet}

<Dock tabs={view ? [{ id: "parts", label: tl("modengine.vehicles_view.parts"), content: panel }] : []} />

<section class="qm-tool" aria-label={tl("modengine.vehicles_view.vehicle")}>
  {#if error && !view}
    <Callout tone="danger" title={tl("modengine.vehicles_view.the_vehicles_can_t_be")}>{error}</Callout>
  {:else if list.length === 0}
    <EmptyState title={tl("modengine.vehicles_view.no_vehicles_to_show")} body={tl("modengine.vehicles_view.no_vehicles_text")} />
  {:else}
    <div class="qm-tool-bar">
      <div class="pick"><Combo boxed label={tl("modengine.vehicles_view.vehicle")} items={vehicleItems} value={tag} onchange={(v) => vehicleItems.some((i) => i.value === v) && void pickTag(v)} /></div>
      {#if view && view.variants.length > 0}
        <div class="pick"><Select label={tl("modengine.vehicles_view.variant")} hideLabel items={variantItems} bind:value={() => variant, (v) => void pickVariant(v)} /></div>
      {/if}
      <div class="zoom"><Select label={tl("modengine.vehicles_view.zoom")} hideLabel items={ZOOMS} bind:value={() => zoom, (v) => ((zoom = v), (pan = { x: 0, y: 0 }))} /></div>
      <span class="shows" role="group" aria-label={tl("common.show")}>
        <Checkbox label={tl("modengine.vehicles_view.arcs")} bind:checked={showArcs} />
        <Checkbox label={tl("modengine.vehicles_view.ranges")} bind:checked={showRanges} />
        <Checkbox label={tl("modengine.vehicles_view.pivots_and_links")} bind:checked={showPivots} />
      </span>
      <Button size="sm" variant="ghost" title={tl("modengine.vehicles_view.read_the_mod_s_files")} disabled={vehicleEdits.dirty} onclick={() => loadView().catch(() => {})}>{tl("modengine.editor_pane.reload")}</Button>
      {#if error}<span class="err">{error}</span>{/if}
    </div>
    {#if view}
        <div class="scroll" bind:clientWidth={stageW} bind:clientHeight={stageH}>
          <svg
            bind:this={svgEl}
            width="100%"
            height="100%"
            viewBox={`${pan.x - viewW} ${pan.y - viewH} ${viewW * 2} ${viewH * 2}`}
            role="img"
            aria-label={view.variant ? tl("modengine.vehicles_view.drawing_variant", { tag: view.tag, variant: view.variant }) : tl("modengine.vehicles_view.drawing", { tag: view.tag })}
            onpointerdown={hold}
            {onwheel}
            ondblclick={() => ((zoom = "fit"), (pan = { x: 0, y: 0 }))}
            onpointermove={moveHandle}
            onpointerup={dropHandle}
            onpointercancel={dropHandle}
          >
            <rect class="ground" x={pan.x - viewW} y={pan.y - viewH} width={viewW * 2} height={viewH * 2} />
            {#each steps as s, i (i)}
              {#if s.kind === "part"}
                {@const p = s.part}
                {@const url = urls[keyOf(p.shown.image)]}
                {#if url && shows(p.when, crew)}
                  {@const pl = p.shown.place}
                  <g transform={`rotate(${deg(partAngle(p, pose))})`}>
                    <g transform={`translate(${-p.shown.box_width / 2 + pl.x + pl.width / 2} ${-p.shown.box_height / 2 + pl.y + pl.height / 2}) rotate(${pl.rotate}) scale(${pl.flip_x ? -1 : 1} ${pl.flip_y ? -1 : 1})`}>
                      <image href={url} x={-pl.width / 2} y={-pl.height / 2} width={pl.width} height={pl.height} preserveAspectRatio="none"><title>{p.part}</title></image>
                    </g>
                  </g>
                {/if}
              {:else}
                {#each layerOverlays(s.layer) as o, j (j)}
                  {@const op = poseOverlay(o, pose)}
                  {@const url = o.image ? urls[keyOf(o.image)] : undefined}
                  {@const sz = shownSize(o.image, o.size)}
                  {#if url}
                    <g transform={`translate(${op.x} ${op.y}) rotate(${deg(op.a)})`}>
                      <image href={url} x={-(sz[0] / 2 + o.pivot[0])} y={-(sz[1] / 2 + o.pivot[1])} width={sz[0]} height={sz[1]} preserveAspectRatio="none"><title>{o.file}</title></image>
                    </g>
                  {/if}
                {/each}
                {#each layerTurrets(s.layer) as t (t.id)}
                  {@const tp = poses[t.id]}
                  {@const url = t.image ? urls[keyOf(t.image)] : undefined}
                  {@const sz = shownSize(t.image, t.size)}
                  {#if url && tp}
                    <g transform={`translate(${tp.x} ${tp.y}) rotate(${deg(tp.a)})`}>
                      <image href={url} x={-(sz[0] / 2 + t.pivot[0])} y={-(sz[1] / 2 + t.pivot[1])} width={sz[0]} height={sz[1]} preserveAspectRatio="none"><title>{t.id}</title></image>
                    </g>
                  {/if}
                {/each}
              {/if}
            {/each}

            <!-- What the game does not draw: arcs, ranges, pivots and links. -->
            {#each view.turrets as t (t.id)}
              {@const tp = poses[t.id]}
              {#if tp}
                {@const picked = selectedId === t.id}
                {@const dim = selectedId !== null && !picked}
                {#if showRanges}
                  <circle class={["range", { dim }]} cx={tp.x} cy={tp.y} r={t.range}><title>{tl("modengine.vehicles_view.range_title", { id: t.id, range: t.range })}</title></circle>
                {/if}
                {#if showArcs && (t.aims === "target" || picked)}
                  <path class={["arc", { dim, fixed: t.aims !== "target" }]} d={arcPath(tp.x, tp.y, tp.rest, t.aims === "target" ? t.arc : [-(t.gun?.cone ?? 0), t.gun?.cone ?? 0], 70)}>
                    <title>{t.id}: {arcText(t)}</title>
                  </path>
                {/if}
                {#if showPivots}
                  {@const parent = t.parent === "body" || t.parent === "turret" ? { x: 0, y: 0 } : poses[t.parent]}
                  {#if parent}<line class={["link", { dim }]} x1={parent.x} y1={parent.y} x2={tp.x} y2={tp.y} />{/if}
                  {@const f = facing(tp.a)}
                  <line class={["aim", { dim }]} x1={tp.x} y1={tp.y} x2={tp.x + f.x * 40} y2={tp.y + f.y * 40} />
                  {#if t.gun && !picked}
                    {@const m = turn(tp.x, tp.y, tp.a, t.gun.muzzle[0], t.gun.muzzle[1])}
                    <circle class={["muzzle", { dim }]} cx={m.x} cy={m.y} r="2.5"><title>{tl("modengine.vehicles_view.muzzle_title", { id: t.id })}</title></circle>
                  {/if}
                  {#if !picked}
                    <circle
                      class="pivot"
                      cx={tp.x}
                      cy={tp.y}
                      r="5"
                      role="button"
                      tabindex="0"
                      aria-label={tl("modengine.turret_form.label", { id: t.id })}
                      onclick={() => pick(t.id)}
                      onkeydown={(e) => {
                        if (e.key === "Enter" || e.key === " ") pick(t.id);
                      }}
                    ><title>{tl("modengine.vehicles_view.on_title", { id: t.id, parent: t.parent })}</title></circle>
                  {/if}
                {/if}
              {/if}
            {/each}
            <!-- The picked turret's handles, over everything else of the vehicle's: children sit on
                 their parent's pivot. -->
            {#if showPivots && selectedId && poses[selectedId] && settled(selectedId)}
              {@const t = settled(selectedId)!}
              {@const tp = poses[selectedId]}
              {#if t.aims === "target" && t.arc}
                {#each [0, 1] as end (end)}
                  {@const e = facing(tp.rest + rad(t.arc[end]))}
                  <circle
                    class="arcend"
                    cx={tp.x + e.x * 70}
                    cy={tp.y + e.y * 70}
                    r={6 / scale}
                    aria-hidden="true"
                    data-handle={`${t.id} arc ${end === 0 ? "from" : "to"}`}
                    onpointerdown={(ev) => grabHandle(ev, end === 0 ? "arc0" : "arc1", t.id)}><title>{tl("modengine.vehicles_view.arc_end_title")}</title></circle
                  >
                {/each}
              {/if}
              {#if t.gun}
                {@const m = turn(tp.x, tp.y, tp.a, t.gun.muzzle[0], t.gun.muzzle[1])}
                <circle
                  class="muzzle handle"
                  cx={m.x}
                  cy={m.y}
                  r={5 / scale}
                  aria-hidden="true"
                  data-handle={`${t.id} muzzle`}
                  onpointerdown={(e) => grabHandle(e, "muzzle", t.id)}><title>{tl("modengine.vehicles_view.muzzle_drag_title", { id: t.id })}</title></circle
                >
              {/if}
              <circle
                class="pivot picked"
                cx={tp.x}
                cy={tp.y}
                r={6 / scale}
                role="button"
                tabindex="0"
                aria-label={tl("modengine.turret_form.label", { id: t.id })}
                onpointerdown={(e) => grabHandle(e, "offset", t.id)}
                onclick={() => {
                  if (suppressClick) suppressClick = false;
                  else pick(t.id);
                }}
                onkeydown={(e) => {
                  if (e.key === "Enter" || e.key === " ") pick(t.id);
                }}
              ><title>{tl("modengine.vehicles_view.on_drag_title", { id: t.id, parent: t.parent })}</title></circle>
            {/if}
            <!-- In action: what each turret holds, the game turret's barrel, shots, and the markers. -->
            {#each Object.entries(holding) as [id, k] (id)}
              {@const tp = poses[id]}
              {@const m = markers[k]}
              {#if tp && m}<line class="holds" x1={tp.x} y1={tp.y} x2={m.x} y2={m.y} style={`stroke: ${colourOf(targets === "shared" ? "shared" : id)}`} />{/if}
            {/each}
            {#if gameMarker && markers[gameMarker]}
              {@const m = markers[gameMarker]}
              {@const f = facing(pose.turret)}
              {@const len = Math.hypot(m.x, m.y)}
              <line class={["barrel", { locked }]} x1="0" y1="0" x2={f.x * len} y2={f.y * len} style={`stroke: ${colourOf(gameMarker)}`}><title>{locked ? tl("modengine.vehicles_view.points_locked") : tl("modengine.vehicles_view.points")}</title></line>
            {/if}
            {#each shots as s, i (i)}
              <line class="tracer" x1={s.x1} y1={s.y1} x2={s.x2} y2={s.y2}><title>{tl("modengine.vehicles_view.fires_title", { id: s.id })}</title></line>
              <circle class="flash" cx={s.x1} cy={s.y1} r={7 / scale} />
            {/each}
            {#each markerKeys as k (k)}
              {@const m = markers[k]}
              {#if m}
                <g
                  class="marker"
                  style={`color: ${colourOf(k)}`}
                  transform={`translate(${m.x} ${m.y}) scale(${1 / scale})`}
                  role="button"
                  tabindex="0"
                  aria-label={tl("modengine.vehicles_view.target_for", { name: markerName(k) })}
                  onpointerdown={(e) => grab(e, k)}
                  onpointermove={(e) => drag(e, k)}
                  onpointerup={() => drop(k)}
                  onpointercancel={() => drop(k)}
                  onkeydown={(e) => nudge(e, k)}
                >
                  <circle r="11" />
                  <line x1="-16" y1="0" x2="16" y2="0" />
                  <line x1="0" y1="-16" x2="0" y2="16" />
                  <text y="-20">{k === "shared" ? "target" : k}</text>
                  <title>{tl("modengine.vehicles_view.target_drag", { name: markerName(k) })}</title>
                </g>
              {/if}
            {/each}
            {#if showPivots}
              <circle class="pivot middle" cx="0" cy="0" r="4"><title>{tl("modengine.vehicles_view.middle_title")}</title></circle>
              {#if view.muzzle}
                {@const m = turn(0, 0, pose.turret, view.muzzle[0], view.muzzle[1])}
                <circle class="muzzle" cx={m.x} cy={m.y} r="3"><title>{tl("modengine.vehicles_view.main_muzzle_title")}</title></circle>
              {/if}
            {/if}
          </svg>
          {#if showRanges && zoom !== "ranges" && rangesHalf > Math.max(viewW, viewH)}
            <p class="note small">{tl("modengine.vehicles_view.ranges_reach_past_the_view")}</p>
          {/if}
        </div>
      <ToolHelp text={tl("modengine.vehicles_view.as_the_game_draws_it")} />
    {/if}
  {/if}
</section>

<Dialog
  bind:open={() => asking !== null, (v) => !v && asking?.resolve(false)}
  title={tl("modengine.vehicles_view.save_the_vehicle_s_changes")}
  description={tl("modengine.vehicles_view.not_saved_desc", { what: changedLists, tag: vehicleEdits.tag })}
>
  {#snippet footer()}
    <Button variant="ghost" onclick={() => asking?.resolve(false)}>{tl("common.cancel")}</Button>
    <Button
      onclick={() => {
        vehicleEdits.discard();
        asking?.resolve(true);
      }}>{tl("modengine.sprite_view.dont_save")}</Button
    >
    <Button variant="primary" data-autofocus="" onclick={async () => (await engine.saveAll(), asking?.resolve(!vehicleEdits.dirty))}>{tl("common.save")}</Button>
  {/snippet}
</Dialog>

<style>
  .pick {
    flex: 0 1 15em;
    min-width: 8em;
  }

  .shows,
  .checks {
    display: flex;
    flex-wrap: wrap;
    gap: var(--qm-space-1) var(--qm-space-3);
  }

  .turret {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    width: 100%;
    padding: var(--qm-space-1) var(--qm-space-2);
    border: 1px solid var(--qm-border);
    border-radius: var(--qm-radius-sm);
    background: none;
    overflow-wrap: anywhere;
    text-align: left;
  }

  .turret:hover {
    background: var(--qm-hover);
  }

  .open {
    border: 1px solid var(--qm-edge);
    border-radius: var(--qm-radius-sm);
  }

  .open .turret {
    border: 0;
    background: var(--qm-raised);
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: calc(var(--qm-text-13) * 0.3);
    font-size: var(--qm-text-13);
  }

  .play {
    display: flex;
    align-items: center;
    gap: var(--qm-space-2);
    width: 100%;
  }

  .small {
    font-size: var(--qm-text-13);
  }

  .warn {
    color: var(--qm-warn);
  }

  .turrets,
  .plain {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-1);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .detail {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-1);
    padding: var(--qm-space-2) var(--qm-space-2) 0;
  }

  .row {
    display: flex;
    flex-wrap: wrap;
    gap: var(--qm-space-1);
  }

  .note {
    position: absolute;
    left: var(--qm-space-2);
    bottom: var(--qm-space-2);
    margin: 0;
    padding: 2px var(--qm-space-2);
    border-radius: var(--qm-radius-sm);
    background: color-mix(in srgb, var(--qm-panel) 85%, transparent);
    color: var(--qm-text);
    pointer-events: none;
  }

  .zoom {
    width: calc(var(--qm-text-13) * 11.1);
  }

  /* Lines keep their width on screen at any zoom. */
  .arc,
  .range,
  .link,
  .aim,
  .holds,
  .barrel,
  .tracer {
    vector-effect: non-scaling-stroke;
  }

  .err {
    color: var(--qm-danger);
  }

  /* The stage: the drawing fills it whatever its shape, and never sizes it. */
  .scroll {
    position: relative;
    flex: 1;
    min-height: 0;
    overflow: hidden;
  }

  svg {
    position: absolute;
    inset: 0;
    display: block;
  }

  /* The ground of an open field, as vehicles drive on it in the game. */
  .ground {
    fill: #6f6a4c;
  }

  .arc {
    fill: color-mix(in srgb, var(--qm-accent) 22%, transparent);
    stroke: var(--qm-accent);
    stroke-width: 1.5;
  }

  .arc.fixed {
    fill: color-mix(in srgb, var(--qm-info) 22%, transparent);
    stroke: var(--qm-info);
  }

  .range {
    fill: none;
    stroke: var(--qm-accent);
    stroke-width: 2;
    stroke-dasharray: 10 8;
  }

  .link {
    stroke: #f2efe4;
    stroke-width: 1.5;
    stroke-dasharray: 4 3;
  }

  .aim {
    stroke: #f2efe4;
    stroke-width: 2;
  }

  .muzzle {
    fill: var(--qm-danger);
  }

  .muzzle.handle,
  .arcend {
    stroke: #1a1914;
    stroke-width: 1.5;
    vector-effect: non-scaling-stroke;
    cursor: grab;
    touch-action: none;
  }

  .arcend {
    fill: var(--qm-accent);
  }

  .pivot {
    fill: #f2efe4;
    stroke: #1a1914;
    stroke-width: 1.5;
    cursor: pointer;
    touch-action: none;
  }

  .pivot.picked {
    fill: var(--qm-accent);
    cursor: grab;
    vector-effect: non-scaling-stroke;
  }

  .pivot.middle {
    /* A turret's own mark may lie under it. */
    pointer-events: none;
    cursor: default;
  }

  .dim {
    opacity: 0.3;
  }

  .mode {
    width: 100%;
  }

  .marker {
    cursor: grab;
    touch-action: none;
  }

  .marker circle {
    fill: color-mix(in srgb, currentColor 25%, transparent);
    stroke: currentColor;
    stroke-width: 2.5;
  }

  .marker line {
    stroke: currentColor;
    stroke-width: 2;
  }

  .marker text {
    fill: currentColor;
    font-size: 14px;
    text-anchor: middle;
    paint-order: stroke;
    stroke: #1a1914;
    stroke-width: 3px;
  }

  .marker:focus-visible circle {
    stroke-width: 4;
  }

  .holds {
    stroke-width: 1.5;
    stroke-dasharray: 6 4;
    opacity: 0.8;
  }

  .barrel {
    stroke-width: 2;
    stroke-dasharray: 3 5;
    opacity: 0.9;
  }

  .barrel.locked {
    stroke-dasharray: none;
  }

  .tracer {
    stroke: #fff3b0;
    stroke-width: 2.5;
  }

  .flash {
    fill: #fff3b0;
    stroke: #e8b04a;
    stroke-width: 2;
    vector-effect: non-scaling-stroke;
  }
</style>
