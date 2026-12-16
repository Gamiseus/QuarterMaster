<script lang="ts">
  import { qm, t } from "../../../lib/i18n.svelte";
  import { Badge, Button, Callout, Checkbox, Select, TextField } from "../../../components/ui";
  import { call, errorText } from "../../../lib/api";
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

  const ZOOMS = $derived([
    { value: "0", label: t("modengine.maps_view.fit_height") },
    { value: "0.1", label: "10%" },
    { value: "0.25", label: "25%" },
    { value: "0.5", label: "50%" },
    { value: "1", label: "100%" },
  ]);

  const keyOf = (g: MapGenerator) => `${g.kind}:${g.name}`;
  const choices = $derived([...(gens?.types ?? []).map((c) => ({ ...c, label: t("modengine.maps_view.this_mod", { name: c.label }) })), ...(gens?.game ?? [])]);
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
      error = errorText(e);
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
    const started = performance.now();
    try {
      const seed = Number.parseInt(seedText, 10);
      const p = await call(commands.engineMapPreview(folder, { generator: c.generator, seed: Number.isFinite(seed) ? seed : 1, reveal }), {
        expect: ["not_found", "invalid_input", "internal"],
      });
      if (ask !== asked) return;
      took = Math.round(performance.now() - started);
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
      if (ask === asked) error = errorText(e);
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
    const parts = [
      t("modengine.maps_view.buildings", { count: n("buildings") }),
      t("modengine.maps_view.roads", { count: n("road") }),
      t("modengine.maps_view.trees", { count: n("forest") }),
      t("modengine.maps_view.rocks", { count: n("rocks") }),
      t("modengine.maps_view.objects", { count: n("placeables") }),
      t("modengine.maps_view.deco", { count: n("deco") }),
    ];
    // A battle shows enemy soldiers, guns, vehicles, mines and crates once they are spotted.
    if (n("hidden") > 0) parts.push(reveal ? t("modengine.maps_view.hidden_shown", { count: n("hidden") }) : t("modengine.maps_view.hidden", { count: n("hidden") }));
    if (n("lootables") > 0) parts.push(t("modengine.maps_view.loot", { count: n("lootables") }));
    return t("modengine.maps_view.summary", { px: Math.round(preview.end_line), parts: parts.join(", "), draws: preview.draws.length, ms: took });
  });
  const replaced = $derived((preview?.images ?? []).filter((i) => i.from !== "game").length);
  /** The mod's map type that built it in place of the game's map, by its name. */
  const builtAs = $derived.by(() => {
    const mt = preview?.map_type;
    if (!mt || isType) return "";
    const name = qm(gens?.types.find((c) => c.generator.name === mt)?.label) ?? mt;
    return " " + t("modengine.maps_view.built_as", { name });
  });
</script>

<section class="maps" aria-label={t("modengine.maps_view.maps")}>
  {#if gens?.why_not}
    <Callout tone="warn" title={t("modengine.maps_view.the_maps_can_t_be")}>{qm(gens.why_not)}</Callout>
  {/if}
  <div class="bar">
    <div class="pick">
      <Select label={t("modengine.maps_view.map")} items={choices.map((c) => ({ value: keyOf(c.generator), label: c.label }))} bind:value={chosen} />
    </div>
    <div class="seed">
      <TextField label={t("modengine.maps_view.seed")} type="number" bind:value={seedText} />
    </div>
    <Button size="sm" onclick={newSeed} disabled={building}>{t("modengine.maps_view.new_seed")}</Button>
    <Button size="sm" variant="ghost" title={t("modengine.maps_view.read_the_mod_s_files")} onclick={() => void build()} disabled={building}>{t("modengine.maps_view.build_again")}</Button>
    <div class="zoom"><Select label={t("modengine.maps_view.zoom")} items={ZOOMS} bind:value={zoom} /></div>
    <Checkbox label={t("modengine.maps_view.screens")} bind:checked={screens} />
    <span title={t("modengine.maps_view.draw_the_enemy_soldiers_guns")}><Checkbox label={t("modengine.maps_view.show_hidden")} bind:checked={reveal} /></span>
    {#if preview?.night}
      <span title={t("modengine.maps_view.the_night_the_game_lays")}><Checkbox label={t("modengine.maps_view.night")} bind:checked={night} /></span>
    {/if}
  </div>

  {#if error}<Callout tone="danger" title={t("modengine.maps_view.the_map_can_t_be")}>{error}</Callout>{/if}
  {#if preview}
    <p class="facts qm-muted" aria-live="polite">{building ? t("modengine.maps_view.building") : summary}{builtAs}{replaced > 0 ? " " + t("modengine.maps_view.replaced", { count: replaced }) : ""}</p>
    {#each preview.errors as e, i (i)}<Callout tone="danger" title={t("modengine.maps_view.the_game_s_code_stopped")}>{e}</Callout>{/each}
    <MapCanvas {preview} {pictures} {version} zoom={Number.parseFloat(zoom) || 0} {screens} {night} label={t("modengine.maps_view.canvas_label", { name: current?.label ?? t("modengine.maps_view.the_map"), seed: seedText })} />
    <p class="small qm-muted">
      {t("modengine.maps_view.built_and_drawn_by_the")}
    </p>
    {#if preview.warnings.length > 0}
      <details class="small">
        <summary>{t("modengine.maps_view.notes", { count: preview.warnings.length })}</summary>
        <ul class="plain" aria-label={t("modengine.maps_view.what_the_game_and_quartermaster")}>
          {#each preview.warnings as w, i (i)}<li><Badge tone="warn">{t("modengine.maps_view.note")}</Badge> {qm(w)}</li>{/each}
        </ul>
      </details>
    {/if}
  {:else if building}
    <p class="qm-muted">{t("modengine.maps_view.building_the_map")}</p>
  {/if}

  {#if sketch}
    <h3 class="head">{t("modengine.maps_view.plan", { name: sketch.name })}</h3>
    <p class="small">
      {[
        t("modengine.maps_view.px_long", { n: sketch.length }),
        ...(sketch.start ? [t("modengine.maps_view.starts_as", { name: sketch.start })] : []),
        ...(sketch.background ? [t("modengine.maps_view.background", { name: sketch.background })] : []),
        ...(sketch.snow !== null ? [sketch.snow ? t("modengine.maps_view.snow") : t("modengine.maps_view.no_snow")] : []),
      ].join(", ")}.
      {#if sketch.dropped > 0}{t("modengine.maps_view.dropped", { count: sketch.dropped })}{/if}
    </p>
    {#if sketch.notes.length > 0}
      <ul class="plain small" aria-label={t("modengine.maps_view.checks")}>
        {#each sketch.notes as n, i (i)}<li><Badge tone={n.error ? "danger" : "warn"}>{n.error ? t("modengine.common.error") : t("settings.appearance_card.sample_check")}</Badge> {qm(n.message)}</li>{/each}
      </ul>
    {/if}
  {:else if gens && gens.types.length === 0}
    <p class="small qm-muted">
      {t("modengine.maps_view.no_types")}
      <button type="button" class="link" onclick={() => engine.openTemplates("add")}>{t("modengine.maps_view.start_example")}</button>.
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
