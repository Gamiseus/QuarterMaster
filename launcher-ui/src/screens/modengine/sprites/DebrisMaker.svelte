<script lang="ts">
  import { Button, Callout, Dialog, Select } from "../../../components/ui";
  import { call } from "../../../lib/api";
  import { commands, type DebrisInfo, type DebrisSaved } from "../../../lib/bindings";
  import { cutPieces, defaultPrefix, pieceSizes, planPieces, solidOf, vehicleOf } from "../../../lib/engine/debris";

  interface Props {
    open: boolean;
    folder: string;
    /** The image to cut, as a data URL, and its name and path in the mod. */
    url: string | null;
    name: string;
    path: string | null;
    /** The game image it replaces (`shermanBody`), to guess the vehicle. */
    global: string | null;
  }

  let { open = $bindable(false), folder, url, name, path, global }: Props = $props();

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
      const guess = vehicleOf(global, first.vehicles) ?? first.vehicles[0] ?? "sherman";
      prefix = defaultPrefix(path, guess);
      await pick(guess);
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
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
    void pick(t).catch((e) => (error = e instanceof Error ? e.message : String(e)));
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
      saved = await call(commands.engineDebrisSave(folder, { prefix, pieces }), { expect: ["invalid_input", "not_found"] });
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      saving = false;
    }
  }
</script>

<Dialog bind:open title="Make debris" description={`Jagged pieces cut from ${name}, sized like the game's debris for a vehicle: a start to draw over.`} size="lg">
  <div class="grid">
    <div class="fields">
      <Select label="Sized like the debris of" items={vehicles.map((v) => ({ value: v, label: v }))} bind:value={tag} />
      <label class="field">
        <span>Pieces</span>
        <input type="number" min="1" max="40" bind:value={count} aria-label="How many pieces" />
        <span class="qm-muted small">The game has {info?.pieces.length ?? "?"} for this vehicle; fewer are spread over them.</span>
      </label>
      <label class="field">
        <span>Jagged edges</span>
        <input type="range" min="0" max="100" bind:value={roughness} aria-label="How jagged the edges are" />
      </label>
      <label class="check">
        <input type="checkbox" bind:checked={burnt} aria-label="Burnt" />
        <span>Burnt</span>
        <span class="qm-muted small">Darker, scorched toward the middle.</span>
      </label>
      <Select
        label="Ink"
        items={[
          { value: 0, label: "None" },
          { value: 1, label: "1 pixel" },
          { value: 2, label: "2 pixels" },
          { value: 3, label: "3 pixels" },
        ]}
        bind:value={ink}
      />
      <span class="qm-muted small">A dark outline, as the game's debris has.</span>
      <div class="row">
        <Button size="sm" variant="ghost" onclick={() => (seed = seed + 1)} title="Other spots and outlines.">Cut again</Button>
        <span class="qm-muted small">Cut {seed}</span>
      </div>
      <label class="field">
        <span>Save as</span>
        <input type="text" bind:value={prefix} aria-label="File name before the number" spellcheck="false" />
        <span class="qm-muted small">{prefix}1.png, {prefix}2.png ... (files of those names are replaced)</span>
      </label>
    </div>
    <div class="pieces" aria-label="The pieces" role="list">
      {#each pieces as p, i (i)}
        <img src={p} alt={`Piece ${i + 1}`} role="listitem" />
      {/each}
    </div>
  </div>
  {#if error}<Callout tone="danger">{error}</Callout>{/if}
  {#if saved}
    <p class="small" role="status">{saved.message}</p>
  {/if}
  {#snippet footer()}
    <Button variant="ghost" onclick={() => (open = false)}>{saved ? "Done" : "Cancel"}</Button>
    <Button variant="primary" disabled={pieces.length === 0 || saving || !prefix.trim()} aria-busy={saving} onclick={() => void save()}>
      {saving ? "Saving..." : `Save ${pieces.length} pieces`}
    </Button>
  {/snippet}
</Dialog>

<style>
  .grid {
    display: grid;
    grid-template-columns: minmax(14rem, 18rem) 1fr;
    gap: var(--qm-space-4, 1rem);
  }
  .fields {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-3, 0.75rem);
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
  }
  .check {
    display: grid;
    grid-template-columns: auto 1fr;
    align-items: center;
    column-gap: 0.5rem;
  }
  .check .small {
    grid-column: 2;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }
  .pieces {
    display: flex;
    flex-wrap: wrap;
    align-content: flex-start;
    gap: 0.5rem;
    padding: 0.5rem;
    min-height: 12rem;
    max-height: 26rem;
    overflow: auto;
    border-radius: var(--qm-radius-md, 6px);
    background: repeating-conic-gradient(var(--qm-surface-2, #2a2a2a) 0% 25%, var(--qm-surface-1, #1e1e1e) 0% 50%) 50% / 16px 16px;
  }
  /* Each piece in a tile, small ones shown bigger (pixels kept sharp). */
  .pieces img {
    width: 5rem;
    height: 5rem;
    object-fit: contain;
    image-rendering: pixelated;
  }
</style>
