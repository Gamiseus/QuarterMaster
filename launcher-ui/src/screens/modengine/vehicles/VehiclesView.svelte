<script lang="ts">
  import { Badge, Button, Callout, Checkbox, Dialog, EmptyState, Select } from "../../../components/ui";
  import { call } from "../../../lib/api";
  import { untrack } from "svelte";
  import { commands, type OverlayDef, type RunCarry, type SpriteItem, type TurretDef, type TurretRun, type TurretRunRequest, type VehicleChoice, type VehicleOverlay, type VehiclePart, type VehicleTurret, type VehicleView } from "../../../lib/bindings";
  import { engine, isDirty } from "../../../lib/stores/engine.svelte";
  import { vehicleEdits } from "../../../lib/stores/vehicles.svelte";
  import { arcPath, deg, degreesFrom, facing, into, partAngle, poseOverlay, poseTurrets, rad, reach, shows, turn, withinArc, type VehiclePose } from "../../../lib/engine/vehicle";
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
  let editDrag: { index: number; what: "offset" | "arc0" | "arc1" | "muzzle"; moved: boolean; x: number; y: number } | null = null;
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

  const ZOOMS = [
    { value: "fit", label: "Fit" },
    { value: "ranges", label: "Fit ranges" },
    { value: "0.5", label: "50%" },
    { value: "1", label: "100%" },
    { value: "1.5", label: "150%" },
    { value: "2", label: "200%" },
  ];

  const mine = $derived(vehicleEdits.folder === folder && vehicleEdits.tag === tag && vehicleEdits.variant === (variant || null));
  /** The lists as edited (or as the files have them, before the view is in). */
  const turretEdits = $derived(mine ? vehicleEdits.turrets : (view?.turret_defs ?? []).map((def, i) => ({ was: i, def })));
  const overlayEdits = $derived(mine ? vehicleEdits.overlays : (view?.overlay_defs ?? []).map((def, i) => ({ was: i, def })));
  const editedThere = $derived(engine.files.some((f) => (f.path === "qm.toml" || f.path === "faction.toml") && isDirty(f)));

  async function loadList() {
    error = null;
    try {
      list = await call(commands.engineVehicleList(folder), { expect: ["not_found"] });
      if (!list.some((v) => v.tag === tag)) tag = (list.find((v) => v.changed) ?? list[0])?.tag ?? "";
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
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
      error = e instanceof Error ? e.message : String(e);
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
  }

  async function pickVariant(v: string) {
    if (v === variant || !(await settle())) return;
    vehicleEdits.reset();
    variant = v;
  }

  async function save() {
    if (await vehicleEdits.save()) {
      await loadView();
      await loadList();
    }
  }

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
  const arcText = (t: VehicleTurret) => (t.aims !== "target" ? "points with its parent" : t.arc ? `${fmt(t.arc[0])} to ${fmt(t.arc[1])} degrees` : "all round");
  const whereText = (p: VehiclePart) =>
    p.shown.from === "game" ? "the game's" : p.shown.from === "variant" ? "the variant's" : p.shown.from === "faction" ? "faction.toml" : "assets";
  const placed = (p: VehiclePart) => {
    const s = p.shown;
    const whole = s.place.x === 0 && s.place.y === 0 && s.place.width === s.box_width && s.place.height === s.box_height && s.place.rotate === 0 && !s.place.flip_x && !s.place.flip_y;
    return whole ? "" : `, drawn ${fmt(s.place.width)} x ${fmt(s.place.height)} at ${fmt(s.place.x)}, ${fmt(s.place.y)}${s.place.rotate ? `, turned ${fmt(s.place.rotate)}` : ""}`;
  };
  const settled = (id: string) => view?.turrets.find((t) => t.id === id);
  /** Where a list is read from and saved to, in one line. */
  const whereFrom = (from: string | null, to: string) => (from ? (from === to ? `In ${to}.` : `From ${from}.`) : `None yet; added ones go in ${to}.`);

  // ---- Editing ----

  function setTurret(i: number, def: TurretDef) {
    const old = vehicleEdits.turrets[i]?.def.id;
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
    vehicleEdits.turrets = l;
    selected = j;
  }

  function removeTurret(i: number) {
    vehicleEdits.turrets = vehicleEdits.turrets.filter((_, j) => j !== i);
    selected = null;
  }

  function addTurret() {
    const ids = new Set(vehicleEdits.turrets.map((e) => e.def.id));
    let n = 1;
    while (ids.has(`turret${n}`)) n++;
    const def: TurretDef = { id: `turret${n}`, ...(view?.game_turret ? { parent: "turret" } : {}), aims: "target" };
    vehicleEdits.turrets = [...vehicleEdits.turrets, { was: null, def }];
    selected = vehicleEdits.turrets.length - 1;
  }

  function setOverlay(i: number, def: OverlayDef) {
    vehicleEdits.overlays = vehicleEdits.overlays.map((e, j) => (j === i ? { ...e, def } : e));
  }

  function moveOverlay(i: number, by: -1 | 1) {
    const l = [...vehicleEdits.overlays];
    const j = i + by;
    if (j < 0 || j >= l.length) return;
    [l[i], l[j]] = [l[j], l[i]];
    vehicleEdits.overlays = l;
    selectedOverlay = j;
  }

  function removeOverlay(i: number) {
    vehicleEdits.overlays = vehicleEdits.overlays.filter((_, j) => j !== i);
    selectedOverlay = null;
  }

  function addOverlay() {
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

  function grabHandle(e: PointerEvent, what: "offset" | "arc0" | "arc1" | "muzzle", id: string) {
    const i = turretEdits.findIndex((x) => x.def.id === id);
    // A turret's pivot moves it only once it is picked; a click picks it.
    if (i < 0 || !mine || (what === "offset" && selected !== i)) return;
    editDrag = { index: i, what, moved: false, x: e.clientX, y: e.clientY };
    (e.currentTarget as Element).setPointerCapture(e.pointerId);
    e.preventDefault();
  }

  function moveHandle(e: PointerEvent) {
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
      const a = degreesFrom(tp.x, tp.y, tp.rest, p.x, p.y);
      if (d.what === "arc0") arc[0] = Math.min(a, arc[1]);
      else arc[1] = Math.max(a, arc[0]);
      def.arc = arc;
    }
    setTurret(d.index, def);
  }

  function dropHandle() {
    suppressClick = !!editDrag?.moved;
    editDrag = null;
  }

  // ---- In action ----

  const TARGET_MODES = [
    { value: "off", label: "No targets" },
    { value: "each", label: "One per turret" },
    { value: "shared", label: "One for all" },
  ];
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
  const markerName = (k: string) => (k === "shared" ? "all turrets" : k === "turret" ? "the game's turret" : k);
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
    return { x: Math.max(-viewW + side, Math.min(viewW - side, x)), y: Math.max(-viewH + top, Math.min(viewH - bottom, y)) };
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
      runError = e instanceof Error ? e.message : String(e);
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
  function svgRaw(e: PointerEvent): { x: number; y: number } | null {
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
        parts.push(runWhy[t.id]);
        if (t.aims === "target" && holding[t.id] && holding[t.id] !== own) parts.push(`It takes the marker for ${markerName(holding[t.id])} instead.`);
      } else if (holding[t.id]) parts.push(t.aims === "target" ? "On its target." : "Its parent's target.");
      if (t.gun && (roundsFired[t.id] ?? 0) > 0) parts.push(`${roundsFired[t.id]} rounds fired${roundsLeft[t.id] !== undefined ? `, ${roundsLeft[t.id]} left` : ""}.`);
      else if (t.gun && roundsLeft[t.id] === 0) parts.push("Out of rounds.");
      if (parts.length > 0) out.push({ id: t.id, text: parts.join(" ") });
    }
    return out;
  });

  const vehicleItems = $derived(list.map((v) => ({ value: v.tag, label: `${v.tag}${v.changed ? " (changed)" : ""}` })));
  const variantItems = $derived([{ value: "", label: "Itself" }, ...(view?.variants ?? []).map((v) => ({ value: v, label: v }))]);
  const layerOverlays = (layer: string): VehicleOverlay[] => (view?.overlays ?? []).filter((o) => o.layer === layer && shows(o.when, crew));
  const layerTurrets = (layer: string): VehicleTurret[] => (view?.turrets ?? []).filter((t) => t.layer === layer && shows(t.when, crew));
  const changedLists = $derived([vehicleEdits.turretsDirty ? "turrets" : null, vehicleEdits.overlaysDirty ? "overlays" : null].filter(Boolean).join(" and "));
</script>

<section class="vehicles" aria-label="Vehicle">
  {#if error && !view}
    <Callout tone="danger" title="The vehicles can't be read">{error}</Callout>
  {:else if list.length === 0}
    <div class="center"><EmptyState title="No vehicles to show" body="Set the game in Settings, Paths: its vehicles are read from its files." /></div>
  {:else}
    <aside class="side">
      <Select label="Vehicle" items={vehicleItems} bind:value={() => tag, (v) => void pickTag(v)} />
      {#if view && view.variants.length > 0}
        <Select label="Variant" items={variantItems} bind:value={() => variant, (v) => void pickVariant(v)} />
      {/if}
      <label class="field">
        <span>Hull turned {hull} degrees</span>
        <input type="range" min="-180" max="180" bind:value={hull} aria-label="Hull turned" />
      </label>
      {#if view?.game_turret}
        <label class="field">
          <span>Turret turned {fmt(turretDeg)} degrees</span>
          <input type="range" min="-180" max="180" bind:value={turretDeg} aria-label="Turret turned" />
        </label>
      {/if}
      {#if uses.driver || uses.gunner || uses.passengers || uses.moving || uses.firing}
        <fieldset class="checks">
          <legend>Crew and state</legend>
          {#if uses.driver}<span title="The game draws its driver, and its turret takes aim, only with crew in."><Checkbox label="Driver in" bind:checked={driver} /></span>{/if}
          {#if uses.gunner}<span title="The game draws its gunner, and its guns fire, only with the gunner in; some turrets and overlays show only with the gunner in or out."><Checkbox label="Gunner in" bind:checked={gunner} /></span>{/if}
          {#if uses.passengers}<span title="The game draws its passengers' picture while they ride in it."><Checkbox label="Passengers" bind:checked={passengers} /></span>{/if}
          {#if uses.moving}<span title="Shows the overlays drawn only while it moves, or only while it stands."><Checkbox label="Moving" bind:checked={moving} /></span>{/if}
          {#if uses.firing}<span title="Shows the overlays drawn as it fires."><Checkbox label="Firing" bind:checked={firing} /></span>{/if}
        </fieldset>
      {/if}
      <fieldset class="checks">
        <legend>Show</legend>
        <Checkbox label="Arcs" bind:checked={showArcs} />
        <Checkbox label="Ranges" bind:checked={showRanges} />
        <Checkbox label="Pivots and links" bind:checked={showPivots} />
      </fieldset>
      {#if view && (view.game_turret || view.turrets.some((t) => t.aims === "target" || t.gun))}
        <fieldset class="checks">
          <legend>Targets</legend>
          <div class="mode"><Select label="Targets" hideLabel items={TARGET_MODES} bind:value={targets} /></div>
          {#if targets !== "off"}
            <div class="play">
              <Button size="sm" variant="secondary" aria-pressed={playing} onclick={togglePlay}>{playing ? "Pause" : "Play"}</Button>
              <span class="small qm-muted" aria-live="polite">{playing ? "Running" : battleTime > 0 ? "Paused" : "Stopped"}, {battleTime.toFixed(1)} s</span>
            </div>
            {#if kindMatters}
              <span title="The markers count as vehicles: a turret that takes soldiers only lets them go, and the game's machine gun needs a vehicle within 5 degrees, a soldier within 15.">
                <Checkbox
                  label="Targets are vehicles"
                  bind:checked={vehicleTargets}
                  onCheckedChange={(c) => {
                    vehicleTargets = c;
                    restart();
                  }}
                />
              </span>
            {/if}
          {/if}
        </fieldset>
        {#if targets !== "off"}
          {#if runError}<Callout tone="warn" title="The turrets can't run">{runError}</Callout>{/if}
          <ul class="plain small" aria-label="What the turrets do">
            {#each doing as d (d.id)}<li><strong>{d.id}</strong>: {d.text}</li>{/each}
            {#if gameMarker}
              <li>
                <strong>The game's turret</strong>:
                {#if gameWhy}{gameWhy}{:else if locked}Locked on: its main gun fires from here once loaded{sights ? ", and its machine gun has it in its sights" : ""}.{:else if sights}In its machine gun's sights.{:else}Turning to its target.{/if}
              </li>
            {/if}
            {#each runWarnings as w, i (i)}<li><Badge tone="warn">Runtime</Badge> {w}</li>{/each}
          </ul>
          <p class="qm-muted small">
            Drag a marker, or move it with the arrow keys: the turrets turn to it and fire as the game runs them. A turret that points with its parent fires at what its parent aims at.
            {#if gameMarker}The game's own turret stops about 4 degrees counterclockwise of its target (its code adds 1.5 radians where a quarter turn is 1.571), so its barrel passes beside the marker as in a battle; and it never turns through straight down, so a target that crosses below it sends it the long way round.{/if}
          </p>
        {/if}
      {/if}

      {#if view}
        <div class="head">
          <h3>Turrets</h3>
          <Button size="sm" variant="ghost" disabled={!mine} onclick={addTurret}>Add turret</Button>
        </div>
        <p class="qm-muted small saves">{whereFrom(view.turrets_from, view.turrets_saves_to)}</p>
        {#if turretEdits.length > 0}
          <ul class="turrets" aria-label="Turrets">
            {#each turretEdits as e, i (i)}
              {@const t = settled(e.def.id)}
              <li class={{ open: selected === i }}>
                <button type="button" class="turret" aria-pressed={selected === i} onclick={() => (selected = selected === i ? null : i)}>
                  <strong>{e.def.id}</strong>
                  {#if t}
                    <span class="small">on {t.parent}, {arcText(t)}, range {fmt(t.range)}{t.gun ? `, ${t.gun.fires ? `fires ${t.gun.fires}` : "machine gun"}` : ""}</span>
                  {:else}
                    <span class="small warn">left out: see the notes below</span>
                  {/if}
                </button>
                {#if selected === i}
                  <div class="detail small">
                    <div class="row">
                      <Button size="sm" variant="ghost" disabled={i === 0} title="Drawn earlier among its layer's" onclick={() => moveTurret(i, -1)}>Move up</Button>
                      <Button size="sm" variant="ghost" disabled={i === turretEdits.length - 1} title="Drawn later among its layer's" onclick={() => moveTurret(i, 1)}>Move down</Button>
                      <Button size="sm" variant="ghost" onclick={() => removeTurret(i)}>Remove</Button>
                    </div>
                    {#if t}
                      <span>Takes {t.targets}; drawn {t.layer.replace("_", " ")}{t.when !== "always" ? `, only ${t.when}` : ""}. Drag its pivot on the drawing to move it{t.aims === "target" && t.arc ? ", its arc's ends to turn them" : ""}{t.gun ? ", its muzzle to place it" : ""}.</span>
                      {#if t.aims === "target"}
                        <label class="field">
                          <span>Turned {fmt(turned[t.id] ?? 0)} degrees</span>
                          <input type="range" min={arcOf(t)[0]} max={arcOf(t)[1]} value={turned[t.id] ?? 0} oninput={(ev) => setTurned(t, Number((ev.currentTarget as HTMLInputElement).value))} aria-label={`${t.id} turned`} />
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

        <div class="head">
          <h3>Overlays</h3>
          <Button size="sm" variant="ghost" disabled={!mine} onclick={addOverlay}>Add overlay</Button>
        </div>
        <p class="qm-muted small saves">{whereFrom(view.overlays_from, view.overlays_saves_to)}</p>
        {#if overlayEdits.length > 0}
          <ul class="turrets" aria-label="Overlays">
            {#each overlayEdits as e, i (i)}
              {@const o = view.overlays[i]}
              <li class={{ open: selectedOverlay === i }}>
                <button type="button" class="turret" aria-pressed={selectedOverlay === i} onclick={() => (selectedOverlay = selectedOverlay === i ? null : i)}>
                  <strong>{e.def.file || "(no image)"}</strong>
                  {#if o}<span class="small">follows the {o.follows}, {o.layer.replace("_", " ")}{o.when !== "always" ? `, only ${o.when}` : ""}</span>{/if}
                </button>
                {#if selectedOverlay === i}
                  <div class="detail small">
                    <div class="row">
                      <Button size="sm" variant="ghost" disabled={i === 0} title="Drawn earlier among its layer's" onclick={() => moveOverlay(i, -1)}>Move up</Button>
                      <Button size="sm" variant="ghost" disabled={i === overlayEdits.length - 1} title="Drawn later among its layer's" onclick={() => moveOverlay(i, 1)}>Move down</Button>
                      <Button size="sm" variant="ghost" onclick={() => removeOverlay(i)}>Remove</Button>
                    </div>
                  </div>
                  <OverlayForm def={e.def} shown={o} onchange={(d) => setOverlay(i, d)} />
                {/if}
              </li>
            {/each}
          </ul>
        {/if}

        <h3 class="head">Images</h3>
        <ul class="plain small" aria-label="Images">
          {#each view.parts as p, i (i)}
            <li>
              <strong>{p.part}</strong>: {p.shown.from === "game" ? p.shown.global : p.shown.image.sprite.path} ({whereText(p)}), box {fmt(p.shown.box_width)} x {fmt(p.shown.box_height)}{placed(p)}{p.when !== "always" ? `; while the ${p.when} ${p.when === "passengers" ? "are" : "is"} in` : ""}
            </li>
          {/each}
        </ul>
        {#if view.notes.length > 0}
          <ul class="plain small" aria-label="Notes">
            {#each view.notes as n, i (i)}<li><Badge tone="warn">Note</Badge> {n}</li>{/each}
          </ul>
        {/if}
      {/if}
    </aside>

    <div class="stage">
      <div class="bar">
        <div class="zoom"><Select label="Zoom" hideLabel items={ZOOMS} bind:value={zoom} /></div>
        <Button size="sm" variant="ghost" title="Read the mod's files again" disabled={vehicleEdits.dirty} onclick={() => loadView().catch(() => {})}>Reload</Button>
        {#if error}<span class="err small">{error}</span>{/if}
        {#if mine && vehicleEdits.dirty}
          <span class="edits small" role="status">Unsaved {changedLists}</span>
          <Button size="sm" variant="ghost" disabled={vehicleEdits.saving} onclick={() => vehicleEdits.discard()}>Discard</Button>
          <Button
            size="sm"
            variant="primary"
            disabled={vehicleEdits.saving || editedThere}
            aria-busy={vehicleEdits.saving}
            title={editedThere ? "qm.toml or faction.toml has unsaved edits in Files: save or undo them there first." : `Writes the ${changedLists} to ${vehicleEdits.turretsDirty ? view?.turrets_saves_to : view?.overlays_saves_to}.`}
            onclick={() => void save()}>Save</Button
          >
        {:else if mine && vehicleEdits.saved}
          <span class="small qm-muted" role="status">{vehicleEdits.saved.message}</span>
        {/if}
      </div>
      {#if mine && vehicleEdits.error}<Callout tone="danger" title="Not saved">{vehicleEdits.error}</Callout>{/if}
      {#if mine && vehicleEdits.saved && vehicleEdits.saved.warnings.length > 0 && !vehicleEdits.dirty}
        <ul class="plain small">
          {#each vehicleEdits.saved.warnings as w, i (i)}<li><Badge tone="warn">Check</Badge> {w}</li>{/each}
        </ul>
      {/if}
      {#if view}
        <div class="scroll" bind:clientWidth={stageW} bind:clientHeight={stageH}>
          <svg
            bind:this={svgEl}
            width="100%"
            height="100%"
            viewBox={`${-viewW} ${-viewH} ${viewW * 2} ${viewH * 2}`}
            role="img"
            aria-label={`${view.tag}${view.variant ? ` as ${view.variant}` : ""}, put together as the game draws it`}
            onpointermove={moveHandle}
            onpointerup={dropHandle}
            onpointercancel={dropHandle}
          >
            <rect class="ground" x={-viewW} y={-viewH} width={viewW * 2} height={viewH * 2} />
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
                  <circle class={["range", { dim }]} cx={tp.x} cy={tp.y} r={t.range}><title>{t.id}: range {t.range}</title></circle>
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
                    <circle class={["muzzle", { dim }]} cx={m.x} cy={m.y} r="2.5"><title>{t.id}: muzzle</title></circle>
                  {/if}
                  {#if !picked}
                    <circle
                      class="pivot"
                      cx={tp.x}
                      cy={tp.y}
                      r="5"
                      role="button"
                      tabindex="0"
                      aria-label={`Turret ${t.id}`}
                      onclick={() => pick(t.id)}
                      onkeydown={(e) => {
                        if (e.key === "Enter" || e.key === " ") pick(t.id);
                      }}
                    ><title>{t.id}, on {t.parent}</title></circle>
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
                    onpointerdown={(ev) => grabHandle(ev, end === 0 ? "arc0" : "arc1", t.id)}><title>Drag to turn this end of the arc</title></circle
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
                  onpointerdown={(e) => grabHandle(e, "muzzle", t.id)}><title>{t.id}: muzzle, drag it</title></circle
                >
              {/if}
              <circle
                class="pivot picked"
                cx={tp.x}
                cy={tp.y}
                r={6 / scale}
                role="button"
                tabindex="0"
                aria-label={`Turret ${t.id}`}
                onpointerdown={(e) => grabHandle(e, "offset", t.id)}
                onclick={() => {
                  if (suppressClick) suppressClick = false;
                  else pick(t.id);
                }}
                onkeydown={(e) => {
                  if (e.key === "Enter" || e.key === " ") pick(t.id);
                }}
              ><title>{t.id}, on {t.parent}: drag it to move it</title></circle>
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
              <line class={["barrel", { locked }]} x1="0" y1="0" x2={f.x * len} y2={f.y * len} style={`stroke: ${colourOf(gameMarker)}`}><title>Where the game's turret points{locked ? ": locked on" : ""}</title></line>
            {/if}
            {#each shots as s, i (i)}
              <line class="tracer" x1={s.x1} y1={s.y1} x2={s.x2} y2={s.y2}><title>{s.id} fires</title></line>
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
                  aria-label={`Target for ${markerName(k)}`}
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
                  <title>Target for {markerName(k)}: drag it</title>
                </g>
              {/if}
            {/each}
            {#if showPivots}
              <circle class="pivot middle" cx="0" cy="0" r="4"><title>The vehicle's middle: the body's and the game turret's pivot</title></circle>
              {#if view.muzzle}
                {@const m = turn(0, 0, pose.turret, view.muzzle[0], view.muzzle[1])}
                <circle class="muzzle" cx={m.x} cy={m.y} r="3"><title>The main gun's muzzle</title></circle>
              {/if}
            {/if}
          </svg>
          {#if showRanges && zoom !== "ranges" && rangesHalf > Math.max(viewW, viewH)}
            <p class="note small">Ranges reach past the view: Fit ranges shows them whole.</p>
          {/if}
        </div>
        <p class="qm-muted small">
          As the game draws it, at the game's size. Arcs start where each turret rests; a turret that points with its parent shows its gun's cone when picked. Pick a turret to change it: its fields in the list, or its pivot, arc and muzzle on the drawing.
        </p>
      {/if}
    </div>
  {/if}
</section>

<Dialog
  bind:open={() => asking !== null, (v) => !v && asking?.resolve(false)}
  title="Save the vehicle's changes first?"
  description={`The ${changedLists} of ${vehicleEdits.tag} are not saved.`}
>
  {#snippet footer()}
    <Button variant="ghost" onclick={() => asking?.resolve(false)}>Cancel</Button>
    <Button
      onclick={() => {
        vehicleEdits.discard();
        asking?.resolve(true);
      }}>Don't save</Button
    >
    <Button variant="primary" data-autofocus="" disabled={editedThere} onclick={async () => asking?.resolve(await vehicleEdits.save())}>Save</Button>
  {/snippet}
</Dialog>

<style>
  .vehicles {
    display: flex;
    flex: 1;
    gap: var(--qm-space-4);
    min-height: 0;
    min-width: 0;
  }

  .center {
    display: grid;
    flex: 1;
    place-items: center;
  }

  .side {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-3);
    width: clamp(17rem, 26vw, 24rem);
    flex-shrink: 0;
    overflow: auto;
    padding-right: var(--qm-space-2);
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
    font-size: var(--qm-text-13);
  }

  .checks {
    display: flex;
    flex-wrap: wrap;
    gap: var(--qm-space-2) var(--qm-space-3);
    margin: 0;
    padding: var(--qm-space-2);
    border: 1px solid var(--qm-border);
    border-radius: var(--qm-radius-sm);
  }

  .checks legend {
    font-size: var(--qm-text-12);
    color: var(--qm-text-muted);
  }

  .play {
    display: flex;
    align-items: center;
    gap: var(--qm-space-2);
    width: 100%;
  }

  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin: 0;
    font-size: var(--qm-text-14);
  }

  .head h3 {
    margin: 0;
    font-size: var(--qm-text-14);
  }

  .saves {
    margin: calc(-1 * var(--qm-space-2)) 0 0;
  }

  .small {
    font-size: var(--qm-text-13);
  }

  .warn {
    color: var(--qm-warning, var(--qm-danger));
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

  .turrets li.open {
    border: 1px solid var(--qm-accent);
    border-radius: var(--qm-radius-sm);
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
    color: var(--qm-text);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  .open .turret {
    border-color: transparent;
  }

  .turret[aria-pressed="true"] {
    background: color-mix(in srgb, var(--qm-accent) 12%, transparent);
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

  .stage {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: var(--qm-space-2);
    min-width: 0;
    min-height: 0;
  }

  .bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--qm-space-2);
  }

  .edits {
    margin-left: auto;
    color: var(--qm-text);
  }

  .note {
    position: absolute;
    left: var(--qm-space-2);
    bottom: var(--qm-space-2);
    margin: 0;
    padding: 2px var(--qm-space-2);
    border-radius: var(--qm-radius-sm);
    background: color-mix(in srgb, var(--qm-surface) 85%, transparent);
    color: var(--qm-text);
    pointer-events: none;
  }

  .zoom {
    width: 9rem;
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
    border: 1px solid var(--qm-border);
    border-radius: var(--qm-radius-sm);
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
