<script lang="ts">
  import RichText from "../../../components/ui/RichText.svelte";
  import { qm, t } from "../../../lib/i18n.svelte";
  import { untrack } from "svelte";
  import { Button, Callout, ConfirmDialog, Dialog, EmptyState } from "../../../components/ui";
  import type { SpriteItem, StructureZone } from "../../../lib/bindings";
  import { LEGEND, clone, colourOf, coverAt, coverBeside, fmt, fortifiedFloor, placedZone, round, sight, zoneLabel, type State } from "../../../lib/engine/structures";
  import { engine } from "../../../lib/stores/engine.svelte";
  import { outline } from "../../../lib/stores/outline.svelte";
  import { structures, type Tool } from "../../../lib/stores/structures.svelte";
  import Dock from "../Dock.svelte";
  import PanelSection from "../PanelSection.svelte";
  import SaveBar from "../SaveBar.svelte";
  import ToolHelp from "../ToolHelp.svelte";
  import ViewMenu from "../ViewMenu.svelte";
  import ZoomBar from "../ZoomBar.svelte";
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
  /** What the name box offers: the mod's own profiles, then the game's buildings. */
  const names = $derived([...new Set([...(list?.entries ?? []).map((e) => e.key), ...(list?.buildings ?? [])])]);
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
    if (!k) return;
    if (!(await settle())) {
      // The Outline goes back to what is still open.
      const row = opened ? outline.byKey(`structure:${opened.key}`) : null;
      if (row) outline.pick(row);
      return;
    }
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

  /** Saves the profile, after the files with unsaved edits: structures.toml may be one. */
  async function save(): Promise<boolean> {
    await engine.saveAll();
    return !structures.dirty;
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
</script>

{#snippet panel()}
  {#if opened && profile}
    <div class="qm-panel-body">
      <PanelSection id="structures.what" title={opened.key}>
        {#snippet actions()}<Button size="sm" variant="ghost" onclick={() => void close()}>{t("modengine.structures_view.open_another")}</Button>{/snippet}
        <p class="qm-muted">{whatLabel}{opened.saved ? "" : " " + t("modengine.structures_view.not_in_file")}</p>
        {#if opened.note}<Callout tone="info">{qm(opened.note)}</Callout>{/if}
        {#if opened.problem}<Callout tone="warn">{t("modengine.structures_view.unreadable", { problem: opened.problem })}</Callout>{/if}
        {#if opened.destroyed_key}<p class="qm-muted">{t("modengine.structures_view.destroyed_leaves", { key: opened.destroyed_key })}</p>{/if}
      </PanelSection>

      <PanelSection id="structures.test" title={t("modengine.structures_view.test")}>
        <div class="qm-nums">
          <label title={t("modengine.structures_view.the_shooter_s_weapon_penetration")}><span>{t("modengine.structures_view.penetration")}</span><input class="qm-field" type="number" step="1" value={structures.penetration} onchange={(e) => setPen(e.currentTarget)} aria-label={t("modengine.structures_view.penetration")} /></label>
        </div>
        {#if result}
          <p role="status">
            {t("modengine.structures_view.sight")} {#if result.s.blockedBy === null}<strong class="ok">{t("modengine.structures_view.passes")}</strong>{:else}<strong class="bad">{t("modengine.structures_view.blocked")}</strong> {t("modengine.structures_view.blocked_by", { zone: zoneLabel(profile.zones[result.s.blockedBy], result.s.blockedBy) })}{/if}.
          </p>
          <p role="status">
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
            <p class="qm-muted">{t("modengine.structures_view.facing_away", { zones: result.c.facingAway.map((n) => zoneLabel(profile.zones[n], n)).join(", ") })}</p>
          {/if}
          <div>
            <Button
              size="sm"
              variant="ghost"
              onclick={() => {
                structures.shooter = null;
                structures.soldier = null;
              }}>{t("common.clear")}</Button
            >
          </div>
        {:else}
          <p class="qm-muted">{t("modengine.structures_view.with_test_drag_from_a")}</p>
        {/if}
      </PanelSection>

      {#if structures.building}
        <PanelSection id="structures.floor" title={t("modengine.structures_view.floor_cover")}>
          <p class="qm-muted">{t("modengine.structures_view.the_cover_of_the_building")}</p>
          <div class="qm-nums">
            <label><span>{t("modengine.structures_view.standing")}</span><input class="qm-field" type="number" min="0" max="100" step="1" value={profile.floor_standing === null ? "" : fmt(profile.floor_standing)} placeholder={t("modengine.structures_view.games")} onchange={(e) => setFloor("floor_standing", e.currentTarget)} aria-label={t("modengine.structures_view.floor_cover_standing")} /></label>
            <label><span>{t("modengine.structures_view.fortified")}</span><input class="qm-field" type="number" min="0" max="100" step="1" value={profile.floor_fortified === null ? "" : fmt(profile.floor_fortified)} placeholder={fmt(fortifiedFloor(profile))} onchange={(e) => setFloor("floor_fortified", e.currentTarget)} aria-label={t("modengine.structures_view.floor_cover_fortified")} /></label>
          </div>
        </PanelSection>
      {/if}

      <PanelSection id="structures.zones" title={t("modengine.structures_view.zones")} flush>
        {#if profile.zones.length}
          <ul class="zones" title={t("modengine.structures_view.in_order_the_first_that")}>
            {#each profile.zones as z, i (i)}
              <li>
                <button type="button" class="zone-row" aria-pressed={structures.selected === i} onclick={() => (structures.selected = structures.selected === i ? null : i)}>
                  <span class="swatch" style:background={colourOf(z)} aria-hidden="true"></span>
                  <span class="zname">{zoneLabel(z, i)}</span>
                  {#if (z.cover ?? 0) > 0}<span class="qm-muted">{t("modengine.zone_card.cover")} {fmt(z.cover ?? 0)}</span>{/if}
                </button>
              </li>
            {/each}
          </ul>
        {:else}
          <p class="none qm-muted">{t("modengine.structures_view.none_yet_draw_one_with")}</p>
        {/if}
      </PanelSection>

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
    </div>

    <SaveBar dirty={structures.dirty} saving={structures.saving} onrevert={() => structures.discard()} disk={structures.changedOnDisk ? { path: "structures.toml", reload: () => void structures.reload(), keep: () => void structures.save(true) } : null} removeTitle={t("modengine.structures_view.take_this_profile_out_of")} onremove={opened.saved ? () => (confirmRemove = true) : undefined}>
      {#if structures.lastSaved && !structures.dirty}
        <p role="status">{qm(structures.lastSaved.message)}</p>
        {#each structures.lastSaved.warnings as w (w)}<p>{qm(w)}</p>{/each}
        {#if structures.lastSaved.written}
          <details>
            <summary>{t("modengine.structures_view.the_lines_in_structures_toml")}</summary>
            <pre class="written">{structures.lastSaved.written}</pre>
          </details>
        {/if}
      {:else}
        <p>{t("modengine.structures_view.into_structures_toml_keeping_its")}</p>
      {/if}
    </SaveBar>
  {/if}
{/snippet}

<Dock tabs={opened && profile ? [{ id: "zones", label: t("modengine.structures_view.zones"), content: panel }] : []} />

<section class="qm-tool" aria-label={t("modengine.structures_view.structures")}>
  {#if opened}
    <div class="qm-tool-bar">
      <div class="qm-segments" role="group" aria-label={t("modengine.structures_view.tool")}>
        {#each tools as tool (tool.value)}
          <Button size="sm" variant="ghost" title={tool.title} aria-pressed={structures.tool === tool.value} onclick={() => (structures.tool = tool.value)}>{tool.label}</Button>
        {/each}
      </div>
      <ZoomBar {zoom} {canvas} />
      <div class="qm-segments" role="group" aria-label={t("modengine.structures_view.state")}>
        {#each stateItems as s (s.value)}
          <Button size="sm" variant="ghost" aria-pressed={structures.state === s.value} onclick={() => (structures.state = s.value)}>{s.label}</Button>
        {/each}
      </div>
      <ViewMenu
        bind:ground={structures.ground}
        items={[
          { label: t("modengine.structures_view.picture"), checked: structures.showImage, onselect: () => (structures.showImage = !structures.showImage) },
          ...(structures.building ? [{ label: t("modengine.structures_view.floors"), description: t("modengine.structures_view.the_floor_areas_the_game"), checked: structures.showFloors, onselect: () => (structures.showFloors = !structures.showFloors) }] : []),
        ]}
      />
      <label class="inline" title={t("modengine.structures_view.turn_the_preview_as_the")}>{t("modengine.structures_view.turn")} <input class="qm-field" type="number" step="15" value={fmt(structures.turn)} onchange={(e) => setTurn(e.currentTarget)} aria-label={t("modengine.structures_view.preview_turn_in_degrees")} /></label>
      {#if !structures.building}
        <label class="inline" title={t("modengine.structures_view.the_size_the_object_is")}>{t("modengine.structures_view.size")} <input class="qm-field" type="number" step="1" min="1" value={fmt(structures.size)} onchange={(e) => setSize(e.currentTarget)} aria-label={t("modengine.structures_view.preview_size")} /></label>
      {/if}
    </div>
    <StructureCanvas bind:this={canvas} bind:zoom />
    <ToolHelp id="structure-canvas-help" text={t("modengine.structures_view.zones_snap_to_the_picture")}>
      <span class="legend" aria-label={t("modengine.structures_view.legend")}>
        {#each LEGEND as l (l.label)}
          <span class="item"><span class="swatch" style:background={l.colour} aria-hidden="true"></span>{l.label}</span>
        {/each}
      </span>
    </ToolHelp>
  {:else}
    <EmptyState title={t("modengine.structures_view.no_structure_open")} body={t("modengine.structures_view.walls_windows_doors_and_cover")}>
      {#snippet action()}
        <form
          class="opener"
          onsubmit={(e) => {
            e.preventDefault();
            void openKey(typed);
          }}
        >
          <label><span>{t("modengine.structures_view.structure_name")}</span><input class="qm-field" type="text" list="structure-names" bind:value={typed} placeholder={t("modengine.structures_view.church_sandbags_art_hut_png")} /></label>
          <datalist id="structure-names">{#each names as n (n)}<option value={n}></option>{/each}</datalist>
          <Button type="submit" variant="primary" disabled={!typed.trim()}>{t("common.open")}</Button>
          <Button onclick={() => (picking = true)}>{t("modengine.structures_view.pick_an_image")}</Button>
        </form>
        {#if list && list.buildings.length === 0}<p class="qm-muted">{t("modengine.structures_view.the_game_s_buildings_show")}</p>{/if}
        {#if list?.problem}<Callout tone="warn">{t("modengine.structures_view.toml_problem", { problem: qm(list.problem) })}</Callout>{/if}
        {#if structures.error}<Callout tone="warn">{qm(structures.error)}</Callout>{/if}
      {/snippet}
    </EmptyState>
  {/if}
</section>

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
    <Button variant="primary" data-autofocus="" onclick={async () => asking?.resolve(await save())}>{t("common.save")}</Button>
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
  .zones {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .zone-row {
    display: flex;
    align-items: center;
    gap: var(--qm-space-2);
    width: 100%;
    min-height: var(--qm-row-h);
    padding: 0 var(--qm-space-3);
    border: 0;
    background: none;
    font-size: var(--qm-text-13);
    text-align: left;
  }

  .zone-row:hover {
    background: var(--qm-hover);
  }

  .zone-row[aria-pressed="true"] {
    background: var(--qm-raised);
  }

  .zone-row:focus-visible {
    box-shadow: inset var(--qm-focus-ring);
  }

  .zname {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .none {
    padding: var(--qm-space-2) var(--qm-space-3);
  }

  .swatch {
    flex: none;
    width: 12px;
    height: 12px;
    border-radius: 2px;
  }

  .ok {
    color: var(--qm-ok);
  }

  .bad {
    color: var(--qm-danger);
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

  .inline {
    display: inline-flex;
    align-items: center;
    gap: var(--qm-space-1);
    color: var(--qm-text-muted);
  }

  .inline input {
    width: 5em;
  }

  .legend {
    display: flex;
    flex-wrap: wrap;
    gap: 0 var(--qm-space-3);
  }

  .item {
    display: inline-flex;
    align-items: center;
    gap: var(--qm-space-1);
  }

  .opener {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: var(--qm-space-2);
  }

  .opener label {
    display: grid;
    flex: 1 1 18em;
    gap: 2px;
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
  }

  .opener input {
    min-height: var(--qm-row-h);
    font-size: var(--qm-text-13);
  }
</style>
