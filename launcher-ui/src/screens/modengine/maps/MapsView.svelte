<script lang="ts">
  import { Badge, Button, Callout, EmptyState, Select, TextField } from "../../../components/ui";
  import { call } from "../../../lib/api";
  import { commands, type MapSketch, type MapTypesView } from "../../../lib/bindings";
  import { engine } from "../../../lib/stores/engine.svelte";

  interface Props {
    folder: string;
  }

  let { folder }: Props = $props();

  let view = $state<MapTypesView | null>(null);
  let chosen = $state<string>("");
  let seedText = $state("1");
  let zoom = $state("0.25");
  let loading = $state(false);

  const ZOOMS = [
    { value: "0.1", label: "10%" },
    { value: "0.25", label: "25%" },
    { value: "0.5", label: "50%" },
    { value: "1", label: "100%" },
  ];
  const HEIGHT = 720;

  async function load() {
    const seed = Number.parseInt(seedText, 10);
    loading = true;
    try {
      view = await call(commands.engineMapTypes(folder, Number.isFinite(seed) ? seed : 1));
      if (!view.types.some((t) => t.key === chosen)) chosen = view.types[0]?.key ?? "";
    } finally {
      loading = false;
    }
  }

  $effect(() => {
    void folder;
    load().catch(() => {});
  });

  function newSeed() {
    seedText = String(1 + Math.floor(Math.random() * 2147483646));
    load().catch(() => {});
  }

  const sketch = $derived<MapSketch | null>(view?.types.find((t) => t.key === chosen) ?? null);
  const scale = $derived(Number.parseFloat(zoom) || 0.25);
  const ticks = $derived(sketch ? Array.from({ length: Math.floor(sketch.length / 1000) + 1 }, (_, i) => i * 1000) : []);
  const errors = $derived(sketch?.notes.filter((n) => n.error) ?? []);
  const warnings = $derived(sketch?.notes.filter((n) => !n.error) ?? []);

  /** One colour per kind of building, the same each time. */
  function colour(object: string): string {
    let h = 0;
    for (const c of object) h = (h * 31 + c.charCodeAt(0)) % 8;
    return `var(--qm-attr-${h + 1})`;
  }

  const kinds = $derived(sketch ? [...new Set(sketch.buildings.map((b) => b.object))] : []);
</script>

<section class="maps" aria-label="Map types">
  {#if view === null}
    <p class="qm-muted">Reading qm.toml...</p>
  {:else if view.error}
    <Callout tone="danger" title="The map types can't be read">{view.error}</Callout>
  {:else if view.types.length === 0}
    <div class="center">
      <EmptyState
        title="No map types yet"
        body="A map type is a kind of battle map built from the game's own pieces: roads, buildings in streets or rows, rooftops, trees and objects. Add [map_types.<name>] to qm.toml, or start from the map types example."
      >
        {#snippet action()}
          <Button variant="primary" onclick={() => engine.openTemplates("add")}>Add example</Button>
        {/snippet}
      </EmptyState>
    </div>
  {:else}
    <div class="bar">
      {#if view.types.length > 1}
        <div class="pick">
          <Select label="Map type" hideLabel items={view.types.map((t) => ({ value: t.key, label: t.name }))} bind:value={chosen} />
        </div>
      {:else}
        <h2 class="qm-stencil head">{sketch?.name}</h2>
      {/if}
      <div class="seed">
        <TextField label="Seed" type="number" bind:value={seedText} onchange={() => load().catch(() => {})} />
      </div>
      <Button size="sm" onclick={newSeed} disabled={loading}>New seed</Button>
      <Button size="sm" variant="ghost" title="Read qm.toml again" onclick={() => load().catch(() => {})} disabled={loading}>Reload</Button>
      <div class="zoom">
        <Select label="Zoom" hideLabel items={ZOOMS} bind:value={zoom} />
      </div>
    </div>

    {#if sketch}
      <p class="facts qm-muted">
        {sketch.length} px long{#if sketch.start}, starts as the game's {sketch.start}{/if}{#if sketch.background}, background {sketch.background}{/if}{#if sketch.snow !== null}, {sketch.snow ? "snow" : "no snow"}{/if}.
        {sketch.roads.length} roads{#if sketch.crossings > 0} ({sketch.crossings} crossings){/if}, {sketch.buildings.length} buildings,{#if sketch.lots.length > 0}
          {sketch.lots.length} empty lots,{/if}
        {sketch.buildings.filter((b) => b.rooftop).length} rooftops; the game scatters
        {sketch.trees} trees, {sketch.rocks} rocks, {sketch.hedges} hedges and {sketch.objects} objects.
      </p>
      {#if sketch.dropped > 0}
        <p class="warn">{sketch.dropped} of the buildings asked for do not fit with this seed.</p>
      {/if}

      <div class="scroll">
        <svg
          class="sketch"
          width={sketch.length * scale}
          height={HEIGHT * scale}
          viewBox={`0 0 ${sketch.length} ${HEIGHT}`}
          role="img"
          aria-label={`Sketch of ${sketch.name} with seed ${view.seed}`}
        >
          <rect class="ground" x="0" y="0" width={sketch.length} height={HEIGHT} />
          {#each ticks as t (t)}
            <line class="tick" x1={t} x2={t} y1="0" y2={HEIGHT} />
            <text class="tick-label" x={t + 8} y="40" font-size={14 / scale}>{t}</text>
          {/each}
          <rect class="start" x="0" y="0" width="300" height={HEIGHT}><title>The squad starts here</title></rect>
          {#each sketch.lots as l, i (i)}
            <rect class="lot" x={l.x - l.w / 2} y={l.y - l.l / 2} width={l.w} height={l.l}><title>An empty lot at {l.x}, {l.y}</title></rect>
          {/each}
          {#each sketch.roads as r, i (i)}
            {#if r.along}
              <rect class={["road", r.kind]} x={r.x - r.length / 2} y={r.y - 80} width={r.length} height="160"
                ><title>{r.kind} road along the map at y {r.y}, from x {r.x - r.length / 2} to {r.x + r.length / 2}</title></rect
              >
            {:else}
              <rect class={["road", r.kind]} x={r.x - 80} y="0" width="160" height={HEIGHT}><title>{r.kind} road at x {r.x}</title></rect>
            {/if}
          {/each}
          {#each sketch.buildings as b, i (i)}
            <rect class="building" x={b.x - b.w / 2} y={b.y - b.l / 2} width={b.w} height={b.l} style:fill={colour(b.object)}>
              <title>{b.object} at {b.x}, {b.y}{b.rooftop ? ", with a rooftop" : ""}</title>
            </rect>
            {#if b.rooftop}
              <circle class="roof" cx={b.x} cy={b.y} r={Math.min(b.w, b.l) / 5} />
            {/if}
          {/each}
          <line class="end" x1={sketch.length} x2={sketch.length} y1="0" y2={HEIGHT} />
        </svg>
      </div>

      <ul class="legend">
        {#each kinds as k (k)}
          <li><span class="swatch" style:background={colour(k)}></span>{k}</li>
        {/each}
        <li><span class="swatch road-key"></span>road</li>
        {#if sketch.lots.length > 0}<li><span class="swatch lot-key"></span>empty lot</li>{/if}
        <li><span class="swatch roof-key"></span>rooftop</li>
      </ul>

      {#if errors.length > 0 || warnings.length > 0}
        <ul class="notes">
          {#each errors as n, i (i)}<li><Badge tone="danger">Error</Badge> {n.message}</li>{/each}
          {#each warnings as n, i (i)}<li><Badge tone="warn">Warning</Badge> {n.message}</li>{/each}
        </ul>
      {/if}
      <p class="qm-muted small">
        Where the roads, buildings and rooftops go is the map this seed gives in game. Trees, rocks and objects are the game's own scatter, put down where the
        buildings leave room.
      </p>
    {/if}
  {/if}
</section>

<style>
  .maps {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: var(--qm-space-3);
    min-height: 0;
    min-width: 0;
    overflow: auto;
    padding-right: var(--qm-space-2);
  }

  .center {
    display: grid;
    flex: 1;
    place-items: center;
  }

  .bar {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: var(--qm-space-2);
  }

  .head {
    margin: 0;
    font-size: var(--qm-text-14);
    align-self: center;
  }

  .pick {
    width: 16rem;
  }

  .seed {
    width: 9rem;
  }

  .zoom {
    width: 6rem;
    margin-left: auto;
  }

  .facts,
  .warn,
  .small {
    margin: 0;
    font-size: var(--qm-text-13);
  }

  .warn {
    color: var(--qm-warn);
  }

  .scroll {
    overflow-x: auto;
    border: 1px solid var(--qm-border);
    border-radius: var(--qm-radius-sm);
    flex-shrink: 0;
  }

  .sketch {
    display: block;
  }

  .ground {
    fill: var(--qm-canvas);
  }

  .tick {
    stroke: var(--qm-border);
    stroke-width: 2;
  }

  .tick-label {
    fill: var(--qm-text-muted);
  }

  .start {
    fill: var(--qm-info);
    opacity: 0.12;
  }

  .end {
    stroke: var(--qm-danger);
    stroke-width: 6;
  }

  .road {
    fill: var(--qm-border-strong);
    opacity: 0.7;
  }

  .road.dirt {
    fill: var(--qm-warn);
    opacity: 0.35;
  }

  .lot {
    fill: none;
    stroke: var(--qm-text);
    stroke-width: 3;
    stroke-dasharray: 12 10;
    opacity: 0.6;
  }

  .building {
    opacity: 0.75;
    stroke: var(--qm-text);
    stroke-width: 3;
  }

  .roof {
    fill: var(--qm-text);
    opacity: 0.85;
  }

  .legend {
    display: flex;
    flex-wrap: wrap;
    gap: var(--qm-space-3);
    margin: 0;
    padding: 0;
    list-style: none;
    font-size: var(--qm-text-13);
  }

  .legend li {
    display: flex;
    align-items: center;
    gap: var(--qm-space-1);
  }

  .swatch {
    width: 0.9rem;
    height: 0.9rem;
    border: 1px solid var(--qm-text);
    border-radius: 2px;
  }

  .road-key {
    background: var(--qm-border-strong);
  }

  .lot-key {
    border-style: dashed;
  }

  .roof-key {
    border-radius: 50%;
    background: var(--qm-text);
  }

  .notes {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-1);
    margin: 0;
    padding: 0;
    list-style: none;
    font-size: var(--qm-text-13);
  }
</style>
