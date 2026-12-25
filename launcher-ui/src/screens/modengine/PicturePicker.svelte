<script lang="ts" module>
  export interface PictureAsk {
    /** The value now: a file of the mod or one of the game's by name. */
    now: string;
    /** One of the game's goes in by its name; else a copy of it is put in the mod. */
    game: boolean;
    onpick: (value: string) => void;
  }
</script>

<script lang="ts">
  // The mod's pictures and the game's, to pick one by its look; or one from this computer.
  import { t } from "../../lib/i18n.svelte";
  import { call } from "../../lib/api";
  import { commands, type EngineImport, type SpriteItem } from "../../lib/bindings";
  import { onFileDrop, readPicked } from "../../lib/dragdrop";
  import { Button, Dialog } from "../../components/ui";
  import { engine } from "../../lib/stores/engine.svelte";
  import { pictures } from "../../lib/stores/pictures.svelte";
  import Picture from "./Picture.svelte";

  let { ask = $bindable(null) }: { ask: PictureAsk | null } = $props();

  /** Where a picture from outside goes. */
  const FOLDER = "images";
  const PAGE = 300;

  let from = $state<"mod" | "game">("mod");
  let find = $state("");
  let mine = $state.raw<SpriteItem[]>([]);
  let shown = $state(PAGE);
  let busy = $state(false);
  let input = $state<HTMLInputElement | null>(null);

  $effect(() => {
    if (!ask) return;
    find = "";
    pictures.readGame();
    const folder = engine.folder;
    if (!folder) return;
    call(commands.engineSpriteCatalog("workspace", folder))
      .then((c) => {
        mine = c.items;
        from = c.items.length > 0 ? "mod" : "game";
      })
      .catch(() => {});
    return onFileDrop((e) => {
      if (e.type === "drop") void bring(e.paths.filter((p) => /\.(png|jpe?g|bmp)$/i.test(p)).map((path) => ({ name: path.split(/[\\/]/).pop() ?? path, path, data: null })));
    });
  });

  const words = $derived(find.trim().toLowerCase().split(/\s+/).filter(Boolean));
  const items = $derived((from === "mod" ? mine : [...pictures.game.values()]).filter((i) => words.every((w) => i.sprite.path.toLowerCase().includes(w))));

  $effect(() => {
    void [from, find];
    shown = PAGE;
  });

  function done(value: string) {
    ask?.onpick(value);
    ask = null;
  }

  async function pick(i: SpriteItem) {
    if (i.sprite.source === "workspace") return done(i.sprite.path);
    if (ask?.game) return done(i.name);
    // The key takes files only: the game's picture comes along, to be painted over.
    const data = await call(commands.engineSpriteImage(i.sprite));
    await bring([{ name: i.sprite.path.split("/").pop() ?? i.name, path: null, data }]);
  }

  async function bring(files: EngineImport[]) {
    if (files.length === 0 || busy) return;
    busy = true;
    try {
      const made = await engine.importFiles(FOLDER, files);
      if (made[0]) done(made[0]);
    } catch {
      // call() reported it.
    } finally {
      busy = false;
    }
  }

</script>

<Dialog bind:open={() => ask !== null, (v) => !v && (ask = null)} title={t("modengine.pictures.pick")} size="xl">
  <div class="picker">
    <div class="tools">
      <div class="qm-segments" role="group" aria-label={t("modengine.pictures.from")}>
        <Button size="sm" variant="ghost" aria-pressed={from === "mod"} onclick={() => (from = "mod")}>{t("modengine.outline.in_this_mod")}</Button>
        <Button size="sm" variant="ghost" aria-pressed={from === "game"} onclick={() => (from = "game")}>{t("modengine.pictures.the_games")}</Button>
      </div>
      <input class="field" type="search" data-autofocus="" placeholder={t("modengine.outline.filter")} aria-label={t("modengine.outline.filter")} bind:value={find} />
      <Button size="sm" disabled={busy} aria-busy={busy} onclick={() => input?.click()}>{t("modengine.pictures.from_computer")}</Button>
      <input bind:this={input} hidden type="file" accept=".png,.jpg,.jpeg,.bmp" onchange={() => void readPicked(input).then(bring).catch(() => {})} />
    </div>
    {#if from === "game" && !ask?.game}<p class="note">{t("modengine.pictures.copied", { folder: FOLDER })}</p>{/if}
    <div class="grid">
      {#each items.slice(0, shown) as i (i.sprite.path)}
        <button type="button" class={{ now: ask?.now === i.sprite.path || ask?.now === i.name }} title={`${i.sprite.path}, ${i.width} x ${i.height}`} disabled={busy} onclick={() => void pick(i).catch(() => {})}>
          <span class="box"><Picture of={i.sprite} lazy /></span>
          <span class="name">{i.name}</span>
        </button>
      {:else}
        <p class="note">{from === "mod" && mine.length === 0 ? t("modengine.pictures.none_yet") : t("modengine.outline.nothing_found")}</p>
      {/each}
      {#if items.length > shown}<Button size="sm" onclick={() => (shown += PAGE)}>{t("modengine.pictures.more", { count: items.length - shown })}</Button>{/if}
    </div>
  </div>
  {#snippet footer()}
    <Button variant="ghost" onclick={() => (ask = null)}>{t("common.cancel")}</Button>
  {/snippet}
</Dialog>

<style>
  .picker {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-2);
    height: 100%;
    min-height: 0;
  }

  .tools {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--qm-space-2);
  }

  .field {
    flex: 1 1 10em;
    min-width: 0;
    height: calc(var(--qm-row-h) - 2px);
    padding: 0 var(--qm-space-2);
    border: 1px solid var(--qm-edge);
    border-radius: var(--qm-radius-sm);
    background: var(--qm-field);
    color: var(--qm-text);
    font: inherit;
  }

  .note {
    margin: 0;
    color: var(--qm-text-muted);
    font-size: var(--qm-text-13);
  }

  .grid {
    display: grid;
    flex: 1;
    grid-template-columns: repeat(auto-fill, minmax(8.5em, 1fr));
    align-content: start;
    gap: var(--qm-space-2);
    min-height: 0;
    padding: 2px;
    overflow: hidden auto;
  }

  .grid > button {
    display: grid;
    min-width: 0;
    grid-template-rows: 5.5em auto;
    gap: var(--qm-space-1);
    padding: var(--qm-space-1);
    border: 1px solid var(--qm-border);
    border-radius: var(--qm-radius-sm);
    background: none;
    font-size: var(--qm-text-12);
  }

  .grid > button:hover {
    background: var(--qm-hover);
  }

  .grid > button.now {
    border-color: var(--qm-text);
  }

  .box {
    display: block;
    min-height: 0;
    background: var(--qm-canvas);
  }

  .name {
    overflow: hidden;
    text-align: center;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .grid > .note {
    grid-column: 1 / -1;
  }
</style>
