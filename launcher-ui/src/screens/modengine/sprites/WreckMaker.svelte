<script lang="ts">
  import { qm, t } from "../../../lib/i18n.svelte";
  import { Button, Callout, Dialog, Select } from "../../../components/ui";
  import { call, errorText } from "../../../lib/api";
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
    /** The game global it is shown as (`shermanBody`), to guess the vehicle. */
    global: string | null;
    /** "qm" for an image under assets/ in place of the game's own; null for a new image. */
    target: string | null;
  }

  let { open = $bindable(false), folder, url, name, path, global, target }: Props = $props();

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
      const cat = await call(commands.engineSpriteCatalog("workspace", folder), { expect: ["not_found"] });
      mine = cat.items.filter((i) => i.sprite.path !== path);
      await pick(guess);
      // Its own wreck only: replacing one other vehicles leave changes theirs too.
      file = defaultWreckPath(path, guess, target, info?.left === `${guess}_husk` ? info.husk.sprite.path : null);
    } catch (e) {
      error = errorText(e);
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
    void pick(t).catch((e) => (error = errorText(e)));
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
      .catch((e) => (error = errorText(e)));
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
    { value: "none", label: t("common.none") },
    ...(info?.turret ? [{ value: "game", label: t("modengine.wreck_maker.game_turret") }] : []),
    ...mine.map((i) => ({ value: i.sprite.path, label: i.sprite.path })),
  ]);

  async function save() {
    saving = true;
    error = null;
    try {
      saved = await call(commands.engineWreckSave(folder, { path: file, image: wreck, tag }), { expect: ["invalid_input", "not_found"] });
    } catch (e) {
      error = errorText(e);
    } finally {
      saving = false;
    }
  }
</script>

<Dialog bind:open title={t("modengine.wreck_maker.make_wreck")} description={t("modengine.wreck_maker.intro", { name })} size="lg">
  <div class="grid">
    <div class="fields">
      <Select label={t("modengine.wreck_maker.wreck_of")} items={vehicles.map((v) => ({ value: v, label: v }))} bind:value={tag} />
      {#if info}
        <span class="qm-muted small" role="note">
          {info.left !== `${info.tag}_husk`
            ? t("modengine.wreck_maker.size_left", { w: info.husk.width, h: info.husk.height, left: info.left })
            : t("modengine.wreck_maker.size", { w: info.husk.width, h: info.husk.height })}
        </span>
      {/if}
      <Select label={t("modengine.wreck_maker.turret")} items={turretItems} bind:value={turretFrom} />
      {#if turretFrom !== "none"}
        <div class="seg" role="group" aria-label={t("modengine.wreck_maker.where_the_turret_lies")}>
          <button type="button" aria-pressed={lies === "on"} onclick={() => (lies = "on")}>{t("modengine.wreck_maker.on_the_hull")}</button>
          <button type="button" aria-pressed={lies === "off"} onclick={() => (lies = "off")}>{t("modengine.wreck_maker.blown_off")}</button>
          <button type="button" aria-pressed={lies === "none"} onclick={() => (lies = "none")}>{t("modengine.wreck_maker.gone")}</button>
        </div>
        <label class="field">
          <span>{t("modengine.wreck_maker.turned", { n: turn })}</span>
          <input type="range" min="-180" max="180" bind:value={turn} aria-label={t("modengine.wreck_maker.how_far_the_turret_is")} />
        </label>
      {/if}
      <label class="field">
        <span>{t("modengine.wreck_maker.scorch_marks")}</span>
        <input type="range" min="0" max="100" bind:value={soot} aria-label={t("modengine.wreck_maker.how_many_scorch_marks")} />
      </label>
      <label class="check">
        <input type="checkbox" bind:checked={burnt} aria-label={t("modengine.wreck_maker.burnt")} />
        <span>{t("modengine.wreck_maker.burnt")}</span>
        <span class="qm-muted small">{t("modengine.wreck_maker.darker_scorched_toward_the_middle")}</span>
      </label>
      <Select
        label={t("modengine.wreck_maker.ink")}
        items={[
          { value: 0, label: t("common.none") },
          { value: 1, label: "1 pixel" },
          { value: 2, label: "2 pixels" },
          { value: 3, label: "3 pixels" },
        ]}
        bind:value={ink}
      />
      <div class="row">
        <Button size="sm" variant="ghost" onclick={() => (seed = seed + 1)} title={t("modengine.wreck_maker.other_scorch_marks_and_another")}>{t("modengine.wreck_maker.again")}</Button>
        <span class="qm-muted small">{t("modengine.common.try", { n: seed })}</span>
      </div>
      <label class="field">
        <span>{t("modengine.wreck_maker.save_as")}</span>
        <input type="text" bind:value={file} aria-label={t("modengine.wreck_maker.wreck_file")} spellcheck="false" />
        <span class="qm-muted small">{t("modengine.wreck_maker.a_file_of_that_name")}</span>
      </label>
    </div>
    <div class="preview" aria-label={t("modengine.wreck_maker.the_wreck")}>
      {#if wreck}<img src={wreck} alt={t("modengine.wreck_maker.wreck_of_tag", { tag })} />{/if}
    </div>
  </div>
  {#if error}<Callout tone="danger">{error}</Callout>{/if}
  {#if saved}
    <p class="small" role="status">{qm(saved.message)}</p>
  {/if}
  {#snippet footer()}
    <Button variant="ghost" onclick={() => (open = false)}>{saved ? t("common.done") : t("common.cancel")}</Button>
    <Button variant="primary" disabled={!wreck || saving || !file.trim()} aria-busy={saving} onclick={() => void save()}>
      {saving ? t("common.saving") : t("modengine.wreck_maker.save")}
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
