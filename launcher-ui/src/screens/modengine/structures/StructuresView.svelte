<script lang="ts">
  import RichText from "../../../components/ui/RichText.svelte";
  import { qm, t } from "../../../lib/i18n.svelte";
  import { untrack } from "svelte";
  import { Badge, Button, Callout, ConfirmDialog, Dialog, EmptyState, Select } from "../../../components/ui";
  import type { SpriteItem, StructureZone } from "../../../lib/bindings";
  import { ZOOMS } from "../../../lib/engine/sprites";
  import { LEGEND, clone, colourOf, coverAt, coverBeside, fmt, fortifiedFloor, placedZone, round, sight, zoneLabel, type State } from "../../../lib/engine/structures";
  import { engine, isDirty } from "../../../lib/stores/engine.svelte";
  import type { Ground } from "../../../lib/stores/sprites.svelte";
  import { sprites } from "../../../lib/stores/sprites.svelte";
  import { structures, type Tool } from "../../../lib/stores/structures.svelte";
  import SpritePicker from "../sprites/SpritePicker.svelte";
  import StructureCanvas from "./StructureCanvas.svelte";
  import ZoneCard from "./ZoneCard.svelte";

  interface Props {
    folder: string;
  }
  let { folder }: Props = $props();

  let canvas = $state<StructureCanvas | null>(null);
  let zoom = $state(1);
  let picking = $state(false);
  let building = $state<string | undefined>(undefined);
  let typed = $state("");
  let asking = $state<{ resolve: (go: boolean) => void } | null>(null);
  let confirmRemove = $state(false);

  $effect(() => {
    const f = folder;
    structures.load(f).catch(() => {});
  });

  // A structure asked for from elsewhere.
  $effect(() => {
    const key = structures.request;
    if (!key || structures.folder !== folder) return;
    untrack(() => {
      structures.request = null;
      void openKey(key);
    });
  });

  const list = $derived(structures.list);
  const opened = $derived(structures.opened);
  const profile = $derived(structures.profile);
  const projectName = $derived(sprites.shelves.find((s) => s.source === "workspace" && s.owner === folder)?.label ?? folder);
  const editedThere = $derived(engine.files.some((f) => f.path.toLowerCase() === "structures.toml" && isDirty(f)));
  const buildingItems = $derived((list?.buildings ?? []).map((b) => ({ value: b, label: b })));
  const whatLabel = $derived(
    opened?.what === "building"
      ? t("modengine.structures_view.what_building")
      : opened?.what === "game_image"
        ? t("modengine.structures_view.what_game_image")
        : opened?.what === "mod_file"
          ? t("modengine.structures_view.what_mod_file")
          : opened?.what === "other_mod_file"
            ? t("modengine.structures_view.what_other_mod")
            : "",
  );

  /** Unsaved changes are settled before another structure replaces them. */
  function settle(): Promise<boolean> {
    if (!structures.dirty) return Promise.resolve(true);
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

  async function openKey(key: string) {
    const k = key.trim();
    if (!k || !(await settle())) return;
    await structures.open(k);
  }

  async function openImage(item: SpriteItem) {
    if (!(await settle())) return;
    await structures.openImage(item.sprite).catch(() => {});
  }

  async function close() {
    if (!(await settle())) return;
    structures.opened = null;
    structures.profile = null;
    structures.saved = null;
    structures.selected = null;
  }

  async function save(): Promise<boolean> {
    if (editedThere) return false;
    return structures.save();
  }

  function openFile() {
    engine.view = "files";
    void engine.open("structures.toml").catch(() => {});
  }

  // ---- Zones ----

  function setZone(i: number, z: StructureZone) {
    if (!profile) return;
    structures.set({ ...profile, zones: profile.zones.map((q, n) => (n === i ? z : q)) });
  }

  function moveZone(i: number, dir: -1 | 1) {
    if (!profile) return;
    const j = i + dir;
    if (j < 0 || j >= profile.zones.length) return;
    const zones = [...profile.zones];
    [zones[i], zones[j]] = [zones[j], zones[i]];
    structures.set({ ...profile, zones });
    structures.selected = j;
  }

  function duplicateZone(i: number) {
    if (!profile) return;
    const z = clone(profile.zones[i]);
    const copy = { ...z, origin: null, name: z.name ? t("profiles.manage_profiles_dialog.copy_name", { name: z.name }) : null, points: z.points.map(([x, y]) => [x + 10, y + 10] as [number, number]) };
    const zones = [...profile.zones.slice(0, i + 1), copy, ...profile.zones.slice(i + 1)];
    structures.set({ ...profile, zones });
    structures.selected = i + 1;
  }

  /** The object at `i`, then a strip of cover along each long side of it. */
  function coverBesideZone(i: number) {
    if (!profile) return;
    const [object, ...strips] = coverBeside(profile.zones[i]);
    const zones = [...profile.zones.slice(0, i), object, ...strips, ...profile.zones.slice(i + 1)];
    structures.set({ ...profile, zones });
    structures.selected = i + 1;
  }

  function deleteZone(i: number) {
    if (!profile) return;
    structures.set({ ...profile, zones: profile.zones.filter((_, n) => n !== i) });
    structures.selected = null;
  }

  function setFloor(which: "floor_standing" | "floor_fortified", input: HTMLInputElement) {
    if (!profile) return;
    const v = input.value.trim();
    if (v === "") {
      structures.set({ ...profile, [which]: null });
      return;
    }
    const n = Number(v);
    if (!Number.isFinite(n) || n < 0 || n > 100) {
      const now = profile[which];
      input.value = now === null ? "" : fmt(now);
      return;
    }
    structures.set({ ...profile, [which]: round(n) });
  }

  // ---- The test ----

  const size = $derived(structures.building ? 10 : structures.size);
  const result = $derived.by(() => {
    const p = profile;
    const a = structures.shooter;
    const b = structures.soldier;
    if (!p || !a || !b) return null;
    const placedProfile = { ...p, zones: p.zones.map((z) => placedZone(z, structures.turn, size)) };
    const s = sight(placedProfile.zones, structures.state, a, b);
    const c = coverAt(placedProfile, structures.building ? (opened?.floors ?? []) : [], structures.state, b, a, structures.penetration);
    return { s, c };
  });

  function setPen(input: HTMLInputElement) {
    const n = Number(input.value);
    if (!Number.isFinite(n)) {
      input.value = String(structures.penetration);
      return;
    }
    structures.penetration = round(n);
  }

  function setTurn(input: HTMLInputElement) {
    const n = Number(input.value);
    if (!Number.isFinite(n)) {
      input.value = fmt(structures.turn);
      return;
    }
    structures.turn = round(((n % 360) + 360) % 360);
  }

  function setSize(input: HTMLInputElement) {
    const n = Number(input.value);
    if (!Number.isFinite(n) || n <= 0) {
      input.value = fmt(structures.size);
      return;
    }
    structures.size = round(n);
  }

  function onkeydown(e: KeyboardEvent) {
    const typing = (e.target instanceof HTMLInputElement && e.target.type !== "checkbox") || e.target instanceof HTMLTextAreaElement;
    if (typing || !(e.ctrlKey || e.metaKey)) return;
    const k = e.key.toLowerCase();
    if (k === "z" && !e.shiftKey) {
      structures.undo();
      e.preventDefault();
    } else if (k === "y" || (k === "z" && e.shiftKey)) {
      structures.redo();
      e.preventDefault();
    } else if (k === "s" && structures.dirty) {
      void save();
      e.preventDefault();
    }
  }

  const tools: { value: Tool; label: string; title: string }[] = $derived([
    { value: "select", label: t("modengine.structures_view.tool_select"), title: t("modengine.structures_view.tool_select_help") },
    { value: "line", label: t("modengine.structures_view.tool_line"), title: t("modengine.structures_view.tool_line_help") },
    { value: "box", label: t("modengine.structures_view.tool_box"), title: t("modengine.structures_view.tool_box_help") },
    { value: "circle", label: t("modengine.structures_view.tool_circle"), title: t("modengine.structures_view.tool_circle_help") },
    { value: "poly", label: t("modengine.structures_view.tool_poly"), title: t("modengine.structures_view.tool_poly_help") },
    { value: "test", label: t("modengine.structures_view.tool_test"), title: t("modengine.structures_view.tool_test_help") },
  ]);
  const stateItems: { value: State; label: string }[] = $derived([
    { value: "standing", label: t("modengine.zone_card.standing") },
    { value: "fortified", label: t("modengine.zone_card.fortified") },
    { value: "destroyed", label: t("modengine.structures_view.destroyed") },
  ]);
  const grounds: { value: Ground; label: string }[] = $derived([
    { value: "checker", label: t("modengine.structures_view.ground_checks") },
    { value: "dark", label: t("modengine.structures_view.ground_dark") },
    { value: "light", label: t("modengine.structures_view.ground_light") },
  ]);
  const zoomText = $derived(`${Math.round(zoom * 100)}%`);
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="structures" {onkeydown}>
  <section class="controls" aria-label={t("modengine.structures_view.structures")}>
    <div class="scroll">
      <h2 class="qm-stencil head">{t("modengine.structures_view.structures_of", { name: projectName })}</h2>
      {#if !opened}
        <p class="qm-muted intro">
          {t("modengine.structures_view.walls_windows_doors_and_cover")}
        </p>
        {#if list?.problem}
          <Callout tone="warn">{t("modengine.structures_view.toml_problem", { problem: qm(list.problem) })}</Callout>
        {/if}
        <section class="card" aria-label={t("modengine.structures_view.in_this_mod")}>
          <h3 class="title">{t("modengine.structures_view.in_this_mod")}</h3>
          {#if list && list.entries.length}
            <ul class="entries">
              {#each list.entries as e (e.key)}
                <li>
                  <button type="button" class="entry" onclick={() => void openKey(e.key)}>
                    <span class="mono key">{e.key}</span>
                    <span class="qm-muted small">{t("modengine.structures_view.zone_count", { count: e.zones })}</span>
                    {#if e.problem}<Badge tone="warn">{t("modengine.structures_view.can_t_be_read")}</Badge>{/if}
                  </button>
                </li>
              {/each}
            </ul>
          {:else}
            <p class="qm-muted small">{list?.exists ? t("modengine.structures_view.no_profiles") : t("modengine.structures_view.no_file")}</p>
          {/if}
        </section>
        <section class="card" aria-label={t("modengine.structures_view.open_a_structure")}>
          <h3 class="title">{t("common.open")}</h3>
          {#if buildingItems.length}
            <div class="row">
              <div class="grow"><Select label={t("modengine.structures_view.a_building_of_the_game")} items={buildingItems} bind:value={building} placeholder={t("modengine.structures_view.choose_a_building")} /></div>
              <Button size="sm" disabled={!building} onclick={() => building && void openKey(building)}>{t("common.open")}</Button>
            </div>
          {:else}
            <p class="qm-muted small">{t("modengine.structures_view.the_game_s_buildings_show")}</p>
          {/if}
          <Button onclick={() => (picking = true)}>{t("modengine.structures_view.pick_an_image")}</Button>
          <form
            class="row"
            onsubmit={(e) => {
              e.preventDefault();
              void openKey(typed);
            }}
          >
            <label class="field grow"><span class="small qm-muted">{t("modengine.structures_view.or_its_name")}</span><input type="text" bind:value={typed} placeholder={t("modengine.structures_view.church_sandbags_art_hut_png")} aria-label={t("modengine.structures_view.structure_name")} /></label>
            <Button size="sm" type="submit" disabled={!typed.trim()}>{t("common.open")}</Button>
          </form>
        </section>
        {#if structures.error}
          <Callout tone="warn">{qm(structures.error)}</Callout>
        {/if}
      {:else if profile}
        <section class="card" aria-label={t("modengine.structures_view.structure")}>
          <div class="row spread">
            <h3 class="title mono key" title={opened.key}>{opened.key}</h3>
            <Button size="sm" variant="ghost" onclick={() => void close()}>{t("modengine.structures_view.open_another")}</Button>
          </div>
          <p class="qm-muted small">{whatLabel}{opened.saved ? "" : " " + t("modengine.structures_view.not_in_file")}</p>
          {#if opened.note}<Callout tone="info">{qm(opened.note)}</Callout>{/if}
          {#if opened.problem}<Callout tone="warn">{t("modengine.structures_view.unreadable", { problem: opened.problem })}</Callout>{/if}
          {#if opened.destroyed_key}
            <p class="qm-muted small">{t("modengine.structures_view.destroyed_leaves", { key: opened.destroyed_key })}</p>
          {/if}
        </section>

        {#if structures.building}
          <section class="card" aria-label={t("modengine.structures_view.floor_cover")}>
            <h3 class="title">{t("modengine.structures_view.floor_cover")}</h3>
            <p class="qm-muted small">{t("modengine.structures_view.the_cover_of_the_building")}</p>
            <div class="nums">
              <label><span>{t("modengine.structures_view.standing")}</span><input type="number" min="0" max="100" step="1" value={profile.floor_standing === null ? "" : fmt(profile.floor_standing)} placeholder={t("modengine.structures_view.games")} onchange={(e) => setFloor("floor_standing", e.currentTarget)} aria-label={t("modengine.structures_view.floor_cover_standing")} /></label>
              <label><span>{t("modengine.structures_view.fortified")}</span><input type="number" min="0" max="100" step="1" value={profile.floor_fortified === null ? "" : fmt(profile.floor_fortified)} placeholder={fmt(fortifiedFloor(profile))} onchange={(e) => setFloor("floor_fortified", e.currentTarget)} aria-label={t("modengine.structures_view.floor_cover_fortified")} /></label>
            </div>
          </section>
        {/if}

        <section class="card" aria-label={t("modengine.structures_view.zones")}>
          <h3 class="title">{t("modengine.structures_view.zones")}</h3>
          {#if profile.zones.length}
            <p class="qm-muted small">{t("modengine.structures_view.in_order_the_first_that")}</p>
            <ul class="zones">
              {#each profile.zones as z, i (i)}
                <li>
                  <button type="button" class="zone-row" aria-pressed={structures.selected === i} onclick={() => (structures.selected = structures.selected === i ? null : i)}>
                    <span class="swatch" style:background={colourOf(z)} aria-hidden="true"></span>
                    <span class="zname">{zoneLabel(z, i)}</span>
                    {#if (z.cover ?? 0) > 0}<span class="qm-muted small">{fmt(z.cover ?? 0)}</span>{/if}
                  </button>
                </li>
              {/each}
            </ul>
          {:else}
            <p class="qm-muted small">{t("modengine.structures_view.none_yet_draw_one_with")}</p>
          {/if}
        </section>

        {#if structures.zone && structures.selected !== null}
          {@const i = structures.selected}
          <ZoneCard
            zone={structures.zone}
            index={i}
            count={profile.zones.length}
            onchange={(z) => setZone(i, z)}
            onmove={(d) => moveZone(i, d)}
            onduplicate={() => duplicateZone(i)}
            oncoverbeside={() => coverBesideZone(i)}
            ondelete={() => deleteZone(i)}
          />
        {/if}

        <section class="card" aria-label={t("modengine.structures_view.test")}>
          <h3 class="title">{t("modengine.structures_view.test")}</h3>
          <div class="nums">
            <label title={t("modengine.structures_view.the_shooter_s_weapon_penetration")}><span>{t("modengine.structures_view.penetration")}</span><input type="number" step="1" value={structures.penetration} onchange={(e) => setPen(e.currentTarget)} aria-label={t("modengine.structures_view.penetration")} /></label>
          </div>
          {#if result}
            <p class="small" role="status">
              {t("modengine.structures_view.sight")} {#if result.s.blockedBy === null}<strong class="ok">{t("modengine.structures_view.passes")}</strong>{:else}<strong class="bad">{t("modengine.structures_view.blocked")}</strong> {t("modengine.structures_view.blocked_by", { zone: zoneLabel(profile.zones[result.s.blockedBy], result.s.blockedBy) })}{/if}.
            </p>
            <p class="small" role="status">
              {#if result.c.zone !== null}
                {result.c.resist > 0
                  ? t("modengine.structures_view.cover_from_resist", { cover: fmt(result.c.cover), zone: zoneLabel(profile.zones[result.c.zone], result.c.zone), pen: fmt(result.c.penetration) })
                  : t("modengine.structures_view.cover_from", { cover: fmt(result.c.cover), zone: zoneLabel(profile.zones[result.c.zone], result.c.zone) })}
              {:else if result.c.floor !== null}
                {t("modengine.structures_view.cover_floor", { cover: fmt(result.c.cover) })}
              {:else}
                {t("modengine.structures_view.no_cover")}
              {/if}
              <RichText key="modengine.structures_view.stopped" args={{ pct: Math.round(result.c.chance * 100) }} />
            </p>
            {#if result.c.facingAway.length}
              <p class="qm-muted small">{t("modengine.structures_view.facing_away", { zones: result.c.facingAway.map((n) => zoneLabel(profile.zones[n], n)).join(", ") })}</p>
            {/if}
            <Button
              size="sm"
              variant="ghost"
              onclick={() => {
                structures.shooter = null;
                structures.soldier = null;
              }}>{t("common.clear")}</Button
            >
          {:else}
            <p class="qm-muted small">{t("modengine.structures_view.with_test_drag_from_a")}</p>
          {/if}
        </section>

        <div class="row">
          <Button size="sm" variant="ghost" disabled={structures.undoSize === 0} onclick={() => structures.undo()}>{t("common.undo")}</Button>
          <Button size="sm" variant="ghost" disabled={structures.redoSize === 0} onclick={() => structures.redo()}>{t("common.redo")}</Button>
        </div>
      {/if}
    </div>

    {#if opened && profile}
      <section class="savebar" aria-label={t("common.save")}>
        <div class="row wrap">
          <Button variant="primary" disabled={!structures.dirty || structures.saving || editedThere} aria-busy={structures.saving} onclick={() => void save()}>
            {structures.saving ? t("common.saving") : t("modengine.sprite_view.save")}
          </Button>
          {#if structures.dirty}
            <Button variant="ghost" title={t("modengine.structures_view.back_to_the_profile_as")} onclick={() => structures.discard()}>{t("modengine.structures_view.revert")}</Button>
            <Badge tone="warn">{t("modengine.structures_view.not_saved")}</Badge>
          {:else if opened.saved}
            <Button variant="ghost" disabled={structures.saving || editedThere} title={t("modengine.structures_view.take_this_profile_out_of")} onclick={() => (confirmRemove = true)}>{t("modengine.structures_view.remove_from_mod")}</Button>
          {/if}
        </div>
        {#if editedThere}
          <p class="note small" role="status">
            {t("modengine.sprite_view.edited_there", { file: "structures.toml" })}
            <button type="button" class="link" onclick={openFile}>{t("modengine.sprite_view.open_it")}</button>
          </p>
        {:else if structures.lastSaved}
          <p class="saved small" role="status">{qm(structures.lastSaved.message)}</p>
          {#each structures.lastSaved.warnings as w (w)}
            <p class="note small">{qm(w)}</p>
          {/each}
          {#if structures.lastSaved.written}
            <details class="lines">
              <summary class="small">{t("modengine.structures_view.the_lines_in_structures_toml")}</summary>
              <pre class="written">{structures.lastSaved.written}</pre>
            </details>
          {/if}
        {:else}
          <p class="qm-muted small">{t("modengine.structures_view.into_structures_toml_keeping_its")}</p>
        {/if}
      </section>
    {/if}
  </section>

  <section class="view" aria-label={t("modengine.structures_view.picture")}>
    {#if opened}
      <div class="bar">
        <div class="seg" role="group" aria-label={t("modengine.structures_view.tool")}>
          {#each tools as tool (tool.value)}
            <button type="button" title={tool.title} aria-pressed={structures.tool === tool.value} onclick={() => (structures.tool = tool.value)}>{tool.label}</button>
          {/each}
        </div>
        <div class="row" role="group" aria-label={t("modengine.structures_view.zoom")}>
          <Button size="sm" variant="ghost" aria-label={t("modengine.structures_view.zoom_out")} disabled={zoom <= ZOOMS[0]} onclick={() => canvas?.zoomBy(-1)}>-</Button>
          <span class="zoom small" aria-live="polite">{zoomText}</span>
          <Button size="sm" variant="ghost" aria-label={t("modengine.structures_view.zoom_in")} disabled={zoom >= ZOOMS[ZOOMS.length - 1]} onclick={() => canvas?.zoomBy(1)}>+</Button>
          <Button size="sm" variant="ghost" onclick={() => canvas?.fit()}>{t("modengine.structures_view.fit")}</Button>
          <Button size="sm" variant="ghost" onclick={() => canvas?.zoomTo(1)}>{t("modengine.structures_view.game_size")}</Button>
        </div>
      </div>
      <div class="bar">
        <div class="seg" role="group" aria-label={t("modengine.structures_view.state")}>
          {#each stateItems as s (s.value)}
            <button type="button" aria-pressed={structures.state === s.value} onclick={() => (structures.state = s.value)}>{s.label}</button>
          {/each}
        </div>
        <label class="inline small" title={t("modengine.structures_view.turn_the_preview_as_the")}>{t("modengine.structures_view.turn")} <input type="number" step="15" value={fmt(structures.turn)} onchange={(e) => setTurn(e.currentTarget)} aria-label={t("modengine.structures_view.preview_turn_in_degrees")} /></label>
        {#if !structures.building}
          <label class="inline small" title={t("modengine.structures_view.the_size_the_object_is")}>{t("modengine.structures_view.size")} <input type="number" step="1" min="1" value={fmt(structures.size)} onchange={(e) => setSize(e.currentTarget)} aria-label={t("modengine.structures_view.preview_size")} /></label>
        {:else}
          <button type="button" class="toggle" aria-pressed={structures.showFloors} title={t("modengine.structures_view.the_floor_areas_the_game")} onclick={() => (structures.showFloors = !structures.showFloors)}>{t("modengine.structures_view.floors")}</button>
        {/if}
        <button type="button" class="toggle" aria-pressed={structures.showImage} onclick={() => (structures.showImage = !structures.showImage)}>{t("modengine.structures_view.picture")}</button>
        <div class="seg" role="group" aria-label={t("modengine.structures_view.background")}>
          {#each grounds as g (g.value)}
            <button type="button" aria-pressed={structures.ground === g.value} onclick={() => (structures.ground = g.value)}>{g.label}</button>
          {/each}
        </div>
      </div>
      <div class="legend small" aria-label={t("modengine.structures_view.legend")}>
        {#each LEGEND as l (l.label)}
          <span class="item"><span class="swatch" style:background={l.colour} aria-hidden="true"></span>{l.label}</span>
        {/each}
      </div>
      <StructureCanvas bind:this={canvas} bind:zoom />
      <p id="structure-canvas-help" class="qm-muted small help">
        {t("modengine.structures_view.zones_snap_to_the_picture")}
      </p>
    {:else}
      <div class="empty">
        <EmptyState title={t("modengine.structures_view.no_structure_open")} body={t("modengine.structures_view.empty_text")} />
      </div>
      <p id="structure-canvas-help" hidden></p>
    {/if}
  </section>
</div>

<SpritePicker bind:open={picking} mode="other" {folder} onpick={(item) => void openImage(item)} />

<Dialog
  bind:open={() => asking !== null, (v) => !v && asking?.resolve(false)}
  title={t("modengine.structures_view.save_the_profile_first")}
  description={t("modengine.structures_view.not_saved_desc", { name: structures.opened?.key ?? t("modengine.structures_view.this_structure") })}
>
  {#snippet footer()}
    <Button variant="ghost" onclick={() => asking?.resolve(false)}>{t("common.cancel")}</Button>
    <Button
      onclick={() => {
        if (structures.saved) structures.profile = clone(structures.saved);
        asking?.resolve(true);
      }}>{t("modengine.sprite_view.dont_save")}</Button
    >
    <Button variant="primary" data-autofocus="" disabled={editedThere} onclick={async () => asking?.resolve(await save())}>{t("common.save")}</Button>
  {/snippet}
</Dialog>

<ConfirmDialog
  bind:open={confirmRemove}
  title={t("modengine.structures_view.remove_the_profile")}
  body={t("modengine.structures_view.remove_body", { key: structures.opened?.key ?? "" })}
  confirmLabel={t("common.remove")}
  onconfirm={() => void structures.remove()}
/>

<style>
  .structures {
    display: grid;
    flex: 1;
    grid-template-columns: minmax(15rem, 19rem) minmax(0, 1fr);
    grid-template-rows: minmax(0, 1fr);
    gap: var(--qm-space-4);
    min-height: 0;
  }

  .controls {
    display: flex;
    flex-direction: column;
    min-height: 0;
  }

  .scroll {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: var(--qm-space-3);
    min-height: 0;
    padding-right: var(--qm-space-2);
    padding-bottom: var(--qm-space-3);
    overflow-y: auto;
  }

  .savebar {
    display: flex;
    flex: none;
    flex-direction: column;
    gap: var(--qm-space-1);
    padding-top: var(--qm-space-3);
    border-top: 1px solid var(--qm-border);
  }

  .savebar p {
    margin: 0;
  }

  .head {
    margin: 0;
    font-size: var(--qm-text-16);
  }

  .intro {
    margin: 0;
    font-size: var(--qm-text-13);
  }

  .card {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-2);
    padding-bottom: var(--qm-space-3);
    border-bottom: 1px solid var(--qm-border);
  }

  .card p {
    margin: 0;
  }

  .title {
    margin: 0;
    font-family: var(--qm-font-stencil);
    font-size: var(--qm-text-13);
    letter-spacing: 0.06em;
    text-transform: uppercase;
  }

  .title.key {
    overflow: hidden;
    font-family: var(--qm-font-mono);
    letter-spacing: 0;
    text-overflow: ellipsis;
    text-transform: none;
    white-space: nowrap;
  }

  .row {
    display: flex;
    align-items: center;
    gap: var(--qm-space-2);
  }

  .row.spread {
    justify-content: space-between;
    min-width: 0;
  }

  .wrap {
    flex-wrap: wrap;
  }

  .grow {
    flex: 1;
    min-width: 0;
  }

  form.row {
    align-items: flex-end;
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .small {
    font-size: var(--qm-text-12);
  }

  .mono {
    font-family: var(--qm-font-mono);
  }

  input {
    min-width: 0;
    padding: 2px var(--qm-space-1);
    border: 1px solid var(--qm-border-strong);
    border-radius: var(--qm-radius-sm);
    background: var(--qm-surface);
    color: var(--qm-text);
    font: inherit;
    font-variant-numeric: tabular-nums;
  }

  input:focus-visible {
    box-shadow: var(--qm-focus-ring);
    outline: none;
  }

  .entries,
  .zones {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .entry,
  .zone-row {
    display: flex;
    align-items: center;
    gap: var(--qm-space-2);
    width: 100%;
    padding: 3px var(--qm-space-2);
    border: 1px solid transparent;
    border-radius: var(--qm-radius-sm);
    background: none;
    color: var(--qm-text);
    font: inherit;
    font-size: var(--qm-text-12);
    text-align: left;
    cursor: pointer;
  }

  .entry:hover,
  .zone-row:hover {
    background: var(--qm-surface-raised);
  }

  .zone-row[aria-pressed="true"] {
    border-color: var(--qm-accent);
    background: color-mix(in srgb, var(--qm-accent) 14%, transparent);
  }

  .entry .key,
  .zname {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .swatch {
    flex: none;
    width: 12px;
    height: 12px;
    border-radius: 2px;
  }

  .nums {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--qm-space-1) var(--qm-space-2);
  }

  .nums label {
    display: flex;
    align-items: center;
    gap: var(--qm-space-1);
    min-width: 0;
    font-size: var(--qm-text-12);
  }

  .nums label span {
    flex: none;
    color: var(--qm-text-muted);
  }

  .nums input {
    flex: 1;
    width: 100%;
  }

  .ok {
    color: var(--qm-ok);
  }

  .bad {
    color: var(--qm-danger, #e5534b);
  }

  .note {
    color: var(--qm-text-muted);
  }

  .saved {
    color: var(--qm-ok);
  }

  .link {
    padding: 0;
    border: 0;
    background: none;
    color: var(--qm-accent-text);
    font: inherit;
    text-decoration: underline;
    cursor: pointer;
  }

  .lines summary {
    color: var(--qm-text-muted);
    cursor: pointer;
  }

  .written {
    margin: var(--qm-space-2) 0 0;
    padding: var(--qm-space-2);
    border-radius: var(--qm-radius-sm);
    background: var(--qm-surface-raised);
    font-family: var(--qm-font-mono);
    font-size: var(--qm-text-12);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .view {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-2);
    min-width: 0;
    min-height: 0;
  }

  .bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--qm-space-2) var(--qm-space-3);
  }

  .zoom {
    min-width: 3.2rem;
    text-align: center;
    font-variant-numeric: tabular-nums;
  }

  .seg {
    display: inline-flex;
    flex-wrap: wrap;
    border: 1px solid var(--qm-border-strong);
    border-radius: var(--qm-radius-sm);
    overflow: hidden;
  }

  .seg button,
  .toggle {
    padding: 2px var(--qm-space-2);
    border: 0;
    background: none;
    color: var(--qm-text-muted);
    font: inherit;
    font-size: var(--qm-text-12);
    cursor: pointer;
  }

  .toggle {
    border: 1px solid var(--qm-border-strong);
    border-radius: var(--qm-radius-sm);
  }

  .seg button[aria-pressed="true"],
  .toggle[aria-pressed="true"] {
    background: color-mix(in srgb, var(--qm-accent) 18%, transparent);
    color: var(--qm-text);
  }

  .inline {
    display: inline-flex;
    align-items: center;
    gap: var(--qm-space-1);
    color: var(--qm-text-muted);
  }

  .inline input {
    width: 4.2rem;
  }

  .legend {
    display: flex;
    flex-wrap: wrap;
    gap: var(--qm-space-1) var(--qm-space-3);
    color: var(--qm-text-muted);
  }

  .legend .item {
    display: inline-flex;
    align-items: center;
    gap: var(--qm-space-1);
  }

  .help {
    flex: none;
    margin: 0;
  }

  .empty {
    display: flex;
    flex: 1;
    align-items: flex-start;
    justify-content: center;
    padding-top: var(--qm-space-6);
    border: 1px dashed var(--qm-border);
    border-radius: var(--qm-radius-sm);
  }
</style>
