<script lang="ts">
  import { qm, t } from "../../../lib/i18n.svelte";
  import { untrack } from "svelte";
  import { Button, Callout, Dialog, EmptyState, Menu, Select, Switch } from "../../../components/ui";
  import type { SpriteItem, SpritePlace } from "../../../lib/bindings";
  import { centredOn, fmt, normalTurn, sizedAround, wholeBox } from "../../../lib/engine/sprites";
  import { refKey, sprites } from "../../../lib/stores/sprites.svelte";
  import CraterMaker from "./CraterMaker.svelte";
  import DebrisMaker from "./DebrisMaker.svelte";
  import WreckMaker from "./WreckMaker.svelte";
  import LayerCard from "./LayerCard.svelte";
  import SpriteCanvas from "./SpriteCanvas.svelte";
  import SpritePicker from "./SpritePicker.svelte";
  import Dock from "../Dock.svelte";
  import PanelSection from "../PanelSection.svelte";
  import SaveBar from "../SaveBar.svelte";
  import ToolHelp from "../ToolHelp.svelte";
  import ViewMenu from "../ViewMenu.svelte";
  import ZoomBar from "../ZoomBar.svelte";
  import { IconChevronDown } from "../../../components/icons";
  import { engine } from "../../../lib/stores/engine.svelte";

  interface Props {
    folder: string;
  }

  let { folder }: Props = $props();

  let canvas = $state<SpriteCanvas | null>(null);
  let zoom = $state(1);
  let picking = $state<"mine" | "other" | null>(null);
  let mineSet = $state<SpriteItem[]>([]);
  let otherSet = $state<SpriteItem[]>([]);
  /** Why Match the drawing could not line it up, until the place changes. */
  let matchNote = $state<string | null>(null);
  let matching = $state(false);
  /** Set while the "save first?" question waits. */
  let asking = $state<{ resolve: (go: boolean) => void } | null>(null);
  /** The debris maker is open. */
  let debris = $state(false);
  let wrecking = $state(false);
  let cratering = $state(false);

  $effect(() => {
    const f = folder;
    sprites.load(f).catch(() => {});
  });

  // An image opened from the Files view.
  $effect(() => {
    const path = sprites.request;
    if (!path || sprites.folder !== folder || sprites.shelves.length === 0) return;
    untrack(() => {
      sprites.request = null;
      void pickMine(path);
    });
  });

  $effect(() => {
    const layer = sprites.mine;
    void sprites.catalogs;
    sprites.setFor(layer).then((s) => (mineSet = s));
  });
  $effect(() => {
    const layer = sprites.other;
    void sprites.catalogs;
    sprites.setFor(layer).then((s) => (otherSet = s));
  });

  // A note about the last Match the drawing goes when the place changes.
  $effect(() => {
    void sprites.place;
    untrack(() => (matchNote = null));
  });

  const use = $derived(sprites.use);
  const place = $derived(sprites.place);
  const box = $derived(sprites.box);
  /** The comparison is something other than the game's image this use replaces. */
  const notTheGames = $derived(
    !!use?.original && (!sprites.other || refKey(sprites.other.item.sprite) !== refKey(use.original.sprite)),
  );
  const target = $derived(use ? (use.target === "qm" ? "qm.toml" : "faction.toml") : null);

  /** Saves the place, after the files with unsaved edits: it goes into one of them. */
  async function save(): Promise<boolean> {
    await engine.saveAll();
    return !sprites.dirty;
  }

  /** Unsaved changes to the place are settled before another image or use replaces them. */
  function settle(): Promise<boolean> {
    if (!sprites.dirty) return Promise.resolve(true);
    asking?.resolve(false);
    return new Promise((resolve) => {
      asking = {
        resolve: (go) => {
          asking = null;
          resolve(go);
        },
      };
    });
  }

  async function pickMine(path: string) {
    if (!(await settle())) return;
    await sprites.pickMine(path).catch(() => {});
  }

  async function stepMine(item: SpriteItem) {
    await pickMine(item.sprite.path);
  }

  async function chooseUse(i: number) {
    if (i === sprites.useIndex || !(await settle())) return;
    await sprites.chooseUse(i);
  }

  function fromLabel(item: SpriteItem): string {
    const s = item.sprite;
    if (s.source === "game") return t("modengine.sprite_view.the_game");
    if (s.source === "workspace" && s.owner === folder) return t("modengine.sprite_view.this_mod");
    return sprites.shelves.find((x) => x.source === s.source && x.owner === s.owner)?.label ?? s.owner;
  }

  // ---- The place, from the numbers and buttons ----

  function set(p: SpritePlace) {
    sprites.setPlace(p);
  }

  /** A typed number, or null (and the box shows the place again) when it is not one. */
  function num(input: HTMLInputElement, now: number): number | null {
    const v = input.value;
    const n = Number(v);
    if (v.trim() === "" || !Number.isFinite(n)) {
      input.value = fmt(now);
      return null;
    }
    return n;
  }

  function setX(input: HTMLInputElement) {
    if (!place) return;
    const n = num(input, place.x);
    if (n !== null) set({ ...place, x: n });
  }
  function setY(input: HTMLInputElement) {
    if (!place) return;
    const n = num(input, place.y);
    if (n !== null) set({ ...place, y: n });
  }
  function setW(input: HTMLInputElement) {
    if (!place) return;
    const n = num(input, place.width);
    if (n === null) return;
    if (n <= 0) {
      input.value = fmt(place.width);
      return;
    }
    const h = sprites.keepShape ? (n * place.height) / place.width : place.height;
    set(sizedAround(place, { w: n, h: Math.max(0.1, Math.round(h * 100) / 100) }));
  }
  function setH(input: HTMLInputElement) {
    if (!place) return;
    const n = num(input, place.height);
    if (n === null) return;
    if (n <= 0) {
      input.value = fmt(place.height);
      return;
    }
    const w = sprites.keepShape ? (n * place.width) / place.height : place.width;
    set(sizedAround(place, { w: Math.max(0.1, Math.round(w * 100) / 100), h: n }));
  }
  function setTurn(input: HTMLInputElement) {
    if (!place) return;
    const n = num(input, place.rotate);
    if (n !== null) set({ ...place, rotate: normalTurn(n) });
  }

  /** Sizes and moves your sprite so its drawn part covers the comparison's. */
  async function matchDrawing() {
    matching = true;
    try {
      const why = await sprites.matchDrawn();
      matchNote = why;
    } finally {
      matching = false;
    }
  }
  /** Your image takes the comparison's size and spot. */
  function fitToIt() {
    const r = sprites.otherRect;
    if (place && r) set({ ...place, x: r.x, y: r.y, width: r.w, height: r.h, rotate: 0 });
  }
  /** Your image's middle on the comparison's middle (the box's middle without one). */
  function centreOnIt() {
    const r = sprites.otherRect;
    const at = r ? { x: r.x + r.w / 2, y: r.y + r.h / 2 } : box ? { x: box.w / 2, y: box.h / 2 } : null;
    if (place && at) set(centredOn(place, at));
  }
  /** Your file at its own size in the game, its middle kept: its pixels over the scale it is drawn at. */
  function actualSize() {
    const s = sprites.mine?.size;
    const k = sprites.fileScale;
    if (place && s) set(sizedAround(place, { w: Math.round((s.w / k) * 100) / 100, h: Math.round((s.h / k) * 100) / 100 }));
  }
  function resetPlace() {
    if (box) set(wholeBox(box));
  }
  async function copyToSet() {
    matching = true;
    try {
      matchNote = (await sprites.copyToSet(mineSet)) ? null : t("modengine.sprite_view.set_none");
    } catch {
      // call() reported it.
    } finally {
      matching = false;
    }
  }

  const useItems = $derived(
    (sprites.uses?.uses ?? []).map((u, i) => ({
      value: i,
      label: t(u.original ? "modengine.sprite_view.use_label" : "modengine.sprite_view.use_label_new", { name: u.global, file: u.target === "qm" ? "qm.toml" : "faction.toml" }),
    })),
  );
  const scaleItems = $derived([
    { value: 1, label: t("modengine.sprite_view.zoom_game_size") },
    { value: 2, label: t("modengine.sprite_view.n_game_size", { n: 2 }) },
    { value: 3, label: t("modengine.sprite_view.n_game_size", { n: 3 }) },
    { value: 4, label: t("modengine.sprite_view.n_game_size", { n: 4 }) },
  ]);
</script>

{#snippet panel()}
  <div class="qm-panel-body">
    <LayerCard
      id="sprites.mine"
      title={t("modengine.sprite_view.your_sprite")}
      who={t("modengine.unsaved_dialog.your_sprite")}
      layer={sprites.mine}
      from={t("modengine.sprite_view.this_mod")}
      set={mineSet}
      pickLabel={t("modengine.sprite_view.pick_another")}
      onpick={() => (picking = "mine")}
      onstep={stepMine}
    >
      {#snippet extra()}
        <div class="scale">
          <Select label={t("modengine.sprite_view.drawn_at")} items={scaleItems} bind:value={sprites.fileScale} />
        </div>
        {#if useItems.length > 1}
          <Select label={t("modengine.sprite_view.shown_in_game_as")} items={useItems} bind:value={() => sprites.useIndex, (v) => v !== undefined && void chooseUse(v)} />
        {:else if use}
          <p>
            {t("modengine.sprite_view.shown_as")} <code>{use.global}</code>{use.original ? t("modengine.sprite_view.in_place") : t("modengine.sprite_view.new_image")}
          </p>
        {/if}
        {#if use?.size_rule}<p class="qm-muted">{t("modengine.sprite_view.size_rule", { rule: qm(use.size_rule) })}</p>{/if}
        {#if sprites.uses?.note}<Callout tone="info">{qm(sprites.uses.note)}</Callout>{/if}
      {/snippet}
    </LayerCard>

    <LayerCard
      id="sprites.other"
      title={t("modengine.sprite_view.compare_with")}
      who={t("modengine.sprite_view.the_comparison")}
      layer={sprites.other}
      from={sprites.other ? fromLabel(sprites.other.item) : ""}
      set={otherSet}
      pickLabel={sprites.other ? t("modengine.sprite_view.pick_another") : t("modengine.sprite_view.pick_image")}
      onpick={() => (picking = "other")}
      onstep={(item) => void sprites.pickOther(item)}
    >
      {#snippet extra()}
        <Switch label={t("modengine.sprite_view.on_top")} bind:checked={sprites.otherOnTop} />
        {#if notTheGames}
          <Button size="sm" variant="ghost" title={t("modengine.sprite_view.compare_with_the_game_s")} onclick={() => void sprites.compareWithGame()}>{t("modengine.sprite_view.the_game_s_image")}</Button>
        {/if}
      {/snippet}
    </LayerCard>

    {#if place}
      <PanelSection id="sprites.place" title={t("modengine.sprite_view.place")}>
        <div class="qm-nums pairs">
          <label title={t("modengine.sprite_view.how_far_right_your_sprite")}><span>X</span><input class="qm-field" type="number" step="1" value={fmt(place.x)} onchange={(e) => setX(e.currentTarget)} aria-label={t("modengine.sprite_view.move_right")} /></label>
          <label title={t("modengine.sprite_view.how_far_down_your_sprite")}><span>Y</span><input class="qm-field" type="number" step="1" value={fmt(place.y)} onchange={(e) => setY(e.currentTarget)} aria-label={t("modengine.sprite_view.move_down")} /></label>
          <label title={t("modengine.sprite_view.the_width_your_sprite_is")}><span>W</span><input class="qm-field" type="number" step="1" min="0.1" value={fmt(place.width)} onchange={(e) => setW(e.currentTarget)} aria-label={t("modengine.sprite_view.width")} /></label>
          <label title={t("modengine.sprite_view.the_height_your_sprite_is")}><span>H</span><input class="qm-field" type="number" step="1" min="0.1" value={fmt(place.height)} onchange={(e) => setH(e.currentTarget)} aria-label={t("modengine.sprite_view.height")} /></label>
          <label title={t("modengine.sprite_view.degrees_clockwise_about_its_middle")}><span>{t("modengine.sprite_view.turn")}</span><input class="qm-field" type="number" step="1" value={fmt(place.rotate)} onchange={(e) => setTurn(e.currentTarget)} aria-label={t("modengine.sprite_view.turn_in_degrees")} /></label>
        </div>
        <div class="row">
          <Switch label={t("modengine.sprite_view.keep_shape")} bind:checked={sprites.keepShape} />
          <span class="mirror" role="group" aria-label={t("modengine.sprite_view.mirror")}>
            {t("modengine.sprite_view.mirror")}
            <Button size="sm" variant="ghost" aria-pressed={place.flip_x} onclick={() => set({ ...place, flip_x: !place.flip_x })}>{t("modengine.sprite_view.flip_x")}</Button>
            <Button size="sm" variant="ghost" aria-pressed={place.flip_y} onclick={() => set({ ...place, flip_y: !place.flip_y })}>{t("modengine.sprite_view.flip_y")}</Button>
          </span>
        </div>
        <div class="row">
          <Button size="sm" disabled={!sprites.otherRect || matching} aria-busy={matching} title={t("modengine.sprite_view.sizes_and_moves_your_sprite")} onclick={matchDrawing}>{t("modengine.sprite_view.match")}</Button>
          <Button size="sm" disabled={!sprites.otherRect} title={t("modengine.sprite_view.your_sprite_takes_the_size")} onclick={fitToIt}>{t("modengine.sprite_view.fit_to_it")}</Button>
          <Button size="sm" title={t("modengine.sprite_view.your_sprite_s_middle_on")} onclick={centreOnIt}>{t("modengine.sprite_view.centre_on_it")}</Button>
          <Button size="sm" disabled={!sprites.mine?.size} title={t("modengine.sprite_view.your_file_at_its_own")} onclick={actualSize}>{t("modengine.sprite_view.actual_size")}</Button>
          <Button size="sm" title={t("modengine.sprite_view.fill_the_game_s_box")} onclick={resetPlace}>{t("common.reset")}</Button>
          {#if use && mineSet.length > 1}
            <Button size="sm" disabled={matching} title={t("modengine.sprite_view.copy_to_set_title")} onclick={copyToSet}>{t("modengine.sprite_view.copy_to_set")}</Button>
          {/if}
        </div>
        {#if matchNote}<p class="qm-muted" role="status">{matchNote}</p>{/if}
        {#if sprites.unsavedOthers.length > 0}<p class="qm-muted" role="status">{t("modengine.sprite_view.set_waits", { count: sprites.unsavedOthers.length })}</p>{/if}
      </PanelSection>
    {/if}
  </div>
  <SaveBar dirty={sprites.dirty} saving={sprites.saving} blocked={use ? undefined : t("modengine.sprite_view.the_game_does_not_load")} onrevert={() => sprites.revert()}>
    {#if sprites.lastSaved && !sprites.dirty}
      <p role="status">{qm(sprites.lastSaved.message)}</p>
      {#if sprites.lastSaved.written}
        <details>
          <summary>{t("modengine.sprite_view.lines_in", { file: sprites.lastSaved.file })}</summary>
          <pre class="written">{sprites.lastSaved.written}</pre>
        </details>
      {/if}
    {:else}
      <p>{t("modengine.sprite_view.into", { file: target })}</p>
    {/if}
  </SaveBar>
{/snippet}

<Dock tabs={sprites.mine ? [{ id: "line-up", label: t("modengine.sprite_view.line_up"), content: panel }] : []} />

<section class="qm-tool" aria-label={t("modengine.sprite_view.sprite_line_up")}>
  <div class="qm-tool-bar">
    {#if sprites.mine}
      <ZoomBar {zoom} {canvas} />
      <ViewMenu bind:ground={sprites.ground} />
      <Button size="sm" variant="ghost" aria-pressed={sprites.blinking} disabled={!sprites.mine || !sprites.other} title={t("modengine.sprite_view.shows_one_image_then_the")} onclick={() => (sprites.blinking = !sprites.blinking)}>{t("modengine.sprite_view.blink")}</Button>
    {/if}
    <Menu
      items={[
        { label: t("modengine.sprite_view.make_debris"), description: t("modengine.sprite_view.cut_jagged_pieces_from_your"), disabled: !sprites.mine?.url, onselect: () => (debris = true) },
        { label: t("modengine.sprite_view.make_wreck"), description: t("modengine.sprite_view.draw_a_burnt_wreck_from"), disabled: !sprites.mine?.url, onselect: () => (wrecking = true) },
        { label: t("modengine.sprite_view.make_crater"), description: t("modengine.sprite_view.draw_a_crater_in_the"), onselect: () => (cratering = true) },
      ]}
    >
      {#snippet trigger({ props })}<Button {...props} size="sm" variant="ghost">{t("modengine.sprite_view.make_image")} <IconChevronDown /></Button>{/snippet}
    </Menu>
    {#if box && sprites.mine}
      <span class="legend" title={t("modengine.sprite_view.the_space_the_game_gives")}>
        <span class="swatch" aria-hidden="true"></span>{t("modengine.sprite_view.game_box", { w: fmt(box.w), h: fmt(box.h) })}
        <span class="swatch mine-swatch" aria-hidden="true"></span>{t("modengine.sprite_view.your_sprite")}
      </span>
    {/if}
  </div>
  {#if sprites.mine}
    <SpriteCanvas bind:this={canvas} bind:zoom />
    <ToolHelp id="sprite-canvas-help" text={t("modengine.sprite_view.drag_your_sprite_to_move")} />
  {:else}
    <EmptyState title={t("modengine.sprite_view.no_sprite_yet")} body={t("modengine.sprite_view.line_up_an_image_of")}>
      {#snippet action()}<Button variant="primary" onclick={() => (picking = "mine")}>{t("modengine.sprite_view.pick_your_sprite")}</Button>{/snippet}
    </EmptyState>
  {/if}
</section>

<WreckMaker
  bind:open={wrecking}
  {folder}
  url={sprites.mine?.url ?? null}
  name={sprites.mine?.item.name ?? t("modengine.unsaved_dialog.your_sprite")}
  path={sprites.mine && sprites.mine.item.sprite.source === "workspace" && sprites.mine.item.sprite.owner === folder ? sprites.mine.item.sprite.path : null}
  global={use?.global ?? null}
  target={use?.original ? use.target : null}
/>

<CraterMaker bind:open={cratering} {folder} />

<DebrisMaker
  bind:open={debris}
  {folder}
  url={sprites.mine?.url ?? null}
  name={sprites.mine?.item.name ?? t("modengine.unsaved_dialog.your_sprite")}
  path={sprites.mine && sprites.mine.item.sprite.source === "workspace" && sprites.mine.item.sprite.owner === folder ? sprites.mine.item.sprite.path : null}
  global={use?.global ?? null}
  target={use?.original ? use.target : null}
/>

<SpritePicker
  bind:open={() => picking !== null, (v) => {
    if (!v) picking = null;
  }}
  mode={picking ?? "mine"}
  {folder}
  onpick={(item) => (picking === "other" ? void sprites.pickOther(item) : void pickMine(item.sprite.path))}
/>

<Dialog
  bind:open={() => asking !== null, (v) => !v && asking?.resolve(false)}
  title={t("modengine.sprite_view.save_the_place_first")}
  description={t("modengine.sprite_view.place_not_saved", { name: sprites.mine?.item.name ?? t("modengine.unsaved_dialog.your_sprite") })}
>
  {#snippet footer()}
    <Button variant="ghost" onclick={() => asking?.resolve(false)}>{t("common.cancel")}</Button>
    <Button
      onclick={() => {
        sprites.discard();
        asking?.resolve(true);
      }}>{t("modengine.sprite_view.dont_save")}</Button
    >
    <Button variant="primary" data-autofocus="" onclick={async () => asking?.resolve(await save())}>{t("common.save")}</Button>
  {/snippet}
</Dialog>

<style>
  /* X beside Y, width beside height. */
  .pairs {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }

  .scale {
    flex: 1 1 100%;
  }

  .row,
  .mirror {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--qm-space-1) var(--qm-space-2);
  }

  .mirror {
    margin-left: auto;
  }

  summary {
    color: var(--qm-text-muted);
    cursor: pointer;
  }

  .written {
    margin: var(--qm-space-1) 0 0;
    font-size: var(--qm-text-12);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .legend {
    display: inline-flex;
    align-items: center;
    gap: var(--qm-space-1);
    margin-left: auto;
    color: var(--qm-text-muted);
    font-variant-numeric: tabular-nums;
  }

  .swatch {
    display: inline-block;
    width: 14px;
    height: 0;
    margin-left: var(--qm-space-2);
    border-top: 2px dashed #e8c25a;
  }

  .mine-swatch {
    border-top: 2px solid #5fb4ff;
  }
</style>
