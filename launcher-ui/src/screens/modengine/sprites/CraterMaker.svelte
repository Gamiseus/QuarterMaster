<script lang="ts">
  import { Button, Callout, Dialog, Select } from "../../../components/ui";
  import { call } from "../../../lib/api";
  import { commands, type CraterInfo, type CraterSaved } from "../../../lib/bindings";
  import { DEFAULT_CRATER, craterPath, drawCrater, planCrater } from "../../../lib/engine/crater";

  interface Props {
    open: boolean;
    folder: string;
  }

  let { open = $bindable(false), folder }: Props = $props();

  let info = $state<CraterInfo | null>(null);
  let global = $state("crater");
  let spikes = $state(DEFAULT_CRATER.spikes);
  let reach = $state(Math.round(DEFAULT_CRATER.reach * 100));
  let floor = $state(Math.round(DEFAULT_CRATER.floor * 100));
  let stones = $state(DEFAULT_CRATER.stones);
  let darkness = $state(75);
  let ink = $state(1);
  let seed = $state(1);
  let file = $state(craterPath("crater"));
  let crater = $state("");
  let game = $state("");
  let error = $state<string | null>(null);
  let saving = $state(false);
  let saved = $state<CraterSaved | null>(null);

  $effect(() => {
    if (!open) return;
    saved = null;
    error = null;
    if (!info) {
      call(commands.engineCraterInfo(), { expect: ["not_found"] })
        .then((i) => (info = i))
        .catch((e) => (error = e instanceof Error ? e.message : String(e)));
    }
  });

  const target = $derived(info?.craters.find((c) => c.global === global) ?? null);

  // Another crater picked: its file name, unless the name was changed by hand.
  let lastGlobal = "crater";
  $effect(() => {
    const g = global;
    if (file === craterPath(lastGlobal)) file = craterPath(g);
    lastGlobal = g;
  });

  // The game's picture, to compare.
  $effect(() => {
    const t = target;
    if (!open || !t) {
      game = "";
      return;
    }
    call(commands.engineSpriteImage(t.item.sprite), { expect: ["not_found", "invalid_input"] })
      .then((u) => (game = u))
      .catch(() => (game = ""));
  });

  // The crater, drawn again whenever a setting changes: twice the game's size.
  $effect(() => {
    const t = target;
    if (!open || !t) {
      crater = "";
      return;
    }
    const plan = planCrater(
      { width: t.item.width * 2, height: t.item.height * 2, spikes, reach: reach / 100, floor: floor / 100, stones },
      seed,
    );
    crater = drawCrater(plan, { darkness: darkness / 100, ink });
  });

  async function save() {
    saving = true;
    error = null;
    try {
      saved = await call(commands.engineCraterSave(folder, { path: file, image: crater, global }), { expect: ["invalid_input", "not_found"] });
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      saving = false;
    }
  }
</script>

<Dialog bind:open title="Make crater" description="A crater in the game's look: a dark splash thrown out in spikes, a lighter floor and scattered stones." size="lg">
  <div class="grid">
    <div class="fields">
      <Select label="Crater" items={(info?.craters ?? []).map((c) => ({ value: c.global, label: c.global }))} bind:value={global} />
      {#if target}
        <span class="qm-muted small" role="note">
          The game's {target.global}, {target.what}, is {target.item.width} x {target.item.height}. Yours is drawn at twice that and shown at the game's size.
        </span>
      {/if}
      <label class="field">
        <span>{spikes} spikes</span>
        <input type="range" min="4" max="40" bind:value={spikes} aria-label="How many spikes" />
      </label>
      <label class="field">
        <span>Spike reach</span>
        <input type="range" min="0" max="100" bind:value={reach} aria-label="How far the spikes reach" />
      </label>
      <label class="field">
        <span>Floor</span>
        <input type="range" min="0" max="100" bind:value={floor} aria-label="The size of the crater's floor" />
      </label>
      <label class="field">
        <span>{stones} stones</span>
        <input type="range" min="0" max="60" bind:value={stones} aria-label="How many stones" />
      </label>
      <label class="field">
        <span>Darkness</span>
        <input type="range" min="20" max="100" bind:value={darkness} aria-label="How dark the splash is" />
      </label>
      <Select
        label="Ink"
        items={[
          { value: 0, label: "None" },
          { value: 1, label: "1 pixel" },
          { value: 2, label: "2 pixels" },
        ]}
        bind:value={ink}
      />
      <div class="row">
        <Button size="sm" variant="ghost" onclick={() => (seed = seed + 1)} title="Other spikes and stones with the same settings.">Again</Button>
        <span class="qm-muted small">Try {seed}</span>
      </div>
      <label class="field">
        <span>Save as</span>
        <input type="text" bind:value={file} aria-label="Crater file" spellcheck="false" />
        <span class="qm-muted small">In assets/sprites with the game's name, it replaces the game's. A file of that name is replaced.</span>
      </label>
    </div>
    <div class="previews">
      <figure class="preview" aria-label="Your crater">
        {#if crater}<img src={crater} alt="Your crater" />{/if}
        <figcaption class="small">Yours</figcaption>
      </figure>
      <figure class="preview" aria-label="The game's crater">
        {#if game}<img src={game} alt={`The game's ${global}`} />{/if}
        <figcaption class="small">The game's</figcaption>
      </figure>
    </div>
  </div>
  {#if error}<Callout tone="danger">{error}</Callout>{/if}
  {#if saved}
    <p class="small" role="status">{saved.message}</p>
  {/if}
  {#snippet footer()}
    <Button variant="ghost" onclick={() => (open = false)}>{saved ? "Done" : "Cancel"}</Button>
    <Button variant="primary" disabled={!crater || saving || !file.trim()} aria-busy={saving} onclick={() => void save()}>
      {saving ? "Saving..." : "Save crater"}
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
  .row {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }
  .previews {
    display: grid;
    gap: var(--qm-space-3, 0.75rem);
  }
  /* The ground of an open field, as the craters lie on it in the game. */
  .previews {
    align-content: start;
  }
  .preview {
    margin: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 0.25rem;
    padding: 0.5rem;
    border-radius: var(--qm-radius-md, 6px);
    background: #6f6a4c;
  }
  /* Both at the same size, as the game shows them. */
  .preview img {
    width: 100%;
    height: 15rem;
    object-fit: contain;
  }
  .preview figcaption {
    color: #f2efe4;
  }
</style>
