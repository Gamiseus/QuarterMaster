<script lang="ts">
  import { Badge, Button, Callout, Checkbox, Select, TextField } from "../../../components/ui";
  import { call } from "../../../lib/api";
  import { commands, type MapGenerator, type MapGenerators, type MapPreview, type MapSketch, type SpriteItem } from "../../../lib/bindings";
  import type { Loaded } from "../../../lib/engine/mapdraw";
  import { engine } from "../../../lib/stores/engine.svelte";
  import MapCanvas from "./MapCanvas.svelte";

  interface Props {
    folder: string;
  }

  let { folder }: Props = $props();

  let gens = $state<MapGenerators | null>(null);
  let chosen = $state("");
  let seedText = $state("1");
  let zoom = $state("0");
  let screens = $state(true);
  /** Draw what a battle keeps hidden until it is spotted. */
  let reveal = $state(false);
  let night = $state(true);
  let preview = $state<MapPreview | null>(null);
  let error = $state<string | null>(null);
  let building = $state(false);
  let took = $state(0);
  /** The mod's map types as planned, for their checks and plan. */
  let sketches = $state<MapSketch[]>([]);
  let pictures = $state(new Map<number, Loaded>());
  let version = $state(0);
  let asked = 0;

  const ZOOMS = [
    { value: "0", label: "Fit height" },
    { value: "0.1", label: "10%" },
    { value: "0.25", label: "25%" },
    { value: "0.5", label: "50%" },
    { value: "1", label: "100%" },
  ];

  const keyOf = (g: MapGenerator) => `${g.kind}:${g.name}`;
  const choices = $derived([...(gens?.types ?? []).map((c) => ({ ...c, label: `${c.label} (this mod)` })), ...(gens?.game ?? [])]);
  const current = $derived(choices.find((c) => keyOf(c.generator) === chosen) ?? null);
  const isType = $derived(current?.generator.kind === "type");
  const sketch = $derived(isType ? (sketches.find((s) => current && current.generator.name.endsWith(`:${s.key}`)) ?? null) : null);

  async function loadChoices() {
    try {
      gens = await call(commands.engineMapGenerators(folder), { expect: ["not_found"] });
      if (!choices.some((c) => keyOf(c.generator) === chosen)) chosen = choices[0] ? keyOf(choices[0].generator) : "";
      const v = await call(commands.engineMapTypes(folder, 1));
      sketches = v.types;
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    }
  }

  $effect(() => {
    void folder;
    preview = null;
    loadChoices().catch(() => {});
  });

  // Each image's picture, read once.
  const loaded = new Map<string, Promise<HTMLImageElement | null>>();
  const pictureKey = (p: SpriteItem) => `${p.sprite.source}:${p.sprite.owner}:${p.sprite.path}`;
  function load(p: SpriteItem): Promise<HTMLImageElement | null> {
    const k = pictureKey(p);
    let got = loaded.get(k);
    if (!got) {
      got = call(commands.engineSpriteImage(p.sprite), { expect: ["not_found", "invalid_input"] })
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
      // A mod's file is read again next time, so an edit shows; the game's once.
      if (p.sprite.source === "game") loaded.set(k, got);
    }
    return got;
  }

  async function build() {
    const c = current;
    if (!c || gens?.why_not) return;
    const ask = ++asked;
    building = true;
    error = null;
    const t = performance.now();
    try {
      const seed = Number.parseInt(seedText, 10);
      const p = await call(commands.engineMapPreview(folder, { generator: c.generator, seed: Number.isFinite(seed) ? seed : 1, reveal }), {
        expect: ["not_found", "invalid_input", "internal"],
      });
      if (ask !== asked) return;
      took = Math.round(performance.now() - t);
      pictures = new Map();
      preview = p;
      for (const img of p.images) {
        const pic = img.picture;
        if (!pic) continue;
        void load(pic).then((el) => {
          if (ask !== asked || !el) return;
          pictures.set(img.id, { img: el, key: pictureKey(pic) });
          version++;
        });
      }
    } catch (e) {
      if (ask === asked) error = e instanceof Error ? e.message : String(e);
    } finally {
      if (ask === asked) building = false;
    }
  }

  // Another map, seed or number: built again.
  let lastAsk = "";
  $effect(() => {
    const k = `${chosen}|${seedText}|${reveal}|${gens ? "ok" : ""}`;
    if (!gens || !chosen || k === lastAsk) return;
    lastAsk = k;
    void build();
  });

  function newSeed() {
    seedText = String(1 + Math.floor(Math.random() * 2147483646));
  }

  const counts = $derived(new Map((preview?.counts ?? []).map((c) => [c.list, c.count])));
  const summary = $derived.by(() => {
    if (!preview) return "";
    const n = (k: string) => counts.get(k) ?? 0;
    const of = (k: string, one: string, many: string) => `${n(k)} ${n(k) === 1 ? one : many}`;
    const parts = [
      of("buildings", "building", "buildings"),
      of("road", "road", "roads"),
      of("forest", "tree", "trees"),
      of("rocks", "rock", "rocks"),
      of("placeables", "object", "objects"),
      of("deco", "small thing on the ground", "small things on the ground"),
    ];
    // A battle shows enemy soldiers, guns, vehicles, mines and crates once they are spotted.
    if (n("hidden") > 0) parts.push(`${of("hidden", "enemy, mine or crate", "enemies, mines or crates")} ${reveal ? "shown, though a battle hides them until spotted" : "hidden until spotted"}`);
    if (n("lootables") > 0) parts.push(of("lootables", "crate to loot", "crates to loot"));
    return `${Math.round(preview.end_line)} px to the battle's end; ${parts.join(", ")}. ${preview.draws.length} draws, built in ${took} ms.`;
  });
  const replaced = $derived((preview?.images ?? []).filter((i) => i.from !== "game").length);
  /** The mod's map type that built it in place of the game's map, by its name. */
  const builtAs = $derived.by(() => {
    const t = preview?.map_type;
    if (!t || isType) return "";
    const name = gens?.types.find((c) => c.generator.name === t)?.label ?? t;
    return ` Built as this mod's map type ${name}, which its [campaign] or [map] puts here.`;
  });
</script>

<section class="maps" aria-label="Maps">
  {#if gens?.why_not}
    <Callout tone="warn" title="The maps can't be built">{gens.why_not}</Callout>
  {/if}
  <div class="bar">
    <div class="pick">
      <Select label="Map" items={choices.map((c) => ({ value: keyOf(c.generator), label: c.label }))} bind:value={chosen} />
    </div>
    <div class="seed">
      <TextField label="Seed" type="number" bind:value={seedText} />
    </div>
    <Button size="sm" onclick={newSeed} disabled={building}>New seed</Button>
    <Button size="sm" variant="ghost" title="Read the mod's files and build the map again" onclick={() => void build()} disabled={building}>Build again</Button>
    <div class="zoom"><Select label="Zoom" items={ZOOMS} bind:value={zoom} /></div>
    <Checkbox label="Screens" bind:checked={screens} />
    <span title="Draw the enemy soldiers, guns and vehicles, the mines and the crates a battle keeps hidden until they are spotted."><Checkbox label="Show hidden" bind:checked={reveal} /></span>
    {#if preview?.night}
      <span title="The night the game lays over this battle. Off: the map lit."><Checkbox label="Night" bind:checked={night} /></span>
    {/if}
  </div>

  {#if error}<Callout tone="danger" title="The map can't be built">{error}</Callout>{/if}
  {#if preview}
    <p class="facts qm-muted" aria-live="polite">{building ? "Building..." : summary}{builtAs}{replaced > 0 ? ` ${replaced} of its images are the mod's.` : ""}</p>
    {#each preview.errors as e, i (i)}<Callout tone="danger" title="The game's code stopped">{e}</Callout>{/each}
    <MapCanvas {preview} {pictures} {version} zoom={Number.parseFloat(zoom) || 0} {screens} {night} label={`${current?.label ?? "The map"}, seed ${seedText}, as the game draws it`} />
    <p class="small qm-muted">
      Built and drawn by the game's own code, with the mod's map types, map data and images: every image at the size and place the game shows it. The seed picks a map; the game's own battles draw their numbers from LOVE's random generator, so a battle is another of the maps the same code builds. Screens marks each 1280-pixel screen the game shows, and the battle's end.
    </p>
    {#if preview.warnings.length > 0}
      <details class="small">
        <summary>{preview.warnings.length} {preview.warnings.length === 1 ? "note" : "notes"} from the game's code and QuarterMaster as the map was built</summary>
        <ul class="plain" aria-label="What the game and QuarterMaster said">
          {#each preview.warnings as w, i (i)}<li><Badge tone="warn">Note</Badge> {w}</li>{/each}
        </ul>
      </details>
    {/if}
  {:else if building}
    <p class="qm-muted">Building the map...</p>
  {/if}

  {#if sketch}
    <h3 class="head">{sketch.name}: its plan</h3>
    <p class="small">
      {sketch.length} px long{#if sketch.start}, starts as the game's {sketch.start}{/if}{#if sketch.background}, background {sketch.background}{/if}{#if sketch.snow !== null}, {sketch.snow ? "snow" : "no snow"}{/if}.
      {#if sketch.dropped > 0}{sketch.dropped} of the buildings asked for do not fit with this seed.{/if}
    </p>
    {#if sketch.notes.length > 0}
      <ul class="plain small" aria-label="Checks">
        {#each sketch.notes as n, i (i)}<li><Badge tone={n.error ? "danger" : "warn"}>{n.error ? "Error" : "Check"}</Badge> {n.message}</li>{/each}
      </ul>
    {/if}
  {:else if gens && gens.types.length === 0}
    <p class="small qm-muted">
      This mod has no map types of its own. A map type is a kind of battle map built from the game's own pieces: add [map_types.&lt;name&gt;] to qm.toml, or
      <button type="button" class="link" onclick={() => engine.openTemplates("add")}>start from the map types example</button>.
    </p>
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

  .bar {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: var(--qm-space-2);
  }

  .head {
    margin: 0;
    font-size: var(--qm-text-14);
  }

  .pick {
    width: 18rem;
  }

  .seed {
    width: 9rem;
  }

  .zoom {
    width: 8rem;
    margin-left: auto;
  }

  .facts,
  .small {
    margin: 0;
    font-size: var(--qm-text-13);
  }

  .plain {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-1);
    margin: 0;
    padding: 0;
    list-style: none;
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
