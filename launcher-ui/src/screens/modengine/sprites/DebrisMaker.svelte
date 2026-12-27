<script lang="ts">
  import { qm, t } from "../../../lib/i18n.svelte";
  import { Button, Callout, Dialog, Select } from "../../../components/ui";
  import { words } from "../../../lib/engine/things";
  import MakerFoot from "./MakerFoot.svelte";
  import { call, errorText } from "../../../lib/api";
  import { commands, type DebrisInfo, type DebrisSaved } from "../../../lib/bindings";
  import { cutPieces, defaultPrefix, pieceSizes, planPieces, solidOf, vehicleOf } from "../../../lib/engine/debris";

  interface Props {
    open: boolean;
    folder: string;
    /** The image to cut, as a data URL, and its name and path in the mod. */
    url: string | null;
    name: string;
    path: string | null;
    /** The game global it is shown as (`shermanBody`), to guess the vehicle. */
    global: string | null;
    /** "qm" for an image under assets/ in place of the game's own; null for a new image. */
    target: string | null;
  }

  let { open = $bindable(false), folder, url, name, path, global, target }: Props = $props();

  let info = $state<DebrisInfo | null>(null);
  let vehicles = $state<string[]>([]);
  let tag = $state<string>("");
  let count = $state(13);
  let roughness = $state(60);
  let seed = $state(1);
  // As the game's debris: burnt and outlined.
  let burnt = $state(true);
  let ink = $state(1);
  let prefix = $state("");
  let pieces = $state<string[]>([]);
  let error = $state<string | null>(null);
  let saving = $state(false);
  let saved = $state<DebrisSaved | null>(null);
  let image = $state<HTMLImageElement | null>(null);

  // Opening: the vehicles with debris, the one this image is of, the file name.
  $effect(() => {
    if (!open) return;
    saved = null;
    error = null;
    void start();
  });

  async function start() {
    try {
      const first = await call(commands.engineDebrisInfo("sherman"), { expect: ["not_found"] });
      vehicles = first.vehicles;
      const guess = vehicleOf(global, first.vehicles) ?? vehicleOf(name, first.vehicles) ?? first.vehicles[0] ?? "sherman";
      await pick(guess);
      prefix = defaultPrefix(path, guess, target, info?.files);
    } catch (e) {
      error = errorText(e);
    }
  }

  async function pick(t: string) {
    tag = t;
    info = await call(commands.engineDebrisInfo(t), { expect: ["not_found"] });
    count = info.pieces.length;
  }

  // Another vehicle picked: its debris.
  $effect(() => {
    const t = tag;
    if (!open || !t || info?.tag === t) return;
    void pick(t).catch((e) => (error = errorText(e)));
  });

  // The image, once per URL.
  $effect(() => {
    const u = url;
    if (!u) {
      image = null;
      return;
    }
    const img = new Image();
    img.onload = () => (image = img);
    img.src = u;
  });

  // The pieces, cut again whenever a setting changes.
  $effect(() => {
    const img = image;
    const i = info;
    const n = Math.max(1, Math.min(40, Math.round(count)));
    const r = roughness / 100;
    const s = seed;
    const finish = { burnt, ink };
    if (!img || !i || !open) {
      pieces = [];
      return;
    }
    const source = { width: img.naturalWidth, height: img.naturalHeight };
    const sizes = pieceSizes(i.pieces, i.body ?? null, source, n);
    const plans = planPieces(sizes, source, r, s, solidOf(img, source.width, source.height));
    pieces = cutPieces(img, plans, finish);
  });

  async function save() {
    saving = true;
    error = null;
    try {
      saved = await call(commands.engineDebrisSave(folder, { prefix, pieces, tag }), { expect: ["invalid_input", "not_found"] });
    } catch (e) {
      error = errorText(e);
    } finally {
      saving = false;
    }
  }
</script>

<Dialog bind:open title={t("modengine.debris_maker.make_debris")} description={t("modengine.debris_maker.intro", { name })} size="lg">
  <div class="grid">
    <div class="fields">
      <Select label={t("modengine.debris_maker.sized_like_the_debris_of")} items={vehicles.map((v) => ({ value: v, label: words(v) }))} bind:value={tag} />
      <label class="field">
        <span>{t("modengine.debris_maker.pieces")}</span>
        <input type="number" class="qm-field" min="1" max="40" bind:value={count} aria-label={t("modengine.debris_maker.how_many_pieces")} />
        <span class="qm-muted small">{t("modengine.debris_maker.game_has", { count: info?.pieces.length ?? "?" })}</span>
      </label>
      <label class="field">
        <span>{t("modengine.debris_maker.jagged_edges")}</span>
        <input type="range" min="0" max="100" bind:value={roughness} aria-label={t("modengine.debris_maker.how_jagged_the_edges_are")} />
      </label>
      <label class="check">
        <input type="checkbox" class="qm-check" bind:checked={burnt} aria-label={t("modengine.debris_maker.burnt")} />
        <span>{t("modengine.debris_maker.burnt")}</span>
        <span class="qm-muted small">{t("modengine.debris_maker.darker_scorched_toward_the_middle")}</span>
      </label>
      <Select
        label={t("modengine.debris_maker.ink")}
        items={[
          { value: 0, label: t("common.none") },
          { value: 1, label: t("modengine.maker.pixels", { count: 1 }) },
          { value: 2, label: t("modengine.maker.pixels", { count: 2 }) },
          { value: 3, label: t("modengine.maker.pixels", { count: 3 }) },
        ]}
        bind:value={ink}
      />
      <span class="qm-muted small">{t("modengine.debris_maker.a_dark_outline_as_the")}</span>
      <div class="row">
        <Button size="sm" variant="ghost" onclick={() => (seed = seed + 1)} title={t("modengine.debris_maker.other_spots_and_outlines")}>{t("modengine.debris_maker.cut_again")}</Button>
        <span class="qm-muted small">{t("modengine.debris_maker.cut", { n: seed })}</span>
      </div>
      <label class="field">
        <span>{t("modengine.debris_maker.save_as")}</span>
        <input type="text" class="qm-field" bind:value={prefix} aria-label={t("modengine.debris_maker.file_name_before_the_number")} spellcheck="false" />
        <span class="qm-muted small">{t("modengine.debris_maker.files", { prefix })}</span>
      </label>
    </div>
    <div class="pieces" aria-label={t("modengine.debris_maker.the_pieces")} role="list">
      {#each pieces as p, i (i)}
        <img src={p} alt={t("modengine.debris_maker.piece", { n: i + 1 })} role="listitem" />
      {/each}
    </div>
  </div>
  {#if error}<Callout tone="danger">{error}</Callout>{/if}
  {#if saved}
    <p class="small" role="status">{qm(saved.message)}</p>
  {/if}
  {#snippet footer()}
    <MakerFoot files={pieces.map((_, i) => `${prefix.trim()}${i + 1}.png`)} label={t("modengine.debris_maker.save", { count: pieces.length })} disabled={pieces.length === 0 || !prefix.trim()} {saving} saved={saved !== null} onsave={() => void save()} onclose={() => (open = false)} />
  {/snippet}
</Dialog>

<style>
  .grid {
    display: grid;
    grid-template-columns: minmax(calc(var(--qm-text-13) * 17.2), calc(var(--qm-text-13) * 22.2)) 1fr;
    gap: var(--qm-space-4);
  }
  .fields {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-3);
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: calc(var(--qm-text-13) * 0.3);
    font-size: var(--qm-text-13);
  }
  .check {
    display: grid;
    grid-template-columns: auto 1fr;
    align-items: center;
    column-gap: calc(var(--qm-text-13) * 0.6);
  }
  .check .small {
    grid-column: 2;
  }
  .row {
    display: flex;
    align-items: center;
    gap: calc(var(--qm-text-13) * 0.6);
  }
  .pieces {
    display: flex;
    flex-wrap: wrap;
    align-content: flex-start;
    gap: calc(var(--qm-text-13) * 0.6);
    padding: calc(var(--qm-text-13) * 0.6);
    min-height: calc(var(--qm-text-13) * 14.8);
    max-height: calc(var(--qm-text-13) * 32);
    overflow: auto;
    border-radius: var(--qm-radius-md, 6px);
    background: repeating-conic-gradient(var(--qm-raised) 0% 25%, var(--qm-canvas) 0% 50%) 50% / 16px 16px;
  }
  /* Each piece in a tile, small ones shown bigger (pixels kept sharp). */
  .pieces img {
    width: calc(var(--qm-text-13) * 6.2);
    height: calc(var(--qm-text-13) * 6.2);
    object-fit: contain;
    image-rendering: pixelated;
  }
</style>
