<script lang="ts">
  import { Button, Callout, Dialog, Select } from "../../../components/ui";
  import { call } from "../../../lib/api";
  import { commands, type SpriteItem, type WreckInfo, type WreckSaved } from "../../../lib/bindings";
  import { vehicleOf } from "../../../lib/engine/debris";
  import { defaultWreckPath, drawWreck, planWreck, type TurretLies } from "../../../lib/engine/wreck";

  interface Props {
    open: boolean;
    folder: string;
    /** The body to wreck, as a data URL, and its name and path in the mod. */
    url: string | null;
    name: string;
    path: string | null;
    /** The game image it replaces (`shermanBody`), to guess the vehicle. */
    global: string | null;
  }

  let { open = $bindable(false), folder, url, name, path, global }: Props = $props();

  let info = $state<WreckInfo | null>(null);
  let vehicles = $state<string[]>([]);
  let tag = $state<string>("");
  /** "none", "game", or a path of the mod's images. */
  let turretFrom = $state<string>("game");
  let lies = $state<TurretLies>("on");
  let turn = $state(18);
  let soot = $state(50);
  let seed = $state(1);
  // As the game's wrecks: burnt and outlined.
  let burnt = $state(true);
  let ink = $state(1);
  let file = $state("");
  let mine = $state<SpriteItem[]>([]);
  let wreck = $state<string>("");
  let error = $state<string | null>(null);
  let saving = $state(false);
  let saved = $state<WreckSaved | null>(null);
  let body = $state<HTMLImageElement | null>(null);
  let turret = $state<HTMLImageElement | null>(null);

  // Opening: the vehicles with a wreck, the one this image is of, the mod's images, the file.
  $effect(() => {
    if (!open) return;
    saved = null;
    error = null;
    void start();
  });

  async function start() {
    try {
      const first = await call(commands.engineWreckInfo("sherman"), { expect: ["not_found"] });
      vehicles = first.vehicles;
      const guess = vehicleOf(global, first.vehicles) ?? first.vehicles[0] ?? "sherman";
      file = defaultWreckPath(path, guess);
      const cat = await call(commands.engineSpriteCatalog("workspace", folder), { expect: ["not_found"] });
      mine = cat.items.filter((i) => i.sprite.path !== path);
      await pick(guess);
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    }
  }

  async function pick(t: string) {
    tag = t;
    info = await call(commands.engineWreckInfo(t), { expect: ["not_found"] });
    // A turret of the mod's beside the body, else the game's.
    const near = mine.find((i) => /turret/i.test(i.name) && sameFolder(i.sprite.path, path));
    turretFrom = near ? near.sprite.path : info.turret ? "game" : "none";
  }

  function sameFolder(a: string, b: string | null): boolean {
    const dir = (p: string) => p.slice(0, Math.max(0, p.lastIndexOf("/")));
    return b !== null && dir(a) === dir(b);
  }

  // Another vehicle picked: its wreck.
  $effect(() => {
    const t = tag;
    if (!open || !t || info?.tag === t) return;
    void pick(t).catch((e) => (error = e instanceof Error ? e.message : String(e)));
  });

  function load(u: string | null, set: (img: HTMLImageElement | null) => void) {
    if (!u) {
      set(null);
      return;
    }
    const img = new Image();
    img.onload = () => set(img);
    img.src = u;
  }

  // The body, once per URL.
  $effect(() => {
    const u = url;
    load(u, (img) => (body = img));
  });

  // The turret: the game's, or one of the mod's images.
  $effect(() => {
    const from = turretFrom;
    const i = info;
    if (!open || !i || from === "none") {
      turret = null;
      return;
    }
    const ref = from === "game" ? i.turret?.sprite : { source: "workspace" as const, owner: folder, path: from };
    if (!ref) {
      turret = null;
      return;
    }
    void call(commands.engineSpriteImage(ref), { expect: ["not_found", "invalid_input"] })
      .then((u) => load(u, (img) => (turret = img)))
      .catch((e) => (error = e instanceof Error ? e.message : String(e)));
  });

  // The wreck, drawn again whenever a setting changes.
  $effect(() => {
    const b = body;
    const t = turret;
    const i = info;
    const finish = { burnt, ink, soot: soot / 100 };
    const s = seed;
    const how = lies;
    const deg = turn;
    const game = turretFrom === "game";
    if (!b || !i || !open) {
      wreck = "";
      return;
    }
    const plan = planWreck(
      { width: i.husk.width, height: i.husk.height },
      i.body ? { width: i.body.width, height: i.body.height } : null,
      { width: b.naturalWidth, height: b.naturalHeight },
      t ? { size: { width: t.naturalWidth, height: t.naturalHeight }, game } : null,
      how,
      deg,
      s,
    );
    wreck = drawWreck(b, t, plan, finish, s);
  });

  const turretItems = $derived([
    { value: "none", label: "None" },
    ...(info?.turret ? [{ value: "game", label: "The game's turret" }] : []),
    ...mine.map((i) => ({ value: i.sprite.path, label: i.sprite.path })),
  ]);

  async function save() {
    saving = true;
    error = null;
    try {
      saved = await call(commands.engineWreckSave(folder, { path: file, image: wreck, tag }), { expect: ["invalid_input", "not_found"] });
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      saving = false;
    }
  }
</script>

<Dialog bind:open title="Make wreck" description={`A burnt wreck drawn from ${name}, the size of the game's wreck for a vehicle: a start to draw over.`} size="lg">
  <div class="grid">
    <div class="fields">
      <Select label="Wreck of" items={vehicles.map((v) => ({ value: v, label: v }))} bind:value={tag} />
      {#if info}
        <span class="qm-muted small" role="note">
          The game's wreck is {info.husk.width} x {info.husk.height}{info.left !== `${info.tag}_husk` ? `, and it leaves ${info.left} for this vehicle; your wreck is shown in its place` : ""}.
        </span>
      {/if}
      <Select label="Turret" items={turretItems} bind:value={turretFrom} />
      {#if turretFrom !== "none"}
        <div class="seg" role="group" aria-label="Where the turret lies">
          <button type="button" aria-pressed={lies === "on"} onclick={() => (lies = "on")}>On the hull</button>
          <button type="button" aria-pressed={lies === "off"} onclick={() => (lies = "off")}>Blown off</button>
          <button type="button" aria-pressed={lies === "none"} onclick={() => (lies = "none")}>Gone</button>
        </div>
        <label class="field">
          <span>Turret turned {turn} degrees</span>
          <input type="range" min="-180" max="180" bind:value={turn} aria-label="How far the turret is turned" />
        </label>
      {/if}
      <label class="field">
        <span>Scorch marks</span>
        <input type="range" min="0" max="100" bind:value={soot} aria-label="How many scorch marks" />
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
      <div class="row">
        <Button size="sm" variant="ghost" onclick={() => (seed = seed + 1)} title="Other scorch marks and another fall of the turret.">Again</Button>
        <span class="qm-muted small">Try {seed}</span>
      </div>
      <label class="field">
        <span>Save as</span>
        <input type="text" bind:value={file} aria-label="Wreck file" spellcheck="false" />
        <span class="qm-muted small">A file of that name is replaced.</span>
      </label>
    </div>
    <div class="preview" aria-label="The wreck">
      {#if wreck}<img src={wreck} alt={`Wreck of the ${tag}`} />{/if}
    </div>
  </div>
  {#if error}<Callout tone="danger">{error}</Callout>{/if}
  {#if saved}
    <p class="small" role="status">{saved.message}</p>
  {/if}
  {#snippet footer()}
    <Button variant="ghost" onclick={() => (open = false)}>{saved ? "Done" : "Cancel"}</Button>
    <Button variant="primary" disabled={!wreck || saving || !file.trim()} aria-busy={saving} onclick={() => void save()}>
      {saving ? "Saving..." : "Save wreck"}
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
  .seg {
    display: flex;
    border: 1px solid var(--qm-border-strong);
    border-radius: var(--qm-radius-sm);
    overflow: hidden;
  }
  .seg button {
    flex: 1;
    padding: 2px var(--qm-space-2);
    border: 0;
    background: none;
    color: var(--qm-text-muted);
    font: inherit;
    font-size: var(--qm-text-12);
    cursor: pointer;
  }
  .seg button[aria-pressed="true"] {
    background: color-mix(in srgb, var(--qm-accent) 18%, transparent);
    color: var(--qm-text);
  }
  .preview {
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 0.5rem;
    min-height: 16rem;
    max-height: 28rem;
    overflow: auto;
    border-radius: var(--qm-radius-md, 6px);
    background: repeating-conic-gradient(var(--qm-surface-2, #2a2a2a) 0% 25%, var(--qm-surface-1, #1e1e1e) 0% 50%) 50% / 16px 16px;
  }
  /* The wreck filling the panel, pixels kept sharp. */
  .preview img {
    width: 100%;
    height: 24rem;
    object-fit: contain;
    image-rendering: pixelated;
  }
</style>
