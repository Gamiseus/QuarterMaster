<script lang="ts">
  import { qm, t } from "../../../lib/i18n.svelte";
  import { Button, Callout, Dialog, Select } from "../../../components/ui";
  import { words } from "../../../lib/engine/things";
  import MakerFoot from "./MakerFoot.svelte";
  import { call, errorText } from "../../../lib/api";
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
        .catch((e) => (error = errorText(e)));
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
      error = errorText(e);
    } finally {
      saving = false;
    }
  }
</script>

<Dialog bind:open title={t("modengine.crater_maker.make_crater")} description={t("modengine.crater_maker.a_crater_in_the_game")} size="lg">
  <div class="grid">
    <div class="fields">
      <Select label={t("modengine.crater_maker.crater")} items={(info?.craters ?? []).map((c) => ({ value: c.global, label: words(c.global) }))} bind:value={global} />
      {#if target}
        <span class="qm-muted small" role="note">
          {t("modengine.crater_maker.size_note", { name: target.global, what: target.what, w: target.item.width, h: target.item.height })}
        </span>
      {/if}
      <label class="field">
        <span>{t("modengine.crater_maker.spikes", { count: spikes })}</span>
        <input type="range" min="4" max="40" bind:value={spikes} aria-label={t("modengine.crater_maker.how_many_spikes")} />
      </label>
      <label class="field">
        <span>{t("modengine.crater_maker.spike_reach")}</span>
        <input type="range" min="0" max="100" bind:value={reach} aria-label={t("modengine.crater_maker.how_far_the_spikes_reach")} />
      </label>
      <label class="field">
        <span>{t("modengine.crater_maker.floor")}</span>
        <input type="range" min="0" max="100" bind:value={floor} aria-label={t("modengine.crater_maker.the_size_of_the_crater")} />
      </label>
      <label class="field">
        <span>{t("modengine.crater_maker.stones", { count: stones })}</span>
        <input type="range" min="0" max="60" bind:value={stones} aria-label={t("modengine.crater_maker.how_many_stones")} />
      </label>
      <label class="field">
        <span>{t("modengine.crater_maker.darkness")}</span>
        <input type="range" min="20" max="100" bind:value={darkness} aria-label={t("modengine.crater_maker.how_dark_the_splash_is")} />
      </label>
      <Select
        label={t("modengine.crater_maker.ink")}
        items={[
          { value: 0, label: t("common.none") },
          { value: 1, label: t("modengine.maker.pixels", { count: 1 }) },
          { value: 2, label: t("modengine.maker.pixels", { count: 2 }) },
        ]}
        bind:value={ink}
      />
      <div class="row">
        <Button size="sm" variant="ghost" onclick={() => (seed = seed + 1)} title={t("modengine.crater_maker.other_spikes_and_stones_with")}>{t("modengine.crater_maker.again")}</Button>
        <span class="qm-muted small">{t("modengine.common.try", { n: seed })}</span>
      </div>
      <label class="field">
        <span>{t("modengine.crater_maker.save_as")}</span>
        <input type="text" class="qm-field" bind:value={file} aria-label={t("modengine.crater_maker.crater_file")} spellcheck="false" />
        <span class="qm-muted small">{t("modengine.crater_maker.in_assets_sprites_with_the")}</span>
      </label>
    </div>
    <div class="previews">
      <figure class="preview" aria-label={t("modengine.crater_maker.your_crater")}>
        {#if crater}<img src={crater} alt={t("modengine.crater_maker.your_crater")} />{/if}
        <figcaption class="small">{t("modengine.crater_maker.yours")}</figcaption>
      </figure>
      <figure class="preview" aria-label={t("modengine.crater_maker.the_game_s_crater")}>
        {#if game}<img src={game} alt={t("modengine.common.games_image", { name: global })} />{/if}
        <figcaption class="small">{t("modengine.crater_maker.the_game_s")}</figcaption>
      </figure>
    </div>
  </div>
  {#if error}<Callout tone="danger">{error}</Callout>{/if}
  {#if saved}
    <p class="small" role="status">{qm(saved.message)}</p>
  {/if}
  {#snippet footer()}
    <MakerFoot files={[/\.png$/i.test(file.trim()) ? file : `${file.trim()}.png`]} label={t("modengine.crater_maker.save")} disabled={!crater || !file.trim()} {saving} saved={saved !== null} onsave={() => void save()} onclose={() => (open = false)} />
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
  .row {
    display: flex;
    align-items: center;
    gap: calc(var(--qm-text-13) * 0.6);
  }
  .previews {
    display: grid;
    gap: var(--qm-space-3);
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
    gap: calc(var(--qm-text-13) * 0.3);
    padding: calc(var(--qm-text-13) * 0.6);
    border-radius: var(--qm-radius-md, 6px);
    background: #6f6a4c;
  }
  /* Both at the same size, as the game shows them. */
  .preview img {
    width: 100%;
    height: calc(var(--qm-text-13) * 18.5);
    object-fit: contain;
  }
  .preview figcaption {
    color: #f2efe4;
  }
</style>
