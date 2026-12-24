<script lang="ts">
  import { untrack } from "svelte";
  import { qm, t } from "../../../lib/i18n.svelte";
  import { Button, Callout, IconButton, Menu, Select, Splitter, Tabs, TextField } from "../../../components/ui";
  import { IconChevronDown, IconLock, IconSidebar, IconUnlock } from "../../../components/icons";
  import { call, errorText } from "../../../lib/api";
  import { commands, type MapGenerator, type MapGenerators, type MapPreview, type MapSketch, type SpriteItem } from "../../../lib/bindings";
  import type { Loaded } from "../../../lib/engine/mapdraw";
  import { carriedBy, closedAt, linkLines, shapeOf } from "../../../lib/engine/maparea";
  import { allowedBox, getAt, groupKeyOf, type Obj } from "../../../lib/engine/mapedit";
  import { engine } from "../../../lib/stores/engine.svelte";
  import { mapEdits } from "../../../lib/stores/mapedits.svelte";
  import MapCanvas from "./MapCanvas.svelte";
  import MapInspector from "./MapInspector.svelte";
  import MapReport from "./MapReport.svelte";
  import NewMapTypeDialog from "./NewMapTypeDialog.svelte";

  interface Props {
    folder: string;
  }

  let { folder }: Props = $props();

  /** A built map: what the game made of it, its pictures as they load, how long it took. */
  interface Built {
    preview: MapPreview;
    pictures: Map<number, Loaded>;
    ms: number;
  }

  const SIDE_MIN = 280;

  let gens = $state.raw<MapGenerators | null>(null);
  /** The mod's map types as planned, for their checks and plan. */
  let sketches = $state.raw<MapSketch[]>([]);
  let chosen = $state("");
  let seed = $state("1");
  let seedB = $state("2");
  let lockSeed = $state(false);
  let compare = $state(false);
  /** Screen pixels per game pixel; 0 fits the map's height. */
  let zoom = $state(0);
  const show = $state({ screens: true, night: true, areas: true, footprints: false, starts: false, fadeRoofs: false, auras: false, reveal: false });
  let a = $state.raw<Built | null>(null);
  let b = $state.raw<Built | null>(null);
  /** Bumped as pictures come in, so the canvases draw them. */
  let version = $state(0);
  let building = $state(false);
  let error = $state<string | null>(null);
  /** The piece picked on the map (its index in the first build's pieces). */
  let picked = $state<number | null>(null);
  let panel = $state("edit");
  let panelOpen = $state(true);
  /** The panel's width once dragged; until then about a third of a wide window, 400 at least. */
  let panelW = $state<number | null>(null);
  let workW = $state(0);
  let newOpen = $state(false);
  let asked = 0;

  const keyOf = (g: MapGenerator) => `${g.kind}:${g.name}`;
  const typeKeyOf = (g: MapGenerator) => g.name.slice(g.name.indexOf(":") + 1);
  const choices = $derived([...(gens?.types ?? []).map((c) => ({ ...c, label: t("modengine.maps_view.this_mod", { name: c.label }) })), ...(gens?.game ?? [])]);
  const current = $derived(choices.find((c) => keyOf(c.generator) === chosen) ?? null);
  const typeKey = $derived(current?.generator.kind === "type" ? typeKeyOf(current.generator) : null);
  const sketch = $derived(typeKey ? (sketches.find((s) => s.key === typeKey) ?? null) : null);
  // The panel never more than half the space: the map keeps the other half at least.
  const panelMax = $derived(Math.max(SIDE_MIN, Math.round(workW * 0.5)));
  const panelAt = $derived(Math.min(panelW ?? Math.max(400, Math.min(540, Math.round(workW * 0.3))), panelMax));
  const tabs = $derived([...(typeKey ? [{ value: "edit", label: t("modengine.maps_view.tab_edit") }] : []), { value: "report", label: t("modengine.maps_view.tab_report") }]);
  const panelTab = $derived(typeKey ? panel : "report");
  const pickedPiece = $derived(picked !== null ? (a?.preview.pieces?.[picked] ?? null) : null);
  /** The group the editor shows, on the map: its pieces outlined, where it may go. */
  const focus = $derived.by(() => {
    const g = typeKey && panelOpen && panelTab === "edit" && mapEdits.holds(folder, typeKey) ? mapEdits.groupPath : null;
    const spec = g ? getAt(mapEdits.doc, g) : undefined;
    if (!g || !a || !spec || typeof spec !== "object" || Array.isArray(spec)) return null;
    const group = groupKeyOf(g);
    return { group, box: allowedBox(spec as Obj, g.length > 2, a.preview.end_line, a.preview.height), label: t("modengine.maps_view.where_group", { name: group.replace(/:/g, " / ") }) };
  });
  /** The editor's map type is the one shown. */
  const held = $derived(typeKey !== null && mapEdits.holds(folder, typeKey));
  const isTable = (v: unknown): v is Obj => typeof v === "object" && v !== null && !Array.isArray(v);
  const CARRIES: Record<string, string> = {
    zone: "modengine.maps_editor.carries_zone",
    objective: "modengine.maps_editor.carries_objective",
    garrison: "modengine.maps_editor.carries_garrison",
    spawns: "modengine.maps_editor.carries_spawns",
  };
  /** The map type's areas as edited, with a label: its name and what it starts. */
  const drawnAreas = $derived.by(() => {
    if (!held || !a) return null;
    const { end_line, height } = a.preview;
    return (Array.isArray(mapEdits.doc.areas) ? mapEdits.doc.areas : []).map((x) => {
      const o: Obj = isTable(x) ? x : {};
      const name = typeof o.name === "string" ? o.name : typeof o.kind === "string" ? o.kind : "";
      const what = carriedBy(o).map((k) => t(CARRIES[k]));
      return { shape: shapeOf(o, end_line, height), label: [name, ...what].filter((s) => s !== "").join(" · "), obstacle: o.obstacle === true, margin: typeof o.margin === "number" ? o.margin : 0 };
    });
  });
  const editingNow = $derived(held && panelOpen && panelTab === "edit");
  const areaSel = $derived(editingNow && mapEdits.kind === "area" ? Number(mapEdits.sel[1]) : null);
  const entrySel = $derived(editingNow && mapEdits.kind === "entry" ? { list: String(mapEdits.sel[0]), index: Number(mapEdits.sel[1]) } : null);
  const links = $derived(held && a ? linkLines(mapEdits.doc, a.preview.pieces ?? []) : []);
  /** How far along the obstacles let a soldier get, when they close the map off. */
  const closed = $derived(a ? closedAt(a.preview.areas, a.preview.end_line, a.preview.height) : null);
  /** What the focused group put down, from the last build. */
  const focusReport = $derived(focus && a ? (a.preview.groups.find((r) => r.group.split(":").slice(2).join(":") === focus.group) ?? null) : null);
  /** The check left the mod's map types out (an edit it can't read): the map shows none of them. */
  const leftOut = $derived((a?.preview.warnings ?? []).filter((w) => /\[map_types[\].]/.test(w) && w.includes("left out")));
  // Sliders along the map run to its length as built.
  $effect(() => {
    if (a) {
      mapEdits.length = a.preview.end_line;
      mapEdits.height = a.preview.height;
    }
  });
  /** The edit the preview builds, while the map type has unsaved changes. */
  const editJson = $derived(typeKey && mapEdits.holds(folder, typeKey) && mapEdits.dirty ? mapEdits.json : null);

  async function loadChoices() {
    try {
      gens = await call(commands.engineMapGenerators(folder), { expect: ["not_found"] });
      if (!choices.some((c) => keyOf(c.generator) === chosen)) chosen = choices[0] ? keyOf(choices[0].generator) : "";
      sketches = (await call(commands.engineMapTypes(folder, 1))).types;
    } catch (e) {
      error = errorText(e);
    }
  }

  $effect(() => {
    void folder;
    a = b = null;
    void loadChoices();
  });

  // The mod's qm.toml changed on disk: its map types are listed again, and one read again built.
  $effect(() => {
    if (mapEdits.fileRev) untrack(() => void loadChoices());
  });
  $effect(() => {
    if (mapEdits.readRev) untrack(() => void build());
  });

  // The map type picked: read for the editor (edits held for it are kept). Only another map
  // type reads it again; open() reads the store's state, which must not run this again.
  $effect(() => {
    const key = typeKey;
    const f = folder;
    if (key) untrack(() => void mapEdits.open(f, key));
  });

  /** Another map, once unsaved edits to this one are saved or dropped. */
  async function choose(next: string) {
    if (next === chosen) return;
    if (mapEdits.dirty && !(await engine.confirmLeave())) return;
    chosen = next;
    picked = null;
    mapEdits.drawing = false;
  }

  // Each picture, read once (a mod's file again each build, so an edit to it shows).
  const pictureCache = new Map<string, Promise<HTMLImageElement | null>>();
  const pictureKey = (p: SpriteItem) => `${p.sprite.source}:${p.sprite.owner}:${p.sprite.path}`;
  function picture(p: SpriteItem): Promise<HTMLImageElement | null> {
    const k = pictureKey(p);
    const kept = pictureCache.get(k);
    if (kept) return kept;
    const got = call(commands.engineSpriteImage(p.sprite), { expect: ["not_found", "invalid_input"] })
      .then(
        (url) =>
          new Promise<HTMLImageElement | null>((resolve) => {
            const img = new Image();
            img.onload = () => resolve(img);
            img.onerror = () => resolve(null);
            img.src = url;
          }),
      )
      .catch(() => null);
    if (p.sprite.source === "game") pictureCache.set(k, got);
    return got;
  }

  async function buildOne(g: MapGenerator, seedText: string, fallback: number, edit: string | null, ask: number): Promise<Built> {
    const started = performance.now();
    const n = Number.parseInt(seedText, 10);
    const req = { generator: g, seed: Number.isFinite(n) ? n : fallback, reveal: show.reveal, edit: edit && typeKey ? { key: typeKey, json: edit } : null };
    const preview = await call(commands.engineMapPreview(folder, req), { expect: ["not_found", "invalid_input", "internal"] });
    const built: Built = { preview, pictures: new Map(), ms: Math.round(performance.now() - started) };
    for (const img of preview.images) {
      const pic = img.picture;
      if (!pic) continue;
      void picture(pic).then((el) => {
        if (ask !== asked || !el) return;
        built.pictures.set(img.id, { img: el, key: pictureKey(pic) });
        version++;
      });
    }
    return built;
  }

  async function build() {
    const c = current;
    if (!c || gens?.why_not) return;
    const ask = ++asked;
    building = true;
    error = null;
    try {
      const [one, two] = await Promise.all([buildOne(c.generator, seed, 1, editJson, ask), compare ? buildOne(c.generator, seedB, 2, editJson, ask).catch(() => null) : null]);
      if (ask !== asked) return;
      if (a?.preview.pieces?.length !== one.preview.pieces?.length) picked = null;
      a = one;
      b = two;
    } catch (e) {
      if (ask === asked) error = errorText(e);
    } finally {
      if (ask === asked) building = false;
    }
  }

  // Another map, seed or setting: built at once. An edit: a moment after the last change.
  let lastAsk = "";
  let timer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    const k = [chosen, seed, seedB, compare, show.reveal].join("|");
    const edit = editJson;
    if (!gens || !chosen) return;
    clearTimeout(timer);
    if (k !== lastAsk) {
      lastAsk = k;
      untrack(() => void build());
    } else {
      void edit;
      timer = setTimeout(() => void build(), 300);
    }
  });
  $effect(() => () => clearTimeout(timer));

  function newSeed() {
    if (!lockSeed) seed = String(1 + Math.floor(Math.random() * 2147483646));
  }

  const ZOOMS = $derived([
    { value: "0", label: t("modengine.maps_view.fit_height") },
    { value: "0.1", label: "10%" },
    { value: "0.25", label: "25%" },
    { value: "0.5", label: "50%" },
    { value: "1", label: "100%" },
  ]);
  const zoomText = $derived(String(zoom));
  const zoomItems = $derived(ZOOMS.some((z) => z.value === zoomText) ? ZOOMS : [...ZOOMS, { value: zoomText, label: `${Math.round(zoom * 100)}%` }]);

  const viewItems = $derived([
    { label: t("modengine.maps_view.screens"), description: t("modengine.maps_view.screens_title"), checked: show.screens, onselect: () => (show.screens = !show.screens) },
    { label: t("modengine.maps_view.starts"), description: t("modengine.maps_view.starts_title"), checked: show.starts, onselect: () => (show.starts = !show.starts) },
    { label: t("modengine.maps_view.footprints"), description: t("modengine.maps_view.footprints_title"), checked: show.footprints, onselect: () => (show.footprints = !show.footprints) },
    { label: t("modengine.maps_view.areas"), description: t("modengine.maps_view.areas_title"), checked: show.areas, onselect: () => (show.areas = !show.areas) },
    { label: t("modengine.maps_view.auras"), description: t("modengine.maps_view.auras_title"), checked: show.auras, onselect: () => (show.auras = !show.auras) },
    { label: t("modengine.maps_view.fade_roofs"), description: t("modengine.maps_view.fade_roofs_title"), checked: show.fadeRoofs, onselect: () => (show.fadeRoofs = !show.fadeRoofs) },
    { label: t("modengine.maps_view.night"), description: t("modengine.maps_view.the_night_the_game_lays"), checked: show.night, onselect: () => (show.night = !show.night) },
    { label: t("modengine.maps_view.show_hidden"), description: t("modengine.maps_view.draw_the_enemy_soldiers_guns"), checked: show.reveal, onselect: () => (show.reveal = !show.reveal), separatorBefore: true },
    { label: t("modengine.maps_view.compare"), description: t("modengine.maps_view.compare_text"), checked: compare, onselect: () => (compare = !compare), separatorBefore: true },
  ]);

  const counts = $derived(new Map((a?.preview.counts ?? []).map((c) => [c.list, c.count])));
  const summary = $derived.by(() => {
    if (!a) return "";
    const p = a.preview;
    const n = (k: string) => counts.get(k) ?? 0;
    const parts = [
      t("modengine.maps_view.buildings", { count: n("buildings") }),
      t("modengine.maps_view.roads", { count: n("road") }),
      t("modengine.maps_view.trees", { count: n("forest") }),
      t("modengine.maps_view.rocks", { count: n("rocks") }),
      t("modengine.maps_view.objects", { count: n("placeables") }),
      t("modengine.maps_view.deco", { count: n("deco") }),
    ];
    // A battle shows enemy soldiers, guns, vehicles, mines and crates once they are spotted.
    if (n("hidden") > 0) parts.push(show.reveal ? t("modengine.maps_view.hidden_shown", { count: n("hidden") }) : t("modengine.maps_view.hidden", { count: n("hidden") }));
    if (n("lootables") > 0) parts.push(t("modengine.maps_view.loot", { count: n("lootables") }));
    let s = t("modengine.maps_view.summary", { px: Math.round(p.end_line), parts: parts.join(", "), draws: p.draws.length, ms: a.ms });
    const replaced = p.images.filter((i) => i.from !== "game").length;
    // The mod's map type that built it in place of the game's map, by its name.
    if (p.map_type && !typeKey) s += " " + t("modengine.maps_view.built_as", { name: qm(gens?.types.find((c) => c.generator.name === p.map_type)?.label) ?? p.map_type });
    if (replaced > 0) s += " " + t("modengine.maps_view.replaced", { count: replaced });
    return s;
  });
  const labelOf = (s: string) => t("modengine.maps_view.canvas_label", { name: current?.label ?? t("modengine.maps_view.the_map"), seed: s });
  const takenKeys = $derived((gens?.types ?? []).map((c) => typeKeyOf(c.generator)));

  async function created(key: string) {
    await loadChoices();
    const g = gens?.types.find((c) => typeKeyOf(c.generator) === key);
    if (g) await choose(keyOf(g.generator));
    panel = "edit";
    panelOpen = true;
  }
</script>

<section class="maps" aria-label={t("modengine.maps_view.maps")}>
  <div class="toolbar" role="toolbar" aria-label={t("modengine.maps_view.toolbar")}>
    <div class="pick">
      <Select label={t("modengine.maps_view.map")} hideLabel items={choices.map((c) => ({ value: keyOf(c.generator), label: c.label }))} bind:value={() => chosen, (v) => void choose(v ?? "")} />
    </div>
    <div class="seed" title={t("modengine.maps_view.seed_title")}>
      <span class="tag" aria-hidden="true">{t("modengine.maps_view.seed")}</span>
      <TextField label={t("modengine.maps_view.seed")} hideLabel type="number" bind:value={seed} disabled={lockSeed} />
      <IconButton icon={lockSeed ? IconLock : IconUnlock} label={t("modengine.maps_view.lock_seed")} aria-pressed={lockSeed} onclick={() => (lockSeed = !lockSeed)} />
      <Button size="sm" title={t("modengine.maps_view.new_seed_title")} onclick={newSeed} disabled={building || lockSeed}>{t("modengine.maps_view.new_seed")}</Button>
    </div>
    {#if compare}
      <div class="seed">
        <span class="tag" aria-hidden="true">{t("modengine.maps_view.second_seed")}</span>
        <TextField label={t("modengine.maps_view.second_seed")} hideLabel type="number" bind:value={seedB} />
      </div>
    {/if}
    <Button size="sm" variant="ghost" title={t("modengine.maps_view.read_the_mod_s_files")} onclick={() => void build()} disabled={building}>{t("modengine.maps_view.build_again")}</Button>
    <span class="divider" aria-hidden="true"></span>
    <Menu items={viewItems} keepOpen>
      {#snippet trigger({ props })}
        <Button {...props} size="sm" variant="ghost">{t("modengine.maps_view.view")} <IconChevronDown /></Button>
      {/snippet}
    </Menu>
    <div class="zoom" title={t("modengine.maps_view.zoom_title")}>
      <Select label={t("modengine.maps_view.zoom")} hideLabel items={zoomItems} bind:value={() => zoomText, (v) => (zoom = Number.parseFloat(v ?? "0") || 0)} />
    </div>
    <div class="end">
      <Button size="sm" variant="primary" title={t("modengine.maps_view.new_map_type_title")} onclick={() => (newOpen = true)}>{t("modengine.maps_view.new_map_type")}</Button>
      <IconButton icon={IconSidebar} label={panelOpen ? t("modengine.maps_view.hide_panel") : t("modengine.maps_view.show_panel")} aria-pressed={panelOpen} onclick={() => (panelOpen = !panelOpen)} />
    </div>
  </div>

  <div class="work" bind:clientWidth={workW}>
    <div class="stage">
      {#if gens?.why_not}<Callout tone="warn" title={t("modengine.maps_view.the_maps_can_t_be")}>{qm(gens.why_not)}</Callout>{/if}
      {#if error}<Callout tone="danger" title={t("modengine.maps_view.the_map_can_t_be")}>{error}</Callout>{/if}
      {#each a?.preview.errors ?? [] as e, i (i)}<Callout tone="danger" title={t("modengine.maps_view.the_game_s_code_stopped")}>{e}</Callout>{/each}
      {#each leftOut as w, i (i)}<Callout tone="danger" title={t("modengine.maps_view.left_out")}>{qm(w) ?? w}</Callout>{/each}
      {#if a}
        <div class="canvases">
          <MapCanvas
            preview={a.preview}
            pictures={a.pictures}
            {version}
            bind:zoom
            screens={show.screens}
            night={show.night}
            areas={show.areas}
            footprints={show.footprints}
            starts={show.starts}
            fadeRoofs={show.fadeRoofs}
            auras={show.auras}
            selected={picked}
            {focus}
            entry={entrySel}
            drawn={drawnAreas}
            area={areaSel}
            drawing={held && mapEdits.drawing}
            {links}
            ondraw={(s) => {
              mapEdits.addArea(s);
              show.areas = true;
              panel = "edit";
              panelOpen = true;
            }}
            ondrawcancel={() => (mapEdits.drawing = false)}
            onpickarea={(i) => {
              picked = null;
              mapEdits.sel = ["areas", i];
              panel = "edit";
            }}
            onshape={(i, s) => mapEdits.shapeArea(i, s)}
            onfocusbox={(was, s) => {
              if (mapEdits.groupPath) mapEdits.shapeGroup(mapEdits.groupPath, was, s);
            }}
            editing={typeKey !== null}
            onpick={(i) => {
              picked = i;
              const p = i !== null ? a?.preview.pieces?.[i] : null;
              if (p) {
                mapEdits.pick(p);
                panel = "edit";
              }
            }}
            onmovefixed={(i, dx, dy) => mapEdits.moveFixed(i, dx, dy)}
            onplace={(what, x, y) => {
              if ("group" in what) mapEdits.placeGroupAt(what.group, x, y);
              else {
                const at = what.piece.indexOf(":");
                if (at > 0) mapEdits.placeAt(what.piece.slice(0, at), what.piece.slice(at + 1), x, y);
              }
              panel = "edit";
            }}
            label={labelOf(seed)}
          />
          {#if compare && b}
            <MapCanvas preview={b.preview} pictures={b.pictures} {version} {zoom} screens={show.screens} night={show.night} areas={show.areas} footprints={show.footprints} starts={show.starts} fadeRoofs={show.fadeRoofs} label={labelOf(seedB)} />
          {/if}
        </div>
        <p class="status" aria-live="polite">
          {#if closed !== null && !building}<span class="warn">{t("modengine.maps_view.closed_off", { px: closed })}</span>{/if}
          {building ? t("modengine.maps_view.building") : summary}
        </p>
      {:else if building}
        <p class="status">{t("modengine.maps_view.building_the_map")}</p>
      {/if}
      {#if gens && gens.types.length === 0}
        <p class="status">
          {t("modengine.maps_view.no_types")}
          <button type="button" class="link" onclick={() => engine.openTemplates("add")}>{t("modengine.maps_view.start_example")}</button>.
        </p>
      {/if}
    </div>

    {#if panelOpen}
      <!-- Dragged left, the panel grows: the splitter's value is its width, negated. -->
      <Splitter bind:value={() => -panelAt, (v) => (panelW = -v)} min={-panelMax} max={-SIDE_MIN} label={t("modengine.maps_view.resize_panel")} onreset={() => (panelW = null)} />
      <aside class="panel" style:width={`${panelAt}px`} aria-label={t("modengine.maps_view.panel")}>
        <Tabs bind:value={() => panelTab, (v) => (panel = v ?? "report")} {tabs} fill>
          {#snippet content(v)}
            {#if v === "edit" && typeKey}
              <MapInspector {folder} picked={pickedPiece} report={focusReport} length={a?.preview.end_line ?? 12600} onremoved={() => void loadChoices()} />
            {:else}
              <div class="report-pane"><MapReport preview={a?.preview ?? null} {sketch} /></div>
            {/if}
          {/snippet}
        </Tabs>
      </aside>
    {/if}
  </div>
</section>

<NewMapTypeDialog bind:open={newOpen} {folder} taken={takenKeys} oncreated={(k) => void created(k)} />

<style>
  .maps {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: var(--qm-space-2);
    min-width: 0;
    min-height: 0;
  }

  .toolbar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--qm-space-2);
    padding-bottom: var(--qm-space-2);
    border-bottom: 1px solid var(--qm-border);
  }

  /* Narrow enough that the toolbar holds one line at 1280 wide; wider where there is room. */
  .pick {
    flex: 1 1 12rem;
    max-width: 20rem;
  }

  .seed {
    display: flex;
    align-items: center;
    gap: var(--qm-space-1);
  }

  .seed :global(input) {
    width: 6.5rem;
  }

  .tag {
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
  }

  .zoom {
    width: 7rem;
  }

  .divider {
    align-self: stretch;
    width: 1px;
    margin: 0 var(--qm-space-1);
    background: var(--qm-border);
  }

  /* At the right, also when the toolbar wraps. */
  .end {
    display: flex;
    align-items: center;
    gap: var(--qm-space-2);
    margin-left: auto;
  }

  .work {
    display: flex;
    flex: 1;
    min-height: 0;
  }

  .stage {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: var(--qm-space-2);
    min-width: 0;
    min-height: 0;
  }

  .canvases {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: var(--qm-space-2);
    min-height: 0;
  }

  .status {
    margin: 0;
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
  }

  .status .warn {
    color: var(--qm-warn);
  }

  .panel {
    display: flex;
    flex: none;
    flex-direction: column;
    min-height: 0;
    padding-left: var(--qm-space-3);
    border-left: 1px solid var(--qm-border);
  }

  .report-pane {
    flex: 1;
    min-height: 0;
    overflow: auto;
  }

  .link {
    padding: 0;
    border: none;
    background: none;
    color: var(--qm-accent);
    font: inherit;
    text-decoration: underline;
    cursor: pointer;
  }
</style>
